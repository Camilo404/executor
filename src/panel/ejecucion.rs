//! Arrancar y detener procesos, recibir su salida, medir su consumo y
//! reiniciarlos si se caen.

use std::time::{Duration, Instant};

use futures::StreamExt;
use gpui::{Context, SystemNotification, SystemNotificationAction, Task, Window};

use super::{Panel, modelo::*};
use crate::{
    config::{self, dotenv},
    deteccion::puerto,
    formato,
    idioma::t,
    proceso::{self, Evento, Fin},
    salida::{
        diagnostico,
        listo::{self, Motivo, Senal},
        resaltado::Nivel,
    },
    sistema::{self, Dueno, Uso},
    tr,
};

/// Si un proceso aguantó esto en marcha, el siguiente fallo no cuenta como seguido.
const VIDA_ESTABLE: Duration = Duration::from_secs(30);
const MAX_REINTENTOS: u32 = 8;
/// Entre un lote de salida y el siguiente: lo que llegue mientras tanto se
/// junta, así un proceso que escribe sin parar no redibuja más de una vez por cuadro.
const PAUSA_ENTRE_LOTES: Duration = Duration::from_millis(16);
pub(super) const PREFIJO_NOTIFICACION: &str = "executor-";
/// Sin señal de listo (en modo automático), se da por iniciado si lleva esto
/// en marcha y [`SILENCIO`] sin escribir, o en cuanto llega a
/// [`TOPE_SIN_SENAL`]: un proceso sin puerto ni aviso, como un worker, no se
/// queda «Iniciando» para siempre.
const ESPERA_SIN_SENAL: Duration = Duration::from_secs(10);
const SILENCIO: Duration = Duration::from_secs(3);
const TOPE_SIN_SENAL: Duration = Duration::from_secs(30);
/// Cuánto se espera la respuesta de una sonda de salud.
const LIMITE_SONDA: Duration = Duration::from_millis(1500);
/// Cada cuántos segundos se pregunta a la sonda de un proyecto ya listo.
const CADA_SONDA: u64 = 5;
/// Sondas seguidas sin respuesta sana para decir que no responde.
const FALLOS_SALUD: u32 = 3;

impl Panel {
    /// Cada segundo: mide CPU, memoria y puertos de lo que corre y refresca los
    /// tiempos que se muestran.
    pub(super) fn pulso(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let mut vuelta: u64 = 0;
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                vuelta += 1;
                let Ok((grupos, esperas, sondas)) = this.update(cx, |this, _| {
                    this.refrescar_bandeja();
                    let grupos: Vec<_> = this
                        .proyectos
                        .iter()
                        .filter_map(|p| p.pgid.map(|g| (p.id, g)))
                        .collect();
                    let esperas: Vec<_> = this
                        .proyectos
                        .iter()
                        .filter(|p| p.iniciando())
                        .map(|p| (p.id, p.senal()))
                        .collect();
                    // Las sondas HTTP: cada segundo mientras arranca; cada
                    // CADA_SONDA segundos cuando ya está listo.
                    let sondas: Vec<(usize, String, bool)> = this
                        .proyectos
                        .iter()
                        .filter(|p| p.corriendo())
                        .filter_map(|p| match p.senal() {
                            Senal::Http(url) if p.iniciando() => Some((p.id, url, true)),
                            Senal::Http(url)
                                if p.estado == Estado::Ejecutando
                                    && vuelta.is_multiple_of(CADA_SONDA) =>
                            {
                                Some((p.id, url, false))
                            }
                            _ => None,
                        })
                        .collect();
                    (grupos, esperas, sondas)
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
                // Mientras alguno espera a escuchar en un puerto, se miran cada segundo.
                let con_puertos = vuelta % 3 == 1 || esperas.iter().any(|(_, s)| *s == Senal::Auto);
                let (medidas, en_su_puerto, respuestas) = cx
                    .background_executor()
                    .spawn(async move {
                        let pgids: Vec<i32> = grupos.iter().map(|&(_, g)| g).collect();
                        let medidas = sistema::medir_grupos(&pgids, con_puertos);
                        let medidas: Vec<_> = grupos
                            .into_iter()
                            .zip(medidas)
                            .map(|((id, _), (uso, puertos))| (id, uso, puertos))
                            .collect();
                        let en_su_puerto: Vec<(usize, u16)> = esperas
                            .into_iter()
                            .filter_map(|(id, senal)| match senal {
                                Senal::Puerto(n) if sistema::puerto_en_uso(n) => Some((id, n)),
                                _ => None,
                            })
                            .collect();
                        let respuestas: Vec<Sonda> = sondas
                            .into_iter()
                            .map(|(id, url, arrancando)| Sonda {
                                id,
                                codigo: sistema::http::estado(&url, LIMITE_SONDA),
                                url,
                                arrancando,
                            })
                            .collect();
                        (medidas, en_su_puerto, respuestas)
                    })
                    .await;
                if this
                    .update(cx, |this, cx| {
                        this.actualizar_medidas(medidas, cx);
                        this.comprobar_listos(&en_su_puerto, &respuestas, cx);
                        this.anotar_salud(&respuestas, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
    }

    /// Cada 3 s: la rama de git de cada proyecto y, cada 6 s, cuántos cambios
    /// sin confirmar tiene el que está a la vista.
    pub(super) fn vigilar_git(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let mut vuelta: u64 = 0;
            loop {
                let Ok((rutas, actual)) = this.update(cx, |this, _| {
                    let rutas: Vec<_> = this
                        .proyectos
                        .iter()
                        .map(|p| (p.id, p.ruta.clone()))
                        .collect();
                    let actual = this.actual().map(|p| (p.id, p.ruta.clone()));
                    (rutas, actual)
                }) else {
                    break;
                };
                let con_cambios = vuelta.is_multiple_of(2);
                let (ramas, cambios) = cx
                    .background_executor()
                    .spawn(async move {
                        let ramas: Vec<_> = rutas
                            .into_iter()
                            .map(|(id, ruta)| (id, sistema::git::rama(&ruta)))
                            .collect();
                        let cambios = actual
                            .filter(|(id, _)| {
                                con_cambios && ramas.iter().any(|(i, r)| i == id && r.is_some())
                            })
                            .map(|(id, ruta)| (id, sistema::git::cambios(&ruta)));
                        (ramas, cambios)
                    })
                    .await;
                let seguir = this.update(cx, |this, cx| {
                    let mut cambio = false;
                    for (id, rama) in ramas {
                        if let Some(p) = this.proyecto_mut(id)
                            && p.rama != rama
                        {
                            p.rama = rama;
                            cambio = true;
                        }
                    }
                    if let Some((id, cambios)) = cambios
                        && let Some(p) = this.proyecto_mut(id)
                        && p.cambios != cambios
                    {
                        p.cambios = cambios;
                        cambio = true;
                    }
                    if cambio {
                        cx.notify();
                    }
                });
                if seguir.is_err() {
                    break;
                }
                vuelta += 1;
                cx.background_executor().timer(Duration::from_secs(3)).await;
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
            if let Some(uso) = uso {
                m.anotar(m.cpu.unwrap_or(0.), uso.memoria);
            }
            m.uso = uso;
            m.medido = Some(ahora);
            if let Some(puertos) = puertos {
                m.puertos = puertos;
            }
        }
        cx.notify();
    }

    /// Da por listos los que esperan un puerto que ya escucha (`en_su_puerto`,
    /// los de puerto fijo; los automáticos, si su grupo escucha en alguno) y,
    /// sin señal, los que llevan un rato en marcha y en silencio.
    fn comprobar_listos(
        &mut self,
        en_su_puerto: &[(usize, u16)],
        sondas: &[Sonda],
        cx: &mut Context<Self>,
    ) {
        let ahora = Instant::now();
        let listos: Vec<(usize, Option<Motivo>)> = self
            .proyectos
            .iter()
            .filter(|p| p.iniciando())
            .filter_map(|p| match p.senal() {
                Senal::Puerto(_) => en_su_puerto
                    .iter()
                    .find(|(id, _)| *id == p.id)
                    .map(|&(_, n)| (p.id, Some(Motivo::Puerto(n)))),
                // Mientras compila, ni el puerto ni el silencio dicen que esté listo
                // (el servidor de Angular abre el puerto antes de compilar).
                Senal::Auto => match p.medidas.puertos.first() {
                    Some(&puerto) if !p.compilando => Some((p.id, Some(Motivo::Puerto(puerto)))),
                    _ => sin_senal(p.inicio, p.ultima_salida, p.compilando, ahora)
                        .then_some((p.id, None)),
                },
                Senal::Texto(_) => None,
                Senal::Http(_) => sondas
                    .iter()
                    .find(|s| s.id == p.id && s.arrancando)
                    .and_then(|s| {
                        let codigo = s.codigo.filter(|c| sistema::http::sano(*c))?;
                        Some((p.id, Some(Motivo::Http(s.url.clone(), codigo))))
                    }),
            })
            .collect();
        for (id, motivo) in listos {
            self.marcar_listo(id, motivo, cx);
        }
    }

    /// Lo que contestaron las sondas de los proyectos ya listos: tras
    /// [`FALLOS_SALUD`] fallos seguidos, «no responde»; al volver a contestar
    /// bien, se dice en el registro.
    fn anotar_salud(&mut self, sondas: &[Sonda], cx: &mut Context<Self>) {
        let notificar = self.preferencias.notificaciones;
        for sonda in sondas.iter().filter(|s| !s.arrancando) {
            let Some(p) = self.proyecto_mut(sonda.id).filter(|p| p.corriendo()) else {
                continue;
            };
            let destino = crate::formato::sin_esquema(&sonda.url).to_string();
            let respuesta = match sonda.codigo {
                Some(c) => c.to_string(),
                None => t("sin respuesta", "no answer").into(),
            };
            if sonda.codigo.is_some_and(sistema::http::sano) {
                p.fallos_salud = 0;
                p.primer_fallo = None;
                if let Some(desde) = p.no_responde.take() {
                    let duro = formato::duracion(desde.elapsed());
                    self.linea_de_sistema(
                        sonda.id,
                        tr!(
                            "✓ Vuelve a responder · GET {destino} → {respuesta} (no respondió durante {duro})",
                            "✓ Responding again · GET {destino} → {respuesta} (it didn't for {duro})"
                        ),
                    );
                }
                continue;
            }
            p.fallos_salud += 1;
            let primer_fallo = *p.primer_fallo.get_or_insert_with(Instant::now);
            if p.fallos_salud < FALLOS_SALUD || p.no_responde.is_some() {
                continue;
            }
            // «No responde desde hace…» cuenta desde la primera sonda que falló.
            p.no_responde = Some(primer_fallo);
            let nombre = p.nombre();
            self.linea_de_sistema(
                sonda.id,
                tr!(
                    "✗ No responde · GET {destino} → {respuesta}, {FALLOS_SALUD} veces seguidas. El proceso sigue en marcha.",
                    "✗ Not responding · GET {destino} → {respuesta}, {FALLOS_SALUD} times in a row. The process is still running."
                ),
            );
            if notificar {
                cx.show_system_notification(SystemNotification {
                    tag: format!("{PREFIJO_NOTIFICACION}{}", sonda.id).into(),
                    title: tr!("{nombre} no responde", "{nombre} isn't responding").into(),
                    body: format!("GET {destino} → {respuesta}").into(),
                    actions: vec![SystemNotificationAction {
                        id: "reiniciar".into(),
                        label: t("Reiniciar", "Restart").into(),
                    }],
                });
            }
        }
        if !sondas.is_empty() {
            cx.notify();
        }
    }

    /// Pasa el proyecto de «Iniciando» a «Ejecutando», lo anota en el registro
    /// y deja seguir a los grupos que lo esperaban.
    fn marcar_listo(&mut self, id: usize, motivo: Option<Motivo>, cx: &mut Context<Self>) {
        let Some(p) = self.proyecto_mut(id).filter(|p| p.iniciando()) else {
            return;
        };
        if let Some(linea) = dar_por_listo(p, motivo) {
            self.linea_de_sistema(id, linea);
        }
        self.avanzar_grupos(cx);
        cx.notify();
    }

    /// Arranca el proyecto ya, sin mirar sus dependencias: lo que usan los
    /// grupos, los reinicios y las cadenas de dependencias. Las personas y los
    /// agentes pasan por [`Panel::ejecutar`].
    pub(super) fn lanzar(&mut self, id: usize, cx: &mut Context<Self>) {
        let colores = self.preferencias.colores;
        let Some(p) = self.proyecto_mut(id) else {
            return;
        };
        if p.corriendo() {
            return;
        }
        p._reintento = None;
        let Some(comando) = p.comando_activo().map(str::to_string) else {
            p.estado = Estado::Error(t("No hay comando", "No command").into());
            cx.notify();
            return;
        };
        // El puerto que usa en lugar del suyo, mientras no cambie de comando.
        if p.otro_puerto.as_ref().is_some_and(|o| o.comando != comando) {
            p.otro_puerto = None;
        }
        let otro_puerto = p.otro_puerto.clone();
        let comando = match &otro_puerto {
            Some(o) => {
                let guion = puerto::guion(&p.ruta, &comando);
                puerto::cambiar(&comando, guion.as_deref(), o.ocupado, o.nuevo).linea
            }
            None => comando,
        };
        let linea = match p.deteccion.necesita_instalar(&p.ruta) {
            Some(instalar) => format!("{instalar} && {comando}"),
            None => comando,
        };
        // Archivos .env < [env] de executor.toml < lo escrito en los ajustes.
        let archivos = p.archivos_entorno_efectivos();
        let (mut entorno, ilegibles) = dotenv::cargar(&p.ruta, &archivos);
        let del_repo = p
            .deteccion
            .repo
            .as_ref()
            .map_or(&[][..], |r| &r.entorno[..]);
        let claves_repo = !del_repo.is_empty();
        for (clave, valor) in del_repo {
            dotenv::poner(&mut entorno, clave.clone(), valor.clone());
        }
        let (manuales, invalidas) = config::leer_entorno(&p.entorno);
        let claves_manuales: Vec<String> = manuales.iter().map(|(k, _)| k.clone()).collect();
        for (clave, valor) in manuales {
            dotenv::poner(&mut entorno, clave, valor);
        }
        if let Some(o) = &otro_puerto {
            dotenv::poner(&mut entorno, "PORT".into(), o.nuevo.to_string());
        }
        p.url = None;
        p.puerto_ocupado = None;
        p.dueno_puerto = None;
        p.falta_programa = None;
        p.medidas = Medidas::default();
        p.listo_en = None;
        p.fallos_salud = 0;
        p.primer_fallo = None;
        p.no_responde = None;
        p.ultima_salida = None;
        p.compilando = false;
        let mut cabecera = format!("$ {linea}");
        // De dónde sale el entorno: los archivos (en su orden) y las claves escritas a mano.
        let mut archivos = archivos;
        dotenv::ordenar(&mut archivos);
        let repo = if claves_repo {
            crate::deteccion::repo::ARCHIVO
        } else {
            ""
        };
        let origen: Vec<String> = [
            archivos.join(", "),
            repo.to_string(),
            claves_manuales.join(", "),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
        if !origen.is_empty() {
            cabecera.push_str(&tr!("   [entorno: {}]", "   [env: {}]", origen.join(" · ")));
        }
        if let Some(o) = &otro_puerto {
            cabecera.push_str(&tr!(
                "   [puerto {} en vez del {}]",
                "   [port {} instead of {}]",
                o.nuevo,
                o.ocupado
            ));
        }
        p.registro.agregar(cabecera, TipoLinea::Sistema);
        for fallo in ilegibles {
            p.registro.agregar(
                tr!("No se pudo leer {fallo}", "Could not read {fallo}"),
                TipoLinea::Sistema,
            );
        }
        if !invalidas.is_empty() {
            p.registro.agregar(
                tr!(
                    "Se ignoran variables mal escritas: {}",
                    "Ignoring malformed variables: {}",
                    invalidas.join(" ")
                ),
                TipoLinea::Sistema,
            );
        }
        match proceso::iniciar(&p.ruta, &linea, &entorno, colores) {
            Ok(ejecucion) => {
                p.pgid = Some(ejecucion.pgid);
                p.entrada = Some(ejecucion.entrada);
                p.estado = Estado::Iniciando;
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
                        cx.background_executor().timer(PAUSA_ENTRE_LOTES).await;
                    }
                }));
            }
            Err(e) => {
                p.registro.agregar(
                    tr!("No se pudo iniciar: {e}", "Could not start: {e}"),
                    TipoLinea::Error,
                );
                p.estado = Estado::Error(e.to_string());
            }
        }
        if self.seleccionado == Some(id) {
            self.seguir = true;
            self.recalcular_busqueda();
        }
        self.vigilar_carpeta(id, cx);
        self.bajar_al_final();
        cx.notify();
    }

    /// Si el proyecto se reinicia al guardar y está en marcha, empieza a vigilar
    /// su carpeta (si no lo hacía ya). Los cambios que llegan juntos (un
    /// formateador que toca varios archivos) se esperan 400 ms y cuentan como uno.
    pub(super) fn vigilar_carpeta(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(p) = self.proyecto_mut(id) else {
            return;
        };
        if !p.al_guardar || p._vigia.is_some() || !p.corriendo() {
            return;
        }
        let (vigia, mut cambios) = match crate::vigia::vigilar(&p.ruta) {
            Ok(v) => v,
            Err(e) => {
                p.al_guardar = false;
                self.avisar(
                    tr!(
                        "No se puede vigilar la carpeta: {e}",
                        "Can't watch the folder: {e}"
                    ),
                    TipoAviso::Alerta,
                    cx,
                );
                return;
            }
        };
        let tarea = cx.spawn(async move |this, cx| {
            while let Some(primera) = cambios.next().await {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                let mut rutas = vec![primera];
                while let Ok(ruta) = cambios.try_recv() {
                    if !rutas.contains(&ruta) {
                        rutas.push(ruta);
                    }
                }
                if this
                    .update(cx, |this, cx| this.al_cambiar_archivos(id, rutas, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        p._vigia = Some((vigia, tarea));
    }

    /// Cambiaron archivos de la carpeta: reinicia el proceso, o lo vuelve a
    /// arrancar si se había caído (al arreglar un error de compilación, por ejemplo).
    fn al_cambiar_archivos(
        &mut self,
        id: usize,
        rutas: Vec<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.proyecto(id) else {
            return;
        };
        let caido = matches!(p.estado, Estado::Termino(_) | Estado::Error(_));
        if !p.al_guardar || !(p.corriendo() || caido) || p.estado == Estado::Deteniendo {
            return;
        }
        let corriendo = p.corriendo();
        let primera = rutas[0].display().to_string();
        let cuales = match rutas.len() {
            1 => primera,
            n => tr!("{primera} y {} más", "{primera} and {} more", n - 1),
        };
        self.linea_de_sistema(
            id,
            tr!(
                "↻ Cambió {cuales}: se reinicia",
                "↻ {cuales} changed: restarting"
            ),
        );
        if corriendo {
            self.reiniciar(id, cx);
        } else {
            self.lanzar(id, cx);
        }
        cx.notify();
    }

    fn recibir(&mut self, id: usize, lote: Vec<Evento>, cx: &mut Context<Self>) {
        let visto = self.seleccionado == Some(id) && self.ventana_activa;
        let Some(p) = self.proyecto_mut(id) else {
            return;
        };
        let (primera_nueva, base_antes) = (p.registro.fin(), p.registro.base());
        // Lo que se ve de un proyecto aunque no esté elegido (la barra lateral y la paleta).
        let resumen = |p: &Proyecto| {
            (
                p.sin_leer,
                p.url.is_some(),
                p.puerto_ocupado.is_some(),
                p.dueno_puerto.is_some(),
            )
        };
        let antes = resumen(p);
        let mut buscar_dueno = None;
        let mut termino = None;
        let senal = p.iniciando().then(|| p.senal());
        let mut listo = None;
        for evento in lote {
            match evento {
                Evento::Salida {
                    texto,
                    error,
                    resaltado,
                    hora,
                } => {
                    if p.url.is_none() {
                        p.url = diagnostico::extraer_url(&texto);
                    }
                    if p.puerto_ocupado.is_none() {
                        // Si el aviso no dice cuál (Python, Django), se deduce del proyecto.
                        p.puerto_ocupado = diagnostico::puerto_ocupado(&texto)
                            .map(|puerto| puerto.or_else(|| p.puerto_esperado()));
                        if let Some(Some(puerto)) = p.puerto_ocupado {
                            buscar_dueno = Some(puerto);
                        }
                    }
                    if error && p.falta_programa.is_none() {
                        p.falta_programa = diagnostico::programa_no_encontrado(&texto);
                    }
                    if senal.is_some()
                        && let Some(fase) = listo::fase(&texto)
                    {
                        p.compilando = fase == listo::Fase::Compilando;
                    }
                    if listo.is_none()
                        && let Some(senal) = &senal
                    {
                        listo = senal.en_linea(&texto);
                    }
                    p.ultima_salida = Some(Instant::now());
                    let tipo = if error {
                        TipoLinea::Error
                    } else {
                        TipoLinea::Normal
                    };
                    p.registro
                        .agregar_linea(Linea::analizada(texto, tipo, resaltado, hora));
                    if !visto {
                        match p.registro.lineas().last().and_then(Linea::nivel) {
                            Some(Nivel::Error) => p.sin_leer.0 += 1,
                            Some(Nivel::Aviso) => p.sin_leer.1 += 1,
                            _ => {}
                        }
                    }
                }
                Evento::Termino(fin) => termino = Some(fin),
            }
        }
        // Si en el mismo lote terminó, ya no hace falta darlo por listo.
        let se_dio_por_listo = termino.is_none() && listo.is_some();
        if se_dio_por_listo && let Some(linea) = dar_por_listo(p, listo) {
            p.registro.agregar(linea, TipoLinea::Sistema);
        }
        let cambio_visible = resumen(p) != antes || termino.is_some() || se_dio_por_listo;
        if let Some(puerto) = buscar_dueno {
            self.buscar_dueno_puerto(id, puerto, cx);
        }
        if let Some(fin) = termino {
            self.al_terminar(id, fin, cx);
        }
        if se_dio_por_listo {
            self.avanzar_grupos(cx);
        }
        if self.seleccionado == Some(id) {
            // También las líneas que agregó `al_terminar`.
            self.al_crecer_registro(id, primera_nueva, base_antes);
        } else if !cambio_visible && self.paleta.is_none() {
            // Salida de un proyecto que no está a la vista: no hay nada que redibujar.
            return;
        }
        cx.notify();
    }

    /// Tras agregar líneas al registro del proyecto `id` (las que empiezan en
    /// `primera_nueva`; `base_antes` era su base): si está a la vista, quita de la
    /// búsqueda y de la selección lo que se descartó, busca en lo nuevo y baja
    /// al final.
    fn al_crecer_registro(&mut self, id: usize, primera_nueva: usize, base_antes: usize) {
        if self.seleccionado != Some(id) {
            return;
        }
        // `self.proyectos` directo, para poder cambiar la búsqueda a la vez.
        let Some(p) = self.proyectos.iter().find(|p| p.id == id) else {
            return;
        };
        let base = p.registro.base();
        if base != base_antes {
            self.busqueda.recortar(base);
            if let Some(s) = &self.seleccion
                && s.ancla.linea.min(s.cursor.linea) < base
            {
                self.seleccion = None;
            }
        }
        if !self.busqueda.consulta.is_empty() {
            let desde = primera_nueva.max(base);
            let lineas = p.registro.desde(desde).iter().map(|l| l.texto.as_ref());
            self.busqueda.agregar(desde, lineas);
        }
        self.bajar_al_final();
    }

    /// Agrega un aviso de Executor al registro del proyecto, al día con la
    /// búsqueda si está a la vista.
    pub(super) fn linea_de_sistema(&mut self, id: usize, texto: String) {
        let Some(p) = self.proyecto_mut(id) else {
            return;
        };
        let (primera_nueva, base_antes) = (p.registro.fin(), p.registro.base());
        p.registro.agregar(texto, TipoLinea::Sistema);
        self.al_crecer_registro(id, primera_nueva, base_antes);
    }

    /// Cancela el reinicio automático pendiente y lo dice en el registro.
    pub(super) fn cancelar_reintento(&mut self, id: usize) {
        if let Some(p) = self.proyecto_mut(id) {
            p.cancelar_reintento();
            self.linea_de_sistema(
                id,
                t(
                    "Reinicio automático cancelado",
                    "Automatic restart cancelled",
                )
                .into(),
            );
        }
    }

    /// Busca en segundo plano quién tiene el puerto (recorre los descriptores de
    /// todos los procesos) y lo anota si no es el propio proyecto.
    fn buscar_dueno_puerto(&mut self, id: usize, puerto: u16, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let dueno = cx
                .background_executor()
                .spawn(async move { sistema::dueno_puerto(puerto) })
                .await;
            this.update(cx, |this, cx| {
                let Some(p) = this.proyecto_mut(id) else {
                    return;
                };
                // Si mientras tanto se volvió a ejecutar, el aviso ya no vale.
                if p.puerto_ocupado != Some(Some(puerto)) {
                    return;
                }
                p.dueno_puerto = dueno.filter(|d| d.grupo.is_none() || d.grupo != p.pgid);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn al_terminar(&mut self, id: usize, fin: Fin, cx: &mut Context<Self>) {
        let notificar = self.preferencias.notificaciones
            && (!self.ventana_activa || self.seleccionado != Some(id));
        let Some(p) = self.proyecto_mut(id) else {
            return;
        };
        p.pgid = None;
        p.entrada = None;
        p.medidas = Medidas::default();
        p.fallos_salud = 0;
        p.primer_fallo = None;
        p.no_responde = None;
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
            (true, _) => tr!(
                "Proceso detenido · duró {}",
                "Process stopped · ran for {}",
                formato::duracion(duro)
            ),
            (false, Fin::Codigo(0)) => {
                tr!(
                    "El proceso terminó · duró {}",
                    "The process finished · ran for {}",
                    formato::duracion(duro)
                )
            }
            (false, Fin::Codigo(c)) => tr!(
                "El proceso terminó con código {c}",
                "The process exited with code {c}"
            ),
            (false, Fin::Senal(s)) => tr!(
                "El proceso terminó por la señal {s}",
                "The process was ended by signal {s}"
            ),
        };
        p.registro.agregar(mensaje, TipoLinea::Sistema);
        // Guardado en disco, para verlo la próxima vez que se abra Executor.
        let (ruta, clave, historial) = (p.ruta.clone(), p.clave.clone(), p.para_historial());
        cx.background_executor()
            .spawn(async move {
                let _ = crate::historial::guardar(&ruta, clave.as_deref(), &historial);
            })
            .detach();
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
                p.registro.agregar(
                    tr!(
                        "Se cayó {MAX_REINTENTOS} veces seguidas: el reinicio automático se detiene",
                        "It crashed {MAX_REINTENTOS} times in a row: automatic restart stops"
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
            p.registro.agregar(
                tr!(
                    "Reinicio automático en {} (intento {})",
                    "Automatic restart in {} (attempt {})",
                    formato::duracion(espera),
                    p.reintentos
                ),
                TipoLinea::Sistema,
            );
            p._reintento = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(espera).await;
                this.update(cx, |this, cx| {
                    if this.proyecto(id).is_some_and(Proyecto::esperando) {
                        this.lanzar(id, cx);
                    }
                })
                .ok();
            }));
        }

        // Si no va a volver a arrancar, el enlace público ya no lleva a nada.
        let vuelve = reiniciar || espera.is_some();

        if fallo && notificar {
            let nombre = p.nombre();
            let detalle = p
                .registro
                .ultimo_error()
                .map(|l| recortar(&l.texto, 140))
                .unwrap_or_else(|| p.estado.texto());
            let titulo = if espera.is_some() {
                tr!(
                    "{nombre} se cayó y se reinicia",
                    "{nombre} crashed and is restarting"
                )
            } else {
                tr!(
                    "{nombre} se detuvo con error",
                    "{nombre} stopped with an error"
                )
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
                        label: t("Reiniciar", "Restart").into(),
                    }]
                },
            });
        }
        if !vuelve {
            self.cerrar_tunel(id, cx);
        }
        if reiniciar {
            // Fuera de esta tarea, que es la que está terminando.
            cx.spawn(async move |this, cx| {
                this.update(cx, |this, cx| this.lanzar(id, cx)).ok();
            })
            .detach();
        } else {
            self.avanzar_grupos(cx);
        }
    }

    pub(super) fn detener(&mut self, id: usize, cx: &mut Context<Self>) {
        // Si espera a sus dependencias, deja de esperar: no hay proceso que detener.
        if self.cancelar_cadena(id) {
            cx.notify();
            return;
        }
        let Some(p) = self.proyecto_mut(id) else {
            return;
        };
        // Detenerlo a mano (no para reiniciar) deja de vigilar su carpeta y
        // cierra su enlace público.
        let a_mano = !p.reiniciar;
        if a_mano {
            p._vigia = None;
        }
        if p.esperando() {
            self.cancelar_reintento(id);
        } else if let Some(pgid) = p.pgid {
            proceso::detener(pgid);
            p.estado = Estado::Deteniendo;
        }
        if a_mano {
            self.cerrar_tunel(id, cx);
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
            self.avisar(
                t("No hay nada más que ejecutar", "Nothing else to run"),
                TipoAviso::Info,
                cx,
            );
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

    /// Vuelve a arrancar el proyecto en el siguiente puerto libre, en vez del que
    /// está ocupado: con `PORT` y, si la herramienta no lo lee, con su opción
    /// (ver [`puerto::cambiar`]). Vale para esta sesión de Executor.
    pub(super) fn usar_otro_puerto(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(p) = self.proyecto(id) else {
            return;
        };
        let (Some(Some(ocupado)), Some(comando)) =
            (p.puerto_ocupado, p.comando_activo().map(str::to_string))
        else {
            return;
        };
        // Si ya usaba otro y también está ocupado, se sigue contando el original.
        let original = p
            .otro_puerto
            .as_ref()
            .filter(|o| o.comando == comando)
            .map_or(ocupado, |o| o.ocupado);
        cx.spawn(async move |this, cx| {
            let libre = cx
                .background_executor()
                .spawn(async move { sistema::puerto_libre(ocupado.saturating_add(1)) })
                .await;
            this.update(cx, |this, cx| {
                let Some(nuevo) = libre else {
                    this.avisar(
                        tr!(
                            "No hay un puerto libre cerca del {ocupado}",
                            "There's no free port near {ocupado}"
                        ),
                        TipoAviso::Alerta,
                        cx,
                    );
                    return;
                };
                let Some(p) = this.proyecto_mut(id) else {
                    return;
                };
                p.otro_puerto = Some(OtroPuerto {
                    ocupado: original,
                    nuevo,
                    comando,
                });
                p.puerto_ocupado = None;
                p.dueno_puerto = None;
                this.linea_de_sistema(
                    id,
                    tr!(
                        "El puerto {ocupado} está ocupado: se usa el {nuevo} hasta que cierres Executor",
                        "Port {ocupado} is in use: using {nuevo} until you close Executor"
                    ),
                );
                this.reiniciar(id, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Deja de usar el otro puerto y, si está en marcha, lo reinicia en el suyo.
    pub(super) fn volver_al_puerto(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(p) = self.proyecto_mut(id) else {
            return;
        };
        let Some(o) = p.otro_puerto.take() else {
            return;
        };
        let corriendo = p.corriendo();
        self.linea_de_sistema(id, tr!("Vuelve al puerto {}", "Back to port {}", o.ocupado));
        if corriendo {
            self.reiniciar(id, cx);
        }
        cx.notify();
    }

    /// Cierra el proceso que tiene ocupado el puerto y, cuando se libera, vuelve
    /// a arrancar el proyecto. Si el dueño es otro proyecto de Executor, lo detiene.
    pub(super) fn liberar_puerto(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(p) = self.proyecto(id) else {
            return;
        };
        let (Some(Some(puerto)), Some(visto)) = (p.puerto_ocupado, p.dueno_puerto.clone()) else {
            return;
        };
        // Se vuelve a mirar, porque el pid pudo cambiar de dueño desde que se
        // avisó; en segundo plano, porque recorre todos los procesos.
        cx.spawn(async move |this, cx| {
            let (dueno, en_uso) = cx
                .background_executor()
                .spawn(async move {
                    let dueno = sistema::dueno_puerto(puerto).filter(|d| d.pid == visto.pid);
                    let en_uso = dueno.is_none() && sistema::puerto_en_uso(puerto);
                    (dueno, en_uso)
                })
                .await;
            this.update(cx, |this, cx| {
                this.cerrar_dueno_puerto(id, puerto, dueno, en_uso, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Sigue con [`Self::liberar_puerto`] tras volver a mirar quién tiene el
    /// puerto: `dueno` es el mismo que se avisó, si todavía lo tiene.
    fn cerrar_dueno_puerto(
        &mut self,
        id: usize,
        puerto: u16,
        dueno: Option<Dueno>,
        en_uso: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(dueno) = dueno else {
            if en_uso {
                self.avisar(
                    tr!(
                        "Ahora otro proceso tiene el puerto {puerto}",
                        "Another process now has port {puerto}"
                    ),
                    TipoAviso::Alerta,
                    cx,
                );
            } else {
                self.reiniciar(id, cx);
            }
            return;
        };
        let otro = self
            .proyecto_del_grupo(dueno.grupo)
            .filter(|q| q.id != id)
            .map(|q| (q.id, q.nombre()));
        let quien = match &otro {
            Some((otro, nombre)) => {
                self.detener(*otro, cx);
                tr!("«{nombre}»", "“{nombre}”")
            }
            None => {
                if let Err(e) = sistema::terminar(dueno.pid) {
                    self.avisar(e, TipoAviso::Alerta, cx);
                    return;
                }
                format!("{} (pid {})", dueno.nombre, dueno.pid)
            }
        };
        if let Some(p) = self.proyecto_mut(id) {
            p.dueno_puerto = None;
        }
        self.linea_de_sistema(
            id,
            tr!(
                "Se cerró {quien} para liberar el puerto {puerto}",
                "Closed {quien} to free port {puerto}"
            ),
        );
        cx.notify();
        cx.spawn(async move |this, cx| {
            let mut libre = false;
            for _ in 0..120 {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                if !sistema::puerto_en_uso(puerto) {
                    libre = true;
                    break;
                }
            }
            this.update(cx, |this, cx| {
                if libre {
                    this.reiniciar(id, cx);
                } else {
                    this.avisar(
                        tr!(
                            "El puerto {puerto} sigue ocupado",
                            "Port {puerto} is still in use"
                        ),
                        TipoAviso::Alerta,
                        cx,
                    );
                }
            })
            .ok();
        })
        .detach();
    }

    /// Manda lo escrito en el campo de entrada al proceso del proyecto a la vista.
    pub(super) fn enviar_entrada(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let texto = self.campo_entrada.read(cx).texto().to_string();
        let Some(id) = self.seleccionado else {
            return;
        };
        let Some(p) = self.proyecto_mut(id) else {
            return;
        };
        let Some(entrada) = &p.entrada else {
            self.avisar(
                t("El proceso no está en marcha", "The process isn't running"),
                TipoAviso::Info,
                cx,
            );
            return;
        };
        if entrada.enviar_linea(&texto) {
            let eco = if texto.is_empty() { "↵" } else { &texto };
            p.registro.agregar(format!("› {eco}"), TipoLinea::Sistema);
            if !texto.trim().is_empty() && p.historial_entrada.last() != Some(&texto) {
                p.historial_entrada.push(texto);
                if p.historial_entrada.len() > 50 {
                    p.historial_entrada.remove(0);
                }
            }
        } else {
            p.entrada = None;
            self.avisar(
                t(
                    "El proceso ya no acepta entrada",
                    "The process no longer accepts input",
                ),
                TipoAviso::Info,
                cx,
            );
        }
        self.posicion_historial = None;
        self.campo_entrada.update(cx, |c, cx| c.poner_texto("", cx));
        self.campo_entrada.update(cx, |c, cx| c.enfocar(window, cx));
        self.recalcular_busqueda();
        self.seguir = true;
        self.bajar_al_final();
        cx.notify();
    }

    /// ↑ ↓ en el campo de entrada: recorre lo que ya se envió.
    pub(super) fn recorrer_historial(&mut self, paso: isize, cx: &mut Context<Self>) {
        let Some(total) = self
            .actual()
            .map(|p| p.historial_entrada.len())
            .filter(|&n| n > 0)
        else {
            return;
        };
        let ultimo = total - 1;
        self.posicion_historial = match (self.posicion_historial, paso < 0) {
            (None, true) => Some(ultimo),
            (None, false) => None,
            (Some(i), true) => Some(i.saturating_sub(1)),
            (Some(i), false) if i < ultimo => Some(i + 1),
            (Some(_), false) => None,
        };
        let texto = self
            .posicion_historial
            .zip(self.actual())
            .and_then(|(i, p)| p.historial_entrada.get(i).cloned())
            .unwrap_or_default();
        self.campo_entrada
            .update(cx, |c, cx| c.poner_texto(texto, cx));
    }
}

/// Pasa de «Iniciando» a «Ejecutando». Si se sabe por qué (`motivo`), anota
/// cuánto tardó y devuelve la línea para el registro.
fn dar_por_listo(p: &mut Proyecto, motivo: Option<Motivo>) -> Option<String> {
    p.estado = Estado::Ejecutando;
    let motivo = motivo?;
    let tardo = p.inicio?.elapsed();
    p.listo_en = Some(tardo);
    let tardo = formato::duracion_precisa(tardo);
    Some(match motivo {
        Motivo::Url(url) => tr!(
            "✓ Listo en {tardo} · {}",
            "✓ Ready in {tardo} · {}",
            formato::sin_esquema(&url).trim_end_matches('/')
        ),
        Motivo::Puerto(n) => tr!(
            "✓ Listo en {tardo} · escucha en el puerto {n}",
            "✓ Ready in {tardo} · listening on port {n}"
        ),
        Motivo::Frase => tr!("✓ Listo en {tardo}", "✓ Ready in {tardo}"),
        Motivo::Http(url, codigo) => tr!(
            "✓ Listo en {tardo} · GET {} → {codigo}",
            "✓ Ready in {tardo} · GET {} → {codigo}",
            formato::sin_esquema(&url)
        ),
    })
}

/// Lo que contestó la sonda de salud de un proyecto en una vuelta del pulso.
struct Sonda {
    id: usize,
    url: String,
    /// Si el proyecto estaba arrancando (la sonda decide cuándo está listo).
    arrancando: bool,
    codigo: Option<u16>,
}

/// ¿Lleva [`ESPERA_SIN_SENAL`] en marcha y [`SILENCIO`] sin escribir, o ya
/// [`TOPE_SIN_SENAL`]?
fn sin_senal(
    inicio: Option<Instant>,
    ultima_salida: Option<Instant>,
    compilando: bool,
    ahora: Instant,
) -> bool {
    let Some(en_marcha) = inicio.map(|i| ahora - i) else {
        return false;
    };
    let callado = !compilando && ultima_salida.is_none_or(|u| ahora - u >= SILENCIO);
    en_marcha >= TOPE_SIN_SENAL || (en_marcha >= ESPERA_SIN_SENAL && callado)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sin_senal_t(inicio: Option<Instant>, ultima: Option<Instant>, ahora: Instant) -> bool {
        sin_senal(inicio, ultima, false, ahora)
    }

    #[test]
    fn compilando_solo_cuenta_el_tope() {
        let ahora = Instant::now() + Duration::from_secs(60);
        let hace = |s| Some(ahora - Duration::from_secs(s));
        assert!(!sin_senal(hace(20), hace(10), true, ahora));
        assert!(sin_senal(hace(31), hace(10), true, ahora));
    }

    #[test]
    fn sin_senal_espera_silencio_o_el_tope() {
        let ahora = Instant::now() + Duration::from_secs(60);
        let hace = |s| Some(ahora - Duration::from_secs(s));
        // Recién arrancado: todavía no.
        assert!(!sin_senal_t(hace(5), None, ahora));
        // Pasada la espera y callado (o sin haber escrito nunca): sí.
        assert!(sin_senal_t(hace(12), hace(4), ahora));
        assert!(sin_senal_t(hace(12), None, ahora));
        // Pasada la espera, pero sigue escribiendo: aún no…
        assert!(!sin_senal_t(hace(12), hace(1), ahora));
        // …salvo que llegue al tope.
        assert!(sin_senal_t(hace(31), hace(1), ahora));
        assert!(!sin_senal_t(None, None, ahora));
    }
}
