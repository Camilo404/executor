//! Botones, teclas, chips, insignias, interruptores, avatares y el logo.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, AnyView, App, Context, Div, ElementId, FontWeight,
    SharedString, Stateful, Window, div, prelude::*, pulsating_between, px, rgb,
};

use super::iconos::{Icono, icono};
use super::tema::{alfa, color, degradado, resplandor};

#[derive(Clone, Copy)]
pub enum Tono {
    Primario,
    Peligro,
    Neutro,
    Fantasma,
}

pub fn boton(
    id: impl Into<ElementId>,
    texto: impl Into<SharedString>,
    tono: Tono,
) -> Stateful<Div> {
    boton_si(true, id, texto, tono)
}

/// Botón que, si no está habilitado, se ve apagado y no reacciona al mouse.
pub fn boton_si(
    habilitado: bool,
    id: impl Into<ElementId>,
    texto: impl Into<SharedString>,
    tono: Tono,
) -> Stateful<Div> {
    base_boton(habilitado, id, tono).child(texto.into())
}

/// Botón con un icono delante del texto.
pub fn boton_con(
    id: impl Into<ElementId>,
    simbolo: Icono,
    texto: impl Into<SharedString>,
    tono: Tono,
) -> Stateful<Div> {
    boton_con_si(true, id, simbolo, texto, tono)
}

/// [`boton_con`] que, si no está habilitado, se ve apagado.
pub fn boton_con_si(
    habilitado: bool,
    id: impl Into<ElementId>,
    simbolo: Icono,
    texto: impl Into<SharedString>,
    tono: Tono,
) -> Stateful<Div> {
    base_boton(habilitado, id, tono)
        .gap_1p5()
        .child(icono_de_boton(simbolo, 13., habilitado, tono))
        .child(texto.into())
}

/// Botón cuadrado de `lado` píxeles con solo un icono (el nombre va en el tooltip).
pub fn boton_icono(
    id: impl Into<ElementId>,
    simbolo: Icono,
    lado: f32,
    tono: Tono,
) -> Stateful<Div> {
    base_boton(true, id, tono)
        .size(px(lado))
        .px_0()
        .child(icono_de_boton(simbolo, (lado * 0.5).round(), true, tono))
}

/// El icono de un botón, con el mismo color que su texto también al pasar el mouse.
fn icono_de_boton(simbolo: Icono, tamano: f32, habilitado: bool, tono: Tono) -> gpui::Svg {
    let (normal, encima) = if !habilitado {
        (color::TENUE, color::TENUE)
    } else {
        match tono {
            Tono::Primario => (color::BLANCO, color::BLANCO),
            Tono::Peligro => (color::ROJO, color::ROJO),
            Tono::Neutro => (color::TEXTO, color::TEXTO),
            Tono::Fantasma => (color::SECUNDARIO, color::TEXTO),
        }
    };
    icono(simbolo, tamano, rgb(normal)).group_hover(GRUPO_BOTON, move |s| s.text_color(rgb(encima)))
}

const GRUPO_BOTON: &str = "boton";

fn base_boton(habilitado: bool, id: impl Into<ElementId>, tono: Tono) -> Stateful<Div> {
    let base = div()
        .id(id.into())
        .group(GRUPO_BOTON)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(28.))
        .px_3()
        .rounded_lg()
        .border_1()
        .text_xs()
        .font_weight(FontWeight::MEDIUM);
    if !habilitado {
        return base
            .bg(rgb(color::ELEVADO))
            .border_color(rgb(color::BORDE_SUAVE))
            .text_color(rgb(color::TENUE))
            .opacity(0.6);
    }
    let base = base.cursor_pointer().active(|s| s.opacity(0.8));
    match tono {
        Tono::Primario => base
            .bg(degradado(color::ACENTO, color::ACENTO_2))
            .border_color(alfa(color::BLANCO, 0.15))
            .text_color(rgb(color::BLANCO))
            .shadow(resplandor(color::ACENTO, 0.35, 16., 4.))
            .hover(|s| s.opacity(0.92)),
        Tono::Peligro => base
            .bg(alfa(color::ROJO, 0.12))
            .border_color(alfa(color::ROJO, 0.30))
            .text_color(rgb(color::ROJO))
            .hover(|s| s.bg(alfa(color::ROJO, 0.20))),
        Tono::Neutro => base
            .bg(rgb(color::ELEVADO))
            .border_color(rgb(color::BORDE))
            .text_color(rgb(color::TEXTO))
            .hover(|s| {
                s.bg(rgb(color::HOVER))
                    .border_color(rgb(color::BORDE_FUERTE))
            }),
        Tono::Fantasma => base
            .border_color(alfa(color::BLANCO, 0.))
            .text_color(rgb(color::SECUNDARIO))
            .hover(|s| s.bg(rgb(color::ELEVADO)).text_color(rgb(color::TEXTO))),
    }
}

/// Botón cuadrado de la barra del registro con solo un icono; `activo` lo
/// deja resaltado y `hex`, si se da, le pone ese color.
pub fn boton_barra_icono(
    id: impl Into<ElementId>,
    simbolo: Icono,
    activo: bool,
    hex: Option<u32>,
) -> Stateful<Div> {
    let (normal, encima) = match hex {
        Some(hex) => (hex, hex),
        None if activo => (color::ACENTO_SUAVE, color::ACENTO_SUAVE),
        None => (color::SECUNDARIO, color::TEXTO),
    };
    div()
        .id(id.into())
        .group(GRUPO_BOTON)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(24.))
        .rounded_md()
        .cursor_pointer()
        .when(activo, |d| d.bg(alfa(color::ACENTO, 0.14)))
        .when(!activo, |d| d.hover(|s| s.bg(rgb(color::ELEVADO))))
        .child(
            icono(simbolo, 14., rgb(normal))
                .group_hover(GRUPO_BOTON, move |s| s.text_color(rgb(encima))),
        )
}

/// Botón pequeño de la barra del registro; `activo` lo deja resaltado.
pub fn boton_barra(
    id: impl Into<ElementId>,
    texto: impl Into<SharedString>,
    activo: bool,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex_none()
        .flex()
        .items_center()
        .gap_1p5()
        .h(px(22.))
        .px_2()
        .rounded_md()
        .text_xs()
        .cursor_pointer()
        .when(activo, |d| {
            d.bg(alfa(color::ACENTO, 0.14))
                .text_color(rgb(color::ACENTO_SUAVE))
        })
        .when(!activo, |d| {
            d.text_color(rgb(color::SECUNDARIO))
                .hover(|s| s.bg(rgb(color::ELEVADO)).text_color(rgb(color::TEXTO)))
        })
        .child(texto.into())
}

/// Botón de la barra del registro con icono, texto y un color propio (rojo
/// para los errores, por ejemplo).
pub fn boton_barra_de(
    id: impl Into<ElementId>,
    simbolo: Icono,
    texto: impl Into<SharedString>,
    hex: u32,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .group(GRUPO_BOTON)
        .flex_none()
        .flex()
        .items_center()
        .gap_1p5()
        .h(px(24.))
        .px_2()
        .rounded_md()
        .text_xs()
        .cursor_pointer()
        .text_color(alfa(hex, 0.85))
        .hover(move |s| s.bg(alfa(hex, 0.12)).text_color(rgb(hex)))
        .child(
            icono(simbolo, 13., alfa(hex, 0.85))
                .group_hover(GRUPO_BOTON, move |s| s.text_color(rgb(hex))),
        )
        .child(texto.into())
}

/// Atajo de teclado, como un `<kbd>`.
pub fn tecla(texto: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .px_1()
        .rounded(px(4.))
        .border_1()
        .border_color(alfa(color::BLANCO, 0.14))
        .bg(alfa(color::BLANCO, 0.06))
        .text_size(px(10.))
        .line_height(px(15.))
        .child(texto.into())
}

/// El cartelito que aparece al dejar el mouse encima: qué hace y, si tiene,
/// su atajo. Los atajos no se dibujan en pantalla; viven aquí y en la ayuda (F1).
struct Pista {
    texto: SharedString,
    teclas: Option<&'static str>,
}

impl Render for Pista {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(color::ELEVADO))
            .border_1()
            .border_color(rgb(color::BORDE))
            .shadow(super::tema::sombra_tarjeta())
            .text_size(px(11.))
            .text_color(rgb(color::TEXTO))
            .child(self.texto.clone())
            .children(
                self.teclas
                    .map(|t| div().text_color(rgb(color::TENUE)).child(t)),
            )
    }
}

/// Para `.tooltip(…)`: `boton(…).tooltip(pista("Ejecutar", Some("F5")))`.
pub fn pista(
    texto: impl Into<SharedString>,
    teclas: Option<&'static str>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let texto = texto.into();
    move |_, cx| {
        let texto = texto.clone();
        cx.new(|_| Pista { texto, teclas }).into()
    }
}

pub fn etiqueta_seccion(texto: &'static str) -> Div {
    div()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(color::TENUE))
        .child(texto)
}

pub fn chip(texto: impl Into<SharedString>) -> Div {
    chip_de(texto, color::ACENTO, color::ACENTO_SUAVE)
}

pub fn chip_de(texto: impl Into<SharedString>, fondo: u32, letra: u32) -> Div {
    div()
        .flex_none()
        .px_2()
        .py_0p5()
        .rounded_md()
        .bg(alfa(fondo, 0.10))
        .border_1()
        .border_color(alfa(fondo, 0.22))
        .text_size(px(10.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(letra))
        .child(texto.into())
}

/// Numerito redondo, como el de los mensajes sin leer.
pub fn insignia(n: usize, hex: u32) -> Div {
    div()
        .flex_none()
        .min_w(px(16.))
        .h(px(16.))
        .px_1()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(alfa(hex, 0.18))
        .border_1()
        .border_color(alfa(hex, 0.4))
        .text_size(px(9.5))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(hex))
        .child(if n > 99 {
            "99+".to_string()
        } else {
            n.to_string()
        })
}

pub fn punto(hex: u32) -> Div {
    div().size_2().flex_none().rounded_full().bg(rgb(hex))
}

/// Punto de color; si hay `periodo` (en ms), late.
pub fn indicador(hex: u32, periodo: Option<u64>, id: impl Into<ElementId>) -> AnyElement {
    let Some(periodo) = periodo else {
        return punto(hex).into_any_element();
    };
    punto(hex)
        .shadow(resplandor(hex, 0.7, 8., 0.))
        .with_animation(
            id,
            Animation::new(Duration::from_millis(periodo))
                .repeat()
                .with_easing(pulsating_between(0.35, 1.)),
            |d, t| d.opacity(t),
        )
        .into_any_element()
}

/// Minigráfica de barras: `valores` entre 0 y 1, de la más vieja a la más
/// nueva. Siempre ocupa `huecos` barras; si hay menos valores, se alinean a la
/// derecha. Las barras viejas se ven más apagadas.
pub fn minigrafica(valores: &[f32], huecos: usize, hex: u32) -> Div {
    const ALTO: f32 = 20.;
    let vacios = huecos.saturating_sub(valores.len());
    let n = valores.len().max(1) as f32;
    div()
        .flex_1()
        .min_w_0()
        .max_w(px(huecos as f32 * 3.))
        .flex()
        .items_end()
        .gap(px(1.))
        .h(px(ALTO))
        .children((0..vacios).map(|_| {
            div()
                .flex_1()
                .min_w(px(1.))
                .h(px(1.))
                .rounded(px(1.))
                .bg(alfa(color::BORDE, 0.6))
        }))
        .children(valores.iter().enumerate().map(|(i, v)| {
            let alto = (v.clamp(0., 1.) * ALTO).max(1.5);
            div()
                .flex_1()
                .min_w(px(1.))
                .h(px(alto))
                .rounded(px(1.))
                .bg(alfa(hex, 0.3 + 0.7 * (i as f32 + 1.) / n))
        }))
}

/// Recuadro de una métrica: etiqueta arriba, valor abajo y, si hay, una
/// minigráfica que ocupa el resto, pegada a la derecha.
pub fn tarjeta_metrica(
    etiqueta: &'static str,
    valor: impl IntoElement,
    hex: u32,
    grafica: Option<Div>,
) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap_3()
        .h(px(46.))
        .px_3()
        .rounded_lg()
        .bg(alfa(color::NEGRO, 0.22))
        .border_1()
        .border_color(rgb(color::BORDE_SUAVE))
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(9.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(color::TENUE))
                        .child(etiqueta),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(hex))
                        .child(valor),
                ),
        )
        .children(grafica.map(|g| div().flex_1().min_w_0().flex().justify_end().child(g)))
}

/// Interruptor de encendido/apagado.
pub fn interruptor(activo: bool) -> Div {
    div()
        .w(px(26.))
        .h(px(15.))
        .flex_none()
        .flex()
        .items_center()
        .p(px(2.))
        .rounded_full()
        .when(activo, |d| {
            d.justify_end()
                .bg(degradado(color::ACENTO, color::ACENTO_2))
        })
        .when(!activo, |d| d.justify_start().bg(rgb(color::BORDE)))
        .child(div().size(px(11.)).rounded_full().bg(rgb(color::BLANCO)))
}

/// Fila con interruptor, título y explicación.
pub fn opcion(
    id: impl Into<ElementId>,
    activo: bool,
    titulo: &'static str,
    detalle: &'static str,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap_2p5()
        .px_2()
        .py_1p5()
        .rounded_lg()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(color::ELEVADO)))
        .child(interruptor(activo))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .child(titulo),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(color::TENUE))
                        .child(detalle),
                ),
        )
}

/// Caja con borde para un campo de texto.
pub fn caja_campo(enfocado: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .h(px(28.))
        .px_2p5()
        .rounded_lg()
        .bg(rgb(color::LOGS))
        .border_1()
        .text_xs()
        .when(enfocado, |d| {
            d.border_color(alfa(color::ACENTO, 0.7))
                .shadow(resplandor(color::ACENTO, 0.25, 8., 0.))
        })
        .when(!enfocado, |d| d.border_color(rgb(color::BORDE)))
}

const PALETAS: [(u32, u32); 8] = [
    (0x7c8cff, 0xc084fc),
    (0x22d3ee, 0x6366f1),
    (0x34d399, 0x0ea5e9),
    (0xf472b6, 0xfb923c),
    (0xfbbf24, 0xf87171),
    (0xa78bfa, 0xf472b6),
    (0x2dd4bf, 0x84cc16),
    (0x60a5fa, 0x22d3ee),
];

/// Los colores del degradado del avatar: siempre los mismos para un nombre.
fn colores_de(nombre: &str) -> (u32, u32) {
    let hash = nombre.bytes().fold(0x811c_9dc5_u32, |a, b| {
        (a ^ b as u32).wrapping_mul(0x0100_0193)
    });
    PALETAS[hash as usize % PALETAS.len()]
}

/// Cuadro con las iniciales del proyecto y un degradado que depende del nombre.
pub fn avatar(nombre: &str, tamano: f32) -> Div {
    let (desde, hasta) = colores_de(nombre);
    div()
        .size(px(tamano))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(tamano * 0.28))
        .bg(degradado(desde, hasta))
        .border_1()
        .border_color(alfa(color::BLANCO, 0.15))
        .text_size(px(tamano * 0.38))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(color::BLANCO))
        .child(iniciales(nombre))
}

/// Icono de un grupo: los colores de sus cuatro primeros proyectos en una
/// cuadrícula de 2 × 2, como una carpeta de apps. Las celdas sin proyecto quedan vacías.
pub fn icono_grupo(nombres: &[SharedString], tamano: f32) -> Div {
    const HUECO: f32 = 2.;
    // El borde (1 px por lado) y un margen de 4 px alrededor de la cuadrícula.
    let celda = ((tamano - 2. - 8. - HUECO) / 2.).max(3.);
    let cuadro = |i: usize| {
        let c = div().size(px(celda)).flex_none().rounded(px(celda * 0.32));
        match nombres.get(i) {
            Some(nombre) => {
                let (desde, hasta) = colores_de(nombre);
                c.bg(degradado(desde, hasta))
            }
            None => c.bg(alfa(color::BORDE, 0.55)),
        }
    };
    let fila = |a: usize| {
        div()
            .flex()
            .gap(px(HUECO))
            .child(cuadro(a))
            .child(cuadro(a + 1))
    };
    div()
        .size(px(tamano))
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(HUECO))
        .rounded(px(tamano * 0.28))
        .bg(rgb(color::ELEVADO))
        .border_1()
        .border_color(rgb(color::BORDE))
        .child(fila(0))
        .child(fila(2))
}

pub fn iniciales(nombre: &str) -> String {
    let partes: Vec<&str> = nombre
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    let letras: String = match partes.as_slice() {
        [] => "?".into(),
        [una] => una.chars().take(2).collect(),
        [a, b, ..] => a.chars().take(1).chain(b.chars().take(1)).collect(),
    };
    letras.to_uppercase()
}

pub fn logo(tamano: f32, fuente_mono: SharedString) -> Div {
    div()
        .size(px(tamano))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(tamano * 0.28))
        .bg(degradado(color::ACENTO, color::ACENTO_2))
        .border_1()
        .border_color(alfa(color::BLANCO, 0.2))
        .shadow(resplandor(color::ACENTO, 0.45, tamano * 0.6, tamano * 0.12))
        .font_family(fuente_mono)
        .font_weight(FontWeight::BOLD)
        .text_size(px(tamano * 0.4))
        .text_color(rgb(color::BLANCO))
        .child(">_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iniciales_de_nombres() {
        assert_eq!(iniciales("executor"), "EX");
        assert_eq!(iniciales("mi-proyecto"), "MP");
        assert_eq!(iniciales("ñandú_web"), "ÑW");
        assert_eq!(iniciales("--"), "?");
    }
}
