mod acciones;
mod actualizar;
mod ajustes;
mod bandeja;
mod control;
mod dependencias;
mod ejecucion;
mod git;
mod grupos;
mod modelo;
mod paleta;
mod proyectos;
mod puertos;
mod registro;
mod tunel;
mod vista;

use std::time::Duration;

use gpui::{
    AppContext, Context, Entity, FocusHandle, Hsla, SharedString, Subscription, Task,
    UniformListScrollHandle, Window,
};

pub use acciones::registrar_atajos;
use ejecucion::PREFIJO_NOTIFICACION;
use modelo::{
    Actualizacion, Aviso, EditorGrupo, Filtro, Formulario, Grupo, MapaPuertos, Paleta, Proyecto,
    TipoAviso,
};

use crate::{
    config::{self, Config, Preferencias},
    idioma::{self, Idioma, t},
    salida::{busqueda::Busqueda, seleccion::Seleccion},
    sistema,
    ui::{alfa, campo::Campo, color},
};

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
    copiado: bool,
    _copiado: Option<Task<()>>,
    filtro: Filtro,
    buscando: bool,
    busqueda: Busqueda,
    campo_busqueda: Entity<Campo>,
    formulario: Option<Formulario>,
    campo_etiqueta: Entity<Campo>,
    campo_linea: Entity<Campo>,
    ajustes: bool,
    campo_alias: Entity<Campo>,
    campo_entorno: Entity<Campo>,
    campo_listo: Entity<Campo>,
    campo_despues: Entity<Campo>,
    archivos_vistos: Vec<(String, Option<usize>)>,
    grupos: Vec<Grupo>,
    siguiente_grupo: usize,
    cadenas: Vec<dependencias::Cadena>,
    editor_grupo: Option<EditorGrupo>,
    campo_grupo: Entity<Campo>,
    atajos: bool,
    puertos: Option<MapaPuertos>,
    paleta: Option<Paleta>,
    campo_paleta: Entity<Campo>,
    campo_entrada: Entity<Campo>,
    posicion_historial: Option<usize>,
    salto_error: Option<usize>,
    confirmar_quitar: Option<usize>,
    _confirmar: Option<Task<()>>,
    ventana_activa: bool,
    memoria_total: Option<u64>,
    actualizacion: Option<Actualizacion>,
    actualizacion_oculta: Option<String>,
    confirmar_reinicio: bool,
    _confirmar_reinicio: Option<Task<()>>,
    _actualizacion: Option<Task<()>>,
    _buscar_actualizaciones: Task<()>,
    _guardar: Option<Task<()>>,
    _pulso: Task<()>,
    _git: Task<()>,
    _terminal: Option<Task<()>>,
    _suscripciones: Vec<Subscription>,
    _ventana: Vec<Subscription>,
    bandeja: Option<crate::bandeja::Bandeja>,
    _bandeja: Option<Task<()>>,
}

struct Marcadores {
    busqueda: &'static str,
    etiqueta: &'static str,
    linea: &'static str,
    alias: &'static str,
    entorno: &'static str,
    listo: &'static str,
    despues: &'static str,
    grupo: &'static str,
    paleta: &'static str,
    entrada: &'static str,
}

impl Marcadores {
    fn actuales() -> Self {
        Self {
            busqueda: t("Buscar en la salida…", "Search the output…"),
            etiqueta: t("Nombre (opcional)", "Name (optional)"),
            linea: t(
                "Comando, p. ej. npm run dev -- --port 4000",
                "Command, e.g. npm run dev -- --port 4000",
            ),
            alias: t("Nombre de la carpeta", "Folder name"),
            entorno: "PORT=4000 DEBUG=1",
            listo: t(
                "auto · 5432 · texto · http://localhost:3000/health",
                "auto · 5432 · text · http://localhost:3000/health",
            ),
            despues: t("db, migraciones", "db, migrations"),
            grupo: t("Nombre del grupo", "Group name"),
            paleta: t(
                "Busca un proyecto o una acción…",
                "Search for a project or an action…",
            ),
            entrada: t(
                "Escribe para el proceso y pulsa Enter",
                "Type to the process and press Enter",
            ),
        }
    }
}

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
        let m = Marcadores::actuales();
        let campo = |marcador: &'static str, cx: &mut Context<Self>| {
            cx.new(|cx| Campo::new(marcador, colores_campo(), cx))
        };
        let campo_busqueda = campo(m.busqueda, cx);
        let campo_etiqueta = campo(m.etiqueta, cx);
        let campo_linea = campo(m.linea, cx);
        let campo_alias = campo(m.alias, cx);
        let campo_entorno = campo(m.entorno, cx);
        let campo_listo = campo(m.listo, cx);
        let campo_despues = campo(m.despues, cx);
        let campo_grupo = campo(m.grupo, cx);
        let campo_paleta = campo(m.paleta, cx);
        let campo_entrada = campo(m.entrada, cx);

        let suscripciones = vec![cx.on_release(|this: &mut Self, _| this.guardar_historiales())];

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
            crate::ventana::mostrar(cx);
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
            buscando: false,
            busqueda: Busqueda::default(),
            campo_busqueda,
            formulario: None,
            campo_etiqueta,
            campo_linea,
            ajustes: false,
            campo_alias,
            campo_entorno,
            campo_listo,
            campo_despues,
            archivos_vistos: Vec::new(),
            grupos: Vec::new(),
            siguiente_grupo: 0,
            cadenas: Vec::new(),
            editor_grupo: None,
            campo_grupo,
            atajos: false,
            puertos: None,
            paleta: None,
            campo_paleta,
            campo_entrada,
            posicion_historial: None,
            salto_error: None,
            confirmar_quitar: None,
            _confirmar: None,
            ventana_activa: true,
            memoria_total: sistema::memoria_total(),
            actualizacion: None,
            actualizacion_oculta: None,
            confirmar_reinicio: false,
            _confirmar_reinicio: None,
            _actualizacion: None,
            _buscar_actualizaciones: Self::buscar_actualizaciones_de_vez_en_cuando(cx),
            _guardar: None,
            _pulso: Self::pulso(cx),
            _git: Self::vigilar_git(cx),
            _terminal: Self::escuchar_terminal(cx),
            _suscripciones: suscripciones,
            _ventana: Vec::new(),
            bandeja: None,
            _bandeja: None,
        };
        panel.conectar_ventana(window, cx);
        panel.empezar_bandeja(cx);
        let mut al_abrir = Vec::new();
        let preparados = proyectos::Preparado::todos(&config.proyectos);
        for (guardado, preparado) in config.proyectos.into_iter().zip(preparados) {
            let arrancar = guardado.al_abrir;
            let id = panel.crear_preparado(guardado, preparado);
            if arrancar {
                al_abrir.push(id);
            }
        }
        panel.cargar_grupos(config.grupos);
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

    pub fn conectar_ventana(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.foco, cx);
        self._ventana = vec![
            cx.subscribe_in(&self.campo_busqueda, window, Self::evento_busqueda),
            cx.subscribe_in(&self.campo_etiqueta, window, Self::evento_formulario),
            cx.subscribe_in(&self.campo_linea, window, Self::evento_formulario),
            cx.subscribe_in(&self.campo_alias, window, Self::evento_ajustes),
            cx.subscribe_in(&self.campo_entorno, window, Self::evento_ajustes),
            cx.subscribe_in(&self.campo_listo, window, Self::evento_ajustes),
            cx.subscribe_in(&self.campo_despues, window, Self::evento_ajustes),
            cx.subscribe_in(&self.campo_grupo, window, Self::evento_grupo),
            cx.subscribe_in(&self.campo_paleta, window, Self::evento_paleta),
            cx.subscribe_in(&self.campo_entrada, window, Self::evento_entrada),
            cx.observe_window_activation(window, |this, window, cx| {
                let antes = this.ventana_activa;
                this.ventana_activa = window.is_window_active();
                if this.ventana_activa {
                    this.marcar_leido();
                    if !antes {
                        this.refrescar_git_actual(cx);
                    }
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
        self.ventana_activa = true;
        cx.notify();
    }

    pub fn guardar_historiales(&self) {
        for p in self.proyectos.iter().filter(|p| p.corrio_en_esta_sesion()) {
            let _ = crate::historial::guardar(&p.ruta, p.clave.as_deref(), &p.para_historial());
        }
    }

    pub fn tiene_bandeja(&self) -> bool {
        self.bandeja.is_some()
    }

    fn proyecto(&self, id: usize) -> Option<&Proyecto> {
        self.proyectos.iter().find(|p| p.id == id)
    }

    fn proyecto_mut(&mut self, id: usize) -> Option<&mut Proyecto> {
        self.proyectos.iter_mut().find(|p| p.id == id)
    }

    fn proyecto_del_grupo(&self, grupos: &[i32]) -> Option<&Proyecto> {
        grupos
            .iter()
            .find_map(|&g| self.proyectos.iter().find(|p| p.pgid == Some(g)))
    }

    fn actual(&self) -> Option<&Proyecto> {
        self.seleccionado.and_then(|id| self.proyecto(id))
    }

    fn guardar(&mut self, cx: &mut Context<Self>) {
        let config = Config {
            proyectos: self.proyectos.iter().map(Proyecto::guardado).collect(),
            preferencias: self.preferencias.clone(),
            grupos: self
                .grupos
                .iter()
                .map(|g| g.guardado(&self.proyectos))
                .collect(),
        };
        if let Err(e) = config::guardar(&config) {
            self.avisar(
                crate::tr!(
                    "No se pudo guardar la configuración: {e}",
                    "Could not save the settings: {e}"
                ),
                TipoAviso::Alerta,
                cx,
            );
        }
    }

    pub(super) fn elegir_idioma(&mut self, elegido: Option<Idioma>, cx: &mut Context<Self>) {
        self.preferencias.idioma = elegido;
        idioma::poner(elegido.unwrap_or_else(idioma::del_sistema));
        let m = Marcadores::actuales();
        for (campo, marcador) in [
            (&self.campo_busqueda, m.busqueda),
            (&self.campo_etiqueta, m.etiqueta),
            (&self.campo_linea, m.linea),
            (&self.campo_alias, m.alias),
            (&self.campo_entorno, m.entorno),
            (&self.campo_listo, m.listo),
            (&self.campo_despues, m.despues),
            (&self.campo_grupo, m.grupo),
            (&self.campo_paleta, m.paleta),
            (&self.campo_entrada, m.entrada),
        ] {
            campo.update(cx, |c, cx| c.poner_marcador(marcador, cx));
        }
        let texto = match (elegido, idioma::actual()) {
            (None, Idioma::Espanol) => "Idioma del sistema: español",
            (None, Idioma::Ingles) => "System language: English",
            (Some(_), Idioma::Espanol) => "La interfaz ahora está en español",
            (Some(_), Idioma::Ingles) => "The interface is now in English",
        };
        self.avisar(texto, TipoAviso::Exito, cx);
        self.guardar(cx);
    }

    fn guardar_luego(&mut self, cx: &mut Context<Self>) {
        self._guardar = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(600))
                .await;
            this.update(cx, |this, cx| this.guardar(cx)).ok();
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

    fn escapar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.paleta.is_some() {
            self.cerrar_paleta(window, cx);
        } else if self.atajos {
            self.atajos = false;
        } else if self.puertos.is_some() {
            self.cerrar_puertos(cx);
        } else if self.editor_grupo.is_some() {
            self.cerrar_editor_grupo(window, cx);
        } else if self.campo_entrada.read(cx).enfocado(window) {
            window.focus(&self.foco, cx);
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

    fn evento_entrada(
        &mut self,
        _: &Entity<Campo>,
        evento: &crate::ui::campo::EventoCampo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::ui::campo::EventoCampo;
        match evento {
            EventoCampo::Enviar => self.enviar_entrada(window, cx),
            EventoCampo::Arriba => self.recorrer_historial(-1, cx),
            EventoCampo::Abajo => self.recorrer_historial(1, cx),
            EventoCampo::Cancelar => {
                window.focus(&self.foco, cx);
                cx.notify();
            }
            EventoCampo::Cambio | EventoCampo::EnviarAtras => {}
        }
    }

    pub fn avisar_huerfanos(&mut self, procesos: usize, cx: &mut Context<Self>) {
        if procesos == 0 {
            return;
        }
        let cuantos = crate::formato::plural(
            procesos,
            t("proceso", "process"),
            t("procesos", "processes"),
        );
        self.avisar(
            crate::tr!(
                "Se cerraron {cuantos} que quedaron abiertos de una sesión anterior",
                "Closed {cuantos} left running by a previous session"
            ),
            TipoAviso::Info,
            cx,
        );
    }

    pub fn avisar_config_apartada(&mut self, ruta: &std::path::Path, cx: &mut Context<Self>) {
        let ruta = crate::formato::ruta_corta(ruta);
        self.avisar(
            crate::tr!(
                "No se pudo leer la configuración: se apartó en {ruta} y se empieza de cero",
                "Could not read the settings: moved them to {ruta} and started fresh"
            ),
            TipoAviso::Alerta,
            cx,
        );
    }

    pub(super) fn enfocar_entrada(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.actual().is_some_and(|p| p.entrada.is_some()) {
            self.campo_entrada.update(cx, |c, cx| c.enfocar(window, cx));
            cx.notify();
        }
    }
}
