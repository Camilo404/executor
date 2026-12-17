//! Lo que la app le pide al sistema: abrir la carpeta, una terminal o el editor,
//! medir cuánta CPU y memoria usa un grupo de procesos y dar formato a horas.

use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

// ---------------------------------------------------------------- abrir

/// Busca un ejecutable en el PATH.
pub fn en_path(nombre: &str) -> Option<PathBuf> {
    if nombre.contains('/') {
        let ruta = PathBuf::from(nombre);
        return ruta.is_file().then_some(ruta);
    }
    env::var_os("PATH").and_then(|path| {
        env::split_paths(&path)
            .map(|d| d.join(nombre))
            .find(|r| r.is_file())
    })
}

/// Lanza un programa sin esperar a que termine; un hilo recoge su salida para
/// no dejar procesos zombis.
fn lanzar(programa: &str, args: &[String], dir: &Path) -> Result<(), String> {
    let mut hijo = Command::new(programa)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo abrir {programa}: {e}"))?;
    thread::spawn(move || hijo.wait());
    Ok(())
}

/// Terminal del usuario: `$TERMINAL`, `xdg-terminal-exec` o la primera conocida.
fn terminal() -> Option<Vec<String>> {
    if let Ok(t) = env::var("TERMINAL") {
        let partes: Vec<String> = t.split_whitespace().map(String::from).collect();
        if partes.first().is_some_and(|p| en_path(p).is_some()) {
            return Some(partes);
        }
    }
    [
        "xdg-terminal-exec",
        "ghostty",
        "alacritty",
        "kitty",
        "foot",
        "wezterm",
        "gnome-terminal",
        "konsole",
        "xfce4-terminal",
        "xterm",
    ]
    .iter()
    .find(|t| en_path(t).is_some())
    .map(|t| vec![t.to_string()])
}

pub fn abrir_terminal(dir: &Path) -> Result<(), String> {
    let partes = terminal().ok_or("No se encontró ninguna terminal")?;
    lanzar(&partes[0], &partes[1..], dir)
}

/// Ejecuta `programa args` dentro de una terminal nueva.
fn en_terminal(dir: &Path, comando: &[String]) -> Result<(), String> {
    let partes = terminal().ok_or("No se encontró ninguna terminal")?;
    let mut args = partes[1..].to_vec();
    // Casi todas aceptan `-e`; xdg-terminal-exec y ghostty también entienden el comando suelto.
    match partes[0].rsplit('/').next() {
        Some("xdg-terminal-exec") => {}
        Some("gnome-terminal") => args.push("--".into()),
        _ => args.push("-e".into()),
    }
    args.extend(comando.iter().cloned());
    lanzar(&partes[0], &args, dir)
}

pub fn abrir_carpeta(dir: &Path) -> Result<(), String> {
    lanzar("xdg-open", &[dir.to_string_lossy().into_owned()], dir)
}

/// Editores gráficos conocidos y cómo pedirles una línea concreta.
const EDITORES: &[(&str, Salto)] = &[
    ("code", Salto::Goto),
    ("cursor", Salto::Goto),
    ("codium", Salto::Goto),
    ("zed", Salto::DosPuntos),
    ("zeditor", Salto::DosPuntos),
    ("subl", Salto::DosPuntos),
];

#[derive(Clone, Copy)]
enum Salto {
    /// `code -g archivo:línea:columna`
    Goto,
    /// `zed archivo:línea:columna`
    DosPuntos,
    /// `nvim +línea archivo`
    Mas,
}

/// Editor a usar: `$EXECUTOR_EDITOR`, un editor gráfico instalado o
/// `$VISUAL`/`$EDITOR` dentro de una terminal.
fn editor() -> Option<(Vec<String>, Salto, bool)> {
    if let Ok(e) = env::var("EXECUTOR_EDITOR") {
        let partes: Vec<String> = e.split_whitespace().map(String::from).collect();
        if partes.first().is_some_and(|p| en_path(p).is_some()) {
            let salto = salto_de(&partes[0]);
            let terminal = matches!(salto, Salto::Mas);
            return Some((partes, salto, terminal));
        }
    }
    if let Some((nombre, salto)) = EDITORES.iter().find(|(e, _)| en_path(e).is_some()) {
        return Some((vec![nombre.to_string()], *salto, false));
    }
    for var in ["VISUAL", "EDITOR"] {
        if let Ok(e) = env::var(var) {
            let partes: Vec<String> = e.split_whitespace().map(String::from).collect();
            if partes.first().is_some_and(|p| en_path(p).is_some()) {
                return Some((partes, Salto::Mas, true));
            }
        }
    }
    None
}

fn salto_de(programa: &str) -> Salto {
    let nombre = programa.rsplit('/').next().unwrap_or(programa);
    EDITORES
        .iter()
        .find(|(e, _)| *e == nombre)
        .map_or(Salto::Mas, |(_, s)| *s)
}

/// Abre un archivo (o carpeta) en el editor, en la línea y columna si se dan.
pub fn abrir_en_editor(
    dir: &Path,
    ruta: &Path,
    linea: Option<u32>,
    columna: Option<u32>,
) -> Result<(), String> {
    let (partes, salto, terminal) = editor().ok_or("No se encontró ningún editor")?;
    let ruta = ruta.to_string_lossy().into_owned();
    let mut args = partes[1..].to_vec();
    match (salto, linea) {
        (Salto::Goto, Some(l)) => {
            args.push("-g".into());
            args.push(format!("{ruta}:{l}:{}", columna.unwrap_or(1)));
        }
        (Salto::DosPuntos, Some(l)) => args.push(format!("{ruta}:{l}:{}", columna.unwrap_or(1))),
        (Salto::Mas, Some(l)) => {
            args.push(format!("+{l}"));
            args.push(ruta);
        }
        (_, None) => args.push(ruta),
    }
    if terminal {
        let mut comando = vec![partes[0].clone()];
        comando.extend(args);
        en_terminal(dir, &comando)
    } else {
        lanzar(&partes[0], &args, dir)
    }
}

/// Separa `src/main.rs:12:5` en ruta, línea y columna.
pub fn ruta_con_linea(texto: &str) -> (&str, Option<u32>, Option<u32>) {
    let texto = texto.trim_end_matches(':');
    let mut piezas = texto.rsplitn(3, ':');
    let ultima = piezas.next().unwrap_or(texto);
    let media = piezas.next();
    let primera = piezas.next();
    match (
        primera,
        media.and_then(|m| m.parse().ok()),
        ultima.parse().ok(),
    ) {
        (Some(ruta), Some(l), Some(c)) => (ruta, Some(l), Some(c)),
        _ => match (media, ultima.parse().ok()) {
            (Some(_), Some(l)) => (&texto[..texto.len() - ultima.len() - 1], Some(l), None),
            _ => (texto, None, None),
        },
    }
}

/// Resuelve una ruta vista en el registro contra la carpeta del proyecto.
pub fn resolver_ruta(dir: &Path, texto: &str) -> Option<PathBuf> {
    let texto = texto.trim_start_matches("file://");
    let ruta = if let Some(resto) = texto.strip_prefix("~/") {
        dirs::home_dir()?.join(resto)
    } else {
        let p = Path::new(texto);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            dir.join(p)
        }
    };
    ruta.exists().then_some(ruta)
}

// ---------------------------------------------------------------- recursos

/// Consumo de un grupo de procesos en un momento dado.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Uso {
    /// Tiempo de CPU acumulado, en ticks del reloj del kernel.
    pub ticks: u64,
    /// Memoria residente, en bytes.
    pub memoria: u64,
    pub procesos: usize,
}

/// Suma lo que usan todos los procesos cuyo grupo es `pgid`.
pub fn medir(pgid: i32) -> Option<Uso> {
    let pagina = pagina();
    let mut uso = Uso::default();
    for entrada in fs::read_dir("/proc").ok()?.flatten() {
        let nombre = entrada.file_name();
        let Some(pid) = nombre
            .to_str()
            .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
        else {
            continue;
        };
        let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
            continue;
        };
        if let Some((grupo, ticks, rss)) = leer_stat(&stat)
            && grupo == pgid
        {
            uso.ticks += ticks;
            uso.memoria += rss * pagina;
            uso.procesos += 1;
        }
    }
    (uso.procesos > 0).then_some(uso)
}

/// De `/proc/<pid>/stat` saca (grupo, utime + stime, rss en páginas). El nombre
/// del proceso va entre paréntesis y puede tener espacios, así que se corta en el último `)`.
fn leer_stat(stat: &str) -> Option<(i32, u64, u64)> {
    let resto = &stat[stat.rfind(')')? + 2..];
    let campos: Vec<&str> = resto.split_whitespace().collect();
    // Tras el nombre: estado(0) ppid(1) pgrp(2) … utime(11) stime(12) … rss(21).
    let grupo = campos.get(2)?.parse().ok()?;
    let utime: u64 = campos.get(11)?.parse().ok()?;
    let stime: u64 = campos.get(12)?.parse().ok()?;
    let rss = campos.get(21)?.parse().ok()?;
    Some((grupo, utime + stime, rss))
}

fn pagina() -> u64 {
    // SAFETY: sysconf solo lee una constante del sistema.
    let p = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if p > 0 { p as u64 } else { 4096 }
}

pub fn ticks_por_segundo() -> f64 {
    // SAFETY: sysconf solo lee una constante del sistema.
    let t = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if t > 0 { t as f64 } else { 100. }
}

/// Porcentaje de CPU entre dos medidas (100 % = un núcleo entero).
pub fn cpu(antes: &Uso, ahora: &Uso, intervalo: Duration) -> f32 {
    let segundos = intervalo.as_secs_f64();
    if segundos <= 0. {
        return 0.;
    }
    let ticks = ahora.ticks.saturating_sub(antes.ticks) as f64;
    (ticks / ticks_por_segundo() / segundos * 100.) as f32
}

/// Memoria total del equipo en bytes, para saber cuánto es mucho.
pub fn memoria_total() -> Option<u64> {
    let info = fs::read_to_string("/proc/meminfo").ok()?;
    let linea = info.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kb: u64 = linea.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

/// Puertos TCP en escucha del grupo de procesos, leyendo `/proc/net/tcp*` y los
/// sockets abiertos de cada proceso.
pub fn puertos(pgid: i32) -> Vec<u16> {
    let mut inodos: HashMap<u64, u16> = HashMap::new();
    for archivo in ["/proc/net/tcp", "/proc/net/tcp6"] {
        let Ok(texto) = fs::read_to_string(archivo) else {
            continue;
        };
        for linea in texto.lines().skip(1) {
            let campos: Vec<&str> = linea.split_whitespace().collect();
            // local_address(1) … st(3) … inode(9). 0A = LISTEN.
            if campos.get(3) != Some(&"0A") {
                continue;
            }
            let puerto = campos
                .get(1)
                .and_then(|d| d.rsplit(':').next())
                .and_then(|p| u16::from_str_radix(p, 16).ok());
            let inodo = campos.get(9).and_then(|i| i.parse().ok());
            if let (Some(p), Some(i)) = (puerto, inodo) {
                inodos.insert(i, p);
            }
        }
    }
    if inodos.is_empty() {
        return Vec::new();
    }
    let mut puertos = Vec::new();
    let Ok(entradas) = fs::read_dir("/proc") else {
        return puertos;
    };
    for entrada in entradas.flatten() {
        let nombre = entrada.file_name();
        let Some(pid) = nombre
            .to_str()
            .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
        else {
            continue;
        };
        let es_del_grupo = fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|s| leer_stat(&s))
            .is_some_and(|(g, _, _)| g == pgid);
        if !es_del_grupo {
            continue;
        }
        let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue;
        };
        for fd in fds.flatten() {
            let Ok(destino) = fs::read_link(fd.path()) else {
                continue;
            };
            let destino = destino.to_string_lossy();
            if let Some(inodo) = destino
                .strip_prefix("socket:[")
                .and_then(|r| r.strip_suffix(']'))
                .and_then(|i| i.parse::<u64>().ok())
                && let Some(&p) = inodos.get(&inodo)
                && !puertos.contains(&p)
            {
                puertos.push(p);
            }
        }
    }
    puertos.sort_unstable();
    puertos
}

// ---------------------------------------------------------------- formato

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
        0..5 => "ahora".into(),
        5..60 => format!("hace {s}s"),
        60..3600 => format!("hace {} min", s / 60),
        3600..86400 => format!("hace {} h", s / 3600),
        _ => format!("hace {} d", s / 86400),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separa_ruta_linea_y_columna() {
        assert_eq!(
            ruta_con_linea("src/main.rs:12:5"),
            ("src/main.rs", Some(12), Some(5))
        );
        assert_eq!(
            ruta_con_linea("src/main.rs:12"),
            ("src/main.rs", Some(12), None)
        );
        assert_eq!(
            ruta_con_linea("src/main.rs:12:"),
            ("src/main.rs", Some(12), None)
        );
        assert_eq!(ruta_con_linea("src/main.rs"), ("src/main.rs", None, None));
        assert_eq!(ruta_con_linea("/a/b.ts:x"), ("/a/b.ts:x", None, None));
    }

    #[test]
    fn resuelve_rutas_relativas() {
        let dir = tempfile::TempDir::new().unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        fs::write(dir.path().join("src/a.rs"), "").unwrap();
        assert_eq!(
            resolver_ruta(dir.path(), "./src/a.rs"),
            Some(dir.path().join("./src/a.rs"))
        );
        assert!(resolver_ruta(dir.path(), "src/no.rs").is_none());
    }

    #[test]
    fn lee_stat_con_espacios_en_el_nombre() {
        let stat = "1234 (mi (raro) proc) S 1 999 999 0 -1 4194560 100 0 0 0 7 3 0 0 20 0 1 0 5 1000 25 18446744073709551615";
        assert_eq!(leer_stat(stat), Some((999, 10, 25)));
    }

    #[test]
    fn mide_su_propio_grupo() {
        // SAFETY: getpgrp no tiene efectos.
        let grupo = unsafe { libc::getpgrp() };
        let uso = medir(grupo).expect("el proceso de pruebas existe");
        assert!(uso.memoria > 0 && uso.procesos >= 1);
    }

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
        assert_eq!(marca_archivo(SystemTime::now()).len(), 15);
    }

    #[test]
    fn cpu_entre_medidas() {
        let antes = Uso {
            ticks: 0,
            ..Default::default()
        };
        let ahora = Uso {
            ticks: ticks_por_segundo() as u64,
            ..Default::default()
        };
        let pct = cpu(&antes, &ahora, Duration::from_secs(2));
        assert!((pct - 50.).abs() < 0.01);
    }
}
