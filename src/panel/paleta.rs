//! La paleta de comandos (Ctrl K): busca proyectos y acciones por nombre y
//! ejecuta la elegida.

use std::ops::Range;

use gpui::{Context, Entity, ScrollStrategy, UniformListScrollHandle, Window};

use super::{Panel, modelo::*};
use crate::{
    difuso,
    formato::{ruta_corta, sin_esquema},
    ui::campo::{Campo, EventoCampo},
};

/// Una entrada de la paleta que encaja con la consulta, con las letras que coinciden.
pub(super) struct Resultado {
    pub(super) entrada: EntradaPaleta,
    pub(super) rangos: Vec<Range<usize>>,
}

/// Puntos que se restan cuando la consulta encaja con el detalle y no con el título.
const CASTIGO_DETALLE: i32 = 15;

impl Panel {
    /// Todo lo que se puede hacer desde la paleta, en el orden en que se muestra
    /// sin consulta: proyectos, acciones del proyecto a la vista, generales y,
    /// al final, ejecutar o detener los demás.
    fn entradas_paleta(&self) -> Vec<EntradaPaleta> {
        let mut v = Vec::new();
        let entrada = |titulo: String,
                       detalle: &str,
                       teclas: Option<&'static str>,
                       icono: &'static str,
                       accion: AccionPaleta| EntradaPaleta {
            titulo,
            detalle: detalle.to_string().into(),
            teclas,
            proyecto: None,
            icono,
            accion,
        };
        const IR_A: [&str; 9] = [
            "Ctrl 1", "Ctrl 2", "Ctrl 3", "Ctrl 4", "Ctrl 5", "Ctrl 6", "Ctrl 7", "Ctrl 8",
            "Ctrl 9",
        ];
        for (i, p) in self.proyectos.iter().enumerate() {
            let detalle = if p.corriendo() {
                p.direccion()
                    .map(|u| sin_esquema(&u).trim_end_matches('/').to_string())
                    .unwrap_or_else(|| p.estado.texto())
            } else {
                format!("{} · {}", p.deteccion.resumen(), ruta_corta(&p.ruta))
            };
            v.push(EntradaPaleta {
                titulo: p.nombre().to_string(),
                detalle: detalle.into(),
                teclas: IR_A.get(i).copied(),
                proyecto: Some((p.nombre(), p.estado.clone())),
                icono: "",
                accion: AccionPaleta::IrA(p.id),
            });
        }

        let acciones_de = |p: &Proyecto, actual: bool, v: &mut Vec<EntradaPaleta>| {
            let nombre = p.nombre();
            let teclas = |t| actual.then_some(t);
            if p.corriendo() || p.esperando() {
                v.push(entrada(
                    format!("Detener {nombre}"),
                    "Ctrl C al proceso; si no sale, se fuerza",
                    teclas("⇧ F5"),
                    "■",
                    AccionPaleta::Detener(p.id),
                ));
            } else if let Some(comando) = p.comando_activo() {
                v.push(entrada(
                    format!("Ejecutar {nombre}"),
                    comando,
                    teclas("F5"),
                    "▶",
                    AccionPaleta::Ejecutar(p.id),
                ));
            }
            if p.corriendo() {
                v.push(entrada(
                    format!("Reiniciar {nombre}"),
                    p.comando_activo().unwrap_or(""),
                    teclas("Ctrl R"),
                    "↻",
                    AccionPaleta::Reiniciar(p.id),
                ));
                if let Some(url) = p.direccion() {
                    v.push(entrada(
                        format!("Abrir {nombre} en el navegador"),
                        sin_esquema(&url),
                        None,
                        "↗",
                        AccionPaleta::Navegador(url.clone()),
                    ));
                }
            }
        };

        if let Some(p) = self.actual() {
            if let (Some(Some(puerto)), Some(d)) = (p.puerto_ocupado, &p.dueno_puerto) {
                v.push(entrada(
                    format!("Liberar el puerto {puerto}"),
                    &format!("Cierra {} (pid {}) y vuelve a ejecutar", d.nombre, d.pid),
                    None,
                    "⚡",
                    AccionPaleta::LiberarPuerto(p.id),
                ));
            }
            acciones_de(p, true, &mut v);
            let ruta = ruta_corta(&p.ruta);
            v.extend([
                entrada(
                    "Abrir en el editor".into(),
                    &ruta,
                    Some("Ctrl E"),
                    "✎",
                    AccionPaleta::Abrir(Abrir::Editor),
                ),
                entrada(
                    "Abrir una terminal".into(),
                    &ruta,
                    Some("Ctrl T"),
                    ">_",
                    AccionPaleta::Abrir(Abrir::Terminal),
                ),
                entrada(
                    "Abrir la carpeta".into(),
                    &ruta,
                    None,
                    "▤",
                    AccionPaleta::Abrir(Abrir::Carpeta),
                ),
                entrada(
                    "Ajustes del proyecto".into(),
                    "Nombre, variables de entorno, reinicio automático",
                    Some("Ctrl ,"),
                    "⚙",
                    AccionPaleta::Ajustes,
                ),
                entrada(
                    "Ir al siguiente error".into(),
                    "En la salida del proyecto",
                    Some("F8"),
                    "⚠",
                    AccionPaleta::SiguienteError,
                ),
                entrada(
                    "Limpiar la salida".into(),
                    "Vacía el registro del proyecto",
                    Some("Ctrl L"),
                    "⌫",
                    AccionPaleta::Limpiar,
                ),
                entrada(
                    "Guardar la salida en un archivo".into(),
                    "Como texto, en un .log",
                    Some("Ctrl S"),
                    "⤓",
                    AccionPaleta::Exportar,
                ),
            ]);
        }

        v.extend([
            entrada(
                "Agregar carpeta".into(),
                "Detecta cómo ejecutarla",
                Some("Ctrl O"),
                "+",
                AccionPaleta::Agregar,
            ),
            entrada(
                "Ejecutar todos".into(),
                "Los que tienen comando y están detenidos",
                Some("Ctrl F5"),
                "▶",
                AccionPaleta::EjecutarTodos,
            ),
            entrada(
                "Detener todos".into(),
                "Todo lo que está en marcha",
                Some("Ctrl Alt F5"),
                "■",
                AccionPaleta::DetenerTodos,
            ),
            entrada(
                if self.preferencias.horas {
                    "Ocultar las horas".into()
                } else {
                    "Mostrar las horas".into()
                },
                "Hora de llegada de cada línea",
                Some("Ctrl H"),
                "◷",
                AccionPaleta::Horas,
            ),
            entrada(
                if self.preferencias.notificaciones {
                    "Desactivar las notificaciones".into()
                } else {
                    "Activar las notificaciones".into()
                },
                "Aviso del escritorio cuando algo falla sin que lo veas",
                None,
                "◉",
                AccionPaleta::Notificaciones,
            ),
            entrada(
                "Atajos de teclado".into(),
                "Todos los atajos",
                Some("Ctrl /"),
                "?",
                AccionPaleta::Atajos,
            ),
        ]);

        for p in self
            .proyectos
            .iter()
            .filter(|p| Some(p.id) != self.seleccionado)
        {
            acciones_de(p, false, &mut v);
        }
        v
    }

    /// Las entradas que encajan con lo escrito, de la que más a la que menos.
    pub(super) fn resultados_paleta(&self, cx: &Context<Self>) -> Vec<Resultado> {
        let consulta = self.campo_paleta.read(cx).texto().trim().to_string();
        let mut con_puntos: Vec<(i32, Resultado)> = self
            .entradas_paleta()
            .into_iter()
            .filter_map(|entrada| {
                let (puntos, rangos) = match difuso::puntuar(&consulta, &entrada.titulo) {
                    Some(c) => (c.puntos, c.rangos),
                    None => {
                        let c = difuso::puntuar(&consulta, &entrada.detalle)?;
                        (c.puntos - CASTIGO_DETALLE, Vec::new())
                    }
                };
                Some((puntos, Resultado { entrada, rangos }))
            })
            .collect();
        if !consulta.is_empty() {
            // Estable: a igualdad de puntos se respeta el orden de la lista.
            con_puntos.sort_by_key(|(puntos, _)| -puntos);
        }
        con_puntos.into_iter().map(|(_, r)| r).collect()
    }

    pub(super) fn abrir_paleta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.paleta.is_some() {
            self.cerrar_paleta(window, cx);
            return;
        }
        self.atajos = false;
        self.paleta = Some(Paleta {
            elegido: 0,
            scroll: UniformListScrollHandle::new(),
        });
        self.campo_paleta.update(cx, |c, cx| {
            c.poner_texto("", cx);
            c.enfocar(window, cx);
        });
        cx.notify();
    }

    pub(super) fn cerrar_paleta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.paleta = None;
        window.focus(&self.foco, cx);
        cx.notify();
    }

    fn mover_en_paleta(&mut self, paso: isize, cx: &mut Context<Self>) {
        let total = self.resultados_paleta(cx).len();
        let Some(paleta) = &mut self.paleta else {
            return;
        };
        if total == 0 {
            return;
        }
        paleta.elegido = (paleta.elegido as isize + paso).rem_euclid(total as isize) as usize;
        paleta
            .scroll
            .scroll_to_item(paleta.elegido, ScrollStrategy::Nearest);
        cx.notify();
    }

    pub(super) fn elegir_en_paleta(&mut self, indice: usize, cx: &mut Context<Self>) {
        if let Some(paleta) = &mut self.paleta
            && paleta.elegido != indice
        {
            paleta.elegido = indice;
            cx.notify();
        }
    }

    pub(super) fn evento_paleta(
        &mut self,
        _: &Entity<Campo>,
        evento: &EventoCampo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoCampo::Cambio => {
                if let Some(paleta) = &mut self.paleta {
                    paleta.elegido = 0;
                    paleta.scroll.scroll_to_item(0, ScrollStrategy::Top);
                }
                cx.notify();
            }
            EventoCampo::Arriba => self.mover_en_paleta(-1, cx),
            EventoCampo::Abajo => self.mover_en_paleta(1, cx),
            EventoCampo::Enviar | EventoCampo::EnviarAtras => {
                let elegido = self.paleta.as_ref().map_or(0, |p| p.elegido);
                self.ejecutar_paleta(elegido, window, cx);
            }
            EventoCampo::Cancelar => self.cerrar_paleta(window, cx),
        }
    }

    /// Cierra la paleta y hace lo que dice la entrada `indice` de los resultados.
    pub(super) fn ejecutar_paleta(
        &mut self,
        indice: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(accion) = self
            .resultados_paleta(cx)
            .into_iter()
            .nth(indice)
            .map(|r| r.entrada.accion)
        else {
            return;
        };
        self.cerrar_paleta(window, cx);
        match accion {
            AccionPaleta::IrA(id) => self.seleccionar(id, cx),
            AccionPaleta::Ejecutar(id) => {
                self.seleccionar(id, cx);
                self.ejecutar(id, cx);
            }
            AccionPaleta::Detener(id) => self.detener(id, cx),
            AccionPaleta::Reiniciar(id) => {
                self.seleccionar(id, cx);
                self.reiniciar(id, cx);
            }
            AccionPaleta::LiberarPuerto(id) => self.liberar_puerto(id, cx),
            AccionPaleta::Navegador(url) => cx.open_url(&url),
            AccionPaleta::Abrir(que) => self.abrir(que, cx),
            AccionPaleta::Agregar => self.elegir_carpetas(cx),
            AccionPaleta::EjecutarTodos => self.ejecutar_todos(cx),
            AccionPaleta::DetenerTodos => self.detener_todos(cx),
            AccionPaleta::Ajustes => {
                if !self.ajustes {
                    self.alternar_ajustes(window, cx);
                }
            }
            AccionPaleta::Limpiar => self.limpiar(cx),
            AccionPaleta::Exportar => self.exportar(cx),
            AccionPaleta::Horas => self.alternar_horas(cx),
            AccionPaleta::Notificaciones => self.alternar_notificaciones(cx),
            AccionPaleta::SiguienteError => self.saltar_error(1, cx),
            AccionPaleta::Atajos => {
                self.atajos = true;
                cx.notify();
            }
        }
    }
}
