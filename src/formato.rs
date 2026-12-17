//! Texto para mostrar: horas, duraciones, tamaños, rutas y plurales.

use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use gpui::SharedString;

use crate::{idioma::t, tr};

/// Una fecha y hora local, ya separada en sus partes.
struct Local {
    anio: i32,
    mes: u32,
    dia: u32,
    hora: u32,
    minuto: u32,
    segundo: u32,
}

/// `momento` en la zona horaria del sistema.
#[cfg(unix)]
fn local(momento: SystemTime) -> Option<Local> {
    let segundos = momento
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as libc::time_t;
    // SAFETY: localtime_r escribe en `tm`, que vive en esta pila.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&segundos, &mut tm).is_null() } {
        return None;
    }
    Some(Local {
        anio: tm.tm_year + 1900,
        mes: (tm.tm_mon + 1) as u32,
        dia: tm.tm_mday as u32,
        hora: tm.tm_hour as u32,
        minuto: tm.tm_min as u32,
        segundo: tm.tm_sec as u32,
    })
}

/// `momento` en la zona horaria del sistema.
#[cfg(windows)]
fn local(momento: SystemTime) -> Option<Local> {
    use windows_sys::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    };
    // FILETIME cuenta intervalos de 100 ns desde 1601.
    const DE_1601_A_1970: u64 = 116_444_736_000_000_000;
    let desde_1970 = momento.duration_since(UNIX_EPOCH).ok()?;
    let intervalos = DE_1601_A_1970 + (desde_1970.as_nanos() / 100) as u64;
    let archivo = FILETIME {
        dwLowDateTime: intervalos as u32,
        dwHighDateTime: (intervalos >> 32) as u32,
    };
    // SAFETY: las estructuras son de datos planos y viven en esta pila.
    let (mut utc, mut local): (SYSTEMTIME, SYSTEMTIME) = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        FileTimeToSystemTime(&archivo, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0
    };
    ok.then(|| Local {
        anio: i32::from(local.wYear),
        mes: u32::from(local.wMonth),
        dia: u32::from(local.wDay),
        hora: u32::from(local.wHour),
        minuto: u32::from(local.wMinute),
        segundo: u32::from(local.wSecond),
    })
}

/// `HH:MM:SS` en la hora local.
pub fn hora_local(momento: SystemTime) -> String {
    match local(momento) {
        Some(l) => format!("{:02}:{:02}:{:02}", l.hora, l.minuto, l.segundo),
        None => "--:--:--".into(),
    }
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

/// `hoy 18:02`, `ayer 18:02` o `17 dic 18:02`, en la hora local.
pub fn fecha_corta(momento: SystemTime) -> String {
    let (Some(l), Some(hoy)) = (local(momento), local(SystemTime::now())) else {
        return hora_local(momento);
    };
    let hora = format!("{:02}:{:02}", l.hora, l.minuto);
    let ayer = local(SystemTime::now() - Duration::from_secs(86_400));
    let mismo_dia = |o: &Local| (o.anio, o.mes, o.dia) == (l.anio, l.mes, l.dia);
    if mismo_dia(&hoy) {
        tr!("hoy {hora}", "today {hora}")
    } else if ayer.as_ref().is_some_and(mismo_dia) {
        tr!("ayer {hora}", "yesterday {hora}")
    } else {
        const MESES_ES: [&str; 12] = [
            "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
        ];
        const MESES_EN: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let i = (l.mes as usize).clamp(1, 12) - 1;
        tr!(
            "{} {} {hora}",
            "{} {} {hora}",
            l.dia,
            if crate::idioma::es_espanol() {
                MESES_ES[i]
            } else {
                MESES_EN[i]
            }
        )
    }
}

/// `20261217-103015`, para nombres de archivo.
pub fn marca_archivo(momento: SystemTime) -> String {
    match local(momento) {
        Some(l) => format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            l.anio, l.mes, l.dia, l.hora, l.minuto, l.segundo
        ),
        None => momento
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
            .to_string(),
    }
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
/// Como [`duracion`], pero con décimas por debajo de 10 s: `2,4s` (`2.4s` en inglés).
pub fn duracion_precisa(d: Duration) -> String {
    if d.as_secs() >= 10 {
        return duracion(d);
    }
    let texto = format!("{:.1}s", d.as_secs_f32());
    if crate::idioma::es_espanol() {
        texto.replace('.', ",")
    } else {
        texto
    }
}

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
        Some(resto) => format!("~{}{}", std::path::MAIN_SEPARATOR, resto.display()),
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
        // Los tests no cambian el idioma: queda el español, el de por defecto.
        assert_eq!(duracion_precisa(Duration::from_millis(2380)), "2,4s");
        assert_eq!(duracion_precisa(Duration::from_millis(12_400)), "12s");
        assert_eq!(hace(Duration::from_secs(2)), "ahora");
        assert_eq!(hace(Duration::from_secs(150)), "hace 2 min");
        assert_eq!(bytes(512 * 1024), "512 KB");
        assert_eq!(bytes(84 * 1024 * 1024), "84 MB");
        assert_eq!(bytes(1288490188), "1.2 GB");
        assert_eq!(hora_local(SystemTime::now()).len(), 8);
        assert_eq!(hora_actual().len(), 8);
        assert_eq!(marca_archivo(SystemTime::now()).len(), 15);
    }

    #[test]
    fn la_hora_y_la_marca_coinciden() {
        // Un momento fijo con minutos y segundos que no dependen de la zona horaria
        // (las zonas se desplazan en múltiplos de 15 min).
        let momento = UNIX_EPOCH + Duration::from_secs(1_780_999_200 + 7 * 60 + 9);
        let hora = hora_local(momento);
        let marca = marca_archivo(momento);
        assert_eq!(&marca[9..], hora.replace(':', ""));
        assert!(hora.ends_with(":09"), "{hora}");
        assert!(marca.starts_with("2026"), "{marca}");
    }
}
