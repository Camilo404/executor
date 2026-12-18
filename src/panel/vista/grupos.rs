//! La ventana de un grupo: su nombre, sus proyectos en el orden de arranque
//! (se reordenan arrastrando) y los que se le pueden agregar.

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Stateful,
    Styled, Window, div, prelude::*, px, rgb,
};

use super::{indicador_estado, lateral::Arrastre};
use crate::panel::{Panel, modelo::*};
use crate::{
    idioma::t,
    salida::listo::Senal,
    tr,
    ui::{Tono, alfa, avatar, boton, color, etiqueta_seccion, icono_grupo, sombra_tarjeta, tecla},
};

impl Panel {
    pub(super) fn ventana_grupo(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let editor = self.editor_grupo.as_ref()?;
        let g = self.grupo(editor.id)?;
        let miembros: Vec<&Proyecto> = g
            .miembros
            .iter()
            .filter_map(|id| self.proyecto(*id))
            .collect();
        let fuera: Vec<&Proyecto> = self
            .proyectos
            .iter()
            .filter(|p| !g.miembros.contains(&p.id))
            .collect();
        let nombres: Vec<SharedString> = miembros.iter().map(|p| p.nombre()).collect();

        let cabecera = div()
            .flex()
            .items_center()
            .gap_3()
            .child(icono_grupo(&nombres, 32.))
            .child(
                self.caja(&self.campo_grupo, window, cx)
                    .flex_1()
                    .h(px(32.))
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(tecla("Esc").text_color(rgb(color::TENUE)));

        let orden = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .child(etiqueta_seccion(t("ORDEN DE ARRANQUE", "START ORDER")))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(color::TENUE))
                            .child(t(
                                "cada uno espera a que el anterior esté listo",
                                "each one waits for the previous one to be ready",
                            )),
                    ),
            )
            .child(self.lista_miembros(g, &miembros, cx));

        let agregar = (!fuera.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(etiqueta_seccion(t("AGREGAR", "ADD")))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1p5()
                        .children(fuera.iter().map(|p| self.chip_agregar(g.id, p, cx))),
                )
        });

        Some(
            div()
                .id("fondo-grupo")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(alfa(color::NEGRO, 0.55))
                .on_click(cx.listener(|this, _, window, cx| this.cerrar_editor_grupo(window, cx)))
                .child(
                    div()
                        .id("grupo-tarjeta")
                        .w(px(480.))
                        .max_h(px(640.))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .p_5()
                        .rounded_xl()
                        .bg(rgb(color::SUPERFICIE))
                        .border_1()
                        .border_color(rgb(color::BORDE))
                        .shadow(sombra_tarjeta())
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(cabecera)
                        .child(orden)
                        .children(agregar)
                        .child(self.pie_grupo(g, editor.confirmar_borrar, cx)),
                )
                .into_any_element(),
        )
    }

    /// Los proyectos del grupo, numerados; o una pista si todavía no tiene.
    fn lista_miembros(&self, g: &Grupo, miembros: &[&Proyecto], cx: &mut Context<Self>) -> Div {
        let caja = div()
            .flex()
            .flex_col()
            .gap_0p5()
            .p_1()
            .rounded_lg()
            .bg(rgb(color::LOGS))
            .border_1()
            .border_color(rgb(color::BORDE_SUAVE));
        if miembros.is_empty() {
            return caja.child(
                div()
                    .px_2()
                    .py_3()
                    .text_xs()
                    .text_color(rgb(color::TENUE))
                    .child(t(
                        "Agrega abajo los proyectos que quieres arrancar juntos.",
                        "Add below the projects you want to start together.",
                    )),
            );
        }
        let paso = g.arranque.as_ref().map(|a| a.paso);
        caja.children(
            miembros
                .iter()
                .enumerate()
                .map(|(i, p)| self.fila_miembro(g.id, i, p, paso == Some(i), cx)),
        )
    }

    fn fila_miembro(
        &self,
        gid: usize,
        posicion: usize,
        p: &Proyecto,
        es_el_paso: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = p.id;
        let nombre = p.nombre();
        div()
            .id(("miembro", id))
            .group("miembro")
            .flex()
            .items_center()
            .gap_2p5()
            .h(px(36.))
            .px_2()
            .rounded_md()
            .border_1()
            .border_color(alfa(color::BLANCO, 0.))
            .cursor_grab()
            .hover(|s| s.bg(rgb(color::ELEVADO)))
            .when(es_el_paso, |d| d.bg(alfa(color::ACENTO, 0.10)))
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
                cx.listener(move |this, a: &Arrastre, _, cx| {
                    this.mover_en_grupo(gid, a.id, id, cx)
                }),
            )
            .child(
                div()
                    .w(px(14.))
                    .flex_none()
                    .text_xs()
                    .font_family(self.fuente_mono.clone())
                    .text_color(rgb(color::TENUE))
                    .child((posicion + 1).to_string()),
            )
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(avatar(&nombre, 22.))
                    .child(
                        div()
                            .absolute()
                            .bottom(px(-3.))
                            .right(px(-3.))
                            .p(px(2.))
                            .rounded_full()
                            .bg(rgb(color::LOGS))
                            .child(indicador_estado(&p.estado, ("punto-miembro", id))),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(nombre),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(11.))
                    .font_family(self.fuente_mono.clone())
                    .text_color(rgb(color::TENUE))
                    .child(senal_corta(&p.senal())),
            )
            .child(
                div()
                    .id(("quitar-miembro", id))
                    .flex_none()
                    .px_1()
                    .invisible()
                    .group_hover("miembro", |s| s.visible())
                    .text_color(rgb(color::TENUE))
                    .cursor_pointer()
                    .hover(|s| s.text_color(rgb(color::ROJO)))
                    .child("×")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.quitar_de_grupo(gid, id, cx)
                    })),
            )
    }

    /// Un proyecto que no está en el grupo: un clic lo agrega al final.
    fn chip_agregar(&self, gid: usize, p: &Proyecto, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = p.id;
        let nombre = p.nombre();
        div()
            .id(("agregar-miembro", id))
            .flex()
            .items_center()
            .gap_1p5()
            .h(px(26.))
            .pl_1()
            .pr_2()
            .rounded_md()
            .border_1()
            .border_dashed()
            .border_color(rgb(color::BORDE))
            .text_xs()
            .text_color(rgb(color::SECUNDARIO))
            .cursor_pointer()
            .hover(|s| {
                s.border_color(alfa(color::ACENTO, 0.6))
                    .bg(alfa(color::ACENTO, 0.08))
                    .text_color(rgb(color::TEXTO))
            })
            .child(avatar(&nombre, 18.))
            .child(nombre)
            .child(div().text_color(rgb(color::ACENTO)).child("+"))
            .on_click(cx.listener(move |this, _, _, cx| this.agregar_a_grupo(gid, id, cx)))
    }

    /// Eliminar (con confirmación), arrancar o detener, y cerrar.
    fn pie_grupo(&self, g: &Grupo, confirmar: bool, cx: &mut Context<Self>) -> Div {
        let gid = g.id;
        let en_marcha = g.arranque.is_some()
            || g.miembros
                .iter()
                .filter_map(|id| self.proyecto(*id))
                .any(|p| p.corriendo() || p.esperando());
        let accion = (!g.miembros.is_empty()).then(|| {
            if en_marcha {
                boton(
                    "detener-este-grupo",
                    t("■  Detener", "■  Stop"),
                    Tono::Peligro,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.detener_grupo(gid, cx)))
            } else {
                boton(
                    "arrancar-este-grupo",
                    t("▶  Arrancar", "▶  Start"),
                    Tono::Neutro,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.arrancar_grupo(gid, cx);
                    this.cerrar_editor_grupo(window, cx);
                }))
            }
        });
        div()
            .flex()
            .items_center()
            .gap_2()
            .pt_3()
            .border_t_1()
            .border_color(rgb(color::BORDE_SUAVE))
            .child(
                boton(
                    "borrar-grupo",
                    if confirmar {
                        t("¿Eliminar? Clic otra vez", "Delete? Click again")
                    } else {
                        t("Eliminar grupo", "Delete group")
                    },
                    if confirmar {
                        Tono::Peligro
                    } else {
                        Tono::Fantasma
                    },
                )
                .on_click(cx.listener(|this, _, window, cx| this.borrar_grupo(window, cx))),
            )
            .child(div().flex_1())
            .children(accion)
            .child(
                boton("cerrar-grupo", t("Cerrar", "Done"), Tono::Primario)
                    .child(tecla("Enter"))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.cerrar_editor_grupo(window, cx)),
                    ),
            )
    }
}

/// La señal de listo en pocas letras, para la lista del grupo.
fn senal_corta(senal: &Senal) -> String {
    match senal {
        Senal::Auto => t("listo: auto", "ready: auto").into(),
        Senal::Puerto(n) => tr!("listo: :{n}", "ready: :{n}"),
        Senal::Texto(texto) => {
            let corto = recortar(texto, 18);
            tr!("listo: «{corto}»", "ready: “{corto}”")
        }
        Senal::Http(url) => {
            let corto = recortar(crate::formato::sin_esquema(url), 18);
            tr!("listo: {corto}", "ready: {corto}")
        }
    }
}
