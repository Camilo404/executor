//! La ventana principal: la lista de proyectos, sus procesos y el registro.
//! Aquí vive el estado y la lógica; `vista` y `registro` lo dibujan.

mod registro;
mod vista;

use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

use futures::StreamExt;
use gpui::{
    App, AppContext, ClipboardItem, Context, Entity, FocusHandle, Hsla, KeyBinding,
    PathPromptOptions, ScrollStrategy, SharedString, Subscription, SystemNotification,
    SystemNotificationAction, Task, UniformListScrollHandle, Window, actions,
};

use crate::{
    busqueda::Busqueda,
    campo::{Campo, EventoCampo},
    config::{self, ComandoPropio, Config, Preferencias, ProyectoGuardado},
    deteccion::{self, Deteccion},
    proceso::{self, Evento, Fin},
    resaltado::{self, Clase, Nivel, Resaltado},
    seleccion::{self, Punto, Seleccion},
    sistema::{self, Uso},
    ui::{alfa, color},
};

actions!(
    panel,
    [
        Ejecutar,
        Detener,
        Reiniciar,
        EjecutarTodos,
        DetenerTodos,
        Anterior,
        Siguiente,
        SubirProyecto,
        BajarProyecto,
        Agregar,
        CopiarSeleccion,
        SeleccionarTodo,
        Escapar,
        Buscar,
        BuscarSiguiente,
        BuscarAnterior,
        Limpiar,
        Exportar,
        AgrandarLetra,
        AchicarLetra,
        LetraNormal,
        IrAlFinal,
        MostrarAtajos,
        AbrirAjustes,
        AbrirEditor,
        AbrirTerminal,
        AlternarHoras,
        FiltroTodo,
        FiltroAvisos,
        FiltroErrores,
        Ir1,
        Ir2,
        Ir3,
        Ir4,
        Ir5,
        Ir6,
        Ir7,
        Ir8,
        Ir9,
    ]
);

/// Atajos que se muestran en la ayuda: (teclas, qué hacen).
pub const ATAJOS: &[(&str, &[(&str, &str)])] = &[
    (
        "Procesos",
        &[
            ("F5", "Ejecutar el proyecto"),
            ("⇧ F5", "Detener"),
            ("Ctrl R", "Reiniciar"),
            ("Ctrl F5", "Ejecutar todos"),
            ("Ctrl Alt F5", "Detener todos"),
        ],
    ),
    (
        "Proyectos",
        &[
            ("↑ ↓", "Moverse por la lista"),
            ("Ctrl 1…9", "Ir al proyecto n"),
            ("Alt ↑ ↓", "Cambiar el orden"),
            ("Ctrl O", "Agregar carpeta"),
            ("Ctrl ,", "Ajustes del proyecto"),
            ("Ctrl E", "Abrir en el editor"),
            ("Ctrl T", "Abrir una terminal"),
        ],
    ),
    (
        "Registro",
        &[
            ("Ctrl F", "Buscar"),
            ("Enter · F3", "Coincidencia anterior"),
            ("⇧ Enter · ⇧ F3", "Coincidencia siguiente"),
            ("Alt 1 · 2 · 3", "Ver todo · avisos · errores"),
            ("Ctrl C", "Copiar la selección"),
            ("Ctrl A", "Seleccionar todo"),
            ("Ctrl S", "Guardar el registro"),
            ("Ctrl L", "Limpiar"),
            ("Ctrl H", "Mostrar horas"),
            ("Ctrl + · − · 0", "Tamaño de letra"),
            ("Ctrl End", "Ir al final y seguir"),
            ("Ctrl clic", "Abrir enlace o archivo"),
        ],
    ),
    (
        "General",
        &[("Ctrl / · F1", "Esta ayuda"), ("Esc", "Cerrar")],
    ),
];

const CONTEXTO: &str = "Panel";

pub fn registrar_atajos(cx: &mut App) {
    let c = Some(CONTEXTO);
    cx.bind_keys([
        KeyBinding::new("f5", Ejecutar, c),
        KeyBinding::new("shift-f5", Detener, c),
        KeyBinding::new("ctrl-shift-f5", Reiniciar, c),
        KeyBinding::new("ctrl-r", Reiniciar, c),
        KeyBinding::new("ctrl-f5", EjecutarTodos, c),
        KeyBinding::new("ctrl-alt-f5", DetenerTodos, c),
        KeyBinding::new("up", Anterior, c),
        KeyBinding::new("down", Siguiente, c),
        KeyBinding::new("alt-up", SubirProyecto, c),
        KeyBinding::new("alt-down", BajarProyecto, c),
        KeyBinding::new("ctrl-o", Agregar, c),
        KeyBinding::new("ctrl-c", CopiarSeleccion, c),
        KeyBinding::new("ctrl-shift-c", CopiarSeleccion, c),
        KeyBinding::new("ctrl-a", SeleccionarTodo, c),
        KeyBinding::new("escape", Escapar, c),
        KeyBinding::new("ctrl-f", Buscar, c),
        KeyBinding::new("f3", BuscarAnterior, c),
        KeyBinding::new("shift-f3", BuscarSiguiente, c),
        KeyBinding::new("ctrl-l", Limpiar, c),
        KeyBinding::new("ctrl-s", Exportar, c),
        KeyBinding::new("ctrl-=", AgrandarLetra, c),
        KeyBinding::new("ctrl-+", AgrandarLetra, c),
        KeyBinding::new("ctrl-shift-=", AgrandarLetra, c),
        KeyBinding::new("ctrl--", AchicarLetra, c),
        KeyBinding::new("ctrl-0", LetraNormal, c),
        KeyBinding::new("ctrl-end", IrAlFinal, c),
        KeyBinding::new("ctrl-/", MostrarAtajos, c),
        KeyBinding::new("f1", MostrarAtajos, c),
        KeyBinding::new("ctrl-,", AbrirAjustes, c),
        KeyBinding::new("ctrl-e", AbrirEditor, c),
        KeyBinding::new("ctrl-t", AbrirTerminal, c),
        KeyBinding::new("ctrl-h", AlternarHoras, c),
        KeyBinding::new("alt-1", FiltroTodo, c),
        KeyBinding::new("alt-2", FiltroAvisos, c),
        KeyBinding::new("alt-3", FiltroErrores, c),
        KeyBinding::new("ctrl-1", Ir1, c),
        KeyBinding::new("ctrl-2", Ir2, c),
        KeyBinding::new("ctrl-3", Ir3, c),
        KeyBinding::new("ctrl-4", Ir4, c),
        KeyBinding::new("ctrl-5", Ir5, c),
        KeyBinding::new("ctrl-6", Ir6, c),
        KeyBinding::new("ctrl-7", Ir7, c),
        KeyBinding::new("ctrl-8", Ir8, c),
        KeyBinding::new("ctrl-9", Ir9, c),
    ]);
}

const MAX_LINEAS: usize = 10_000;
/// Si un proceso aguantó esto en marcha, el siguiente fallo no cuenta como seguido.
const VIDA_ESTABLE: Duration = Duration::from_secs(30);
const MAX_REINTENTOS: u32 = 8;
const PREFIJO_NOTIFICACION: &str = "executor-";

#[derive(Clone, Debug, PartialEq)]
enum Estado {
    Detenido,
    Ejecutando,
    Deteniendo,
    Termino(Fin),
    Error(String),
    /// Se cayó y vuelve a arrancar en ese momento.
    Reintentando(Instant),
}

impl Estado {
    fn color(&self) -> u32 {
        match self {
            Estado::Ejecutando => color::VERDE,
            Estado::Deteniendo | Estado::Reintentando(_) => color::AMARILLO,
            Estado::Termino(Fin::Codigo(0)) | Estado::Detenido => color::TENUE,
            Estado::Termino(_) | Estado::Error(_) => color::ROJO,
        }
    }

    /// Cada cuánto late el punto de estado, si late.
    fn latido(&self) -> Option<u64> {
        match self {
            Estado::Ejecutando => Some(1800),
            Estado::Deteniendo | Estado::Reintentando(_) => Some(700),
            _ => None,
        }
    }

    fn texto(&self) -> String {
        match self {
            Estado::Detenido => "Detenido".into(),
            Estado::Ejecutando => "Ejecutando".into(),
            Estado::Deteniendo => "Deteniendo…".into(),
            Estado::Termino(Fin::Codigo(0)) => "Terminó".into(),
            Estado::Termino(Fin::Codigo(c)) => format!("Falló (código {c})"),
            Estado::Termino(Fin::Senal(s)) => format!("Terminó por señal {s}"),
            Estado::Error(_) => "No se pudo iniciar".into(),
            Estado::Reintentando(cuando) => {
                let faltan = cuando.saturating_duration_since(Instant::now()).as_secs() + 1;
                format!("Reinicia en {faltan}s")
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum TipoLinea {
    Normal,
    Error,
    Sistema,
}

struct Linea {
    texto: SharedString,
    tipo: TipoLinea,
    resaltado: Resaltado,
    hora: SharedString,
}

impl Linea {
    fn nivel(&self) -> Option<Nivel> {
        (self.tipo != TipoLinea::Sistema).then_some(self.resaltado.nivel)
    }
}

/// Qué líneas del registro se ven.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Filtro {
    #[default]
    Todo,
    /// Avisos y errores.
    Avisos,
    Errores,
}

impl Filtro {
    fn deja(&self, l: &Linea) -> bool {
        match (self, l.nivel()) {
            (Filtro::Todo, _) | (_, None) => true,
            (Filtro::Avisos, Some(n)) => n != Nivel::Normal,
            (Filtro::Errores, Some(n)) => n == Nivel::Error,
        }
    }
}

/// Cómo acabó la última ejecución.
struct Ultima {
    cuando: Instant,
    duro: Duration,
    estado: Estado,
}

/// Lo que se ve de una ejecución en curso: consumo y puertos.
#[derive(Default)]
struct Medidas {
    uso: Option<Uso>,
    cpu: Option<f32>,
    medido: Option<Instant>,
    puertos: Vec<u16>,
}

struct Proyecto {
    id: usize,
    ruta: PathBuf,
    carpeta: SharedString,
    alias: Option<String>,
    deteccion: Deteccion,
    propios: Vec<ComandoPropio>,
    /// Comando elegido a mano; si es `None` se usa el primero disponible.
    comando: Option<String>,
    entorno: String,
    reinicio_automatico: bool,
    al_abrir: bool,
    estado: Estado,
    lineas: Vec<Linea>,
    /// Índice de la línea más larga, para medir el ancho del registro.
    mas_larga: usize,
    /// Líneas ya descartadas por el tope: `lineas[0]` es la línea absoluta `base`.
    base: usize,
    errores: usize,
    avisos: usize,
    /// Errores y avisos que llegaron sin que nadie mirara.
    sin_leer: (usize, usize),
    url: Option<String>,
    /// El proceso avisó de que un puerto está ocupado (con el número si se supo).
    puerto_ocupado: Option<Option<u16>>,
    /// El shell no encontró este programa (código 127).
    falta_programa: Option<String>,
    pgid: Option<i32>,
    reiniciar: bool,
    inicio: Option<Instant>,
    ultima: Option<Ultima>,
    reintentos: u32,
    medidas: Medidas,
    _reintento: Option<Task<()>>,
    _lector: Option<Task<()>>,
}

impl Proyecto {
    fn nombre(&self) -> SharedString {
        match &self.alias {
            Some(a) if !a.trim().is_empty() => a.trim().to_string().into(),
            _ => self.carpeta.clone(),
        }
    }

    /// Detectados y propios: `(etiqueta, línea, propio)`.
    fn comandos(&self) -> impl Iterator<Item = (&str, &str, bool)> {
        self.deteccion
            .comandos
            .iter()
            .map(|c| (c.etiqueta.as_str(), c.linea.as_str(), false))
            .chain(
                self.propios
                    .iter()
                    .map(|c| (c.etiqueta.as_str(), c.linea.as_str(), true)),
            )
    }

    fn existe_comando(&self, linea: &str) -> bool {
        self.comandos().any(|(_, l, _)| l == linea)
    }

    fn comando_activo(&self) -> Option<&str> {
        self.comando
            .as_deref()
            .filter(|c| self.existe_comando(c))
            .or(self.comandos().next().map(|(_, l, _)| l))
    }

    fn corriendo(&self) -> bool {
        self.pgid.is_some()
    }

    fn esperando(&self) -> bool {
        matches!(self.estado, Estado::Reintentando(_))
    }

    /// Dirección para abrir en el navegador: la que dijo el proceso o, si no, el
    /// primer puerto en el que escucha.
    fn direccion(&self) -> Option<String> {
        self.url.clone().or_else(|| {
            self.medidas
                .puertos
                .first()
                .map(|p| format!("http://localhost:{p}"))
        })
    }

    fn agregar_linea(&mut self, texto: String, tipo: TipoLinea) -> usize {
        let mut descartadas = 0;
        if self.lineas.len() >= MAX_LINEAS {
            descartadas = MAX_LINEAS / 10;
            self.lineas.drain(..descartadas);
            self.base += descartadas;
            self.recontar();
        }
        let largo = texto.len();
        let resaltado = match tipo {
            TipoLinea::Sistema => Resaltado::default(),
            _ => resaltado::analizar(&texto),
        };
        if tipo != TipoLinea::Sistema {
            match resaltado.nivel {
                Nivel::Error => self.errores += 1,
                Nivel::Aviso => self.avisos += 1,
                Nivel::Normal => {}
            }
        }
        self.lineas.push(Linea {
            texto: texto.into(),
            tipo,
            resaltado,
            hora: sistema::hora_local(SystemTime::now()).into(),
        });
        if self
            .lineas
            .get(self.mas_larga)
            .is_none_or(|l| largo > l.texto.len())
        {
            self.mas_larga = self.lineas.len() - 1;
        }
        descartadas
    }

    fn recontar(&mut self) {
        self.mas_larga = self
            .lineas
            .iter()
            .enumerate()
            .max_by_key(|(_, l)| l.texto.len())
            .map_or(0, |(i, _)| i);
        self.errores = 0;
        self.avisos = 0;
        for l in &self.lineas {
            match l.nivel() {
                Some(Nivel::Error) => self.errores += 1,
                Some(Nivel::Aviso) => self.avisos += 1,
                _ => {}
            }
        }
    }

    fn limpiar(&mut self) {
        self.base += self.lineas.len();
        self.lineas.clear();
        self.mas_larga = 0;
        self.errores = 0;
        self.avisos = 0;
        self.sin_leer = (0, 0);
        self.puerto_ocupado = None;
        self.falta_programa = None;
    }

    fn guardado(&self) -> ProyectoGuardado {
        ProyectoGuardado {
            ruta: self.ruta.clone(),
            comando: self.comando.clone(),
            alias: self.alias.clone().filter(|a| !a.trim().is_empty()),
            propios: self.propios.clone(),
            entorno: self.entorno.clone(),
            reinicio_automatico: self.reinicio_automatico,
            al_abrir: self.al_abrir,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum TipoAviso {
    Info,
    Exito,
    Alerta,
}

impl TipoAviso {
    fn color(&self) -> u32 {
        match self {
            TipoAviso::Info => color::ACENTO,
            TipoAviso::Exito => color::VERDE,
            TipoAviso::Alerta => color::AMARILLO,
        }
    }
}

struct Aviso {
    texto: SharedString,
    tipo: TipoAviso,
}

/// El formulario para escribir un comando propio.
struct Formulario {
    proyecto: usize,
    /// Línea del comando que se está editando, si no es uno nuevo.
    original: Option<String>,
    error: Option<SharedString>,
}

pub struct Panel {
    proyectos: Vec<Proyecto>,
    seleccionado: Option<usize>,
    siguiente_id: usize,
    preferencias: Preferencias,
    seguir: bool,
    scroll: UniformListScrollHandle,
    fuente_mono: SharedString,
    aviso: Option<Aviso>,
    _aviso: Option<Task<()>>,
    foco: FocusHandle,
    seleccion: Option<Seleccion>,
    /// Muestra «Copiado» en el botón durante un momento.
    copiado: bool,
    _copiado: Option<Task<()>>,
    filtro: Filtro,
    /// Índices de `lineas` que pasan el filtro (todas si es `None`); se calcula al dibujar.
    visibles: Option<Vec<usize>>,
    buscando: bool,
    busqueda: Busqueda,
    campo_busqueda: Entity<Campo>,
    formulario: Option<Formulario>,
    campo_etiqueta: Entity<Campo>,
    campo_linea: Entity<Campo>,
    ajustes: bool,
    campo_alias: Entity<Campo>,
    campo_entorno: Entity<Campo>,
    atajos: bool,
    /// Proyecto al que se le pidió quitar y espera la confirmación.
    confirmar_quitar: Option<usize>,
    _confirmar: Option<Task<()>>,
    ventana_activa: bool,
    memoria_total: Option<u64>,
    _guardar: Option<Task<()>>,
    _pulso: Task<()>,
    _suscripciones: Vec<Subscription>,
}

/// Colores del campo de texto: cursor, selección y texto de ejemplo.
fn colores_campo() -> (Hsla, Hsla, Hsla) {
    (
        alfa(color::ACENTO, 1.).into(),
        alfa(color::ACENTO, 0.35).into(),
        alfa(color::TENUE, 1.).into(),
    )
}

impl Panel {
    pub fn new(config: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let foco = cx.focus_handle();
        window.focus(&foco, cx);
        let campo = |marcador: &'static str, cx: &mut Context<Self>| {
            cx.new(|cx| Campo::new(marcador, colores_campo(), cx))
        };
        let campo_busqueda = campo("Buscar en la salida…", cx);
        let campo_etiqueta = campo("Nombre (opcional)", cx);
        let campo_linea = campo("Comando, p. ej. npm run dev -- --port 4000", cx);
        let campo_alias = campo("Nombre de la carpeta", cx);
        let campo_entorno = campo("PORT=4000 DEBUG=1", cx);

        let suscripciones = vec![
            cx.subscribe_in(&campo_busqueda, window, Self::evento_busqueda),
            cx.subscribe_in(&campo_etiqueta, window, Self::evento_formulario),
            cx.subscribe_in(&campo_linea, window, Self::evento_formulario),
            cx.subscribe_in(&campo_alias, window, Self::evento_ajustes),
            cx.subscribe_in(&campo_entorno, window, Self::evento_ajustes),
            cx.observe_window_activation(window, |this, window, cx| {
                this.ventana_activa = window.is_window_active();
                if this.ventana_activa {
                    this.marcar_leido();
                }
                cx.notify();
            }),
            cx.observe_window_bounds(window, |this, window, cx| {
                if let gpui::WindowBounds::Windowed(b) = window.window_bounds() {
                    let tamano = (f32::from(b.size.width), f32::from(b.size.height));
                    if this.preferencias.ventana != Some(tamano) {
                        this.preferencias.ventana = Some(tamano);
                        this.guardar_luego(cx);
                    }
                }
            }),
        ];

        let panel = cx.entity().downgrade();
        cx.on_system_notification_response(move |respuesta, cx| {
            let Some(id) = respuesta
                .tag
                .strip_prefix(PREFIJO_NOTIFICACION)
                .and_then(|n| n.parse().ok())
            else {
                return;
            };
            let reiniciar = respuesta.action_id.as_deref() == Some("reiniciar");
            panel
                .update(cx, |this, cx| {
                    this.seleccionar(id, cx);
                    if reiniciar {
                        this.reiniciar(id, cx);
                    }
                })
                .ok();
            cx.activate(true);
        });

        let mut panel = Self {
            proyectos: Vec::new(),
            seleccionado: None,
            siguiente_id: 0,
            preferencias: config.preferencias,
            seguir: true,
            scroll: UniformListScrollHandle::new(),
            fuente_mono: crate::ui::fuente_monoespaciada().into(),
            aviso: None,
            _aviso: None,
            foco,
            seleccion: None,
            copiado: false,
            _copiado: None,
            filtro: Filtro::Todo,
            visibles: None,
            buscando: false,
            busqueda: Busqueda::default(),
            campo_busqueda,
            formulario: None,
            campo_etiqueta,
            campo_linea,
            ajustes: false,
            campo_alias,
            campo_entorno,
            atajos: false,
            confirmar_quitar: None,
            _confirmar: None,
            ventana_activa: true,
            memoria_total: sistema::memoria_total(),
            _guardar: None,
            _pulso: Self::pulso(cx),
            _suscripciones: suscripciones,
        };
        let mut al_abrir = Vec::new();
        for guardado in config.proyectos {
            let arrancar = guardado.al_abrir;
            let id = panel.crear_proyecto(guardado);
            if arrancar {
                al_abrir.push(id);
            }
        }
        panel.seleccionado = panel.proyectos.first().map(|p| p.id);
        if !al_abrir.is_empty() {
            cx.spawn(async move |this, cx| {
                this.update(cx, |this, cx| {
                    for id in al_abrir {
                        this.ejecutar(id, cx);
                    }
                })
                .ok();
            })
            .detach();
        }
        panel
    }

    /// Cada segundo: mide CPU, memoria y puertos de lo que corre y refresca los
    /// tiempos que se muestran.
    fn pulso(cx: &mut Context<Self>) -> Task<()> {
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

    // ------------------------------------------------------------ modelo

    fn crear_proyecto(&mut self, guardado: ProyectoGuardado) -> usize {
        let id = self.siguiente_id;
        self.siguiente_id += 1;
        let ruta = guardado.ruta;
        let carpeta = ruta
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| ruta.display().to_string());
        let deteccion = deteccion::detectar(&ruta);
        let mut p = Proyecto {
            id,
            ruta,
            carpeta: carpeta.into(),
            alias: guardado.alias,
            deteccion,
            propios: guardado.propios,
            comando: None,
            entorno: guardado.entorno,
            reinicio_automatico: guardado.reinicio_automatico,
            al_abrir: guardado.al_abrir,
            estado: Estado::Detenido,
            lineas: Vec::new(),
            mas_larga: 0,
            base: 0,
            errores: 0,
            avisos: 0,
            sin_leer: (0, 0),
            url: None,
            puerto_ocupado: None,
            falta_programa: None,
            pgid: None,
            reiniciar: false,
            inicio: None,
            ultima: None,
            reintentos: 0,
            medidas: Medidas::default(),
            _reintento: None,
            _lector: None,
        };
        // Si el comando guardado ya no existe, se descarta.
        p.comando = guardado.comando.filter(|c| p.existe_comando(c));
        self.proyectos.push(p);
        id
    }

    fn proyecto(&self, id: usize) -> Option<&Proyecto> {
        self.proyectos.iter().find(|p| p.id == id)
    }

    fn proyecto_mut(&mut self, id: usize) -> Option<&mut Proyecto> {
        self.proyectos.iter_mut().find(|p| p.id == id)
    }

    fn actual(&self) -> Option<&Proyecto> {
        self.seleccionado.and_then(|id| self.proyecto(id))
    }

    fn guardar(&mut self) {
        let config = Config {
            proyectos: self.proyectos.iter().map(Proyecto::guardado).collect(),
            preferencias: self.preferencias.clone(),
        };
        if let Err(e) = config::guardar(&config) {
            self.aviso = Some(Aviso {
                texto: format!("No se pudo guardar la configuración: {e}").into(),
                tipo: TipoAviso::Alerta,
            });
        }
    }

    /// Guarda dentro de un momento, para no escribir a cada tecla.
    fn guardar_luego(&mut self, cx: &mut Context<Self>) {
        self._guardar = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(600))
                .await;
            this.update(cx, |this, _| this.guardar()).ok();
        }));
    }

    fn avisar(&mut self, texto: impl Into<SharedString>, tipo: TipoAviso, cx: &mut Context<Self>) {
        self.aviso = Some(Aviso {
            texto: texto.into(),
            tipo,
        });
        self._aviso = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(7)).await;
            this.update(cx, |this, cx| {
                this.aviso = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn agregar_carpetas(&mut self, rutas: Vec<PathBuf>, cx: &mut Context<Self>) {
        let mut repetidas = Vec::new();
        let mut nuevas = 0;
        let mut ultima = None;
        for ruta in rutas {
            let ruta = ruta.canonicalize().unwrap_or(ruta);
            if !ruta.is_dir() {
                continue;
            }
            if let Some(p) = self.proyectos.iter().find(|p| p.ruta == ruta) {
                repetidas.push(p.nombre().to_string());
                ultima = Some(p.id);
                continue;
            }
            ultima = Some(self.crear_proyecto(ProyectoGuardado {
                ruta,
                ..Default::default()
            }));
            nuevas += 1;
        }
        if !repetidas.is_empty() {
            self.avisar(
                format!("Ya estaba en la lista: {}", repetidas.join(", ")),
                TipoAviso::Info,
                cx,
            );
        } else if nuevas > 1 {
            self.avisar(
                format!("Se agregaron {nuevas} proyectos"),
                TipoAviso::Exito,
                cx,
            );
        }
        if let Some(id) = ultima {
            self.seleccionar(id, cx);
        }
        self.guardar();
        cx.notify();
    }

    fn elegir_carpetas(&mut self, cx: &mut Context<Self>) {
        let respuesta = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Agregar".into()),
        });
        cx.spawn(async move |this, cx| {
            let resultado = respuesta.await;
            this.update(cx, |this, cx| match resultado {
                Ok(Ok(Some(rutas))) => this.agregar_carpetas(rutas, cx),
                Ok(Err(e)) => this.avisar(
                    format!(
                        "No se pudo abrir el selector de carpetas: {e}. Arrastra la carpeta a la ventana."
                    ),
                    TipoAviso::Alerta,
                    cx,
                ),
                _ => {}
            })
            .ok();
        })
        .detach();
    }

    /// El primer clic pide confirmación; el segundo, dentro de unos segundos, quita.
    fn pedir_quitar(&mut self, id: usize, cx: &mut Context<Self>) {
        if self.confirmar_quitar == Some(id) {
            self.confirmar_quitar = None;
            self.quitar(id, cx);
            return;
        }
        self.confirmar_quitar = Some(id);
        self._confirmar = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            this.update(cx, |this, cx| {
                this.confirmar_quitar = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn quitar(&mut self, id: usize, cx: &mut Context<Self>) {
        if let Some(pgid) = self.proyecto(id).and_then(|p| p.pgid) {
            proceso::detener(pgid);
        }
        let posicion = self.proyectos.iter().position(|p| p.id == id);
        let nombre = self.proyecto(id).map(|p| p.nombre());
        self.proyectos.retain(|p| p.id != id);
        if self.seleccionado == Some(id) {
            self.seleccionado = posicion
                .and_then(|i| self.proyectos.get(i).or(self.proyectos.last()))
                .map(|p| p.id);
            self.al_cambiar_de_proyecto(cx);
        }
        if self.formulario.as_ref().is_some_and(|f| f.proyecto == id) {
            self.formulario = None;
        }
        self.guardar();
        if let Some(nombre) = nombre {
            self.avisar(
                format!("Se quitó «{nombre}» de la lista"),
                TipoAviso::Info,
                cx,
            );
        }
        cx.notify();
    }

    fn seleccionar(&mut self, id: usize, cx: &mut Context<Self>) {
        if self.seleccionado != Some(id) {
            self.seleccion = None;
            self.seleccionado = Some(id);
            self.seguir = true;
            self.formulario = None;
            self.al_cambiar_de_proyecto(cx);
        }
        self.marcar_leido();
        self.bajar_al_final();
        cx.notify();
    }

    /// Rehace lo que depende del proyecto a la vista: búsqueda y ajustes.
    fn al_cambiar_de_proyecto(&mut self, cx: &mut Context<Self>) {
        self.recalcular_busqueda();
        if self.ajustes {
            self.cargar_ajustes(cx);
        }
    }

    fn marcar_leido(&mut self) {
        let activa = self.ventana_activa;
        if let Some(id) = self.seleccionado
            && activa
            && let Some(p) = self.proyecto_mut(id)
        {
            p.sin_leer = (0, 0);
        }
    }

    fn elegir_comando(&mut self, id: usize, linea: String, cx: &mut Context<Self>) {
        if let Some(p) = self.proyecto_mut(id) {
            p.comando = Some(linea);
        }
        self.guardar();
        cx.notify();
    }

    fn volver_a_detectar(&mut self, id: usize, cx: &mut Context<Self>) {
        if let Some(p) = self.proyecto_mut(id) {
            p.deteccion = deteccion::detectar(&p.ruta);
            if let Some(c) = p.comando.clone()
                && !p.existe_comando(&c)
            {
                p.comando = None;
            }
            let total = p.deteccion.comandos.len();
            let texto = match total {
                0 => "No se encontró cómo ejecutarlo".to_string(),
                n => crate::ui::plural(n, "comando detectado", "comandos detectados"),
            };
            self.avisar(texto, TipoAviso::Info, cx);
        }
        self.guardar();
        cx.notify();
    }

    fn mover_proyecto(&mut self, desde: usize, hasta: usize, cx: &mut Context<Self>) {
        let (Some(i), Some(j)) = (
            self.proyectos.iter().position(|p| p.id == desde),
            self.proyectos.iter().position(|p| p.id == hasta),
        ) else {
            return;
        };
        if i == j {
            return;
        }
        let p = self.proyectos.remove(i);
        self.proyectos.insert(j, p);
        self.guardar();
        cx.notify();
    }

    fn desplazar_seleccionado(&mut self, paso: isize, cx: &mut Context<Self>) {
        let Some(i) = self
            .seleccionado
            .and_then(|id| self.proyectos.iter().position(|p| p.id == id))
        else {
            return;
        };
        let j = i.saturating_add_signed(paso).min(self.proyectos.len() - 1);
        if i != j {
            self.proyectos.swap(i, j);
            self.guardar();
            cx.notify();
        }
    }

    // ------------------------------------------------------------ comandos propios

    fn abrir_formulario(
        &mut self,
        id: usize,
        original: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (etiqueta, linea) = original
            .as_ref()
            .and_then(|o| self.proyecto(id)?.propios.iter().find(|c| &c.linea == o))
            .map(|c| (c.etiqueta.clone(), c.linea.clone()))
            .unwrap_or_default();
        self.campo_etiqueta
            .update(cx, |c, cx| c.poner_texto(etiqueta, cx));
        self.campo_linea
            .update(cx, |c, cx| c.poner_texto(linea, cx));
        self.formulario = Some(Formulario {
            proyecto: id,
            original,
            error: None,
        });
        self.campo_linea.update(cx, |c, cx| c.enfocar(window, cx));
        cx.notify();
    }

    fn cerrar_formulario(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.formulario = None;
        window.focus(&self.foco, cx);
        cx.notify();
    }

    fn guardar_formulario(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = &self.formulario else {
            return;
        };
        let (id, original) = (f.proyecto, f.original.clone());
        let linea = self.campo_linea.read(cx).texto().trim().to_string();
        let etiqueta = self.campo_etiqueta.read(cx).texto().trim().to_string();
        let error = if linea.is_empty() {
            Some("Escribe el comando que hay que ejecutar")
        } else if self.proyecto(id).is_some_and(|p| {
            original.as_deref() != Some(linea.as_str()) && p.existe_comando(&linea)
        }) {
            Some("Ese comando ya está en la lista")
        } else {
            None
        };
        if let Some(error) = error {
            if let Some(f) = &mut self.formulario {
                f.error = Some(error.into());
            }
            cx.notify();
            return;
        }
        let etiqueta = if etiqueta.is_empty() {
            etiqueta_de(&linea)
        } else {
            etiqueta
        };
        if let Some(p) = self.proyecto_mut(id) {
            let nuevo = ComandoPropio {
                etiqueta,
                linea: linea.clone(),
            };
            match original
                .as_ref()
                .and_then(|o| p.propios.iter().position(|c| &c.linea == o))
            {
                Some(i) => p.propios[i] = nuevo,
                None => p.propios.push(nuevo),
            }
            p.comando = Some(linea);
        }
        self.guardar();
        self.cerrar_formulario(window, cx);
    }

    fn borrar_propio(&mut self, id: usize, linea: &str, cx: &mut Context<Self>) {
        if let Some(p) = self.proyecto_mut(id) {
            p.propios.retain(|c| c.linea != linea);
            if p.comando.as_deref() == Some(linea) {
                p.comando = None;
            }
        }
        self.guardar();
        cx.notify();
    }

    fn evento_formulario(
        &mut self,
        _: &Entity<Campo>,
        evento: &EventoCampo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoCampo::Enviar => self.guardar_formulario(window, cx),
            EventoCampo::Cancelar => self.cerrar_formulario(window, cx),
            EventoCampo::Cambio => {
                if let Some(f) = &mut self.formulario
                    && f.error.take().is_some()
                {
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ ajustes

    fn alternar_ajustes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.actual().is_none() {
            return;
        }
        self.ajustes = !self.ajustes;
        if self.ajustes {
            self.cargar_ajustes(cx);
        } else {
            window.focus(&self.foco, cx);
        }
        cx.notify();
    }

    fn cargar_ajustes(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.actual() else {
            self.ajustes = false;
            return;
        };
        let alias = p.alias.clone().unwrap_or_default();
        let entorno = p.entorno.clone();
        self.campo_alias
            .update(cx, |c, cx| c.poner_texto(alias, cx));
        self.campo_entorno
            .update(cx, |c, cx| c.poner_texto(entorno, cx));
    }

    fn evento_ajustes(
        &mut self,
        campo: &Entity<Campo>,
        evento: &EventoCampo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoCampo::Cambio => {
                let texto = campo.read(cx).texto().to_string();
                let es_alias = campo == &self.campo_alias;
                if let Some(id) = self.seleccionado
                    && let Some(p) = self.proyecto_mut(id)
                {
                    if es_alias {
                        p.alias = Some(texto).filter(|t| !t.trim().is_empty());
                    } else {
                        p.entorno = texto;
                    }
                }
                self.guardar_luego(cx);
                cx.notify();
            }
            EventoCampo::Enviar | EventoCampo::Cancelar => {
                window.focus(&self.foco, cx);
                cx.notify();
            }
            _ => {}
        }
    }

    fn alternar_opcion(&mut self, id: usize, cual: OpcionProyecto, cx: &mut Context<Self>) {
        if let Some(p) = self.proyecto_mut(id) {
            match cual {
                OpcionProyecto::Reinicio => {
                    p.reinicio_automatico = !p.reinicio_automatico;
                    if !p.reinicio_automatico && p.esperando() {
                        p._reintento = None;
                        p.estado = Estado::Detenido;
                    }
                }
                OpcionProyecto::AlAbrir => p.al_abrir = !p.al_abrir,
            }
        }
        self.guardar();
        cx.notify();
    }

    // ------------------------------------------------------------ procesos

    fn ejecutar(&mut self, id: usize, cx: &mut Context<Self>) {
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
                        p.url = proceso::extraer_url(&texto);
                    }
                    if p.puerto_ocupado.is_none() {
                        p.puerto_ocupado = proceso::puerto_ocupado(&texto);
                    }
                    if error && p.falta_programa.is_none() {
                        p.falta_programa = proceso::programa_no_encontrado(&texto);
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
            (true, _) => format!("Proceso detenido · duró {}", sistema::duracion(duro)),
            (false, Fin::Codigo(0)) => {
                format!("El proceso terminó · duró {}", sistema::duracion(duro))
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
                    sistema::duracion(espera),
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

    fn detener(&mut self, id: usize, cx: &mut Context<Self>) {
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

    fn reiniciar(&mut self, id: usize, cx: &mut Context<Self>) {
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

    fn ejecutar_todos(&mut self, cx: &mut Context<Self>) {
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

    fn detener_todos(&mut self, cx: &mut Context<Self>) {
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

    fn mover_seleccion(&mut self, paso: isize, cx: &mut Context<Self>) {
        let actual = self
            .seleccionado
            .and_then(|id| self.proyectos.iter().position(|p| p.id == id));
        let destino = match actual {
            Some(i) => i
                .saturating_add_signed(paso)
                .min(self.proyectos.len().saturating_sub(1)),
            None => 0,
        };
        if let Some(id) = self.proyectos.get(destino).map(|p| p.id) {
            self.seleccionar(id, cx);
        }
    }

    fn ir_a(&mut self, n: usize, cx: &mut Context<Self>) {
        if let Some(id) = self.proyectos.get(n).map(|p| p.id) {
            self.seleccionar(id, cx);
        }
    }

    // ------------------------------------------------------------ registro

    /// Líneas que pasan el filtro del proyecto a la vista.
    fn cantidad_visible(&self, p: &Proyecto) -> usize {
        match self.filtro {
            Filtro::Todo => p.lineas.len(),
            f => p.lineas.iter().filter(|l| f.deja(l)).count(),
        }
    }

    fn bajar_al_final(&self) {
        if !self.seguir || self.seleccion.as_ref().is_some_and(|s| s.arrastrando) {
            return;
        }
        if let Some(p) = self.actual() {
            let total = self.cantidad_visible(p);
            if total > 0 {
                self.scroll
                    .scroll_to_item(total - 1, ScrollStrategy::Bottom);
            }
        }
    }

    fn ir_al_final(&mut self, cx: &mut Context<Self>) {
        self.seguir = true;
        self.bajar_al_final();
        cx.notify();
    }

    fn poner_filtro(&mut self, filtro: Filtro, cx: &mut Context<Self>) {
        self.filtro = if self.filtro == filtro && filtro != Filtro::Todo {
            Filtro::Todo
        } else {
            filtro
        };
        self.seguir = true;
        self.bajar_al_final();
        cx.notify();
    }

    fn limpiar(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.seleccionado
            && let Some(p) = self.proyecto_mut(id)
        {
            p.limpiar();
        }
        self.seleccion = None;
        self.recalcular_busqueda();
        cx.notify();
    }

    fn cambiar_letra(&mut self, paso: f32, cx: &mut Context<Self>) {
        let nuevo = if paso == 0. {
            Preferencias::default().tamano_letra
        } else {
            (self.preferencias.tamano_letra + paso)
                .clamp(config::TAMANO_MINIMO, config::TAMANO_MAXIMO)
        };
        if nuevo != self.preferencias.tamano_letra {
            self.preferencias.tamano_letra = nuevo;
            self.guardar_luego(cx);
            self.bajar_al_final();
            cx.notify();
        }
    }

    fn alternar_horas(&mut self, cx: &mut Context<Self>) {
        self.preferencias.horas = !self.preferencias.horas;
        self.guardar_luego(cx);
        cx.notify();
    }

    fn alternar_notificaciones(&mut self, cx: &mut Context<Self>) {
        self.preferencias.notificaciones = !self.preferencias.notificaciones;
        let texto = if self.preferencias.notificaciones {
            "Avisaremos en el escritorio cuando un proceso falle"
        } else {
            "Notificaciones del escritorio desactivadas"
        };
        self.avisar(texto, TipoAviso::Info, cx);
        self.guardar();
    }

    /// Guarda el registro en un archivo que elige la persona.
    fn exportar(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.actual() else {
            return;
        };
        if p.lineas.is_empty() {
            self.avisar("El registro está vacío", TipoAviso::Info, cx);
            return;
        }
        let horas = self.preferencias.horas;
        let mut texto = p
            .lineas
            .iter()
            .map(|l| {
                if horas {
                    format!("{}  {}", l.hora, l.texto)
                } else {
                    l.texto.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        texto.push('\n');
        let nombre = format!(
            "{}-{}.log",
            p.nombre().replace(['/', ' '], "-"),
            sistema::marca_archivo(SystemTime::now())
        );
        let carpeta = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| p.ruta.clone());
        let respuesta = cx.prompt_for_new_path(&carpeta, Some(&nombre));
        cx.spawn(async move |this, cx| {
            let ruta = match respuesta.await {
                Ok(Ok(Some(ruta))) => ruta,
                // Sin selector de archivos: se guarda directo en Descargas.
                Ok(Err(_)) => carpeta.join(&nombre),
                _ => return,
            };
            let resultado = std::fs::write(&ruta, texto);
            this.update(cx, |this, cx| match resultado {
                Ok(()) => this.avisar(
                    format!("Registro guardado en {}", crate::ui::ruta_corta(&ruta)),
                    TipoAviso::Exito,
                    cx,
                ),
                Err(e) => this.avisar(
                    format!("No se pudo guardar el registro: {e}"),
                    TipoAviso::Alerta,
                    cx,
                ),
            })
            .ok();
        })
        .detach();
    }

    // ------------------------------------------------------------ búsqueda

    fn abrir_busqueda(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.actual().is_none() {
            return;
        }
        self.buscando = true;
        // Si hay una palabra seleccionada en una línea, se busca esa.
        if let Some(texto) = self.texto_seleccionado().filter(|t| !t.contains('\n')) {
            self.campo_busqueda
                .update(cx, |c, cx| c.poner_texto(texto.clone(), cx));
            self.busqueda.consulta = texto;
            self.busqueda.actual = None;
            self.recalcular_busqueda();
            self.ir_a_coincidencia(0, cx);
        }
        self.campo_busqueda
            .update(cx, |c, cx| c.enfocar_y_seleccionar(window, cx));
        cx.notify();
    }

    fn cerrar_busqueda(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.buscando = false;
        self.busqueda = Busqueda::default();
        self.campo_busqueda
            .update(cx, |c, cx| c.poner_texto("", cx));
        window.focus(&self.foco, cx);
        cx.notify();
    }

    fn recalcular_busqueda(&mut self) {
        let Some(p) = self
            .seleccionado
            .and_then(|id| self.proyectos.iter().find(|p| p.id == id))
        else {
            self.busqueda.resultados.clear();
            self.busqueda.actual = None;
            return;
        };
        self.busqueda
            .recalcular(p.base, p.lineas.iter().map(|l| l.texto.as_ref()));
    }

    /// Salta a otra coincidencia (`paso` −1 = más arriba) y la centra en pantalla.
    fn ir_a_coincidencia(&mut self, paso: isize, cx: &mut Context<Self>) {
        let linea = if paso == 0 {
            self.busqueda.elegida().map(|r| r.linea)
        } else {
            self.busqueda.siguiente(paso).map(|r| r.linea)
        };
        let Some(linea) = linea else {
            cx.notify();
            return;
        };
        let Some(p) = self
            .seleccionado
            .and_then(|id| self.proyectos.iter().find(|p| p.id == id))
        else {
            return;
        };
        let indice = linea.saturating_sub(p.base);
        // Si el filtro esconde la línea, se quita el filtro.
        if p.lineas.get(indice).is_some_and(|l| !self.filtro.deja(l)) {
            self.filtro = Filtro::Todo;
        }
        let visible = match self.filtro {
            Filtro::Todo => indice,
            f => p.lineas[..indice].iter().filter(|l| f.deja(l)).count(),
        };
        self.seguir = false;
        self.scroll.scroll_to_item(visible, ScrollStrategy::Center);
        cx.notify();
    }

    fn evento_busqueda(
        &mut self,
        campo: &Entity<Campo>,
        evento: &EventoCampo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoCampo::Cambio => {
                self.busqueda.consulta = campo.read(cx).texto().to_string();
                self.busqueda.actual = None;
                self.recalcular_busqueda();
                self.ir_a_coincidencia(0, cx);
            }
            EventoCampo::Enviar | EventoCampo::Arriba => self.ir_a_coincidencia(-1, cx),
            EventoCampo::EnviarAtras | EventoCampo::Abajo => self.ir_a_coincidencia(1, cx),
            EventoCampo::Cancelar => self.cerrar_busqueda(window, cx),
        }
    }

    // ------------------------------------------------------------ selección

    fn pulsar_registro(
        &mut self,
        id: usize,
        linea: usize,
        byte: usize,
        evento: &gpui::MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((texto, tramos)) = self
            .proyecto(id)
            .and_then(|p| p.lineas.get(linea.checked_sub(p.base)?))
            .map(|l| (l.texto.clone(), l.resaltado.tramos.clone()))
        else {
            return;
        };
        window.focus(&self.foco, cx);
        // Ctrl + clic abre enlaces y archivos.
        if evento.modifiers.control || evento.modifiers.platform {
            let enlace = tramos
                .iter()
                .find(|(r, c)| r.contains(&byte) && matches!(c, Clase::Url | Clase::Ruta));
            if let Some((rango, clase)) = enlace {
                self.abrir_enlace(id, &texto[rango.clone()], *clase, cx);
                return;
            }
        }
        let punto = |byte| Punto { linea, byte };
        self.seleccion = Some(match evento.click_count {
            2 => {
                let r = seleccion::palabra(&texto, byte);
                Seleccion::nueva(id, punto(r.start), punto(r.end))
            }
            n if n >= 3 => Seleccion::nueva(id, punto(0), punto(texto.len())),
            _ => match self.seleccion.take() {
                Some(s) if evento.modifiers.shift && s.proyecto == id => Seleccion {
                    cursor: punto(byte),
                    arrastrando: true,
                    ..s
                },
                _ => Seleccion::nueva(id, punto(byte), punto(byte)),
            },
        });
        cx.notify();
    }

    fn abrir_enlace(&mut self, id: usize, texto: &str, clase: Clase, cx: &mut Context<Self>) {
        if clase == Clase::Url {
            cx.open_url(texto);
            return;
        }
        let Some(dir) = self.proyecto(id).map(|p| p.ruta.clone()) else {
            return;
        };
        let (ruta, linea, columna) = sistema::ruta_con_linea(texto);
        match sistema::resolver_ruta(&dir, ruta) {
            Some(archivo) => {
                if let Err(e) = sistema::abrir_en_editor(&dir, &archivo, linea, columna) {
                    self.avisar(e, TipoAviso::Alerta, cx);
                }
            }
            None => self.avisar(
                format!("No se encontró «{ruta}» en la carpeta del proyecto"),
                TipoAviso::Info,
                cx,
            ),
        }
    }

    fn arrastrar_registro(&mut self, id: usize, linea: usize, byte: usize, cx: &mut Context<Self>) {
        if let Some(s) = &mut self.seleccion
            && s.proyecto == id
            && s.arrastrando
        {
            let cursor = Punto { linea, byte };
            if s.cursor != cursor {
                s.cursor = cursor;
                cx.notify();
            }
        }
    }

    fn soltar_registro(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = &mut self.seleccion
            && s.arrastrando
        {
            s.arrastrando = false;
            if s.vacia() {
                self.seleccion = None;
            }
            cx.notify();
        }
    }

    fn seleccionar_todo(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.actual() else {
            return;
        };
        let Some(ultima) = p.lineas.last() else {
            return;
        };
        self.seleccion = Some(Seleccion {
            arrastrando: false,
            ..Seleccion::nueva(
                p.id,
                Punto {
                    linea: p.base,
                    byte: 0,
                },
                Punto {
                    linea: p.base + p.lineas.len() - 1,
                    byte: ultima.texto.len(),
                },
            )
        });
        cx.notify();
    }

    /// Esc cierra lo que esté abierto, de lo más reciente a lo más general.
    fn escapar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.atajos {
            self.atajos = false;
        } else if self.formulario.is_some() {
            self.formulario = None;
        } else if self.buscando {
            self.cerrar_busqueda(window, cx);
        } else if self.seleccion.take().is_some() {
        } else if self.ajustes {
            self.ajustes = false;
        } else if self.confirmar_quitar.take().is_some() {
        } else {
            self.aviso = None;
        }
        cx.notify();
    }

    /// Selección del proyecto a la vista, si hay texto elegido.
    fn seleccion_visible(&self) -> Option<&Seleccion> {
        self.seleccion
            .as_ref()
            .filter(|s| Some(s.proyecto) == self.seleccionado && !s.vacia())
    }

    fn texto_seleccionado(&self) -> Option<String> {
        let p = self.actual()?;
        let s = self.seleccion_visible()?;
        Some(s.texto(p.base, p.lineas.iter().map(|l| l.texto.as_ref())))
    }

    /// Copia la selección; si no hay y `todo_si_no_hay`, el registro entero.
    fn copiar(&mut self, todo_si_no_hay: bool, cx: &mut Context<Self>) {
        let Some(p) = self.actual() else {
            return;
        };
        let texto = match self.texto_seleccionado() {
            Some(t) => t,
            None if todo_si_no_hay && !p.lineas.is_empty() => p
                .lineas
                .iter()
                .filter(|l| self.filtro.deja(l))
                .map(|l| l.texto.as_ref())
                .collect::<Vec<_>>()
                .join("\n"),
            None => return,
        };
        cx.write_to_clipboard(ClipboardItem::new_string(texto));
        self.copiado = true;
        self._copiado = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            this.update(cx, |this, cx| {
                this.copiado = false;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    // ------------------------------------------------------------ sistema

    fn abrir(&mut self, que: Abrir, cx: &mut Context<Self>) {
        let Some(dir) = self.actual().map(|p| p.ruta.clone()) else {
            return;
        };
        let resultado = match que {
            Abrir::Carpeta => sistema::abrir_carpeta(&dir),
            Abrir::Terminal => sistema::abrir_terminal(&dir),
            Abrir::Editor => sistema::abrir_en_editor(&dir, &dir, None, None),
        };
        if let Err(e) = resultado {
            self.avisar(e, TipoAviso::Alerta, cx);
        }
    }
}

#[derive(Clone, Copy)]
enum OpcionProyecto {
    Reinicio,
    AlAbrir,
}

#[derive(Clone, Copy)]
enum Abrir {
    Carpeta,
    Terminal,
    Editor,
}

/// Nombre corto para un comando escrito a mano: sin el gestor ni `run`.
fn etiqueta_de(linea: &str) -> String {
    let palabras: Vec<&str> = linea.split_whitespace().collect();
    let sin_gestor = match palabras.as_slice() {
        [g, "run", resto @ ..]
            if !resto.is_empty() && ["npm", "pnpm", "yarn", "bun"].contains(g) =>
        {
            resto
        }
        todo => todo,
    };
    recortar(&sin_gestor.join(" "), 24)
}

fn recortar(texto: &str, maximo: usize) -> String {
    if texto.chars().count() <= maximo {
        texto.to_string()
    } else {
        let corto: String = texto.chars().take(maximo - 1).collect();
        format!("{}…", corto.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etiquetas_de_comandos_propios() {
        assert_eq!(
            etiqueta_de("pnpm run dev -- --port 4000"),
            "dev -- --port 4000"
        );
        assert_eq!(etiqueta_de("docker compose up db"), "docker compose up db");
        assert_eq!(
            etiqueta_de("python3 -m http.server 8000 --bind 127.0.0.1"),
            "python3 -m http.server…"
        );
    }

    #[test]
    fn filtros_por_nivel() {
        let linea = |texto: &str, tipo| Linea {
            texto: texto.to_string().into(),
            tipo,
            resaltado: resaltado::analizar(texto),
            hora: "".into(),
        };
        let error = linea("error: boom", TipoLinea::Normal);
        let aviso = linea("warning: hmm", TipoLinea::Normal);
        let normal = linea("todo bien", TipoLinea::Normal);
        let sistema = linea("$ error", TipoLinea::Sistema);
        assert!(Filtro::Errores.deja(&error) && !Filtro::Errores.deja(&aviso));
        assert!(Filtro::Avisos.deja(&aviso) && !Filtro::Avisos.deja(&normal));
        assert!(Filtro::Errores.deja(&sistema));
    }
}
