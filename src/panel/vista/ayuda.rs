//! La ventana sobrepuesta con los atajos de teclado.

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px, rgb,
};

use crate::panel::{Panel, acciones::ATAJOS};
use crate::ui::{alfa, color, etiqueta_seccion, sombra_tarjeta, tecla};

impl Panel {
    /// Ventana sobrepuesta con los atajos de teclado.
    pub(super) fn ayuda(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("fondo-ayuda")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(alfa(color::NEGRO, 0.55))
            .on_click(cx.listener(|this, _, _, cx| {
                this.atajos = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("ayuda-tarjeta")
                    .w(px(640.))
                    .max_h(px(720.))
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
                    // Que un clic dentro no cierre la ayuda.
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Atajos de teclado"),
                            )
                            .child(tecla("Esc")),
                    )
                    .child(div().flex().flex_wrap().gap_x_8().gap_y_4().children(
                        ATAJOS.iter().map(|(grupo, atajos)| {
                            div()
                                .w(px(280.))
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .child(etiqueta_seccion(match *grupo {
                                    "Procesos" => "PROCESOS",
                                    "Proyectos" => "PROYECTOS",
                                    "Registro" => "REGISTRO",
                                    _ => "GENERAL",
                                }))
                                .children(atajos.iter().map(|(teclas, que)| {
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_3()
                                        .text_xs()
                                        .child(div().text_color(rgb(color::SECUNDARIO)).child(*que))
                                        .child(tecla(*teclas))
                                }))
                        }),
                    )),
            )
            .into_any_element()
    }
}
