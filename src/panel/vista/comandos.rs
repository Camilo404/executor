//! La lista de comandos del proyecto y el formulario para escribir uno propio.

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*,
    px, rgb,
};

use crate::panel::{Panel, modelo::*};
use crate::ui::{Tono, alfa, boton, color, etiqueta_seccion, tecla};
use crate::{idioma::t, tr};

impl Panel {
    pub(super) fn comandos(
        &self,
        p: &Proyecto,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = p.id;
        let activo = p.comando_activo().map(str::to_string);
        let fila = div().flex().flex_col().gap_2();
        let formulario = self
            .formulario
            .as_ref()
            .filter(|f| f.proyecto == id)
            .map(|f| self.formulario_comando(f.original.is_some(), f.error.clone(), window, cx));
        let hay_comandos = p.comandos().next().is_some();
        if !hay_comandos && formulario.is_none() {
            return fila
                .child(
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
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.volver_a_detectar(id, cx)
                                })),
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
                        ),
                )
                .into_any_element();
        }
        let selector = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(etiqueta_seccion(t("COMANDO", "COMMAND")))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_0p5()
                    .p_0p5()
                    .rounded_lg()
                    .bg(rgb(color::LOGS))
                    .border_1()
                    .border_color(rgb(color::BORDE_SUAVE))
                    .children(
                        p.comandos()
                            .enumerate()
                            .map(|(i, (etiqueta, linea, propio))| {
                                let elegido = activo.as_deref() == Some(linea);
                                let linea_elegir = linea.to_string();
                                let linea_editar = linea.to_string();
                                let linea_borrar = linea.to_string();
                                div()
                                    .id(("comando", i))
                                    .group("comando")
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .text_xs()
                                    .font_family(self.fuente_mono.clone())
                                    .cursor_pointer()
                                    .when(elegido, |d| {
                                        d.bg(rgb(color::ELEVADO))
                                            .text_color(rgb(color::TEXTO))
                                            .shadow(crate::ui::resplandor(
                                                color::NEGRO,
                                                0.4,
                                                3.,
                                                1.,
                                            ))
                                    })
                                    .when(!elegido, |d| {
                                        d.text_color(rgb(color::TENUE))
                                            .hover(|s| s.text_color(rgb(color::TEXTO)))
                                    })
                                    .when(propio, |d| {
                                        d.child(div().text_color(rgb(color::ACENTO_2)).child("✦"))
                                    })
                                    .child(etiqueta.to_string())
                                    .when(propio, |d| {
                                        d.child(
                                            div()
                                                .id(("editar-propio", i))
                                                .invisible()
                                                .group_hover("comando", |s| s.visible())
                                                .text_color(rgb(color::TENUE))
                                                .hover(|s| s.text_color(rgb(color::ACENTO)))
                                                .child("✎")
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        cx.stop_propagation();
                                                        this.abrir_formulario(
                                                            id,
                                                            Some(linea_editar.clone()),
                                                            window,
                                                            cx,
                                                        )
                                                    },
                                                )),
                                        )
                                        .child(
                                            div()
                                                .id(("borrar-propio", i))
                                                .invisible()
                                                .group_hover("comando", |s| s.visible())
                                                .text_color(rgb(color::TENUE))
                                                .hover(|s| s.text_color(rgb(color::ROJO)))
                                                .child("×")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.borrar_propio(id, &linea_borrar, cx)
                                                })),
                                        )
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.elegir_comando(id, linea_elegir.clone(), cx)
                                    }))
                            }),
                    ),
            )
            .child(
                div()
                    .id(("nuevo-comando", id))
                    .text_xs()
                    .text_color(rgb(color::TENUE))
                    .cursor_pointer()
                    .hover(|s| s.text_color(rgb(color::ACENTO)))
                    .child(t("+ comando", "+ command"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.abrir_formulario(id, None, window, cx)
                    })),
            )
            .child(
                div()
                    .id(("detectar", id))
                    .text_xs()
                    .text_color(rgb(color::TENUE))
                    .cursor_pointer()
                    .hover(|s| s.text_color(rgb(color::ACENTO)))
                    .child(t("↻ volver a detectar", "↻ detect again"))
                    .on_click(cx.listener(move |this, _, _, cx| this.volver_a_detectar(id, cx))),
            );
        let instalar = p.deteccion.necesita_instalar(&p.ruta).map(str::to_string);
        let aviso_reinicio = p.corriendo() && p.comando.is_some();
        let notas = (instalar.is_some() || aviso_reinicio).then(|| {
            div()
                .flex()
                .flex_wrap()
                .gap_x_4()
                .gap_y_1()
                .text_xs()
                .when_some(instalar, |d, instalar| {
                    d.child(div().text_color(rgb(color::AMARILLO)).child(tr!(
                        "Falta node_modules: antes se ejecuta «{instalar}»",
                        "node_modules is missing: “{instalar}” runs first"
                    )))
                })
                .when(aviso_reinicio, |d| {
                    d.child(div().text_color(rgb(color::TENUE)).child(t(
                        "Un cambio de comando se aplica al reiniciar.",
                        "A command change applies on restart.",
                    )))
                })
        });
        fila.when(hay_comandos, |d| d.child(selector))
            .children(formulario)
            .children(notas)
            .into_any_element()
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
