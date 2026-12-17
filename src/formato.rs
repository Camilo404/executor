//! Texto para mostrar: horas, duraciones, tamaños, rutas y plurales.

use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use gpui::SharedString;

use crate::{idioma::t, tr};

/// `HH:MM:SS` en la hora local.
pub fn hora_local(momento: SystemTime) -> String {
    let segundos = momento
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as libc::time_t;
    // SAFETY: localtime_r escribe en `tm`, que vive en esta pila.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { !libc::localtime_r(&segundos, &mut tm).is_null() };
    if !ok {
        return "--:--:--".into();
    }
    format!("{:02}:{:02}:{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec)
}

/// La hora local de ahora, `HH:MM:SS`. Se calcula una vez por segundo y por
/// hilo: las líneas que llegan en el mismo segundo comparten el texto.
pub fn hora_actual() -> SharedString {
    use std::cell::RefCell;
    thread_local! {
        static ULTIMA: RefCell<Option<(u64, SharedString)>> = const { RefCell::new(None) };
    }
    let ahora = SystemTime::now();
    let segundo = ahora.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    ULTIMA.with_borrow_mut(|ultima| match ultima {
        Some((s, hora)) if *s == segundo => hora.clone(),
        _ => {
            let hora: SharedString = hora_local(ahora).into();
            *ultima = Some((segundo, hora.clone()));
            hora
        }
    })
}

/// `20261217-103015`, para nombres de archivo.
pub fn marca_archivo(momento: SystemTime) -> String {
    let segundos = momento
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as libc::time_t;
    // SAFETY: localtime_r escribe en `tm`, que vive en esta pila.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&segundos, &mut tm).is_null() } {
        return segundos.to_string();
    }
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

/// `45s`, `3m 05s`, `2h 14m`, `3d 4h`.
pub fn duracion(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m {:02}s", s / 60, s % 60),
        3600..86400 => format!("{}h {:02}m", s / 3600, s % 3600 / 60),
        _ => format!("{}d {}h", s / 86400, s % 86400 / 3600),
    }
}

/// `hace 5s`, `hace 3 min`, `hace 2 h`.
pub fn hace(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..5 => t("ahora", "just now").into(),
        5..60 => tr!("hace {s}s", "{s}s ago"),
        60..3600 => tr!("hace {} min", "{} min ago", s / 60),
        3600..86400 => tr!("hace {} h", "{} h ago", s / 3600),
        _ => tr!("hace {} d", "{} d ago", s / 86400),
    }
}

/// `512 KB`, `84 MB`, `1.2 GB`.
pub fn bytes(n: u64) -> String {
    const KB: f64 = 1024.;
    let n = n as f64;
    if n < KB * KB {
        format!("{:.0} KB", n / KB)
    } else if n < KB * KB * KB {
        format!("{:.0} MB", n / KB / KB)
    } else {
        format!("{:.1} GB", n / KB / KB / KB)
    }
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
    fn formatos() {
        assert_eq!(duracion(Duration::from_secs(45)), "45s");
        assert_eq!(duracion(Duration::from_secs(185)), "3m 05s");
        assert_eq!(duracion(Duration::from_secs(7260)), "2h 01m");
        assert_eq!(duracion(Duration::from_secs(90000)), "1d 1h");
        assert_eq!(hace(Duration::from_secs(2)), "ahora");
        assert_eq!(hace(Duration::from_secs(150)), "hace 2 min");
        assert_eq!(bytes(512 * 1024), "512 KB");
        assert_eq!(bytes(84 * 1024 * 1024), "84 MB");
        assert_eq!(bytes(1288490188), "1.2 GB");
        assert_eq!(hora_local(SystemTime::now()).len(), 8);
        assert_eq!(hora_actual().len(), 8);
        assert_eq!(marca_archivo(SystemTime::now()).len(), 15);
    }
}
