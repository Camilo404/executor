//! Arrancar y detener procesos, recibir su salida, medir su consumo y
//! reiniciarlos si se caen.

use std::time::{Duration, Instant};

use futures::StreamExt;
use gpui::{Context, SystemNotification, SystemNotificationAction, Task};

use super::{Panel, modelo::*};
use crate::{
    config, formato,
    proceso::{self, Evento, Fin},
    salida::{diagnostico, resaltado::Nivel},
    sistema::{self, Uso},
};

/// Si un proceso aguantó esto en marcha, el siguiente fallo no cuenta como seguido.
const VIDA_ESTABLE: Duration = Duration::from_secs(30);
const MAX_REINTENTOS: u32 = 8;
pub(super) const PREFIJO_NOTIFICACION: &str = "executor-";

impl Panel {
    /// Cada segundo: mide CPU, memoria y puertos de lo que corre y refresca los
    /// tiempos que se muestran.
    pub(super) fn pulso(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let mut vuelta: u64 = 0;
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                vuelta += 1;
                let Ok(grupos) = this.update(cx, |this, _| {
                    this.proyectos
                        .iter()
                        .filter_map(|p| p.pgid.map(|g| (p.id, g)))
                        .collect::<Vec<_>>()
                }) else {
                    break;
                };
                if grupos.is_empty() {
                    let seguir = this.update(cx, |this, cx| {
                        if vuelta.is_multiple_of(10) || this.proyectos.iter().any(|p| p.esperando())
                        {
                            cx.notify();
                        }
                    });
                    if seguir.is_err() {
                        break;
                    }
                    continue;
                }
                let con_puertos = vuelta % 3 == 1;
                let medidas = cx
                    .background_executor()
                    .spawn(async move {
                        grupos
                            .into_iter()
                            .map(|(id, g)| {
                                (
                                    id,
                                    sistema::medir(g),
                                    con_puertos.then(|| sistema::puertos(g)),
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                    .await;
                if this
                    .update(cx, |this, cx| this.actualizar_medidas(medidas, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
    }

    fn actualizar_medidas(
        &mut self,
        medidas: Vec<(usize, Option<Uso>, Option<Vec<u16>>)>,
        cx: &mut Context<Self>,
    ) {
        let ahora = Instant::now();
        for (id, uso, puertos) in medidas {
            let Some(p) = self.proyecto_mut(id) else {
                continue;
            };
            if !p.corriendo() {
                continue;
            }
            let m = &mut p.medidas;
            if let (Some(antes), Some(cuando), Some(uso)) = (m.uso, m.medido, uso) {
                m.cpu = Some(sistema::cpu(&antes, &uso, ahora - cuando));
            }
            m.uso = uso;
            m.medido = Some(ahora);
            if let Some(puertos) = puertos {
                m.puertos = puertos;
            }
        }
        cx.notify();
    }

    pub(super) fn ejecutar(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(p) = self.proyecto_mut(id) else {
            return;
        };
        if p.corriendo() {
            return;
        }
        p._reintento = None;
        let Some(comando) = p.comando_activo().map(str::to_string) else {
            p.estado = Estado::Error("No hay comando".into());
            cx.notify();
            return;
        };
        let linea = match p.deteccion.necesita_instalar(&p.ruta) {
            Some(instalar) => format!("{instalar} && {comando}"),
            None => comando,
        };
        let (entorno, invalidas) = config::leer_entorno(&p.entorno);
        p.url = None;
        p.puerto_ocupado = None;
        p.falta_programa = None;
        p.medidas = Medidas::default();
        let mut cabecera = format!("$ {linea}");
        if !entorno.is_empty() {
            let claves: Vec<&str> = entorno.iter().map(|(k, _)| k.as_str()).collect();
            cabecera.push_str(&format!("   [entorno: {}]", claves.join(", ")));
        }
        p.agregar_linea(cabecera, TipoLinea::Sistema);
        if !invalidas.is_empty() {
            p.agregar_linea(
                format!("Se ignoran variables mal escritas: {}", invalidas.join(" ")),
                TipoLinea::Sistema,
            );
        }
        match proceso::iniciar(&p.ruta, &linea, &entorno) {
            Ok(ejecucion) => {
                p.pgid = Some(ejecucion.pgid);
                p.estado = Estado::Ejecutando;
                p.inicio = Some(Instant::now());
                let mut eventos = ejecucion.eventos;
                p._lector = Some(cx.spawn(async move |this, cx| {
                    while let Some(evento) = eventos.next().await {
                        // Agrupa lo que ya llegó para redibujar una vez por lote.
                        let mut lote = vec![evento];
                        while let Ok(evento) = eventos.try_recv() {
                            lote.push(evento);
                        }
                        if this
                            .update(cx, |this, cx| this.recibir(id, lote, cx))
                            .is_err()
                        {
                            break;
                        }
                    }
                }));
            }
            Err(e) => {
                p.agregar_linea(format!("No se pudo iniciar: {e}"), TipoLinea::Error);
                p.estado = Estado::Error(e.to_string());
            }
        }
        if self.seleccionado == Some(id) {
            self.seguir = true;
            self.recalcular_busqueda();
        }
        self.bajar_al_final();
        cx.notify();
    }

    fn recibir(&mut self, id: usize, lote: Vec<Evento>, cx: &mut Context<Self>) {
        let visto = self.seleccionado == Some(id) && self.ventana_activa;
        let Some(p) = self.proyecto_mut(id) else {
            return;
        };
        let primera_nueva = p.base + p.lineas.len();
        let mut descartadas = 0;
        let mut termino = None;
        for evento in lote {
            match evento {
                Evento::Salida { texto, error } => {
                    if p.url.is_none() {
                        p.url = diagnostico::extraer_url(&texto);
                    }
                    if p.puerto_ocupado.is_none() {
                        p.puerto_ocupado = diagnostico::puerto_ocupado(&texto);
                    }
                    if error && p.falta_programa.is_none() {
                        p.falta_programa = diagnostico::programa_no_encontrado(&texto);
                    }
                    let tipo = if error {
                        TipoLinea::Error
                    } else {
                        TipoLinea::Normal
                    };
                    let (errores, avisos) = (p.errores, p.avisos);
                    descartadas += p.agregar_linea(texto, tipo);
                    if !visto {
                        p.sin_leer.0 += p.errores.saturating_sub(errores);
                        p.sin_leer.1 += p.avisos.saturating_sub(avisos);
                    }
                }
                Evento::Termino(fin) => termino = Some(fin),
            }
        }
        if let Some(fin) = termino {
            self.al_terminar(id, fin, cx);
        }
        if self.seleccionado == Some(id) {
            if let Some(p) = self.proyectos.iter().find(|p| p.id == id) {
                let base = p.base;
                if descartadas > 0 {
                    self.busqueda.recortar(base);
                    if let Some(s) = &self.seleccion
                        && s.ancla.linea.min(s.cursor.linea) < base
                    {
                        self.seleccion = None;
                    }
                }
                if !self.busqueda.consulta.is_empty() {
                    let desde = primera_nueva.max(base);
                    let lineas: Vec<&str> = p.lineas[desde - base..]
                        .iter()
                        .map(|l| l.texto.as_ref())
                        .collect();
                    self.busqueda.agregar(desde, lineas);
                }
            }
            self.bajar_al_final();
        }
        cx.notify();
    }

    fn al_terminar(&mut self, id: usize, fin: Fin, cx: &mut Context<Self>) {
        let notificar = self.preferencias.notificaciones
            && (!self.ventana_activa || self.seleccionado != Some(id));
        let Some(p) = self.proyecto_mut(id) else {
            return;
        };
        p.pgid = None;
        p.medidas = Medidas::default();
        let pedido = p.estado == Estado::Deteniendo;
        let duro = p.inicio.take().map(|i| i.elapsed()).unwrap_or_default();
        p.estado = if pedido {
            Estado::Detenido
        } else {
            Estado::Termino(fin)
        };
        p.ultima = Some(Ultima {
            cuando: Instant::now(),
            duro,
            estado: p.estado.clone(),
        });
        let mensaje = match (pedido, fin) {
            (true, _) => format!("Proceso detenido · duró {}", formato::duracion(duro)),
            (false, Fin::Codigo(0)) => {
                format!("El proceso terminó · duró {}", formato::duracion(duro))
            }
            (false, Fin::Codigo(c)) => format!("El proceso terminó con código {c}"),
            (false, Fin::Senal(s)) => format!("El proceso terminó por la señal {s}"),
        };
        p.agregar_linea(mensaje, TipoLinea::Sistema);
        let fallo = !pedido && fin != Fin::Codigo(0);
        let reiniciar = std::mem::take(&mut p.reiniciar);

        // Reinicio automático con espera creciente si se cae varias veces seguidas.
        let mut espera = None;
        if fallo && p.reinicio_automatico && !reiniciar {
            if duro >= VIDA_ESTABLE {
                p.reintentos = 0;
            }
            if p.reintentos < MAX_REINTENTOS {
                let segundos = 1u64 << p.reintentos.min(4);
                p.reintentos += 1;
                espera = Some(Duration::from_secs(segundos));
            } else {
                p.agregar_linea(
                    format!(
                        "Se cayó {MAX_REINTENTOS} veces seguidas: el reinicio automático se detiene"
                    ),
                    TipoLinea::Sistema,
                );
                p.reintentos = 0;
            }
        }
        if !fallo {
            p.reintentos = 0;
        }
        if let Some(espera) = espera {
            p.estado = Estado::Reintentando(Instant::now() + espera);
            p.agregar_linea(
                format!(
                    "Reinicio automático en {} (intento {})",
                    formato::duracion(espera),
                    p.reintentos
                ),
                TipoLinea::Sistema,
            );
            p._reintento = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(espera).await;
                this.update(cx, |this, cx| {
                    if this.proyecto(id).is_some_and(Proyecto::esperando) {
                        this.ejecutar(id, cx);
                    }
                })
                .ok();
            }));
        }

        if fallo && notificar {
            let nombre = p.nombre();
            let detalle = p
                .lineas
                .iter()
                .rev()
                .find(|l| l.nivel() == Some(Nivel::Error))
                .map(|l| recortar(&l.texto, 140))
                .unwrap_or_else(|| p.estado.texto());
            let titulo = if espera.is_some() {
                format!("{nombre} se cayó y se reinicia")
            } else {
                format!("{nombre} se detuvo con error")
            };
            cx.show_system_notification(SystemNotification {
                tag: format!("{PREFIJO_NOTIFICACION}{id}").into(),
                title: titulo.into(),
                body: detalle.into(),
                actions: if espera.is_some() {
                    vec![]
                } else {
                    vec![SystemNotificationAction {
                        id: "reiniciar".into(),
                        label: "Reiniciar".into(),
                    }]
                },
            });
        }
        if reiniciar {
            // Fuera de esta tarea, que es la que está terminando.
            cx.spawn(async move |this, cx| {
                this.update(cx, |this, cx| this.ejecutar(id, cx)).ok();
            })
            .detach();
        }
    }

    pub(super) fn detener(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(p) = self.proyecto_mut(id) else {
            return;
        };
        if p.esperando() {
            // Cancela el reinicio automático pendiente.
            p._reintento = None;
            p.reintentos = 0;
            p.estado = Estado::Detenido;
            p.agregar_linea("Reinicio automático cancelado".into(), TipoLinea::Sistema);
        } else if let Some(pgid) = p.pgid {
            proceso::detener(pgid);
            p.estado = Estado::Deteniendo;
        }
        cx.notify();
    }

    pub(super) fn reiniciar(&mut self, id: usize, cx: &mut Context<Self>) {
        match self.proyecto_mut(id) {
            Some(p) if p.corriendo() => {
                p.reiniciar = true;
                p.reintentos = 0;
                self.detener(id, cx);
            }
            Some(p) => {
                p.reintentos = 0;
                self.ejecutar(id, cx)
            }
            None => {}
        }
    }

    pub(super) fn ejecutar_todos(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<usize> = self
            .proyectos
            .iter()
            .filter(|p| !p.corriendo() && p.comando_activo().is_some())
            .map(|p| p.id)
            .collect();
        for id in &ids {
            self.ejecutar(*id, cx);
        }
        if ids.is_empty() {
            self.avisar("No hay nada más que ejecutar", TipoAviso::Info, cx);
        }
    }

    pub(super) fn detener_todos(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<usize> = self
            .proyectos
            .iter()
            .filter(|p| (p.corriendo() && p.estado != Estado::Deteniendo) || p.esperando())
            .map(|p| p.id)
            .collect();
        for id in ids {
            self.detener(id, cx);
        }
    }
}
