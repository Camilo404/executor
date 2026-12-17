//! El panel de ajustes del proyecto: nombre, variables de entorno y opciones.

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px, rgb,
};

use crate::panel::{Panel, modelo::*};
use crate::{
    config,
    idioma::t,
    ui::{alfa, chip_de, color, etiqueta_seccion, opcion},
};

impl Panel {
    pub(super) fn panel_ajustes(
        &self,
        p: &Proyecto,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = p.id;
        let (variables, invalidas) = config::leer_entorno(&p.entorno);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .rounded_lg()
            .bg(alfa(color::NEGRO, 0.25))
            .border_1()
            .border_color(rgb(color::BORDE_SUAVE))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(180.))
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(etiqueta_seccion(t("NOMBRE", "NAME")))
                            .child(self.caja(&self.campo_alias, window, cx)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(260.))
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(etiqueta_seccion(t(
                                "VARIABLES DE ENTORNO",
                                "ENVIRONMENT VARIABLES",
                            )))
                            .child(
                                self.caja(&self.campo_entorno, window, cx)
                                    .font_family(self.fuente_mono.clone()),
                            ),
                    ),
            )
            .when(!variables.is_empty() || !invalidas.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .children(variables.iter().map(|(k, v)| {
                            chip_de(format!("{k} = {v}"), color::VERDE, color::VERDE)
                                .font_family(self.fuente_mono.clone())
                        }))
                        .children(invalidas.iter().map(|x| {
                            chip_de(format!("✗ {x}"), color::ROJO, color::ROJO)
                                .font_family(self.fuente_mono.clone())
                        }))
                        .when(p.corriendo(), |d| {
                            d.child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(color::TENUE))
                                    .child(t("Se aplican al reiniciar.", "They apply on restart.")),
                            )
                        }),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        opcion(
                            ("op-reinicio", id),
                            p.reinicio_automatico,
                            t("Reiniciar si se cae", "Restart if it crashes"),
                            t(
                                "Vuelve a arrancarlo si termina con error",
                                "Starts it again if it exits with an error",
                            ),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.alternar_opcion(id, OpcionProyecto::Reinicio, cx)
                        })),
                    )
                    .child(
                        opcion(
                            ("op-al-abrir", id),
                            p.al_abrir,
                            t("Ejecutar al abrir Executor", "Run when Executor opens"),
                            t(
                                "Arranca solo cuando abres la app",
                                "Starts on its own when you open the app",
                            ),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.alternar_opcion(id, OpcionProyecto::AlAbrir, cx)
                        })),
                    ),
            )
            .into_any_element()
    }
}
