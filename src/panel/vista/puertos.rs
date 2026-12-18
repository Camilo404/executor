//! La ventana sobrepuesta «Puertos en uso» (ver [`crate::panel::puertos`]).

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px, rgb,
};

use crate::idioma::t;
use crate::panel::Panel;
use crate::sistema::Escucha;
use crate::tr;
use crate::ui::{Tono, alfa, boton, chip_de, color, sombra_tarjeta, tecla};

impl Panel {
    pub(super) fn mapa_puertos(&self, cx: &mut Context<Self>) -> AnyElement {
        let filas = self.puertos.as_ref().and_then(|m| m.filas.as_ref());
        let titulo = match filas {
            Some(f) => tr!("Puertos en uso · {}", "Ports in use · {}", f.len()),
            None => t("Puertos en uso", "Ports in use").to_string(),
        };
        let cuerpo = match filas {
            None => vec![nota(t("Mirando…", "Looking…"))],
            Some(f) if f.is_empty() => vec![nota(t(
                "Nada escucha en ningún puerto.",
                "Nothing is listening on any port.",
            ))],
            Some(f) => f.iter().map(|e| self.fila_puerto(e, cx)).collect(),
        };
        div()
            .id("fondo-puertos")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .bg(alfa(color::NEGRO, 0.55))
            .on_click(cx.listener(|this, _, _, cx| this.cerrar_puertos(cx)))
            .child(
                div()
                    .id("puertos-tarjeta")
                    .w_full()
                    .max_w(px(760.))
                    .max_h(px(640.))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_5()
                    .rounded_xl()
                    .bg(rgb(color::SUPERFICIE))
                    .border_1()
                    .border_color(rgb(color::BORDE))
                    .shadow(sombra_tarjeta())
                    // Que un clic dentro no la cierre.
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
                                    .child(titulo),
                            )
                            .child(tecla("Esc")),
                    )
                    .child(div().text_xs().text_color(rgb(color::TENUE)).child(t(
                        "«En la red» quiere decir que otros equipos pueden conectarse; «local», que solo esta máquina.",
                        "“Network” means other machines can connect; “local”, only this one.",
                    )))
                    .child(
                        div()
                            .id("puertos-lista")
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .overflow_y_scroll()
                            .children(cuerpo),
                    ),
            )
            .into_any_element()
    }

    fn fila_puerto(&self, escucha: &Escucha, cx: &mut Context<Self>) -> AnyElement {
        let puerto = escucha.puerto;
        let (proyecto, bloqueados) = self.puerto_en_executor(escucha);
        let propio = escucha
            .dueno
            .as_ref()
            .is_some_and(|d| d.pid == std::process::id() as i32);
        let quien = match (&escucha.dueno, propio) {
            (_, true) => div().text_color(rgb(color::TENUE)).child(t(
                "Executor (órdenes de la terminal)",
                "Executor (terminal commands)",
            )),
            (Some(d), false) => div().flex().gap_1p5().child(d.nombre.clone()).child(
                div()
                    .text_color(rgb(color::TENUE))
                    .child(format!("pid {}", d.pid)),
            ),
            (None, false) => div().text_color(rgb(color::TENUE)).child(t(
                "de otro usuario o del sistema",
                "another user's or the system's",
            )),
        };
        let red = if escucha.local {
            chip_de(t("local", "local"), color::BORDE_FUERTE, color::TENUE)
        } else {
            chip_de(t("en la red", "network"), color::AMARILLO, color::AMARILLO)
        };
        let confirmando = escucha
            .dueno
            .as_ref()
            .is_some_and(|d| self.puertos.as_ref().and_then(|m| m.confirmar) == Some(d.pid));
        let cerrar = escucha.dueno.as_ref().filter(|_| !propio).map(|d| {
            let (texto, tono) = match (proyecto, confirmando) {
                (Some(_), _) => (t("Detener", "Stop").to_string(), Tono::Neutro),
                (None, true) => (tr!("¿Cerrar {}?", "Close {}?", d.nombre), Tono::Peligro),
                (None, false) => (t("Cerrar", "Close").to_string(), Tono::Neutro),
            };
            let escucha = escucha.clone();
            boton(("cerrar-puerto", puerto as usize), texto, tono)
                .h(px(24.))
                .min_w(px(ANCHO_CERRAR))
                .on_click(cx.listener(move |this, _, _, cx| this.cerrar_puerto(&escucha, cx)))
        });
        let abrir = boton(
            ("abrir-puerto", puerto as usize),
            t("Abrir", "Open"),
            Tono::Fantasma,
        )
        .h(px(24.))
        .on_click(move |_, _, cx| cx.open_url(&format!("http://localhost:{puerto}")));
        div()
            .id(("puerto", puerto as usize))
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_1p5()
            .rounded_lg()
            .text_xs()
            .hover(|s| s.bg(rgb(color::HOVER)))
            .child(
                div()
                    .w(px(56.))
                    .flex_none()
                    .font_family(self.fuente_mono.clone())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(color::TEXTO))
                    .child(puerto.to_string()),
            )
            .child(div().w(px(76.)).flex_none().child(red))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .overflow_hidden()
                    .child(quien)
                    .children(
                        proyecto.map(|p| chip_de(p.nombre(), color::ACENTO, color::ACENTO_SUAVE)),
                    )
                    .children(bloqueados.into_iter().map(|p| {
                        chip_de(
                            tr!("bloquea «{}»", "blocks “{}”", p.nombre()),
                            color::ROJO,
                            color::ROJO,
                        )
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap_1p5()
                    .child(abrir)
                    // Sin botón para cerrar, un hueco del mismo ancho: «Abrir» queda en columna.
                    .child(match cerrar {
                        Some(b) => b.into_any_element(),
                        None => div().w(px(ANCHO_CERRAR)).into_any_element(),
                    }),
            )
            .into_any_element()
    }
}

/// Ancho mínimo del botón para cerrar o detener (y del hueco cuando no lo hay).
const ANCHO_CERRAR: f32 = 76.;

fn nota(texto: &'static str) -> AnyElement {
    div()
        .py_6()
        .flex()
        .justify_center()
        .text_sm()
        .text_color(rgb(color::TENUE))
        .child(texto)
        .into_any_element()
}
