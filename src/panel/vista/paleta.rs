//! La paleta de comandos: un buscador flotante con proyectos y acciones.

use std::ops::Range;

use gpui::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, IntoElement, MouseMoveEvent,
    ParentElement, Styled, StyledText, Window, div, prelude::*, px, rgb, uniform_list,
};

use super::indicador_estado;
use crate::panel::{Panel, modelo::Resultado};
use crate::ui::{alfa, avatar, color, sombra_tarjeta, tecla};
use crate::{idioma::t, tr};

/// Alto de cada fila y cuántas se ven sin desplazar.
const ALTO_FILA: f32 = 40.;
const FILAS_VISIBLES: usize = 9;

impl Panel {
    pub(super) fn paleta(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // Al día con el estado de los proyectos, y una sola vez por dibujo.
        self.refrescar_paleta(cx);
        let paleta = self.paleta.as_ref()?;
        let total = paleta.resultados.len();
        let consulta = self.campo_paleta.read(cx).texto().trim().to_string();
        let enfocado = self.campo_paleta.read(cx).enfocado(window);

        let lista = if total == 0 {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_1()
                .h(px(96.))
                .text_xs()
                .text_color(rgb(color::TENUE))
                .child(div().text_lg().text_color(rgb(color::BORDE)).child("∅"))
                .child(tr!(
                    "Nada coincide con «{consulta}»",
                    "Nothing matches “{consulta}”"
                ))
                .into_any_element()
        } else {
            uniform_list(
                "paleta-lista",
                total,
                cx.processor(|this, rango: Range<usize>, _, cx| this.filas_paleta(rango, cx)),
            )
            .track_scroll(&paleta.scroll)
            .h(px(ALTO_FILA * total.min(FILAS_VISIBLES) as f32 + 8.))
            .py_1()
            .into_any_element()
        };

        Some(
            div()
                .id("fondo-paleta")
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(84.))
                .bg(alfa(color::NEGRO, 0.5))
                .on_click(cx.listener(|this, _, window, cx| this.cerrar_paleta(window, cx)))
                .child(
                    div()
                        .id("paleta")
                        .w(px(620.))
                        .flex()
                        .flex_col()
                        .rounded_xl()
                        .overflow_hidden()
                        .bg(rgb(color::SUPERFICIE))
                        .border_1()
                        .border_color(rgb(color::BORDE))
                        .shadow(sombra_tarjeta())
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .h(px(50.))
                                .px_4()
                                .border_b_1()
                                .border_color(if enfocado {
                                    alfa(color::ACENTO, 0.35)
                                } else {
                                    rgb(color::BORDE_SUAVE)
                                })
                                .text_size(px(14.))
                                .child(
                                    div()
                                        .text_size(px(16.))
                                        .text_color(rgb(color::ACENTO_SUAVE))
                                        .child("⌕"),
                                )
                                .child(div().flex_1().min_w_0().child(self.campo_paleta.clone()))
                                .child(tecla("Esc").text_color(rgb(color::TENUE))),
                        )
                        .child(lista)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_4()
                                .h(px(30.))
                                .px_4()
                                .border_t_1()
                                .border_color(rgb(color::BORDE_SUAVE))
                                .bg(alfa(color::NEGRO, 0.18))
                                .text_size(px(10.5))
                                .text_color(rgb(color::TENUE))
                                .child(pista("↑ ↓", t("moverse", "move")))
                                .child(pista("Enter", t("elegir", "choose")))
                                .child(pista("Esc", t("cerrar", "close")))
                                .child(div().flex_1())
                                .child(crate::formato::plural(
                                    total,
                                    t("resultado", "result"),
                                    t("resultados", "results"),
                                )),
                        ),
                )
                .into_any_element(),
        )
    }

    fn filas_paleta(&mut self, rango: Range<usize>, cx: &mut Context<Self>) -> Vec<Div> {
        let Some(paleta) = &self.paleta else {
            return Vec::new();
        };
        let elegido = paleta.elegido;
        paleta
            .resultados
            .iter()
            .enumerate()
            .skip(rango.start)
            .take(rango.len())
            .map(|(i, r)| {
                fila_paleta(i, r, i == elegido)
                    .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                        this.elegir_en_paleta(i, cx)
                    }))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.ejecutar_paleta(i, window, cx)
                        }),
                    )
            })
            .collect()
    }
}

fn pista(teclas: &'static str, que: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .child(tecla(teclas))
        .child(que)
}

fn fila_paleta(i: usize, r: &Resultado, elegido: bool) -> Div {
    let e = &r.entrada;
    let icono = match &e.proyecto {
        Some((nombre, estado)) => div()
            .relative()
            .flex_none()
            .child(avatar(nombre, 24.))
            .child(
                div()
                    .absolute()
                    .bottom(px(-3.))
                    .right(px(-3.))
                    .p(px(2.))
                    .rounded_full()
                    .bg(rgb(color::SUPERFICIE))
                    .child(indicador_estado(estado, ("punto-paleta", i))),
            ),
        None => div()
            .size(px(24.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(7.))
            .bg(rgb(color::ELEVADO))
            .border_1()
            .border_color(rgb(color::BORDE_SUAVE))
            .text_size(px(11.))
            .text_color(rgb(if elegido {
                color::ACENTO_SUAVE
            } else {
                color::SECUNDARIO
            }))
            .child(e.icono),
    };
    let realce = HighlightStyle {
        color: Some(rgb(color::ACENTO_SUAVE).into()),
        font_weight: Some(FontWeight::BOLD),
        ..Default::default()
    };
    let titulo = StyledText::new(e.titulo.clone())
        .with_highlights(r.rangos.iter().map(|rango| (rango.clone(), realce)));
    let fila = div()
        .flex_1()
        .h(px(ALTO_FILA - 2.))
        .flex()
        .items_center()
        .gap_3()
        .px_2p5()
        .rounded_lg()
        .cursor_pointer()
        .when(elegido, |d| {
            d.bg(alfa(color::ACENTO, 0.13))
                .border_1()
                .border_color(alfa(color::ACENTO, 0.28))
        })
        .when(!elegido, |d| {
            d.border_1().border_color(alfa(color::BLANCO, 0.))
        })
        .child(icono)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_baseline()
                .gap_2()
                .child(
                    div()
                        .flex_none()
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(color::TEXTO))
                        .child(titulo),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(rgb(color::TENUE))
                        .child(e.detalle.clone()),
                ),
        )
        .children(
            e.teclas
                .map(|t| tecla(t).text_color(rgb(color::SECUNDARIO))),
        );
    div()
        .w_full()
        .h(px(ALTO_FILA))
        .flex()
        .items_center()
        .px_1p5()
        .child(fila)
}
