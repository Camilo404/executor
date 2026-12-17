//! Colores y piezas visuales reutilizables: botones, teclas, chips, avatares…

use std::{path::Path, time::Duration};

use gpui::{
    Animation, AnimationExt, AnyElement, Background, BoxShadow, Div, ElementId, FontWeight, Rgba,
    SharedString, Stateful, div, linear_color_stop, linear_gradient, prelude::*, pulsating_between,
    px, rgb,
};

pub mod color {
    pub const FONDO: u32 = 0x0d0f15;
    pub const LATERAL: u32 = 0x090a0f;
    pub const SUPERFICIE: u32 = 0x13151d;
    pub const TARJETA_TINTE: u32 = 0x1a1c2e;
    pub const ELEVADO: u32 = 0x1b1e29;
    pub const HOVER: u32 = 0x232736;
    pub const ARRASTRE: u32 = 0x151834;
    pub const BORDE_SUAVE: u32 = 0x1c1f2b;
    pub const BORDE: u32 = 0x2a2f40;
    pub const BORDE_FUERTE: u32 = 0x3a4056;
    pub const LOGS: u32 = 0x08090d;
    pub const TEXTO: u32 = 0xeceef5;
    pub const SECUNDARIO: u32 = 0xa4aabd;
    pub const TENUE: u32 = 0x6b7288;
    pub const ACENTO: u32 = 0x7c8cff;
    pub const ACENTO_2: u32 = 0xc084fc;
    pub const ACENTO_SUAVE: u32 = 0xb4bdff;
    pub const VERDE: u32 = 0x4ade80;
    pub const AMARILLO: u32 = 0xfbbf24;
    pub const ROJO: u32 = 0xf87171;
    pub const BLANCO: u32 = 0xffffff;
    pub const NEGRO: u32 = 0x000000;

    // Registro
    pub const LOG_TEXTO: u32 = 0xc9cedd;
    pub const LOG_TENUE: u32 = 0x5f667c;
    pub const LOG_NUMERO_LINEA: u32 = 0x343a4d;
    pub const LOG_STDERR: u32 = 0x7a3a46;
    pub const LOG_ETIQUETA: u32 = 0xc4a7ff;
    pub const LOG_URL: u32 = 0x67e8f9;
    pub const LOG_RUTA: u32 = 0x93a7ff;
    pub const LOG_CADENA: u32 = 0xf9a8d4;
    pub const LOG_NUMERO: u32 = 0xfdba74;
    pub const LOG_METODO: u32 = 0x93c5fd;
    pub const LOG_INFO: u32 = 0x60a5fa;
    pub const LOG_EXITO: u32 = 0x4ade80;
    pub const LOG_ERROR: u32 = 0xf87171;
    pub const LOG_ERROR_TEXTO: u32 = 0xfecaca;
    pub const LOG_AVISO: u32 = 0xfbbf24;
    pub const LOG_AVISO_TEXTO: u32 = 0xfde68a;
    pub const LOG_COINCIDENCIA: u32 = 0xfacc15;
    pub const LOG_COINCIDENCIA_ACTUAL: u32 = 0xfb923c;
}

#[derive(Clone, Copy)]
pub enum Tono {
    Primario,
    Peligro,
    Neutro,
    Fantasma,
}

pub fn alfa(hex: u32, a: f32) -> Rgba {
    Rgba { a, ..rgb(hex) }
}

pub fn degradado(desde: u32, hasta: u32) -> Background {
    linear_gradient(
        135.,
        linear_color_stop(rgb(desde), 0.),
        linear_color_stop(rgb(hasta), 1.),
    )
}

pub fn resplandor(hex: u32, opacidad: f32, desenfoque: f32, y: f32) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(y), alfa(hex, opacidad).into()).blur_radius(px(desenfoque))]
}

pub fn sombra_tarjeta() -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(10.), alfa(color::NEGRO, 0.35).into()).blur_radius(px(30.))]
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
    let base = div()
        .id(id.into())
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
        .font_weight(FontWeight::MEDIUM)
        .child(texto.into());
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

pub fn boton_icono(id: impl Into<ElementId>, icono: &'static str, tono: Tono) -> Stateful<Div> {
    boton(id, icono, tono)
        .size(px(24.))
        .px_0()
        .text_size(px(9.))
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

/// Cuadro con las iniciales del proyecto y un degradado que depende del nombre.
pub fn avatar(nombre: &str, tamano: f32) -> Div {
    let hash = nombre.bytes().fold(0x811c_9dc5_u32, |a, b| {
        (a ^ b as u32).wrapping_mul(0x0100_0193)
    });
    let (desde, hasta) = PALETAS[hash as usize % PALETAS.len()];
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

pub fn sin_esquema(url: &str) -> &str {
    url.split_once("://").map_or(url, |(_, resto)| resto)
}

/// Ruta con `~` en lugar de la carpeta personal.
pub fn ruta_corta(ruta: &Path) -> String {
    match dirs::home_dir().and_then(|casa| ruta.strip_prefix(casa).ok().map(Path::to_path_buf)) {
        Some(resto) => format!("~/{}", resto.display()),
        None => ruta.display().to_string(),
    }
}

/// Familia monoespaciada que el sistema usa por defecto (vía fontconfig).
pub fn fuente_monoespaciada() -> String {
    std::process::Command::new("fc-match")
        .args(["-f", "%{family[0]}", "monospace"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .filter(|f| !f.trim().is_empty())
        .unwrap_or_else(|| "DejaVu Sans Mono".into())
}

/// `1 línea` / `3 líneas`.
pub fn plural(n: usize, singular: &str, plural: &str) -> String {
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{n} {plural}")
    }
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
