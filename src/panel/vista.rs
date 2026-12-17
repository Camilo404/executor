//! Cómo se dibuja el panel: barra lateral, encabezado del proyecto, comandos,
//! ajustes y la ayuda de atajos. El registro está en `registro.rs`.

use gpui::{
    AnyElement, Context, Entity, ExternalPaths, FontWeight, IntoElement, MouseButton,
    ParentElement, Render, SharedString, Styled, Window, div, linear_color_stop, linear_gradient,
    prelude::*, px, rgb,
};

use super::*;
use crate::{
    campo::Campo,
    ui::{
        Tono, alfa, avatar, boton, boton_icono, boton_si, caja_campo, chip, chip_de, color,
        etiqueta_seccion, indicador, insignia, logo, opcion, ruta_corta, sin_esquema,
        sombra_tarjeta, tecla,
    },
};

/// Lo que se arrastra al reordenar la lista.
#[derive(Clone)]
pub(super) struct Arrastre {
    id: usize,
    nombre: SharedString,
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

fn indicador_estado(estado: &Estado, id: impl Into<gpui::ElementId>) -> AnyElement {
    indicador(estado.color(), estado.latido(), id)
}

fn pastilla_estado(estado: &Estado, id: impl Into<gpui::ElementId>) -> gpui::Div {
    let hex = estado.color();
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap_1p5()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(alfa(hex, 0.12))
        .border_1()
        .border_color(alfa(hex, 0.28))
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(hex))
        .child(indicador_estado(estado, id))
        .child(estado.texto())
}

/// Dato pequeño con su etiqueta, para la fila de métricas.
fn metrica(etiqueta: &'static str, valor: impl Into<SharedString>, hex: u32) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .text_size(px(10.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(color::TENUE))
                .child(etiqueta),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(hex))
                .child(valor.into()),
        )
}

impl Panel {
    pub(super) fn barra_lateral(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let activos = self.proyectos.iter().filter(|p| p.corriendo()).count();
        let resumen = match activos {
            0 => div()
                .text_color(rgb(color::TENUE))
                .child("Nada en ejecución"),
            n => div().text_color(rgb(color::VERDE)).child(crate::ui::plural(
                n,
                "en ejecución",
                "en ejecución",
            )),
        };
        let hay_ejecutables = self
            .proyectos
            .iter()
            .any(|p| !p.corriendo() && p.comando_activo().is_some());
        let hay_activos = activos > 0 || self.proyectos.iter().any(Proyecto::esperando);
        div()
            .w(px(244.))
            .h_full()
            .flex()
            .flex_col()
            .bg(rgb(color::LATERAL))
            .border_r_1()
            .border_color(rgb(color::BORDE_SUAVE))
            // Marca
            .child(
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
                    ),
            )
            // Título de la sección y acciones de todos
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .pt_2()
                    .pb_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(color::TENUE))
                            .child("PROYECTOS"),
                    )
                    .child(
                        div()
                            .px_1p5()
                            .rounded_full()
                            .bg(rgb(color::ELEVADO))
                            .text_size(px(10.))
                            .text_color(rgb(color::SECUNDARIO))
                            .child(self.proyectos.len().to_string()),
                    )
                    .child(div().flex_1())
                    .when(hay_ejecutables && self.proyectos.len() > 1, |d| {
                        d.child(
                            accion_lateral("ejecutar-todos", "▶ todos", color::VERDE)
                                .on_click(cx.listener(|this, _, _, cx| this.ejecutar_todos(cx))),
                        )
                    })
                    .when(hay_activos, |d| {
                        d.child(
                            accion_lateral("detener-todos", "■ todos", color::ROJO)
                                .on_click(cx.listener(|this, _, _, cx| this.detener_todos(cx))),
                        )
                    }),
            )
            .child(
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
                                .child("Todavía no hay proyectos."),
                        )
                    }),
            )
            // Pie: agregar, preferencias y atajos
            .child(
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
                            .child("+  Agregar carpeta")
                            .child(tecla("Ctrl O"))
                            .on_click(cx.listener(|this, _, _, cx| this.elegir_carpetas(cx))),
                    )
                    .child(
                        div()
                            .id("notificaciones")
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_1()
                            .text_size(px(11.))
                            .text_color(rgb(color::TENUE))
                            .cursor_pointer()
                            .hover(|s| s.text_color(rgb(color::SECUNDARIO)))
                            .child(crate::ui::interruptor(self.preferencias.notificaciones))
                            .child("Notificar si algo falla")
                            .on_click(
                                cx.listener(|this, _, _, cx| this.alternar_notificaciones(cx)),
                            ),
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
                            .child("ejecutar")
                            .child(div().w_2())
                            .child(tecla("Ctrl /"))
                            .child("atajos"),
                    ),
            )
    }

    fn elemento_lista(&self, posicion: usize, p: &Proyecto, cx: &mut Context<Self>) -> AnyElement {
        let id = p.id;
        let seleccionado = self.seleccionado == Some(id);
        let corriendo = p.corriendo();
        let activo = corriendo || p.esperando();
        let puede_ejecutar = p.comando_activo().is_some();
        let nombre = p.nombre();
        let subtitulo = if corriendo {
            let texto = match (p.direccion(), p.inicio) {
                (Some(url), _) => sin_esquema(&url).trim_end_matches('/').to_string(),
                (None, Some(inicio)) => {
                    format!("En ejecución · {}", sistema::duracion(inicio.elapsed()))
                }
                (None, None) => "En ejecución".to_string(),
            };
            div().text_color(rgb(color::VERDE)).child(texto)
        } else if p.esperando() {
            div()
                .text_color(rgb(color::AMARILLO))
                .child(p.estado.texto())
        } else {
            div()
                .text_color(rgb(color::TENUE))
                .child(p.deteccion.resumen())
        };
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
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(avatar(&nombre, 28.))
                    .child(
                        div()
                            .absolute()
                            .bottom(px(-3.))
                            .right(px(-3.))
                            .p(px(2.5))
                            .rounded_full()
                            .bg(rgb(color::LATERAL))
                            .child(indicador_estado(&p.estado, ("punto-lista", id))),
                    ),
            )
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
                            .when(posicion < 9, |d| {
                                d.child(
                                    div()
                                        .flex_none()
                                        .invisible()
                                        .group_hover("proyecto", |s| s.visible())
                                        .text_size(px(9.5))
                                        .text_color(rgb(color::TENUE))
                                        .child(format!("Ctrl {}", posicion + 1)),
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

    fn aviso(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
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

    fn encabezado(&self, id: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(p) = self.proyecto(id) else {
            return div().into_any_element();
        };
        let nombre = p.nombre();
        let confirmar = self.confirmar_quitar == Some(id);
        let identidad = div()
            .flex()
            .items_center()
            .gap_3()
            .child(avatar(&nombre, 36.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(nombre.clone()),
                            )
                            .when(p.alias.is_some(), |d| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(color::TENUE))
                                        .child(p.carpeta.clone()),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(pastilla_estado(&p.estado, ("punto-encabezado", id)))
                            .children(p.deteccion.tecnologias.iter().map(|t| chip(t.clone())))
                            .child(
                                div()
                                    .id(("ruta", id))
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .font_family(self.fuente_mono.clone())
                                    .text_color(rgb(color::TENUE))
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(rgb(color::ACENTO_SUAVE)))
                                    .child(ruta_corta(&p.ruta))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.abrir(Abrir::Carpeta, cx)
                                        }),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        boton("abrir-editor", "Editor", Tono::Fantasma)
                            .child(tecla("Ctrl E"))
                            .on_click(cx.listener(|this, _, _, cx| this.abrir(Abrir::Editor, cx))),
                    )
                    .child(
                        boton("abrir-terminal", "Terminal", Tono::Fantasma).on_click(
                            cx.listener(|this, _, _, cx| this.abrir(Abrir::Terminal, cx)),
                        ),
                    )
                    .child(
                        boton(
                            "ajustes",
                            if self.ajustes {
                                "Ajustes ▴"
                            } else {
                                "Ajustes ▾"
                            },
                            if self.ajustes {
                                Tono::Neutro
                            } else {
                                Tono::Fantasma
                            },
                        )
                        .on_click(
                            cx.listener(|this, _, window, cx| this.alternar_ajustes(window, cx)),
                        ),
                    )
                    .child(
                        boton(
                            ("quitar", id),
                            if confirmar {
                                "¿Quitar? Clic otra vez"
                            } else {
                                "Quitar"
                            },
                            if confirmar {
                                Tono::Peligro
                            } else {
                                Tono::Fantasma
                            },
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.pedir_quitar(id, cx))),
                    ),
            );

        let error = match &p.estado {
            Estado::Error(e) => Some(banda(color::ROJO, e.clone()).into_any_element()),
            _ => None,
        };
        let falta = p.falta_programa.as_ref().map(|programa| {
            banda(
                color::AMARILLO,
                format!(
                    "No se encontró «{programa}». ¿Está instalado y en el PATH de tu shell de inicio de sesión?"
                ),
            )
            .into_any_element()
        });
        let ocupado = p.puerto_ocupado.map(|puerto| {
            let texto = match puerto {
                Some(n) => format!(
                    "El puerto {n} ya está en uso: otro proceso lo tiene abierto. Ciérralo o usa otro puerto (p. ej. PORT={} en Ajustes).",
                    n.saturating_add(1)
                ),
                None => "Un puerto que necesita el proceso ya está en uso.".to_string(),
            };
            banda(color::AMARILLO, texto).into_any_element()
        });

        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded_xl()
            .border_1()
            .border_color(rgb(color::BORDE_SUAVE))
            .bg(linear_gradient(
                135.,
                linear_color_stop(rgb(color::TARJETA_TINTE), 0.),
                linear_color_stop(rgb(color::SUPERFICIE), 0.7),
            ))
            .shadow(sombra_tarjeta())
            .child(identidad)
            .child(self.metricas(p))
            .children(error)
            .children(ocupado)
            .children(falta)
            .when(self.ajustes, |d| d.child(self.panel_ajustes(p, window, cx)))
            .child(div().h(px(1.)).bg(rgb(color::BORDE_SUAVE)))
            .child(self.comandos(p, window, cx))
            .child(self.herramientas(p, cx))
            .into_any_element()
    }

    /// Tiempo en marcha, CPU, memoria y puertos; o cómo acabó la última vez.
    fn metricas(&self, p: &Proyecto) -> AnyElement {
        let fila = div().flex().flex_wrap().items_center().gap_x_5().gap_y_1();
        if p.corriendo() {
            let m = &p.medidas;
            let cpu = m.cpu.map_or("—".to_string(), |c| format!("{c:.0} %"));
            let cpu_color = match m.cpu {
                Some(c) if c >= 90. => color::ROJO,
                Some(c) if c >= 40. => color::AMARILLO,
                _ => color::TEXTO,
            };
            let memoria = m.uso.map(|u| u.memoria);
            let memoria_color = match (memoria, self.memoria_total) {
                (Some(m), Some(t)) if m * 4 >= t => color::ROJO,
                (Some(m), Some(t)) if m * 10 >= t => color::AMARILLO,
                _ => color::TEXTO,
            };
            return fila
                .child(metrica(
                    "EN MARCHA",
                    p.inicio
                        .map_or("—".into(), |i| sistema::duracion(i.elapsed())),
                    color::TEXTO,
                ))
                .child(metrica("CPU", cpu, cpu_color))
                .child(metrica(
                    "MEMORIA",
                    memoria.map_or("—".into(), sistema::bytes),
                    memoria_color,
                ))
                .when_some(m.uso.filter(|u| u.procesos > 1), |d, u| {
                    d.child(metrica("PROCESOS", u.procesos.to_string(), color::TEXTO))
                })
                .when(!m.puertos.is_empty(), |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(color::TENUE))
                                    .child("PUERTOS"),
                            )
                            .children(m.puertos.iter().map(|&puerto| {
                                let url = format!("http://localhost:{puerto}");
                                div()
                                    .id(("puerto", puerto as usize))
                                    .px_1p5()
                                    .rounded_md()
                                    .bg(alfa(color::VERDE, 0.10))
                                    .text_xs()
                                    .text_color(rgb(color::VERDE))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(alfa(color::VERDE, 0.2)))
                                    .child(format!(":{puerto}"))
                                    .on_click(move |_, _, cx| cx.open_url(&url))
                            })),
                    )
                })
                .into_any_element();
        }
        match &p.ultima {
            Some(u) => {
                let como = match &u.estado {
                    Estado::Detenido => "se detuvo".to_string(),
                    Estado::Termino(super::Fin::Codigo(0)) => "terminó bien".to_string(),
                    otro => otro.texto().to_lowercase(),
                };
                fila.child(metrica(
                    "ÚLTIMA VEZ",
                    format!(
                        "{} · {} · duró {}",
                        sistema::hace(u.cuando.elapsed()),
                        como,
                        sistema::duracion(u.duro)
                    ),
                    if matches!(u.estado, Estado::Termino(super::Fin::Codigo(c)) if c != 0)
                        || matches!(u.estado, Estado::Termino(super::Fin::Senal(_)))
                    {
                        color::ROJO
                    } else {
                        color::SECUNDARIO
                    },
                ))
                .into_any_element()
            }
            None => fila
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(color::TENUE))
                        .child("Todavía no se ha ejecutado en esta sesión."),
                )
                .into_any_element(),
        }
    }

    fn panel_ajustes(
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
                            .child(etiqueta_seccion("NOMBRE"))
                            .child(self.caja(&self.campo_alias, window, cx)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(260.))
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(etiqueta_seccion("VARIABLES DE ENTORNO"))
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
                                    .child("Se aplican al reiniciar."),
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
                            "Reiniciar si se cae",
                            "Vuelve a arrancarlo si termina con error",
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.alternar_opcion(id, OpcionProyecto::Reinicio, cx)
                        })),
                    )
                    .child(
                        opcion(
                            ("op-al-abrir", id),
                            p.al_abrir,
                            "Ejecutar al abrir Executor",
                            "Arranca solo cuando abres la app",
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.alternar_opcion(id, OpcionProyecto::AlAbrir, cx)
                        })),
                    ),
            )
            .into_any_element()
    }

    /// Campo de texto dentro de su caja, con el borde resaltado si tiene el foco.
    fn caja(&self, campo: &Entity<Campo>, window: &Window, cx: &Context<Self>) -> gpui::Div {
        let enfocado = campo.read(cx).enfocado(window);
        caja_campo(enfocado).child(campo.clone())
    }

    fn comandos(&self, p: &Proyecto, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
                                .child("No se reconoció cómo ejecutar esta carpeta. Escribe el comando a mano."),
                        )
                        .child(
                            boton(("detectar", id), "↻  Volver a detectar", Tono::Fantasma)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.volver_a_detectar(id, cx)
                                })),
                        )
                        .child(
                            boton(("nuevo-comando", id), "+  Escribir comando", Tono::Neutro)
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
            .child(etiqueta_seccion("COMANDO"))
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
                    .child("+ comando")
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
                    .child("↻ volver a detectar")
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
                    d.child(
                        div()
                            .text_color(rgb(color::AMARILLO))
                            .child(format!("Falta node_modules: antes se ejecuta «{instalar}»")),
                    )
                })
                .when(aviso_reinicio, |d| {
                    d.child(
                        div()
                            .text_color(rgb(color::TENUE))
                            .child("Un cambio de comando se aplica al reiniciar."),
                    )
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
                "EDITAR COMANDO"
            } else {
                "NUEVO COMANDO"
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
                        boton("guardar-comando", "Guardar", Tono::Primario)
                            .child(tecla("Enter"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.guardar_formulario(window, cx)
                            })),
                    )
                    .child(
                        boton("cancelar-comando", "Cancelar", Tono::Fantasma).on_click(
                            cx.listener(|this, _, window, cx| this.cerrar_formulario(window, cx)),
                        ),
                    ),
            )
            .child(match error {
                Some(e) => div().text_xs().text_color(rgb(color::ROJO)).child(e),
                None => div().text_xs().text_color(rgb(color::TENUE)).child(
                    "Se ejecuta en la carpeta del proyecto con tu shell, como en una terminal.",
                ),
            })
            .into_any_element()
    }

    fn herramientas(&self, p: &Proyecto, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = p.id;
        let corriendo = p.corriendo();
        let esperando = p.esperando();
        let tiene_comando = p.comando_activo().is_some();
        let linea = div()
            .id(("linea-comando", id))
            .flex_1()
            .min_w(px(200.))
            .h(px(28.))
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .rounded_lg()
            .bg(rgb(color::LOGS))
            .border_1()
            .border_color(rgb(color::BORDE_SUAVE))
            .font_family(self.fuente_mono.clone())
            .text_xs()
            .child(div().text_color(rgb(color::ACENTO)).child("$"))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(color::TEXTO))
                    .flex_1()
                    .child(p.comando_activo().unwrap_or("—").to_string()),
            )
            .when(!p.entorno.trim().is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(10.))
                        .text_color(rgb(color::TENUE))
                        .child("+ entorno"),
                )
            })
            .when(p.reinicio_automatico, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(10.))
                        .text_color(rgb(color::TENUE))
                        .child("↻ auto"),
                )
            })
            .when_some(p.direccion().filter(|_| corriendo), |d, url| {
                d.child(
                    div()
                        .id(("abrir", id))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .px_2()
                        .py_0p5()
                        .rounded_md()
                        .bg(alfa(color::VERDE, 0.10))
                        .text_color(rgb(color::VERDE))
                        .cursor_pointer()
                        .hover(|s| s.bg(alfa(color::VERDE, 0.18)))
                        .child(sin_esquema(&url).trim_end_matches('/').to_string())
                        .child("↗")
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                )
            });
        let acciones = div()
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .child(
                boton_si(
                    tiene_comando,
                    ("reiniciar", id),
                    "↻  Reiniciar",
                    Tono::Neutro,
                )
                .when(tiene_comando, |b| {
                    b.on_click(cx.listener(move |this, _, _, cx| this.reiniciar(id, cx)))
                }),
            )
            .child(if corriendo || esperando {
                boton(
                    ("detener", id),
                    if esperando {
                        "■  Cancelar"
                    } else {
                        "■  Detener"
                    },
                    Tono::Peligro,
                )
                .child(tecla("⇧F5"))
                .on_click(cx.listener(move |this, _, _, cx| this.detener(id, cx)))
            } else {
                boton_si(
                    tiene_comando,
                    ("ejecutar", id),
                    "▶  Ejecutar",
                    Tono::Primario,
                )
                .child(tecla("F5"))
                .when(tiene_comando, |b| {
                    b.on_click(cx.listener(move |this, _, _, cx| this.ejecutar(id, cx)))
                })
            });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(linea)
            .child(acciones)
    }

    /// Ventana sobrepuesta con los atajos de teclado.
    fn ayuda(&self, cx: &mut Context<Self>) -> AnyElement {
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

fn banda(hex: u32, texto: impl Into<SharedString>) -> gpui::Div {
    div()
        .px_3()
        .py_1p5()
        .rounded_md()
        .bg(alfa(hex, 0.08))
        .border_1()
        .border_color(alfa(hex, 0.25))
        .text_xs()
        .text_color(rgb(hex))
        .child(texto.into())
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let contenido = self.contenido(window, cx);
        let ayuda = self.atajos.then(|| self.ayuda(cx));
        div()
            .id("raiz")
            .key_context(super::CONTEXTO)
            .track_focus(&self.foco)
            .on_action(cx.listener(|this, _: &Ejecutar, _, cx| {
                if let Some(id) = this.seleccionado {
                    this.ejecutar(id, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Detener, _, cx| {
                if let Some(id) = this.seleccionado {
                    this.detener(id, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Reiniciar, _, cx| {
                if let Some(id) = this.seleccionado {
                    this.reiniciar(id, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &EjecutarTodos, _, cx| this.ejecutar_todos(cx)))
            .on_action(cx.listener(|this, _: &DetenerTodos, _, cx| this.detener_todos(cx)))
            .on_action(cx.listener(|this, _: &Anterior, _, cx| this.mover_seleccion(-1, cx)))
            .on_action(cx.listener(|this, _: &Siguiente, _, cx| this.mover_seleccion(1, cx)))
            .on_action(
                cx.listener(|this, _: &SubirProyecto, _, cx| this.desplazar_seleccionado(-1, cx)),
            )
            .on_action(
                cx.listener(|this, _: &BajarProyecto, _, cx| this.desplazar_seleccionado(1, cx)),
            )
            .on_action(cx.listener(|this, _: &Agregar, _, cx| this.elegir_carpetas(cx)))
            .on_action(cx.listener(|this, _: &CopiarSeleccion, _, cx| this.copiar(false, cx)))
            .on_action(cx.listener(|this, _: &SeleccionarTodo, _, cx| this.seleccionar_todo(cx)))
            .on_action(cx.listener(|this, _: &Escapar, window, cx| this.escapar(window, cx)))
            .on_action(cx.listener(|this, _: &Buscar, window, cx| this.abrir_busqueda(window, cx)))
            .on_action(cx.listener(|this, _: &BuscarAnterior, window, cx| {
                if !this.buscando {
                    this.abrir_busqueda(window, cx);
                } else {
                    this.ir_a_coincidencia(-1, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &BuscarSiguiente, window, cx| {
                if !this.buscando {
                    this.abrir_busqueda(window, cx);
                } else {
                    this.ir_a_coincidencia(1, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &Limpiar, _, cx| this.limpiar(cx)))
            .on_action(cx.listener(|this, _: &Exportar, _, cx| this.exportar(cx)))
            .on_action(cx.listener(|this, _: &AgrandarLetra, _, cx| this.cambiar_letra(1., cx)))
            .on_action(cx.listener(|this, _: &AchicarLetra, _, cx| this.cambiar_letra(-1., cx)))
            .on_action(cx.listener(|this, _: &LetraNormal, _, cx| this.cambiar_letra(0., cx)))
            .on_action(cx.listener(|this, _: &IrAlFinal, _, cx| this.ir_al_final(cx)))
            .on_action(cx.listener(|this, _: &MostrarAtajos, _, cx| {
                this.atajos = !this.atajos;
                cx.notify();
            }))
            .on_action(
                cx.listener(|this, _: &AbrirAjustes, window, cx| this.alternar_ajustes(window, cx)),
            )
            .on_action(cx.listener(|this, _: &AbrirEditor, _, cx| this.abrir(Abrir::Editor, cx)))
            .on_action(
                cx.listener(|this, _: &AbrirTerminal, _, cx| this.abrir(Abrir::Terminal, cx)),
            )
            .on_action(cx.listener(|this, _: &AlternarHoras, _, cx| this.alternar_horas(cx)))
            .on_action(
                cx.listener(|this, _: &FiltroTodo, _, cx| this.poner_filtro(Filtro::Todo, cx)),
            )
            .on_action(
                cx.listener(|this, _: &FiltroAvisos, _, cx| this.poner_filtro(Filtro::Avisos, cx)),
            )
            .on_action(
                cx.listener(|this, _: &FiltroErrores, _, cx| {
                    this.poner_filtro(Filtro::Errores, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &Ir1, _, cx| this.ir_a(0, cx)))
            .on_action(cx.listener(|this, _: &Ir2, _, cx| this.ir_a(1, cx)))
            .on_action(cx.listener(|this, _: &Ir3, _, cx| this.ir_a(2, cx)))
            .on_action(cx.listener(|this, _: &Ir4, _, cx| this.ir_a(3, cx)))
            .on_action(cx.listener(|this, _: &Ir5, _, cx| this.ir_a(4, cx)))
            .on_action(cx.listener(|this, _: &Ir6, _, cx| this.ir_a(5, cx)))
            .on_action(cx.listener(|this, _: &Ir7, _, cx| this.ir_a(6, cx)))
            .on_action(cx.listener(|this, _: &Ir8, _, cx| this.ir_a(7, cx)))
            .on_action(cx.listener(|this, _: &Ir9, _, cx| this.ir_a(8, cx)))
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
