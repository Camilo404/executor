//! La paleta de comandos (Ctrl K): busca proyectos y acciones por nombre y
//! ejecuta la elegida.

use gpui::{Context, Entity, ScrollStrategy, UniformListScrollHandle, Window};

use super::{Panel, acciones::TECLAS_IR_A, modelo::*};
use crate::{
    difuso,
    formato::{ruta_corta, sin_esquema},
    idioma::{self, t},
    tr,
    ui::campo::{Campo, EventoCampo},
};

/// Puntos que se restan cuando la consulta encaja con el detalle y no con el título.
const CASTIGO_DETALLE: i32 = 15;

impl Panel {
    /// Todo lo que se puede hacer desde la paleta, en el orden en que se muestra
    /// sin consulta: proyectos, acciones del proyecto a la vista, generales y,
    /// al final, ejecutar o detener los demás.
    fn entradas_paleta(&self) -> Vec<EntradaPaleta> {
        let mut v = Vec::new();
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
                teclas: TECLAS_IR_A.get(i).copied(),
                proyecto: Some((p.nombre(), p.estado.clone())),
                icono: "",
                accion: AccionPaleta::IrA(p.id),
            });
        }

        self.entradas_grupos(&mut v);
        if let Some(p) = self.actual() {
            entradas_del_actual(p, &mut v);
            if let Some((etiqueta, linea)) = self.otro_comando(p.id) {
                v.push(entrada(
                    tr!(
                        "Ejecutar también «{etiqueta}» a la vez",
                        "Also run “{etiqueta}” alongside"
                    ),
                    &linea,
                    None,
                    "⧉",
                    AccionPaleta::OtroALaVez(p.id),
                ));
            }
        }
        self.entradas_generales(&mut v);
        for p in self
            .proyectos
            .iter()
            .filter(|p| Some(p.id) != self.seleccionado)
        {
            acciones_de(p, false, &mut v);
        }
        v
    }

    /// Arrancar o detener cada grupo, y editarlo.
    fn entradas_grupos(&self, v: &mut Vec<EntradaPaleta>) {
        for g in &self.grupos {
            let nombre = g.nombre();
            let orden = g
                .miembros
                .iter()
                .filter_map(|id| self.proyecto(*id))
                .map(|p| p.nombre().to_string())
                .collect::<Vec<_>>()
                .join(" → ");
            let en_marcha = g.arranque.is_some()
                || g.miembros
                    .iter()
                    .filter_map(|id| self.proyecto(*id))
                    .any(|p| p.corriendo() || p.esperando());
            if en_marcha {
                v.push(entrada(
                    tr!("Detener el grupo {nombre}", "Stop the {nombre} group"),
                    &orden,
                    None,
                    "■",
                    AccionPaleta::DetenerGrupo(g.id),
                ));
            }
            if g.arranque.is_none() && !g.miembros.is_empty() {
                v.push(entrada(
                    tr!("Arrancar el grupo {nombre}", "Start the {nombre} group"),
                    &orden,
                    None,
                    "▶",
                    AccionPaleta::ArrancarGrupo(g.id),
                ));
            }
            v.push(entrada(
                tr!("Editar el grupo {nombre}", "Edit the {nombre} group"),
                t(
                    "Nombre, proyectos y orden de arranque",
                    "Name, projects and start order",
                ),
                None,
                "✎",
                AccionPaleta::EditarGrupo(g.id),
            ));
        }
    }

    /// Lo que no depende de un proyecto: agregar, ejecutar o detener todos,
    /// preferencias, actualizaciones e idioma.
    fn entradas_generales(&self, v: &mut Vec<EntradaPaleta>) {
        v.extend([
            entrada(
                t("Agregar carpeta", "Add folder").into(),
                t("Detecta cómo ejecutarla", "Detects how to run it"),
                Some("Ctrl O"),
                "+",
                AccionPaleta::Agregar,
            ),
            entrada(
                t("Nuevo grupo", "New group").into(),
                t(
                    "Proyectos que arrancan juntos, cada uno cuando el anterior está listo",
                    "Projects that start together, each when the previous one is ready",
                ),
                None,
                "⧉",
                AccionPaleta::NuevoGrupo,
            ),
            entrada(
                t("Ejecutar todos", "Run all").into(),
                t(
                    "Los que tienen comando y están detenidos",
                    "Those with a command that are stopped",
                ),
                Some("Ctrl F5"),
                "▶",
                AccionPaleta::EjecutarTodos,
            ),
            entrada(
                t("Detener todos", "Stop all").into(),
                t("Todo lo que está en marcha", "Everything that is running"),
                Some("Ctrl Alt F5"),
                "■",
                AccionPaleta::DetenerTodos,
            ),
            entrada(
                if self.preferencias.horas {
                    t("Ocultar las horas", "Hide times").into()
                } else {
                    t("Mostrar las horas", "Show times").into()
                },
                t("Hora de llegada de cada línea", "Arrival time of each line"),
                Some("Ctrl H"),
                "◷",
                AccionPaleta::Horas,
            ),
            entrada(
                if self.preferencias.notificaciones {
                    t("Desactivar las notificaciones", "Turn off notifications").into()
                } else {
                    t("Activar las notificaciones", "Turn on notifications").into()
                },
                t(
                    "Aviso del escritorio cuando algo falla sin que lo veas",
                    "Desktop alert when something fails while you're not looking",
                ),
                None,
                "◉",
                AccionPaleta::Notificaciones,
            ),
            entrada(
                if self.preferencias.colores {
                    t(
                        "Solo el resaltado de Executor",
                        "Only Executor's highlighting",
                    )
                    .into()
                } else {
                    t(
                        "Usar los colores de cada programa",
                        "Use each program's colors",
                    )
                    .into()
                },
                t(
                    "Colores de la salida; se aplica al reiniciar el proceso",
                    "Output colors; applies when the process restarts",
                ),
                None,
                "◐",
                AccionPaleta::Colores,
            ),
            entrada(
                t("Atajos de teclado", "Keyboard shortcuts").into(),
                t("Todos los atajos", "All the shortcuts"),
                Some("Ctrl /"),
                "?",
                AccionPaleta::Atajos,
            ),
        ]);

        match &self.actualizacion {
            Some(a) if a.estado == EstadoActualizacion::Instalada => v.push(entrada(
                t("Reiniciar Executor", "Restart Executor").into(),
                &tr!(
                    "Para usar la versión {}",
                    "To use version {}",
                    a.release.version
                ),
                None,
                "↻",
                AccionPaleta::ReiniciarApp,
            )),
            Some(a) => v.push(entrada(
                tr!(
                    "Actualizar Executor a la {}",
                    "Update Executor to {}",
                    a.release.version
                ),
                t(
                    "Descarga el paquete y lo instala en una terminal",
                    "Downloads the package and installs it in a terminal",
                ),
                None,
                "↑",
                AccionPaleta::Actualizar,
            )),
            None => {}
        }
        v.push(entrada(
            t("Buscar actualizaciones", "Check for updates").into(),
            &tr!(
                "Tienes la versión {}",
                "You have version {}",
                crate::actualizacion::VERSION
            ),
            None,
            "↑",
            AccionPaleta::BuscarActualizaciones,
        ));

        // Los dos idiomas en el título, para encontrarlo aunque no se entienda el actual.
        let otro = idioma::actual().otro();
        v.push(entrada(
            t(
                "Cambiar a inglés · Switch to English",
                "Switch to Spanish · Cambiar a español",
            )
            .into(),
            t(
                "Idioma de la interfaz · language",
                "Interface language · idioma",
            ),
            None,
            "Aa",
            AccionPaleta::Idioma(Some(otro)),
        ));
        if self.preferencias.idioma.is_some() {
            let sistema = idioma::del_sistema();
            v.push(entrada(
                tr!(
                    "Usar el idioma del sistema ({})",
                    "Use the system language ({})",
                    sistema.nombre()
                ),
                t(
                    "Ahora está elegido a mano · language",
                    "Currently chosen by hand · idioma",
                ),
                None,
                "Aa",
                AccionPaleta::Idioma(None),
            ));
        }
    }

    /// Vuelve a calcular lo que muestra la paleta abierta.
    pub(super) fn refrescar_paleta(&mut self, cx: &Context<Self>) {
        if self.paleta.is_some() {
            let resultados = self.resultados_paleta(cx).into();
            if let Some(paleta) = &mut self.paleta {
                paleta.resultados = resultados;
                paleta.elegido = paleta
                    .elegido
                    .min(paleta.resultados.len().saturating_sub(1));
            }
        }
    }

    /// Las entradas que encajan con lo escrito, de la que más a la que menos.
    fn resultados_paleta(&self, cx: &Context<Self>) -> Vec<Resultado> {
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
            resultados: Default::default(),
        });
        self.campo_paleta.update(cx, |c, cx| {
            c.poner_texto("", cx);
            c.enfocar(window, cx);
        });
        self.refrescar_paleta(cx);
        cx.notify();
    }

    pub(super) fn cerrar_paleta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.paleta = None;
        window.focus(&self.foco, cx);
        cx.notify();
    }

    fn mover_en_paleta(&mut self, paso: isize, cx: &mut Context<Self>) {
        let Some(paleta) = &mut self.paleta else {
            return;
        };
        let total = paleta.resultados.len();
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
                self.refrescar_paleta(cx);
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

    /// Cierra la paleta y hace lo que dice la entrada `indice` de los resultados
    /// a la vista.
    pub(super) fn ejecutar_paleta(
        &mut self,
        indice: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(accion) = self
            .paleta
            .as_ref()
            .and_then(|p| p.resultados.get(indice))
            .map(|r| r.entrada.accion.clone())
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
            AccionPaleta::Colores => self.alternar_colores(cx),
            AccionPaleta::SiguienteError => self.saltar_error(1, cx),
            AccionPaleta::Idioma(elegido) => self.elegir_idioma(elegido, cx),
            AccionPaleta::BuscarActualizaciones => self.buscar_actualizaciones(cx),
            AccionPaleta::Actualizar => {
                self.actualizacion_oculta = None;
                self.actualizar(cx);
            }
            AccionPaleta::ReiniciarApp => self.reiniciar_app(cx),
            AccionPaleta::Atajos => {
                self.atajos = true;
                cx.notify();
            }
            AccionPaleta::NuevoGrupo => self.nuevo_grupo(window, cx),
            AccionPaleta::OtroALaVez(id) => self.ejecutar_otro_a_la_vez(id, cx),
            AccionPaleta::ArrancarGrupo(g) => self.arrancar_grupo(g, cx),
            AccionPaleta::DetenerGrupo(g) => self.detener_grupo(g, cx),
            AccionPaleta::EditarGrupo(g) => self.editar_grupo(g, window, cx),
        }
    }
}

fn entrada(
    titulo: String,
    detalle: &str,
    teclas: Option<&'static str>,
    icono: &'static str,
    accion: AccionPaleta,
) -> EntradaPaleta {
    EntradaPaleta {
        titulo,
        detalle: detalle.to_string().into(),
        teclas,
        proyecto: None,
        icono,
        accion,
    }
}

/// Ejecutar o detener, reiniciar y abrir en el navegador. Las teclas solo se
/// muestran para el proyecto a la vista (`actual`), que es al que van.
fn acciones_de(p: &Proyecto, actual: bool, v: &mut Vec<EntradaPaleta>) {
    let nombre = p.nombre();
    let teclas = |t| actual.then_some(t);
    if p.corriendo() || p.esperando() {
        v.push(entrada(
            tr!("Detener {nombre}", "Stop {nombre}"),
            t(
                "Ctrl C al proceso; si no sale, se fuerza",
                "Ctrl C to the process; forced if it doesn't exit",
            ),
            teclas("⇧ F5"),
            "■",
            AccionPaleta::Detener(p.id),
        ));
    } else if let Some(comando) = p.comando_activo() {
        v.push(entrada(
            tr!("Ejecutar {nombre}", "Run {nombre}"),
            comando,
            teclas("F5"),
            "▶",
            AccionPaleta::Ejecutar(p.id),
        ));
    }
    if p.corriendo() {
        v.push(entrada(
            tr!("Reiniciar {nombre}", "Restart {nombre}"),
            p.comando_activo().unwrap_or(""),
            teclas("Ctrl R"),
            "↻",
            AccionPaleta::Reiniciar(p.id),
        ));
        if let Some(url) = p.direccion() {
            v.push(entrada(
                tr!(
                    "Abrir {nombre} en el navegador",
                    "Open {nombre} in the browser"
                ),
                sin_esquema(&url),
                None,
                "↗",
                AccionPaleta::Navegador(url.clone()),
            ));
        }
    }
}

/// Lo que se puede hacer con el proyecto a la vista.
fn entradas_del_actual(p: &Proyecto, v: &mut Vec<EntradaPaleta>) {
    if let (Some(Some(puerto)), Some(d)) = (p.puerto_ocupado, &p.dueno_puerto) {
        v.push(entrada(
            tr!("Liberar el puerto {puerto}", "Free port {puerto}"),
            &tr!(
                "Cierra {} (pid {}) y vuelve a ejecutar",
                "Closes {} (pid {}) and runs again",
                d.nombre,
                d.pid
            ),
            None,
            "⚡",
            AccionPaleta::LiberarPuerto(p.id),
        ));
    }
    acciones_de(p, true, v);
    let ruta = ruta_corta(&p.ruta);
    v.extend([
        entrada(
            t("Abrir en el editor", "Open in the editor").into(),
            &ruta,
            Some("Ctrl E"),
            "✎",
            AccionPaleta::Abrir(Abrir::Editor),
        ),
        entrada(
            t("Abrir una terminal", "Open a terminal").into(),
            &ruta,
            Some("Ctrl T"),
            ">_",
            AccionPaleta::Abrir(Abrir::Terminal),
        ),
        entrada(
            t("Abrir la carpeta", "Open the folder").into(),
            &ruta,
            None,
            "▤",
            AccionPaleta::Abrir(Abrir::Carpeta),
        ),
        entrada(
            t("Ajustes del proyecto", "Project settings").into(),
            t(
                "Nombre, entorno y .env, cuándo está listo, reinicio automático",
                "Name, environment and .env, when it's ready, automatic restart",
            ),
            Some("Ctrl ,"),
            "⚙",
            AccionPaleta::Ajustes,
        ),
        entrada(
            t("Ir al siguiente error", "Go to the next error").into(),
            t("En la salida del proyecto", "In the project output"),
            Some("F8"),
            "⚠",
            AccionPaleta::SiguienteError,
        ),
        entrada(
            t("Limpiar la salida", "Clear the output").into(),
            t("Vacía el registro del proyecto", "Empties the project log"),
            Some("Ctrl L"),
            "⌫",
            AccionPaleta::Limpiar,
        ),
        entrada(
            t(
                "Guardar la salida en un archivo",
                "Save the output to a file",
            )
            .into(),
            t("Como texto, en un .log", "As text, in a .log"),
            Some("Ctrl S"),
            "⤓",
            AccionPaleta::Exportar,
        ),
    ]);
}
