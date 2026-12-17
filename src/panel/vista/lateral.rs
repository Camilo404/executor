//! La barra lateral: la marca, la lista de proyectos y sus acciones.

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Render, SharedString,
    Stateful, Styled, Window, div, prelude::*, px, rgb,
};

use super::{ANCHO_LATERAL, indicador_estado};
use crate::panel::{Panel, acciones::TECLAS_IR_A, modelo::*};
use crate::{
    formato::{self, sin_esquema},
    idioma::{self, t},
    proceso::Fin,
    tr,
    ui::{
        Tono, alfa, avatar, boton, boton_icono, color, icono_grupo, indicador, insignia, logo,
        sombra_tarjeta, tecla,
    },
};

/// Lo que se arrastra al reordenar la lista.
#[derive(Clone)]
pub(super) struct Arrastre {
    pub(super) id: usize,
    pub(super) nombre: SharedString,
}

impl Render for Arrastre {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded_lg()
            .bg(rgb(color::ELEVADO))
            .border_1()
            .border_color(alfa(color::ACENTO, 0.5))
            .shadow(sombra_tarjeta())
            .text_size(px(13.))
            .text_color(rgb(color::TEXTO))
            .child(avatar(&self.nombre, 20.))
            .child(self.nombre.clone())
    }
}

impl Panel {
    pub(super) fn barra_lateral(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .w(px(ANCHO_LATERAL))
            .h_full()
            .flex()
            .flex_col()
            .bg(rgb(color::LATERAL))
            .border_r_1()
            .border_color(rgb(color::BORDE_SUAVE))
            .child(self.marca_lateral(cx))
            .child(self.buscador_lateral(cx))
            .children(self.seccion_grupos(cx))
            .child(self.cabecera_proyectos(cx))
            .child(self.lista_proyectos(cx))
            .children(self.tarjeta_actualizacion(cx))
            .child(self.pie_lateral(cx))
    }

    /// Cuántos proyectos hay en marcha y cuánta memoria usan entre todos.
    fn resumen_lateral(&self) -> Div {
        let activos = self.proyectos.iter().filter(|p| p.corriendo()).count();
        let memoria: u64 = self
            .proyectos
            .iter()
            .filter_map(|p| p.medidas.uso.map(|u| u.memoria))
            .sum();
        match activos {
            0 => div()
                .text_color(rgb(color::TENUE))
                .child(t("Nada en ejecución", "Nothing running")),
            n => div()
                .flex()
                .gap_1()
                .text_color(rgb(color::VERDE))
                .child(tr!("{n} en ejecución", "{n} running"))
                .when(memoria > 0, |d| {
                    d.child(
                        div()
                            .text_color(rgb(color::TENUE))
                            .child(format!("· {}", formato::bytes(memoria))),
                    )
                }),
        }
    }

    /// La marca, cuánto hay en marcha y el botón de ayuda.
    fn marca_lateral(&self, cx: &mut Context<Self>) -> Div {
        let resumen = self.resumen_lateral();
        div()
            .flex()
            .items_center()
            .gap_2p5()
            .px_4()
            .pt_4()
            .pb_4()
            .child(logo(28., self.fuente_mono.clone()))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Executor"))
                    .child(resumen.text_size(px(11.))),
            )
            .child(
                div()
                    .id("ayuda")
                    .size(px(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(color::BORDE))
                    .text_xs()
                    .text_color(rgb(color::TENUE))
                    .cursor_pointer()
                    .hover(|s| {
                        s.text_color(rgb(color::TEXTO))
                            .border_color(rgb(color::BORDE_FUERTE))
                    })
                    .child("?")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.atajos = !this.atajos;
                        cx.notify();
                    })),
            )
    }

    /// El buscador, que abre la paleta de comandos.
    fn buscador_lateral(&self, cx: &mut Context<Self>) -> Div {
        div().px_3().pb_2().child(
            div()
                .id("abrir-paleta")
                .flex()
                .items_center()
                .gap_2()
                .h(px(30.))
                .px_2p5()
                .rounded_lg()
                .bg(rgb(color::SUPERFICIE))
                .border_1()
                .border_color(rgb(color::BORDE_SUAVE))
                .text_xs()
                .text_color(rgb(color::TENUE))
                .cursor_pointer()
                .hover(|s| {
                    s.border_color(rgb(color::BORDE))
                        .text_color(rgb(color::SECUNDARIO))
                })
                .child("⌕")
                .child(
                    div()
                        .flex_1()
                        .child(t("Buscar o ejecutar…", "Search or run…")),
                )
                .child(tecla("Ctrl K"))
                .on_click(cx.listener(|this, _, window, cx| this.abrir_paleta(window, cx))),
        )
    }

    /// Los grupos, con su estado y el botón para arrancarlos o detenerlos. Con
    /// menos de dos proyectos y sin grupos no se muestra.
    fn seccion_grupos(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.grupos.is_empty() && self.proyectos.len() < 2 {
            return None;
        }
        let cabecera = div()
            .flex()
            .items_center()
            .gap_2()
            .px_4()
            .pt_2()
            .pb_2()
            .child(titulo_lateral(t("GRUPOS", "GROUPS")))
            .when(!self.grupos.is_empty(), |d| {
                d.child(contador_lateral(self.grupos.len()))
            })
            .child(div().flex_1())
            .child(
                accion_lateral("nuevo-grupo", t("+ nuevo", "+ new"), color::ACENTO)
                    .on_click(cx.listener(|this, _, window, cx| this.nuevo_grupo(window, cx))),
            );
        Some(
            div()
                .flex()
                .flex_col()
                .child(cabecera)
                .when(!self.grupos.is_empty(), |d| {
                    d.child(
                        div()
                            .id("lista-grupos")
                            .max_h(px(184.))
                            .overflow_y_scroll()
                            .px_2()
                            .pb_1()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .children(self.grupos.iter().map(|g| self.fila_grupo(g, cx))),
                    )
                }),
        )
    }

    /// Un grupo: su icono, nombre, en qué va y ▶ / ■. Un clic lo abre para editarlo.
    fn fila_grupo(&self, g: &Grupo, cx: &mut Context<Self>) -> AnyElement {
        let gid = g.id;
        let miembros: Vec<&Proyecto> = g
            .miembros
            .iter()
            .filter_map(|id| self.proyecto(*id))
            .collect();
        let nombres: Vec<SharedString> = miembros.iter().map(|p| p.nombre()).collect();
        let resumen = resumen_grupo(g, &miembros);
        let en_marcha = miembros
            .iter()
            .filter(|p| p.corriendo() || p.esperando())
            .count();
        let arrancando = g.arranque.is_some();
        let puede_arrancar = !arrancando && en_marcha < miembros.len();
        let puede_detener = arrancando || en_marcha > 0;
        div()
            .id(("grupo", gid))
            .flex()
            .items_center()
            .gap_2p5()
            .px_2()
            .py_1p5()
            .rounded_lg()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(color::SUPERFICIE)))
            .on_click(cx.listener(move |this, _, window, cx| this.editar_grupo(gid, window, cx)))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(icono_grupo(&nombres, 28.))
                    .when_some(resumen.punto, |d, (hex, latido)| {
                        d.child(
                            div()
                                .absolute()
                                .bottom(px(-3.))
                                .right(px(-3.))
                                .p(px(2.5))
                                .rounded_full()
                                .bg(rgb(color::LATERAL))
                                .child(indicador(hex, latido, ("punto-grupo", gid))),
                        )
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(g.nombre()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .truncate()
                            .text_color(rgb(resumen.color))
                            .child(resumen.texto),
                    ),
            )
            .when(puede_arrancar, |d| {
                d.child(
                    boton_icono(("arrancar-grupo", gid), "▶", Tono::Fantasma).on_click(
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.arrancar_grupo(gid, cx);
                        }),
                    ),
                )
            })
            .when(puede_detener, |d| {
                d.child(
                    boton_icono(("detener-grupo", gid), "■", Tono::Peligro).on_click(cx.listener(
                        move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.detener_grupo(gid, cx);
                        },
                    )),
                )
            })
            .into_any_element()
    }

    /// El título de la lista, cuántos proyectos hay y ejecutar o detener todos.
    fn cabecera_proyectos(&self, cx: &mut Context<Self>) -> Div {
        let hay_ejecutables = self
            .proyectos
            .iter()
            .any(|p| !p.corriendo() && p.comando_activo().is_some());
        let hay_activos = self
            .proyectos
            .iter()
            .any(|p| p.corriendo() || p.esperando());
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_4()
            .pt_2()
            .pb_2()
            .child(titulo_lateral(t("PROYECTOS", "PROJECTS")))
            .child(contador_lateral(self.proyectos.len()))
            .child(div().flex_1())
            .when(hay_ejecutables && self.proyectos.len() > 1, |d| {
                d.child(
                    accion_lateral("ejecutar-todos", t("▶ todos", "▶ all"), color::VERDE)
                        .on_click(cx.listener(|this, _, _, cx| this.ejecutar_todos(cx))),
                )
            })
            .when(hay_activos, |d| {
                d.child(
                    accion_lateral("detener-todos", t("■ todos", "■ all"), color::ROJO)
                        .on_click(cx.listener(|this, _, _, cx| this.detener_todos(cx))),
                )
            })
    }

    /// Los proyectos, o un aviso si no hay ninguno.
    fn lista_proyectos(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("lista-proyectos")
            .flex_1()
            .overflow_y_scroll()
            .px_2()
            .pb_2()
            .flex()
            .flex_col()
            .gap_1()
            .children(
                self.proyectos
                    .iter()
                    .enumerate()
                    .map(|(i, p)| self.elemento_lista(i, p, cx)),
            )
            .when(self.proyectos.is_empty(), |d| {
                d.child(
                    div()
                        .px_2()
                        .py_3()
                        .text_xs()
                        .text_color(rgb(color::TENUE))
                        .child(t("Todavía no hay proyectos.", "No projects yet.")),
                )
            })
    }

    /// El pie: agregar carpeta, notificaciones, idioma y los atajos principales.
    fn pie_lateral(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_t_1()
            .border_color(rgb(color::BORDE_SUAVE))
            .child(
                div()
                    .id("agregar")
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .h(px(30.))
                    .rounded_lg()
                    .border_1()
                    .border_dashed()
                    .border_color(rgb(color::BORDE))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(color::SECUNDARIO))
                    .cursor_pointer()
                    .hover(|s| {
                        s.border_color(alfa(color::ACENTO, 0.6))
                            .bg(alfa(color::ACENTO, 0.08))
                            .text_color(rgb(color::TEXTO))
                    })
                    .child(t("+  Agregar carpeta", "+  Add folder"))
                    .child(tecla("Ctrl O"))
                    .on_click(cx.listener(|this, _, _, cx| this.elegir_carpetas(cx))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("notificaciones")
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_1()
                            .text_size(px(11.))
                            .text_color(rgb(color::TENUE))
                            .cursor_pointer()
                            .hover(|s| s.text_color(rgb(color::SECUNDARIO)))
                            .child(crate::ui::interruptor(self.preferencias.notificaciones))
                            .child(t("Notificar si algo falla", "Notify on failure"))
                            .on_click(
                                cx.listener(|this, _, _, cx| this.alternar_notificaciones(cx)),
                            ),
                    )
                    .child(self.boton_idioma(cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .text_size(px(10.))
                    .text_color(rgb(color::TENUE))
                    .child(tecla("F5"))
                    .child(t("ejecutar", "run"))
                    .child(div().w_2())
                    .child(tecla("F1"))
                    .child(t("atajos", "shortcuts")),
            )
    }

    /// La versión nueva y el paso en que va su instalación, sobre el pie de la barra.
    fn tarjeta_actualizacion(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let a = self.actualizacion.as_ref()?;
        let version = a.release.version.clone();
        if a.estado == EstadoActualizacion::Disponible
            && self.actualizacion_oculta.as_deref() == Some(version.as_str())
        {
            return None;
        }
        let (icono, hex, titulo, detalle) = self.textos_actualizacion(a);
        let acciones = self.acciones_actualizacion(a, cx);
        let se_puede_ocultar = matches!(
            a.estado,
            EstadoActualizacion::Disponible | EstadoActualizacion::Error(_)
        );
        Some(
            div()
                .mx_3()
                .mb_3()
                .p_2p5()
                .flex()
                .flex_col()
                .gap_2()
                .rounded_lg()
                .border_1()
                .border_color(alfa(hex, 0.35))
                .bg(alfa(hex, 0.08))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap_2()
                        .child(
                            div()
                                .size(px(20.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .bg(alfa(hex, 0.18))
                                .text_color(rgb(hex))
                                .text_size(px(11.))
                                .font_weight(FontWeight::BOLD)
                                .font_family(self.fuente_mono.clone())
                                .child(icono),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(titulo),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(rgb(color::TENUE))
                                        .child(detalle),
                                ),
                        )
                        .when(se_puede_ocultar, |d| {
                            d.child(
                                div()
                                    .id("ocultar-actualizacion")
                                    .flex_none()
                                    .px_1()
                                    .text_color(rgb(color::TENUE))
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(rgb(color::TEXTO)))
                                    .child("×")
                                    .on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.ocultar_actualizacion(cx)
                                        }),
                                    ),
                            )
                        }),
                )
                .child(acciones.flex().items_center().gap_1())
                .into_any_element(),
        )
    }

    /// Icono, color, título y detalle de la tarjeta según el paso en que va.
    fn textos_actualizacion(&self, a: &Actualizacion) -> (&'static str, u32, String, String) {
        let version = &a.release.version;
        let en_marcha = self.en_marcha();
        match &a.estado {
            EstadoActualizacion::Disponible => (
                "↑",
                color::ACENTO,
                tr!("Executor {version} disponible", "Executor {version} is out"),
                tr!("Tienes la {}", "You have {}", crate::actualizacion::VERSION),
            ),
            EstadoActualizacion::Descargando => (
                "↓",
                color::ACENTO,
                tr!("Descargando {version}…", "Downloading {version}…"),
                if cfg!(windows) {
                    t("Después se instala sola", "Then it installs itself")
                } else {
                    t(
                        "Después se instala en una terminal",
                        "Then it installs in a terminal",
                    )
                }
                .into(),
            ),
            // En Windows se instala sola en un momento: no hay terminal.
            EstadoActualizacion::Instalando(_) if cfg!(windows) => (
                "↓",
                color::ACENTO,
                tr!("Instalando {version}…", "Installing {version}…"),
                t("Solo un momento", "Just a moment").into(),
            ),
            EstadoActualizacion::Instalando(_) => (
                ">_",
                color::AMARILLO,
                t("Termina en la terminal", "Finish in the terminal").into(),
                t(
                    "Escribe tu contraseña y confirma la instalación",
                    "Type your password and confirm the install",
                )
                .into(),
            ),
            EstadoActualizacion::Instalada => (
                "✓",
                color::VERDE,
                tr!("{version} instalada", "{version} installed"),
                if en_marcha > 0 {
                    tr!(
                        "Reiniciar detiene {}",
                        "Restarting stops {}",
                        formato::plural(
                            en_marcha,
                            t("proyecto en marcha", "running project"),
                            t("proyectos en marcha", "running projects")
                        )
                    )
                } else {
                    t("Reinicia para usarla", "Restart to use it").into()
                },
            ),
            EstadoActualizacion::Error(e) => (
                "!",
                color::ROJO,
                t("No se pudo actualizar", "Couldn't update").into(),
                e.clone(),
            ),
        }
    }

    /// Los botones de la tarjeta: actualizar, abrir la terminal, reiniciar…
    fn acciones_actualizacion(&self, a: &Actualizacion, cx: &mut Context<Self>) -> Div {
        let pagina = a.release.pagina.clone();
        let novedades = boton(
            "novedades",
            t("Novedades ↗", "What's new ↗"),
            Tono::Fantasma,
        )
        .on_click(move |_, _, cx| cx.open_url(&pagina));
        match &a.estado {
            EstadoActualizacion::Disponible => div()
                .child(
                    boton("actualizar", t("Actualizar", "Update"), Tono::Primario)
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| this.actualizar(cx))),
                )
                .child(novedades),
            EstadoActualizacion::Descargando => div().child(novedades),
            EstadoActualizacion::Instalando(_) if cfg!(windows) => div().child(novedades),
            EstadoActualizacion::Instalando(_) => div()
                .child(
                    boton(
                        "otra-terminal",
                        t("Abrir la terminal", "Open the terminal"),
                        Tono::Neutro,
                    )
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| this.actualizar(cx))),
                )
                .child(
                    boton(
                        "cancelar-actualizacion",
                        t("Cancelar", "Cancel"),
                        Tono::Fantasma,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.cancelar_actualizacion(cx))),
                ),
            EstadoActualizacion::Instalada => div().child(
                boton(
                    "reiniciar-app",
                    if self.confirmar_reinicio {
                        t("Pulsa otra vez para reiniciar", "Press again to restart")
                    } else {
                        t("Reiniciar Executor", "Restart Executor")
                    },
                    if self.confirmar_reinicio {
                        Tono::Peligro
                    } else {
                        Tono::Primario
                    },
                )
                .flex_1()
                .on_click(cx.listener(|this, _, _, cx| this.reiniciar_app(cx))),
            ),
            EstadoActualizacion::Error(_) => div()
                .child(
                    boton("reintentar", t("Reintentar", "Try again"), Tono::Neutro)
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| this.actualizar(cx))),
                )
                .child(novedades),
        }
    }

    /// Botón con el código del idioma actual; un clic cambia al otro.
    fn boton_idioma(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let actual = idioma::actual();
        div()
            .id("idioma")
            .flex_none()
            .px_1p5()
            .py_0p5()
            .rounded_md()
            .border_1()
            .border_color(rgb(color::BORDE))
            .text_size(px(10.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(color::TENUE))
            .cursor_pointer()
            .hover(|s| {
                s.text_color(rgb(color::TEXTO))
                    .border_color(rgb(color::BORDE_FUERTE))
            })
            .child(actual.codigo())
            .on_click(
                cx.listener(move |this, _, _, cx| this.elegir_idioma(Some(actual.otro()), cx)),
            )
    }

    fn elemento_lista(&self, posicion: usize, p: &Proyecto, cx: &mut Context<Self>) -> AnyElement {
        let id = p.id;
        let seleccionado = self.seleccionado == Some(id);
        let corriendo = p.corriendo();
        let activo = corriendo || p.esperando();
        let puede_ejecutar = p.comando_activo().is_some();
        let nombre = p.nombre();
        let subtitulo = subtitulo_proyecto(p);
        let (errores, avisos) = p.sin_leer;
        div()
            .id(("proyecto", id))
            .group("proyecto")
            .flex()
            .items_center()
            .gap_2p5()
            .px_2()
            .py_1p5()
            .rounded_lg()
            .border_1()
            .cursor_pointer()
            .when(seleccionado, |d| {
                d.bg(alfa(color::ACENTO, 0.10))
                    .border_color(alfa(color::ACENTO, 0.30))
            })
            .when(!seleccionado, |d| {
                d.border_color(alfa(color::BLANCO, 0.))
                    .hover(|s| s.bg(rgb(color::SUPERFICIE)))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.seleccionar(id, cx)))
            .on_drag(
                Arrastre {
                    id,
                    nombre: nombre.clone(),
                },
                |a: &Arrastre, _, _, cx| cx.new(|_| a.clone()),
            )
            .drag_over::<Arrastre>(|s, _, _, _| {
                s.border_color(alfa(color::ACENTO, 0.8))
                    .bg(alfa(color::ACENTO, 0.16))
            })
            .on_drop(
                cx.listener(move |this, a: &Arrastre, _, cx| this.mover_proyecto(a.id, id, cx)),
            )
            .child(avatar_con_estado(p))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(nombre.clone()),
                            )
                            .when_some(TECLAS_IR_A.get(posicion), |d, teclas| {
                                d.child(
                                    div()
                                        .flex_none()
                                        .invisible()
                                        .group_hover("proyecto", |s| s.visible())
                                        .text_size(px(9.5))
                                        .text_color(rgb(color::TENUE))
                                        .child(*teclas),
                                )
                            }),
                    )
                    .child(subtitulo.text_size(px(11.)).truncate()),
            )
            .when(errores > 0, |d| d.child(insignia(errores, color::ROJO)))
            .when(errores == 0 && avisos > 0, |d| {
                d.child(insignia(avisos, color::AMARILLO))
            })
            .when(activo || puede_ejecutar, |d| {
                d.child(
                    boton_icono(
                        ("accion", id),
                        if activo { "■" } else { "▶" },
                        if activo {
                            Tono::Peligro
                        } else {
                            Tono::Fantasma
                        },
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if activo {
                            this.detener(id, cx);
                        } else {
                            this.ejecutar(id, cx);
                        }
                    })),
                )
            })
            .into_any_element()
    }
}

fn titulo_lateral(texto: &'static str) -> Div {
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(color::TENUE))
        .child(texto)
}

fn contador_lateral(n: usize) -> Div {
    div()
        .px_1p5()
        .rounded_full()
        .bg(rgb(color::ELEVADO))
        .text_size(px(10.))
        .text_color(rgb(color::SECUNDARIO))
        .child(n.to_string())
}

/// Lo que se dice de un grupo bajo su nombre, y el punto de su icono.
struct ResumenGrupo {
    texto: String,
    color: u32,
    /// Color del punto y, si late, cada cuánto. Sin nada en marcha, no hay punto.
    punto: Option<(u32, Option<u64>)>,
}

/// En qué va el grupo: arrancando (y por cuál), si alguno falló, cuántos
/// están en marcha o, si ninguno, el orden de arranque.
fn resumen_grupo(g: &Grupo, miembros: &[&Proyecto]) -> ResumenGrupo {
    let total = miembros.len();
    if let Some(a) = &g.arranque {
        let actual = g
            .miembros
            .get(a.paso)
            .and_then(|id| miembros.iter().find(|p| p.id == *id))
            .map(|p| p.nombre())
            .unwrap_or_default();
        return ResumenGrupo {
            texto: tr!(
                "Arrancando {}/{total} · {actual}",
                "Starting {}/{total} · {actual}",
                (a.paso + 1).min(total)
            ),
            color: color::ACENTO_SUAVE,
            punto: Some((color::ACENTO, Some(900))),
        };
    }
    if total == 0 {
        return ResumenGrupo {
            texto: t("Sin proyectos", "No projects").into(),
            color: color::TENUE,
            punto: None,
        };
    }
    let fallo = miembros.iter().find(|p| match p.estado {
        Estado::Error(_) | Estado::Termino(Fin::Senal(_)) => true,
        Estado::Termino(Fin::Codigo(c)) => c != 0,
        _ => false,
    });
    let en_marcha = miembros.iter().filter(|p| p.corriendo()).count();
    match (fallo, en_marcha) {
        (Some(p), _) => ResumenGrupo {
            texto: tr!("{} falló", "{} failed", p.nombre()),
            color: color::ROJO,
            punto: Some((color::ROJO, None)),
        },
        (None, 0) => ResumenGrupo {
            texto: miembros
                .iter()
                .map(|p| p.nombre().to_string())
                .collect::<Vec<_>>()
                .join(" → "),
            color: color::TENUE,
            punto: None,
        },
        (None, n) if n == total => ResumenGrupo {
            texto: t("Todo en marcha", "All running").into(),
            color: color::VERDE,
            punto: Some((color::VERDE, Some(1800))),
        },
        (None, n) => ResumenGrupo {
            texto: tr!("{n} de {total} en marcha", "{n} of {total} running"),
            color: color::SECUNDARIO,
            punto: Some((color::VERDE, Some(1800))),
        },
    }
}

fn accion_lateral(id: &'static str, texto: &'static str, hex: u32) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_1p5()
        .py_0p5()
        .rounded_md()
        .text_size(px(10.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(alfa(hex, 0.85))
        .cursor_pointer()
        .hover(move |s| s.bg(alfa(hex, 0.14)).text_color(rgb(hex)))
        .child(texto)
}

/// Bajo el nombre: la dirección o el tiempo en marcha, la espera del reinicio
/// o lo que se detectó.
fn subtitulo_proyecto(p: &Proyecto) -> Div {
    if p.iniciando() {
        let texto = match p.inicio {
            Some(inicio) => tr!(
                "Iniciando · {}",
                "Starting · {}",
                formato::duracion(inicio.elapsed())
            ),
            None => p.estado.texto(),
        };
        div().text_color(rgb(color::ACENTO_SUAVE)).child(texto)
    } else if p.corriendo() {
        let texto = match (p.direccion(), p.inicio) {
            (Some(url), _) => sin_esquema(&url).trim_end_matches('/').to_string(),
            (None, Some(inicio)) => {
                tr!(
                    "En ejecución · {}",
                    "Running · {}",
                    formato::duracion(inicio.elapsed())
                )
            }
            (None, None) => t("En ejecución", "Running").to_string(),
        };
        div().text_color(rgb(color::VERDE)).child(texto)
    } else if p.esperando() {
        div()
            .text_color(rgb(color::AMARILLO))
            .child(p.estado.texto())
    } else {
        let resumen = match &p.rama {
            Some(rama) => format!("{rama} · {}", p.deteccion.resumen()),
            None => p.deteccion.resumen(),
        };
        div().text_color(rgb(color::TENUE)).child(resumen)
    }
}

/// El avatar del proyecto con su estado en la esquina.
fn avatar_con_estado(p: &Proyecto) -> Div {
    div()
        .relative()
        .flex_none()
        .child(avatar(&p.nombre(), 28.))
        .child(
            div()
                .absolute()
                .bottom(px(-3.))
                .right(px(-3.))
                .p(px(2.5))
                .rounded_full()
                .bg(rgb(color::LATERAL))
                .child(indicador_estado(&p.estado, ("punto-lista", p.id))),
        )
}
