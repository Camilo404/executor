//! Cómo se dibuja el panel. Cada archivo dibuja una zona:
//! - `lateral`: la barra con la lista de proyectos.
//! - `proyecto`: el encabezado del proyecto elegido, métricas y herramientas.
//! - `comandos` y `ajustes`: la lista de comandos y el panel de ajustes.
//! - `registro`: la salida del proceso.
//! - `ayuda`: la ventana con los atajos.

mod ajustes;
mod ayuda;
mod comandos;
mod lateral;
mod proyecto;
mod registro;

use gpui::{
    AnyElement, Context, Entity, ExternalPaths, FontWeight, IntoElement, MouseButton,
    ParentElement, Render, Styled, Window, div, linear_color_stop, linear_gradient, prelude::*, px,
    rgb,
};

use super::{Panel, acciones::CONTEXTO, modelo::*};
use crate::ui::{
    Tono, alfa, boton, caja_campo, campo::Campo, chip_de, color, indicador, logo, tecla,
};

fn indicador_estado(estado: &Estado, id: impl Into<gpui::ElementId>) -> AnyElement {
    indicador(estado.color(), estado.latido(), id)
}

impl Panel {
    pub(super) fn aviso(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let aviso = self.aviso.as_ref()?;
        let hex = aviso.tipo.color();
        let icono = match aviso.tipo {
            TipoAviso::Info => "i",
            TipoAviso::Exito => "✓",
            TipoAviso::Alerta => "!",
        };
        Some(
            div()
                .id("aviso")
                .flex()
                .items_center()
                .gap_2()
                .px_4()
                .py_2p5()
                .rounded_lg()
                .bg(alfa(hex, 0.08))
                .border_1()
                .border_color(alfa(hex, 0.25))
                .text_color(rgb(hex))
                .cursor_pointer()
                .hover(|s| s.bg(alfa(hex, 0.12)))
                .child(
                    div()
                        .size(px(18.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(alfa(hex, 0.18))
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .child(icono),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .child(aviso.texto.clone()),
                )
                .child(div().text_color(alfa(hex, 0.7)).child("×"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.aviso = None;
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    fn contenido(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let aviso = self.aviso(cx);
        let Some(id) = self.actual().map(|p| p.id) else {
            return self.bienvenida(aviso, cx).into_any_element();
        };
        let encabezado = self.encabezado(id, window, cx);
        let registro = self.registro(id, window, cx);
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .child(encabezado)
            .children(aviso)
            .child(registro)
            .into_any_element()
    }

    fn bienvenida(
        &self,
        aviso: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .children(aviso)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .rounded_xl()
                    .border_1()
                    .border_dashed()
                    .border_color(rgb(color::BORDE))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(alfa(color::ACENTO, 0.06), 0.),
                        linear_color_stop(alfa(color::ACENTO, 0.), 1.),
                    ))
                    .child(logo(48., self.fuente_mono.clone()))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Agrega tu primer proyecto"),
                            )
                            .child(
                                div()
                                    .text_color(rgb(color::SECUNDARIO))
                                    .child("Detectamos cómo ejecutarlo y lo arrancas con un clic."),
                            ),
                    )
                    .child(
                        boton("agregar-bienvenida", "+  Agregar carpeta", Tono::Primario)
                            .h(px(32.))
                            .px_5()
                            .text_xs()
                            .child(tecla("Ctrl O"))
                            .on_click(cx.listener(|this, _, _, cx| this.elegir_carpetas(cx))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(color::TENUE))
                            .child("o arrástrala a esta ventana"),
                    )
                    .child(
                        div()
                            .mt_4()
                            .flex()
                            .flex_wrap()
                            .justify_center()
                            .gap_1p5()
                            .max_w(px(520.))
                            .children(
                                [
                                    "Node", "Deno", "Rust", "Go", "Python", ".NET", "Java", "PHP",
                                    "Ruby", "Elixir", "Dart", "Zig", "Swift", "Hugo", "Make",
                                    "just", "Docker",
                                ]
                                .into_iter()
                                .map(|t| chip_de(t, color::BORDE_FUERTE, color::TENUE)),
                            ),
                    ),
            )
    }

    /// Campo de texto dentro de su caja, con el borde resaltado si tiene el foco.
    pub(super) fn caja(
        &self,
        campo: &Entity<Campo>,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let enfocado = campo.read(cx).enfocado(window);
        caja_campo(enfocado).child(campo.clone())
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let contenido = self.contenido(window, cx);
        let ayuda = self.atajos.then(|| self.ayuda(cx));
        let raiz = div()
            .id("raiz")
            .key_context(CONTEXTO)
            .track_focus(&self.foco);
        Self::con_acciones(raiz, cx)
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.soltar_registro(cx)),
            )
            .relative()
            .size_full()
            .flex()
            .bg(rgb(color::FONDO))
            .text_color(rgb(color::TEXTO))
            .text_size(px(13.))
            .on_drop(cx.listener(|this, rutas: &ExternalPaths, _, cx| {
                this.agregar_carpetas(rutas.paths().to_vec(), cx)
            }))
            .drag_over::<ExternalPaths>(|estilo, _, _, _| estilo.bg(rgb(color::ARRASTRE)))
            .child(self.barra_lateral(cx))
            .child(contenido)
            .children(ayuda)
    }
}
