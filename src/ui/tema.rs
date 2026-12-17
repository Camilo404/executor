//! Colores, transparencias, degradados, sombras y la fuente monoespaciada.

use gpui::{Background, BoxShadow, Rgba, linear_color_stop, linear_gradient, px, rgb};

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

/// Familia monoespaciada para el registro: Cascadia Mono (la de Windows
/// Terminal) si está instalada, si no Consolas, que viene con Windows.
#[cfg(windows)]
pub fn fuente_monoespaciada() -> String {
    let fuentes = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| r"C:\Windows".into())
        .join("Fonts");
    let locales = dirs::data_local_dir().map(|d| d.join(r"Microsoft\Windows\Fonts"));
    let hay_cascadia = std::iter::once(fuentes)
        .chain(locales)
        .any(|d| d.join("CascadiaMono.ttf").exists());
    if hay_cascadia {
        "Cascadia Mono".into()
    } else {
        "Consolas".into()
    }
}

/// Familia monoespaciada que el sistema usa por defecto (vía fontconfig).
#[cfg(not(windows))]
pub fn fuente_monoespaciada() -> String {
    std::process::Command::new("fc-match")
        .args(["-f", "%{family[0]}", "monospace"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .filter(|f| !f.trim().is_empty())
        .unwrap_or_else(|| "DejaVu Sans Mono".into())
}
