//! El registro de salida: barra con filtros y búsqueda, y la lista de líneas.

use std::ops::Range;

use gpui::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, ListHorizontalSizingBehavior,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollEvent, Stateful, StyledText,
    TextLayout, UnderlineStyle, Window, div, prelude::*, px, rgb, uniform_list,
};

use crate::panel::{Panel, modelo::*};
use crate::{
    formato::plural,
    idioma::t,
    salida::{
        resaltado::{Clase, Nivel},
        seleccion,
    },
    tr,
    ui::{
        Icono, alfa, boton_barra, boton_barra_de, boton_barra_icono, caja_campo, color, icono,
        interruptor,
    },
};

/// Medidas de una fila, que dependen del tamaño de letra.
#[derive(Clone, Copy)]
struct Medida {
    alto: f32,
    ancho_numero: f32,
    ancho_hora: Option<f32>,
}

impl Panel {
    pub(super) fn registro(
        &mut self,
        id: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(p) = self.proyecto(id) else {
            return div().into_any_element();
        };
        // Qué líneas pasan el filtro, y cuál de ellas es la más larga.
        let r = &p.registro;
        let total = r.cantidad(self.filtro);
        let mas_larga = r.mas_larga(self.filtro);
        let (errores, avisos, lineas) = (r.errores(), r.avisos(), r.len());
        let vacio_del_todo = r.is_empty();
        let con_entrada = p.entrada.is_some();
        let ultimo_numero = r.fin();

        let tamano = self.preferencias.tamano_letra;
        let ancho_caracter = tamano * 0.62;
        let medida = Medida {
            alto: crate::panel::registro::alto_linea(tamano),
            ancho_numero: ultimo_numero.to_string().len().max(3) as f32 * ancho_caracter + 28.,
            ancho_hora: self.preferencias.horas.then_some(8. * ancho_caracter + 22.),
        };

        let cabecera = self.cabecera_registro(id, lineas, errores, avisos, cx);
        let busqueda = self.buscando.then(|| self.barra_busqueda(window, cx));

        let cuerpo = div()
            .id("cuerpo-registro")
            .relative()
            .flex_1()
            .min_h_0()
            .py_2p5()
            .text_size(px(tamano))
            .line_height(px(medida.alto));
        let cuerpo = if total == 0 {
            self.registro_vacio(cuerpo, vacio_del_todo)
        } else {
            cuerpo
                .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| {
                    // Subir deja de seguir la salida; volver al final la sigue otra vez.
                    let subiendo = ev.delta.pixel_delta(px(16.)).y > px(0.);
                    let seguir = !subiendo && this.scroll.is_scrolled_to_end() != Some(false);
                    if seguir != this.seguir {
                        this.seguir = seguir;
                        cx.notify();
                    }
                }))
                .child(
                    uniform_list(
                        "registro",
                        total,
                        cx.processor(move |this, rango: Range<usize>, _, cx| {
                            this.filas(id, rango, medida, cx)
                        }),
                    )
                    .size_full()
                    .font_family(self.fuente_mono.clone())
                    .track_scroll(&self.scroll)
                    .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                    .with_width_from_item(Some(mas_larga)),
                )
                .when(!self.seguir, |d| {
                    d.child(
                        div()
                            .absolute()
                            .bottom_3()
                            .right_4()
                            .child(boton_ir_al_final(cx)),
                    )
                })
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .rounded_xl()
            .overflow_hidden()
            .border_1()
            .border_color(rgb(color::BORDE_SUAVE))
            .bg(rgb(color::LOGS))
            .child(cabecera)
            .children(busqueda)
            .child(cuerpo)
            .when(con_entrada, |d| d.child(self.barra_entrada(window, cx)))
            .into_any_element()
    }

    /// Lo que se ve sin líneas que mostrar: aún no hay salida, o el filtro no
    /// deja ninguna.
    fn registro_vacio(&self, cuerpo: Stateful<Div>, vacio_del_todo: bool) -> Stateful<Div> {
        let (icono, texto) = match (vacio_del_todo, self.filtro) {
            (true, _) => (
                ">_",
                t(
                    "Sin salida todavía. Pulsa Ejecutar o F5 para iniciar.",
                    "No output yet. Press Run or F5 to start.",
                ),
            ),
            (false, Filtro::Errores) => (
                "✓",
                t("No hay errores en la salida.", "No errors in the output."),
            ),
            (false, _) => (
                "✓",
                t(
                    "No hay avisos ni errores en la salida.",
                    "No warnings or errors in the output.",
                ),
            ),
        };
        cuerpo
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .text_xs()
            .child(
                div()
                    .text_xl()
                    .font_family(self.fuente_mono.clone())
                    .text_color(rgb(color::BORDE))
                    .child(icono),
            )
            .child(div().text_color(rgb(color::TENUE)).child(texto))
    }

    /// Campo para escribirle al proceso, al pie del registro.
    fn barra_entrada(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let enfocado = self.campo_entrada.read(cx).enfocado(window);
        div()
            .id("barra-entrada")
            .flex()
            .items_center()
            .h(px(42.))
            .px_4()
            .gap_3()
            .border_t_1()
            .border_color(if enfocado {
                alfa(color::ACENTO, 0.45)
            } else {
                rgb(color::BORDE_SUAVE)
            })
            .bg(if enfocado {
                alfa(color::ACENTO, 0.05)
            } else {
                rgb(color::SUPERFICIE)
            })
            .text_xs()
            .cursor_text()
            .on_click(cx.listener(|this, _, window, cx| this.enfocar_entrada(window, cx)))
            .child(
                div()
                    .font_family(self.fuente_mono.clone())
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(if enfocado {
                        color::ACENTO
                    } else {
                        color::TENUE
                    }))
                    .child("›"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(self.fuente_mono.clone())
                    .child(self.campo_entrada.clone()),
            )
    }

    /// Todo, avisos o errores, con cuántas líneas hay de cada cosa.
    fn filtros_registro(
        &self,
        lineas: usize,
        errores: usize,
        avisos: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let filtro = self.filtro;
        let segmento = |clave: &'static str, texto: String, f: Filtro, hex: Option<u32>| {
            let elegido = filtro == f;
            div()
                .id(clave)
                .flex()
                .items_center()
                .gap_1p5()
                .px_2()
                .h(px(20.))
                .rounded_md()
                .text_xs()
                .cursor_pointer()
                .when(elegido, |d| {
                    d.bg(rgb(color::ELEVADO)).text_color(rgb(color::TEXTO))
                })
                .when(!elegido, |d| {
                    d.text_color(rgb(color::TENUE))
                        .hover(|s| s.text_color(rgb(color::TEXTO)))
                })
                .when_some(hex, |d, hex| d.child(crate::ui::punto(hex)))
                .child(texto)
                .on_click(cx.listener(move |this, _, _, cx| this.poner_filtro(f, cx)))
        };
        div()
            .flex()
            .items_center()
            .gap_0p5()
            .p_0p5()
            .rounded_lg()
            .bg(rgb(color::LOGS))
            .border_1()
            .border_color(rgb(color::BORDE_SUAVE))
            .child(segmento(
                "filtro-todo",
                plural(lineas, t("línea", "line"), t("líneas", "lines")),
                Filtro::Todo,
                None,
            ))
            .child(segmento(
                "filtro-avisos",
                plural(avisos, t("aviso", "warning"), t("avisos", "warnings")),
                Filtro::Avisos,
                Some(color::AMARILLO),
            ))
            .child(segmento(
                "filtro-errores",
                plural(errores, "error", t("errores", "errors")),
                Filtro::Errores,
                Some(color::ROJO),
            ))
    }

    /// A− y A+ con el tamaño de letra entre medio.
    fn control_letra(&self, cx: &mut Context<Self>) -> Div {
        let tamano = self.preferencias.tamano_letra;
        div()
            .flex()
            .items_center()
            .child(
                boton_barra("letra-menos", "A−", false)
                    .on_click(cx.listener(|this, _, _, cx| this.cambiar_letra(-1., cx))),
            )
            .child(
                div()
                    .text_size(px(10.))
                    .text_color(rgb(color::TENUE))
                    .child(format!("{tamano:.0}")),
            )
            .child(
                boton_barra("letra-mas", "A+", false)
                    .on_click(cx.listener(|this, _, _, cx| this.cambiar_letra(1., cx))),
            )
    }

    /// Ir al error, buscar, horas, letra, seguir, copiar, guardar y limpiar.
    fn herramientas_registro(&self, id: usize, errores: usize, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .when(errores > 0, |d| {
                d.child(
                    boton_barra_de(
                        "ir-error",
                        Icono::Alerta,
                        t("Ir al error", "Go to error"),
                        color::ROJO,
                    )
                    .tooltip(crate::ui::pista(
                        t("Error siguiente", "Next error"),
                        Some("F8"),
                    ))
                    .on_click(cx.listener(|this, _, _, cx| this.saltar_error(1, cx))),
                )
            })
            .child(
                boton_barra_icono("buscar", Icono::Buscar, self.buscando, None)
                    .tooltip(crate::ui::pista(t("Buscar", "Search"), Some("Ctrl F")))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.buscando {
                            this.cerrar_busqueda(window, cx)
                        } else {
                            this.abrir_busqueda(window, cx)
                        }
                    })),
            )
            .child(
                boton_barra_icono("horas", Icono::Reloj, self.preferencias.horas, None)
                    .tooltip(crate::ui::pista(
                        t("Mostrar horas", "Show times"),
                        Some("Ctrl H"),
                    ))
                    .on_click(cx.listener(|this, _, _, cx| this.alternar_horas(cx))),
            )
            .child(self.control_letra(cx))
            .child(
                div()
                    .id("seguir")
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .h(px(22.))
                    .rounded_md()
                    .text_xs()
                    .text_color(rgb(color::SECUNDARIO))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(color::ELEVADO)))
                    .child(interruptor(self.seguir))
                    .child(t("Seguir", "Follow"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.seguir = !this.seguir;
                        this.bajar_al_final();
                        cx.notify();
                    })),
            )
            .child(
                boton_barra_icono(
                    ("copiar", id),
                    if self.copiado {
                        Icono::Hecho
                    } else {
                        Icono::Copiar
                    },
                    false,
                    self.copiado.then_some(color::VERDE),
                )
                .tooltip(crate::ui::pista(
                    if self.seleccion_visible().is_some() {
                        t("Copiar la selección", "Copy the selection")
                    } else {
                        t("Copiar todo el registro", "Copy the whole output")
                    },
                    Some("Ctrl C"),
                ))
                .on_click(cx.listener(|this, _, _, cx| this.copiar(true, cx))),
            )
            .child(
                boton_barra_icono(("guardar", id), Icono::Guardar, false, None)
                    .tooltip(crate::ui::pista(
                        t("Guardar el registro", "Save the output"),
                        Some("Ctrl S"),
                    ))
                    .on_click(cx.listener(|this, _, _, cx| this.exportar(cx))),
            )
            .child(
                boton_barra_icono(("limpiar", id), Icono::Limpiar, false, None)
                    .tooltip(crate::ui::pista(t("Limpiar", "Clear"), Some("Ctrl L")))
                    .on_click(cx.listener(|this, _, _, cx| this.limpiar(cx))),
            )
    }

    fn cabecera_registro(
        &self,
        id: usize,
        lineas: usize,
        errores: usize,
        avisos: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x_4()
            .gap_y_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(rgb(color::BORDE_SUAVE))
            .bg(rgb(color::SUPERFICIE))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(crate::ui::etiqueta_seccion(t("SALIDA", "OUTPUT")))
                    .child(self.filtros_registro(lineas, errores, avisos, cx)),
            )
            .child(self.herramientas_registro(id, errores, cx))
    }

    fn barra_busqueda(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let b = &self.busqueda;
        let total = b.resultados.len();
        let (estado, hex) = match (b.consulta.is_empty(), total, b.actual) {
            (true, _, _) => (String::new(), color::TENUE),
            (false, 0, _) => (t("Sin resultados", "No results").into(), color::ROJO),
            (false, n, Some(i)) => (tr!("{} de {n}", "{} of {n}", i + 1), color::SECUNDARIO),
            (false, n, None) => (
                plural(n, t("resultado", "result"), t("resultados", "results")),
                color::SECUNDARIO,
            ),
        };
        let enfocado = self.campo_busqueda.read(cx).enfocado(window);
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(rgb(color::BORDE_SUAVE))
            .bg(alfa(color::ACENTO, 0.04))
            .child(
                caja_campo(enfocado)
                    .flex_1()
                    .max_w(px(420.))
                    .child(icono(Icono::Buscar, 13., rgb(color::TENUE)))
                    .child(self.campo_busqueda.clone())
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(11.))
                            .text_color(rgb(hex))
                            .child(estado),
                    ),
            )
            .child(
                boton_barra("anterior", "↑", false)
                    .on_click(cx.listener(|this, _, _, cx| this.ir_a_coincidencia(-1, cx))),
            )
            .child(
                boton_barra("siguiente", "↓", false)
                    .on_click(cx.listener(|this, _, _, cx| this.ir_a_coincidencia(1, cx))),
            )
            .child(div().flex_1())
            .child(
                boton_barra("cerrar-busqueda", "×", false)
                    .on_click(cx.listener(|this, _, window, cx| this.cerrar_busqueda(window, cx))),
            )
    }

    /// Filas visibles del registro, de `rango` (índices en la lista filtrada).
    fn filas(
        &mut self,
        id: usize,
        rango: Range<usize>,
        medida: Medida,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let Some(p) = self.proyecto(id) else {
            return Vec::new();
        };
        let filtro = self.filtro;
        let seleccion = self.seleccion_visible();
        let elegida = self.busqueda.elegida();
        rango
            .filter_map(|posicion| {
                let i = p.registro.indice_visible(filtro, posicion)?;
                let l = p.registro.lineas().get(i)?;
                let linea = p.registro.base() + i;
                let largo = l.texto.len();
                let elegido = seleccion.and_then(|s| s.en_linea(linea, largo));
                let coincidencias = self.busqueda.en_linea(linea);
                let actual = elegida
                    .filter(|r| r.linea == linea)
                    .map(|r| r.rango.clone());
                let (fila, layout) =
                    fila_registro(linea + 1, l, elegido, &coincidencias, actual, medida);
                let layout_mov = layout.clone();
                // Tras el último marco visible de una traza larga, el botón que la despliega.
                let pliegue = (filtro == Filtro::Todo)
                    .then(|| p.registro.pliegue_tras(linea))
                    .flatten()
                    .map(|(inicio, n, abierto)| boton_pliegue(inicio, n, abierto, cx));
                Some(
                    fila.children(pliegue)
                        .cursor_text()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                let byte = indice_en(&layout, ev.position, largo);
                                this.pulsar_registro(id, linea, byte, ev, window, cx);
                            }),
                        )
                        .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                            if ev.pressed_button == Some(MouseButton::Left) {
                                let byte = indice_en(&layout_mov, ev.position, largo);
                                this.arrastrar_registro(id, linea, byte, cx);
                            } else {
                                this.soltar_registro(cx);
                            }
                        })),
                )
            })
            .collect()
    }
}

/// Una línea del registro: hora, número, marca lateral según el nivel y texto resaltado.
fn fila_registro(
    numero: usize,
    l: &Linea,
    elegido: Option<Range<usize>>,
    coincidencias: &[Range<usize>],
    actual: Option<Range<usize>>,
    medida: Medida,
) -> (Div, TextLayout) {
    // (marca lateral, fondo, color del número, color del texto)
    let (marca, fondo, color_numero, color_texto) = match l.nivel() {
        None => (
            alfa(color::ACENTO, 0.8),
            alfa(color::ACENTO, 0.07),
            alfa(color::ACENTO, 0.6),
            rgb(color::ACENTO_SUAVE),
        ),
        Some(Nivel::Error) => (
            alfa(color::LOG_ERROR, 0.9),
            alfa(color::LOG_ERROR, 0.07),
            alfa(color::LOG_ERROR, 0.6),
            rgb(color::LOG_ERROR_TEXTO),
        ),
        Some(Nivel::Aviso) => (
            alfa(color::LOG_AVISO, 0.9),
            alfa(color::LOG_AVISO, 0.05),
            alfa(color::LOG_AVISO, 0.6),
            rgb(color::LOG_AVISO_TEXTO),
        ),
        Some(Nivel::Normal) => (
            alfa(color::BLANCO, 0.),
            alfa(color::BLANCO, 0.),
            // Lo que llega por stderr sin ser un error se marca solo en el número.
            rgb(if l.tipo == TipoLinea::Error {
                color::LOG_STDERR
            } else {
                color::LOG_NUMERO_LINEA
            }),
            rgb(color::LOG_TEXTO),
        ),
    };
    let realces = seleccion::cortar(&l.resaltado.tramos, elegido, coincidencias, actual)
        .into_iter()
        .map(|(rango, clase, marca)| {
            let mut estilo = clase.map(estilo_clase).unwrap_or_default();
            if marca.actual {
                estilo.background_color = Some(alfa(color::LOG_COINCIDENCIA_ACTUAL, 0.85).into());
                estilo.color = Some(rgb(color::NEGRO).into());
                estilo.font_weight = Some(FontWeight::BOLD);
            } else if marca.coincidencia {
                // Las demás coincidencias: fondo claro y subrayado, sin tapar el color del texto.
                estilo.background_color = Some(alfa(color::BLANCO, 0.16).into());
                estilo.underline = Some(UnderlineStyle {
                    thickness: px(1.5),
                    color: Some(rgb(color::LOG_COINCIDENCIA).into()),
                    wavy: false,
                });
            }
            if marca.seleccionado {
                estilo.background_color = Some(alfa(color::ACENTO, 0.38).into());
            }
            (rango, estilo)
        });
    let texto = StyledText::new(l.texto.clone()).with_highlights(realces);
    let layout = texto.layout().clone();
    let fila = div()
        .h(px(medida.alto))
        .min_w_full()
        .flex()
        .items_center()
        .whitespace_nowrap()
        .pr_8()
        .border_l_2()
        .border_color(marca)
        .bg(fondo)
        .when_some(medida.ancho_hora, |d, ancho| {
            d.child(
                div()
                    .w(px(ancho))
                    .flex_none()
                    .pl_4()
                    .text_color(rgb(color::LOG_TENUE))
                    .child(l.hora.clone()),
            )
        })
        .child(
            div()
                .w(px(medida.ancho_numero))
                .flex_none()
                .pr_4()
                .text_right()
                .text_color(color_numero)
                .child(numero.to_string()),
        )
        .child(div().text_color(color_texto).child(texto));
    (fila, layout)
}

/// Byte del texto bajo el puntero; a la izquierda del texto da 0 y a la derecha, el final.
fn indice_en(layout: &TextLayout, posicion: Point<Pixels>, largo: usize) -> usize {
    layout
        .index_for_position(posicion)
        .unwrap_or_else(|i| i)
        .min(largo)
}

fn estilo_clase(clase: Clase) -> HighlightStyle {
    if let Clase::Ansi(e) = clase {
        // Atenuado sin color propio: el tono tenue del registro.
        let color = match (e.color, e.tenue) {
            (Some(hex), tenue) => Some(alfa(hex, if tenue { 0.6 } else { 1. })),
            (None, true) => Some(rgb(color::LOG_TENUE)),
            (None, false) => None,
        };
        return HighlightStyle {
            color: color.map(Into::into),
            font_weight: e.negrita.then_some(FontWeight::BOLD),
            font_style: e.cursiva.then_some(gpui::FontStyle::Italic),
            underline: e.subrayado.then_some(UnderlineStyle {
                thickness: px(1.),
                color: None,
                wavy: false,
            }),
            ..Default::default()
        };
    }
    let (hex, negrita) = match clase {
        Clase::Tenue => (color::LOG_TENUE, false),
        Clase::Etiqueta => (color::LOG_ETIQUETA, false),
        Clase::Url => (color::LOG_URL, false),
        Clase::Ruta => (color::LOG_RUTA, false),
        Clase::Cadena => (color::LOG_CADENA, false),
        Clase::Numero => (color::LOG_NUMERO, false),
        Clase::Metodo => (color::LOG_METODO, true),
        Clase::Info => (color::LOG_INFO, true),
        Clase::Exito => (color::LOG_EXITO, true),
        Clase::Aviso => (color::LOG_AVISO, true),
        Clase::Error => (color::LOG_ERROR, true),
        Clase::Ansi(_) => unreachable!("se trata arriba"),
    };
    HighlightStyle {
        color: Some(rgb(hex).into()),
        font_weight: negrita.then_some(FontWeight::BOLD),
        underline: (clase == Clase::Url).then(|| UnderlineStyle {
            thickness: px(1.),
            color: Some(alfa(hex, 0.4).into()),
            wavy: false,
        }),
        ..Default::default()
    }
}

/// `▸ 12 líneas más` tras una traza plegada (o `▾ ocultar 12` si está abierta).
fn boton_pliegue(inicio: usize, n: usize, abierto: bool, cx: &mut Context<Panel>) -> Stateful<Div> {
    let texto = if abierto {
        tr!("▾ ocultar {n}", "▾ hide {n}")
    } else {
        format!(
            "▸ {}",
            crate::formato::plural(
                n,
                t("línea más", "more line"),
                t("líneas más", "more lines")
            )
        )
    };
    div()
        .id(("pliegue", inicio))
        .flex_none()
        .ml_3()
        .px_1p5()
        .rounded(px(4.))
        .bg(alfa(color::ACENTO, 0.10))
        .border_1()
        .border_color(alfa(color::ACENTO, 0.22))
        .text_color(rgb(color::ACENTO_SUAVE))
        .cursor_pointer()
        .hover(|s| s.bg(alfa(color::ACENTO, 0.2)))
        // Que el clic no empiece una selección en la fila.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| this.alternar_pliegue(inicio, cx)))
        .child(texto)
}

/// Aparece al subir: vuelve al final y sigue otra vez la salida.
fn boton_ir_al_final(cx: &mut Context<Panel>) -> Stateful<Div> {
    div()
        .id("ir-al-final")
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .h(px(26.))
        .rounded_full()
        .bg(rgb(color::ELEVADO))
        .border_1()
        .border_color(alfa(color::ACENTO, 0.4))
        .shadow(crate::ui::sombra_tarjeta())
        .text_xs()
        .text_color(rgb(color::ACENTO_SUAVE))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(color::HOVER)))
        .child(t("↓  Ir al final", "↓  Jump to end"))
        .tooltip(crate::ui::pista(
            t("Ir al final y seguir", "Jump to end and follow"),
            Some("Ctrl End"),
        ))
        .on_click(cx.listener(|this, _, _, cx| this.ir_al_final(cx)))
}
