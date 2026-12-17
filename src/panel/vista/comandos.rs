//! La lista de comandos del proyecto y el formulario para escribir uno propio.

use gpui::{
    AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::*, px, rgb,
};

use crate::panel::{Panel, modelo::*};
use crate::ui::{Tono, alfa, boton, color, etiqueta_seccion, tecla};
use crate::{idioma::t, tr};

impl Panel {
    /// Bajo la línea del comando: el formulario para escribir uno propio (si
    /// está abierto), el aviso de que falta instalar o, si no se detectó nada,
    /// la banda para escribirlo. Elegir entre los comandos se hace en el
    /// selector de la línea (ver `herramientas`). Sin nada que mostrar, `None`.
    pub(super) fn comandos(
        &self,
        p: &Proyecto,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = p.id;
        let formulario = self
            .formulario
            .as_ref()
            .filter(|f| f.proyecto == id)
            .map(|f| self.formulario_comando(f.original.is_some(), f.error.clone(), window, cx));
        if p.comandos().next().is_none() && formulario.is_none() {
            return Some(self.banda_sin_comandos(id, cx).into_any_element());
        }
        let instalar = p.deteccion.necesita_instalar(&p.ruta).map(|instalar| {
            div().text_xs().text_color(rgb(color::AMARILLO)).child(tr!(
                "Falta node_modules: antes se ejecuta «{instalar}»",
                "node_modules is missing: “{instalar}” runs first"
            ))
        });
        if formulario.is_none() && instalar.is_none() {
            return None;
        }
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .children(formulario)
                .children(instalar)
                .into_any_element(),
        )
    }

    /// Cuando no se detectó nada: volver a detectar o escribir el comando.
    fn banda_sin_comandos(&self, id: usize, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_3()
            .py_2p5()
            .rounded_lg()
            .bg(alfa(color::AMARILLO, 0.08))
            .border_1()
            .border_color(alfa(color::AMARILLO, 0.25))
            .child(
                div()
                    .flex_1()
                    .text_xs()
                    .text_color(rgb(color::AMARILLO))
                    .child(t(
                        "No se reconoció cómo ejecutar esta carpeta. Escribe el comando a mano.",
                        "Couldn't tell how to run this folder. Type the command yourself.",
                    )),
            )
            .child(
                boton(
                    ("detectar", id),
                    t("↻  Volver a detectar", "↻  Detect again"),
                    Tono::Fantasma,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.volver_a_detectar(id, cx))),
            )
            .child(
                boton(
                    ("nuevo-comando", id),
                    t("+  Escribir comando", "+  Write a command"),
                    Tono::Neutro,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.abrir_formulario(id, None, window, cx)
                })),
            )
    }

    fn formulario_comando(
        &self,
        editando: bool,
        error: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_lg()
            .bg(alfa(color::ACENTO, 0.05))
            .border_1()
            .border_color(alfa(color::ACENTO, 0.25))
            .child(etiqueta_seccion(if editando {
                t("EDITAR COMANDO", "EDIT COMMAND")
            } else {
                t("NUEVO COMANDO", "NEW COMMAND")
            }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        self.caja(&self.campo_linea, window, cx)
                            .flex_1()
                            .min_w(px(280.))
                            .font_family(self.fuente_mono.clone())
                            .child(div().text_color(rgb(color::ACENTO)).child("$")),
                    )
                    .child(self.caja(&self.campo_etiqueta, window, cx).w(px(180.)))
                    .child(
                        boton("guardar-comando", t("Guardar", "Save"), Tono::Primario)
                            .child(tecla("Enter"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.guardar_formulario(window, cx)
                            })),
                    )
                    .child(
                        boton("cancelar-comando", t("Cancelar", "Cancel"), Tono::Fantasma)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cerrar_formulario(window, cx)
                            })),
                    ),
            )
            .child(match error {
                Some(e) => div().text_xs().text_color(rgb(color::ROJO)).child(e),
                None => div().text_xs().text_color(rgb(color::TENUE)).child(t(
                    "Se ejecuta en la carpeta del proyecto con tu shell, como en una terminal.",
                    "Runs in the project folder with your shell, just like in a terminal.",
                )),
            })
            .into_any_element()
    }
}
