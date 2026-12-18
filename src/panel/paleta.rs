//! La paleta de comandos (Ctrl K): busca proyectos y acciones por nombre y
//! ejecuta la elegida.

use gpui::{Context, Entity, ScrollStrategy, UniformListScrollHandle, Window};

use super::{Panel, modelo::*};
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
        if let Some(Paleta {
            modo: ModoPaleta::Ramas { proyecto, ramas },
            ..
        }) = &self.paleta
        {
            return entradas_ramas(*proyecto, ramas, self.proyecto(*proyecto));
        }
        if let Some(Paleta {
            modo: ModoPaleta::Comandos { proyecto },
            ..
        }) = &self.paleta
        {
            return self.entradas_comandos(*proyecto);
        }
        let mut v = Vec::new();
        for p in &self.proyectos {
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
            acciones_de(p, &mut v);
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
                    "■",
                    AccionPaleta::DetenerGrupo(g.id),
                ));
            }
            if g.arranque.is_none() && !g.miembros.is_empty() {
                v.push(entrada(
                    tr!("Arrancar el grupo {nombre}", "Start the {nombre} group"),
                    &orden,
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
                "+",
                AccionPaleta::Agregar,
            ),
            entrada(
                t("Nuevo grupo", "New group").into(),
                t(
                    "Proyectos que arrancan juntos, cada uno cuando el anterior está listo",
                    "Projects that start together, each when the previous one is ready",
                ),
                "⧉",
                AccionPaleta::NuevoGrupo,
            ),
            entrada(
                t("Ejecutar todos", "Run all").into(),
                t(
                    "Los que tienen comando y están detenidos",
                    "Those with a command that are stopped",
                ),
                "▶",
                AccionPaleta::EjecutarTodos,
            ),
            entrada(
                t("Detener todos", "Stop all").into(),
                t("Todo lo que está en marcha", "Everything that is running"),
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
                "◐",
                AccionPaleta::Colores,
            ),
            entrada(
                t("Puertos en uso", "Ports in use").into(),
                t(
                    "Todo lo que escucha en la máquina, de quién es y cómo cerrarlo",
                    "Everything listening on this machine, whose it is and how to close it",
                ),
                "⇄",
                AccionPaleta::Puertos,
            ),
            entrada(
                t("Atajos de teclado", "Keyboard shortcuts").into(),
                t("Todos los atajos", "All the shortcuts"),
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
        let mut resultados: Vec<Resultado> = con_puntos.into_iter().map(|(_, r)| r).collect();
        // Entre las ramas, lo escrito que no es ninguna se ofrece crear, al final.
        if let Some(Paleta {
            modo: ModoPaleta::Ramas { proyecto, ramas },
            ..
        }) = &self.paleta
            && !consulta.is_empty()
            && !consulta.contains(char::is_whitespace)
            && !ramas.iter().any(|r| r.nombre == consulta)
        {
            let desde = ramas
                .iter()
                .find(|r| r.actual)
                .map(|r| r.nombre.clone())
                .unwrap_or_default();
            resultados.push(Resultado {
                entrada: entrada(
                    tr!("Crear la rama «{consulta}»", "Create branch “{consulta}”"),
                    &tr!("desde «{desde}»", "from “{desde}”"),
                    "+",
                    AccionPaleta::CambiarRama {
                        proyecto: *proyecto,
                        nombre: consulta,
                        crear: true,
                    },
                ),
                rangos: Vec::new(),
            });
        }
        resultados
    }

    /// Los comandos del proyecto `id` (el elegido, marcado) y, después, lo que
    /// se puede hacer con ellos.
    fn entradas_comandos(&self, id: usize) -> Vec<EntradaPaleta> {
        let Some(p) = self.proyecto(id) else {
            return Vec::new();
        };
        let activo = p.comando_activo();
        let mut v: Vec<EntradaPaleta> = p
            .comandos()
            .map(|(etiqueta, linea, propio)| {
                entrada(
                    etiqueta.to_string(),
                    linea,
                    match (activo == Some(linea), propio) {
                        (true, _) => "✓",
                        (false, true) => "✦",
                        (false, false) => "$",
                    },
                    AccionPaleta::ElegirComando {
                        proyecto: id,
                        linea: linea.to_string(),
                    },
                )
            })
            .collect();
        v.push(entrada(
            t("Nuevo comando", "New command").into(),
            t(
                "Escribe uno propio, p. ej. npm run dev -- --port 4000",
                "Write your own, e.g. npm run dev -- --port 4000",
            ),
            "+",
            AccionPaleta::NuevoComando(id),
        ));
        if let Some((etiqueta, linea)) = self.otro_comando(id) {
            v.push(entrada(
                tr!(
                    "Ejecutar también «{etiqueta}» a la vez",
                    "Also run “{etiqueta}” alongside"
                ),
                &linea,
                "⧉",
                AccionPaleta::OtroALaVez(id),
            ));
        }
        for c in &p.propios {
            v.push(entrada(
                tr!("Editar «{}»", "Edit “{}”", c.etiqueta),
                &c.linea,
                "✎",
                AccionPaleta::EditarComando {
                    proyecto: id,
                    linea: c.linea.clone(),
                },
            ));
            v.push(entrada(
                tr!("Borrar «{}»", "Delete “{}”", c.etiqueta),
                &c.linea,
                "×",
                AccionPaleta::BorrarComando {
                    proyecto: id,
                    linea: c.linea.clone(),
                },
            ));
        }
        v.push(entrada(
            t("Volver a detectar", "Detect again").into(),
            t(
                "Lee otra vez package.json, Cargo.toml, executor.toml…",
                "Reads package.json, Cargo.toml, executor.toml… again",
            ),
            "↻",
            AccionPaleta::Detectar(id),
        ));
        v
    }

    /// Abre la paleta con los comandos del proyecto `id`.
    pub(super) fn abrir_comandos(
        &mut self,
        id: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.atajos = false;
        self.paleta = Some(Paleta {
            elegido: 0,
            scroll: UniformListScrollHandle::new(),
            resultados: Default::default(),
            modo: ModoPaleta::Comandos { proyecto: id },
        });
        self.campo_paleta.update(cx, |c, cx| {
            c.poner_texto("", cx);
            c.poner_marcador(
                t(
                    "Busca un comando o una acción…",
                    "Find a command or an action…",
                ),
                cx,
            );
            c.enfocar(window, cx);
        });
        self.refrescar_paleta(cx);
        cx.notify();
    }

    /// Abre la paleta con las ramas del proyecto `id` (las lee en segundo plano).
    pub(super) fn abrir_ramas(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ruta) = self
            .proyecto(id)
            .filter(|p| p.rama.is_some())
            .map(|p| p.ruta.clone())
        else {
            self.avisar(
                t(
                    "Esta carpeta no está en un repositorio de git",
                    "This folder isn't in a git repository",
                ),
                TipoAviso::Info,
                cx,
            );
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let ramas = cx
                .background_executor()
                .spawn(async move { crate::sistema::git::ramas(&ruta) })
                .await;
            this.update_in(cx, |this, window, cx| match ramas {
                Ok(ramas) => {
                    this.mostrar_ramas(id, ramas, window, cx);
                    // En silencio: al terminar se ve lo que hay por traer y
                    // las ramas nuevas del remoto.
                    this.buscar_cambios(id, false, cx);
                }
                Err(e) => this.avisar(
                    tr!(
                        "No se pudieron leer las ramas: {e}",
                        "Couldn't read the branches: {e}"
                    ),
                    TipoAviso::Alerta,
                    cx,
                ),
            })
            .ok();
        })
        .detach();
    }

    /// Si la lista de ramas de `id` está abierta, la vuelve a leer (tras un
    /// fetch pueden aparecer ramas del remoto) sin tocar lo escrito.
    pub(super) fn refrescar_ramas_abiertas(&mut self, id: usize, cx: &mut Context<Self>) {
        let abierta = matches!(
            &self.paleta,
            Some(Paleta { modo: ModoPaleta::Ramas { proyecto, .. }, .. }) if *proyecto == id
        );
        let Some(ruta) = self
            .proyecto(id)
            .map(|p| p.ruta.clone())
            .filter(|_| abierta)
        else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let ramas = cx
                .background_executor()
                .spawn(async move { crate::sistema::git::ramas(&ruta) })
                .await;
            this.update(cx, |this, cx| {
                if let (
                    Ok(nuevas),
                    Some(Paleta {
                        modo: ModoPaleta::Ramas { proyecto, ramas },
                        ..
                    }),
                ) = (ramas, &mut this.paleta)
                    && *proyecto == id
                {
                    *ramas = nuevas.into();
                    this.refrescar_paleta(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn mostrar_ramas(
        &mut self,
        id: usize,
        ramas: Vec<crate::sistema::git::Rama>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.atajos = false;
        self.paleta = Some(Paleta {
            elegido: 0,
            scroll: UniformListScrollHandle::new(),
            resultados: Default::default(),
            modo: ModoPaleta::Ramas {
                proyecto: id,
                ramas: ramas.into(),
            },
        });
        self.campo_paleta.update(cx, |c, cx| {
            c.poner_texto("", cx);
            c.poner_marcador(
                t(
                    "Busca una rama, o escribe el nombre de una nueva…",
                    "Find a branch, or type the name of a new one…",
                ),
                cx,
            );
            c.enfocar(window, cx);
        });
        self.refrescar_paleta(cx);
        cx.notify();
    }

    /// Cambia a la rama en segundo plano y, al terminar, pone al día la rama
    /// de todos los proyectos (los de otras carpetas del mismo repositorio también).
    fn cambiar_rama(&mut self, id: usize, nombre: String, crear: bool, cx: &mut Context<Self>) {
        let Some(p) = self.proyecto(id) else {
            return;
        };
        if !crear && p.rama.as_deref() == Some(nombre.as_str()) {
            return;
        }
        let ruta = p.ruta.clone();
        let corriendo = p.corriendo();
        self.avisar(
            tr!("Cambiando a «{nombre}»…", "Switching to “{nombre}”…"),
            TipoAviso::Info,
            cx,
        );
        cx.spawn(async move |this, cx| {
            let rutas_nombre = nombre.clone();
            let resultado = cx
                .background_executor()
                .spawn(async move { crate::sistema::git::cambiar(&ruta, &rutas_nombre, crear) })
                .await;
            this.update(cx, |this, cx| {
                match resultado {
                    Ok(()) => {
                        let texto = if corriendo {
                            tr!(
                                "Ahora en «{nombre}». El proceso sigue en marcha con lo que cambió: reinícialo si no recarga solo",
                                "Now on “{nombre}”. The process keeps running with what changed: restart it if it doesn't reload"
                            )
                        } else {
                            tr!("Ahora en «{nombre}»", "Now on “{nombre}”")
                        };
                        this.avisar(texto, TipoAviso::Exito, cx);
                    }
                    Err(e) => this.avisar(
                        tr!(
                            "No se pudo cambiar a «{nombre}»: {e}",
                            "Couldn't switch to “{nombre}”: {e}"
                        ),
                        TipoAviso::Alerta,
                        cx,
                    ),
                }
                for p in &mut this.proyectos {
                    p.rama = crate::sistema::git::rama(&p.ruta);
                }
                if let Some(ruta) = this.proyecto(id).map(|p| p.ruta.clone()) {
                    this.poner_estado_git(id, crate::sistema::git::estado(&ruta));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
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
            modo: ModoPaleta::General,
        });
        let marcador = super::Marcadores::actuales().paleta;
        self.campo_paleta.update(cx, |c, cx| {
            c.poner_texto("", cx);
            c.poner_marcador(marcador, cx);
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
            AccionPaleta::Puertos => self.abrir_puertos(cx),
            AccionPaleta::Compartir(id) => self.compartir(id, cx),
            AccionPaleta::TraerCambios(id) => self.traer_cambios(id, cx),
            AccionPaleta::BuscarCambios(id) => self.buscar_cambios(id, true, cx),
            AccionPaleta::CopiarEnlace(id) => self.copiar_enlace(id, cx),
            AccionPaleta::CerrarEnlace(id) => self.cerrar_tunel(id, cx),
            AccionPaleta::UsarOtroPuerto(id) => self.usar_otro_puerto(id, cx),
            AccionPaleta::VolverAlPuerto(id) => self.volver_al_puerto(id, cx),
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
            AccionPaleta::Comandos => {
                if let Some(id) = self.seleccionado {
                    self.abrir_comandos(id, window, cx);
                }
            }
            AccionPaleta::ElegirComando { proyecto, linea } => {
                self.elegir_comando(proyecto, linea, cx)
            }
            AccionPaleta::NuevoComando(id) => self.abrir_formulario(id, None, window, cx),
            AccionPaleta::EditarComando { proyecto, linea } => {
                self.abrir_formulario(proyecto, Some(linea), window, cx)
            }
            AccionPaleta::BorrarComando { proyecto, linea } => {
                self.borrar_propio(proyecto, &linea, cx)
            }
            AccionPaleta::Detectar(id) => self.volver_a_detectar(id, cx),
            AccionPaleta::Ramas => {
                if let Some(id) = self.seleccionado {
                    self.abrir_ramas(id, window, cx);
                }
            }
            AccionPaleta::CambiarRama {
                proyecto,
                nombre,
                crear,
            } => self.cambiar_rama(proyecto, nombre, crear, cx),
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
    icono: &'static str,
    accion: AccionPaleta,
) -> EntradaPaleta {
    EntradaPaleta {
        titulo,
        detalle: detalle.to_string().into(),
        proyecto: None,
        icono,
        accion,
    }
}

/// Ejecutar o detener, reiniciar y abrir en el navegador.
fn acciones_de(p: &Proyecto, v: &mut Vec<EntradaPaleta>) {
    let nombre = p.nombre();
    if p.corriendo() || p.esperando() {
        v.push(entrada(
            tr!("Detener {nombre}", "Stop {nombre}"),
            t(
                "Ctrl C al proceso; si no sale, se fuerza",
                "Ctrl C to the process; forced if it doesn't exit",
            ),
            "■",
            AccionPaleta::Detener(p.id),
        ));
    } else if let Some(comando) = p.comando_activo() {
        v.push(entrada(
            tr!("Ejecutar {nombre}", "Run {nombre}"),
            comando,
            "▶",
            AccionPaleta::Ejecutar(p.id),
        ));
    }
    if p.corriendo() {
        v.push(entrada(
            tr!("Reiniciar {nombre}", "Restart {nombre}"),
            p.comando_activo().unwrap_or(""),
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
                "↗",
                AccionPaleta::Navegador(url.clone()),
            ));
        }
    }
}

/// Traer y buscar cambios arriba; después una fila por rama: la actual (no
/// hace nada), las locales y las remotas.
fn entradas_ramas(
    proyecto: usize,
    ramas: &[crate::sistema::git::Rama],
    p: Option<&Proyecto>,
) -> Vec<EntradaPaleta> {
    let ahora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut v = Vec::new();
    if let Some(p) = p {
        acciones_git(p, &mut v);
    }
    v.extend(ramas.iter().map(|r| {
        let cuando = crate::formato::hace(std::time::Duration::from_secs(
            ahora.saturating_sub(r.fecha),
        ));
        let detalle = match (&r.remoto, r.actual) {
            (_, true) => tr!("rama actual · {cuando}", "current branch · {cuando}"),
            (Some(remoto), _) => tr!(
                "{remoto} · solo en el remoto · {cuando}",
                "{remoto} · remote only · {cuando}"
            ),
            (None, false) => cuando,
        };
        entrada(
            r.nombre.clone(),
            &detalle,
            match (r.actual, &r.remoto) {
                (true, _) => "✓",
                (false, Some(_)) => "↓",
                (false, None) => "⑂",
            },
            AccionPaleta::CambiarRama {
                proyecto,
                nombre: r.nombre.clone(),
                crear: false,
            },
        )
    }));
    v
}

/// Traer cambios (si la rama sigue a una del remoto) y buscarlos.
fn acciones_git(p: &Proyecto, v: &mut Vec<EntradaPaleta>) {
    if p.rama.is_none() {
        return;
    }
    let ocupado = if p.git_ocupado {
        t(" · trabajando…", " · working…")
    } else {
        ""
    };
    if let Some(s) = &p.sincronia {
        let detalle = match (s.por_traer, s.por_subir) {
            (0, 0) => tr!("al día con {}", "up to date with {}", s.remota),
            (0, subir) => tr!(
                "nada por traer · {subir} por subir a {}",
                "nothing to pull · {subir} to push to {}",
                s.remota
            ),
            (traer, _) => tr!(
                "{traer} commits por traer de {}",
                "{traer} commits to pull from {}",
                s.remota
            ),
        };
        v.push(entrada(
            t("Traer cambios (pull)", "Pull changes").into(),
            &format!("{detalle}{ocupado}"),
            "⇣",
            AccionPaleta::TraerCambios(p.id),
        ));
    }
    v.push(entrada(
        t(
            "Buscar cambios en el remoto (fetch)",
            "Look for changes on the remote (fetch)",
        )
        .into(),
        &format!(
            "{}{ocupado}",
            t(
                "para saber qué hay por traer y ver ramas nuevas",
                "to see what there is to pull and any new branches"
            )
        ),
        "↻",
        AccionPaleta::BuscarCambios(p.id),
    ));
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
            "⚡",
            AccionPaleta::LiberarPuerto(p.id),
        ));
    }
    match p.tunel.as_ref().map(|t| t.url.clone()) {
        Some(Some(url)) => {
            v.push(entrada(
                t("Copiar el enlace público", "Copy the public link").into(),
                &url,
                "⧉",
                AccionPaleta::CopiarEnlace(p.id),
            ));
            v.push(entrada(
                t("Cerrar el enlace público", "Close the public link").into(),
                t(
                    "Deja de estar accesible desde internet",
                    "It stops being reachable from the internet",
                ),
                "⊘",
                AccionPaleta::CerrarEnlace(p.id),
            ));
        }
        Some(None) => v.push(entrada(
            t("Cancelar el enlace público", "Cancel the public link").into(),
            t("Todavía se está abriendo", "It's still opening"),
            "⊘",
            AccionPaleta::CerrarEnlace(p.id),
        )),
        None if Panel::se_puede_compartir(p) => v.push(entrada(
            t(
                "Compartir con un enlace público",
                "Share with a public link",
            )
            .into(),
            t(
                "Un túnel de cloudflared o ngrok: cualquiera con el enlace puede abrirlo",
                "A cloudflared or ngrok tunnel: anyone with the link can open it",
            ),
            "⇪",
            AccionPaleta::Compartir(p.id),
        )),
        None => {}
    }
    if let Some(Some(puerto)) = p.puerto_ocupado {
        v.push(entrada(
            t("Usar otro puerto", "Use another port").into(),
            &tr!(
                "Vuelve a ejecutar en el siguiente puerto libre después del {puerto}",
                "Runs again on the next free port after {puerto}"
            ),
            "⇢",
            AccionPaleta::UsarOtroPuerto(p.id),
        ));
    }
    if let Some(o) = &p.otro_puerto {
        v.push(entrada(
            tr!("Volver al puerto {}", "Back to port {}", o.ocupado),
            &tr!(
                "Ahora usa el {} porque el {} estaba ocupado",
                "It uses {} now because {} was in use",
                o.nuevo,
                o.ocupado
            ),
            "⇠",
            AccionPaleta::VolverAlPuerto(p.id),
        ));
    }
    acciones_de(p, v);
    if let Some(comando) = p.comando_activo() {
        v.push(entrada(
            t("Elegir comando", "Choose command").into(),
            comando,
            "$",
            AccionPaleta::Comandos,
        ));
    }
    if let Some(rama) = &p.rama {
        v.push(entrada(
            t("Cambiar de rama", "Switch branch").into(),
            &tr!("Ahora en «{rama}»", "Now on “{rama}”"),
            "⑂",
            AccionPaleta::Ramas,
        ));
    }
    if let Some(s) = p.sincronia.as_ref().filter(|s| s.por_traer > 0) {
        v.push(entrada(
            tr!("Traer cambios de {}", "Pull from {}", s.remota),
            &tr!(
                "{} commits por traer (git pull --ff-only)",
                "{} commits to pull (git pull --ff-only)",
                s.por_traer
            ),
            "⇣",
            AccionPaleta::TraerCambios(p.id),
        ));
    }
    let ruta = ruta_corta(&p.ruta);
    v.extend([
        entrada(
            t("Abrir en el editor", "Open in the editor").into(),
            &ruta,
            "✎",
            AccionPaleta::Abrir(Abrir::Editor),
        ),
        entrada(
            t("Abrir una terminal", "Open a terminal").into(),
            &ruta,
            ">_",
            AccionPaleta::Abrir(Abrir::Terminal),
        ),
        entrada(
            t("Abrir la carpeta", "Open the folder").into(),
            &ruta,
            "▤",
            AccionPaleta::Abrir(Abrir::Carpeta),
        ),
        entrada(
            t("Ajustes del proyecto", "Project settings").into(),
            t(
                "Nombre, entorno y .env, cuándo está listo, reinicio automático",
                "Name, environment and .env, when it's ready, automatic restart",
            ),
            "⚙",
            AccionPaleta::Ajustes,
        ),
        entrada(
            t("Ir al siguiente error", "Go to the next error").into(),
            t("En la salida del proyecto", "In the project output"),
            "⚠",
            AccionPaleta::SiguienteError,
        ),
        entrada(
            t("Limpiar la salida", "Clear the output").into(),
            t("Vacía el registro del proyecto", "Empties the project log"),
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
            "⤓",
            AccionPaleta::Exportar,
        ),
    ]);
}
