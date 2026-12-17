//! Arranca y detiene comandos en su propio grupo de procesos, y entrega su salida
//! línea a línea por un canal.

use std::{
    io::{self, BufRead, BufReader, Read},
    os::unix::process::{CommandExt, ExitStatusExt},
    path::Path,
    process::{Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

/// Grupos de procesos en marcha, para poder detenerlos todos al salir.
static ACTIVOS: Mutex<Vec<i32>> = Mutex::new(Vec::new());

pub fn activos() -> Vec<i32> {
    ACTIVOS.lock().map(|a| a.clone()).unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fin {
    Codigo(i32),
    Senal(i32),
}

pub enum Evento {
    Salida { texto: String, error: bool },
    Termino(Fin),
}

pub struct Ejecucion {
    /// Id del grupo de procesos: el shell y todo lo que lance.
    pub pgid: i32,
    pub eventos: UnboundedReceiver<Evento>,
}

/// Ejecuta `linea` en un login shell del usuario, para que cargue su PATH
/// (mise, nvm, etc.) y respete las versiones fijadas en la carpeta.
pub fn iniciar(dir: &Path, linea: &str, entorno: &[(String, String)]) -> io::Result<Ejecucion> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    let mut hijo = Command::new(shell)
        .arg("-lc")
        .arg(linea)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("NO_COLOR", "1")
        .env("FORCE_COLOR", "0")
        .env("BROWSER", "none")
        .env("PYTHONUNBUFFERED", "1")
        .envs(entorno.iter().map(|(k, v)| (k, v)))
        .process_group(0)
        .spawn()?;
    let pgid = hijo.id() as i32;
    if let Ok(mut activos) = ACTIVOS.lock() {
        activos.push(pgid);
    }
    let (tx, rx) = unbounded();
    let lectores = [
        leer(hijo.stdout.take().expect("stdout"), false, tx.clone()),
        leer(hijo.stderr.take().expect("stderr"), true, tx.clone()),
    ];
    thread::spawn(move || {
        let fin = match hijo.wait() {
            Ok(estado) => estado
                .code()
                .map(Fin::Codigo)
                .or(estado.signal().map(Fin::Senal))
                .unwrap_or(Fin::Codigo(-1)),
            Err(_) => Fin::Codigo(-1),
        };
        // Esperar a los lectores para no perder las últimas líneas.
        for lector in lectores {
            let _ = lector.join();
        }
        if let Ok(mut activos) = ACTIVOS.lock() {
            activos.retain(|&p| p != pgid);
        }
        let _ = tx.unbounded_send(Evento::Termino(fin));
    });
    Ok(Ejecucion { pgid, eventos: rx })
}

fn leer(
    fuente: impl Read + Send + 'static,
    error: bool,
    tx: UnboundedSender<Evento>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut lector = BufReader::new(fuente);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match lector.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let texto = limpiar(&String::from_utf8_lossy(&buf));
                    if tx.unbounded_send(Evento::Salida { texto, error }).is_err() {
                        break;
                    }
                }
            }
        }
    })
}

/// Detiene el grupo como lo haría Ctrl+C. Si sigue vivo, escala a SIGTERM y luego a SIGKILL.
pub fn detener(pgid: i32) {
    senal(pgid, libc::SIGINT);
    thread::spawn(move || {
        if esperar(&[pgid], Duration::from_secs(8)) {
            return;
        }
        senal(pgid, libc::SIGTERM);
        if !esperar(&[pgid], Duration::from_secs(3)) {
            senal(pgid, libc::SIGKILL);
        }
    });
}

/// Para cerrar la app: detiene todos los grupos y espera como mucho `limite`.
pub fn detener_todos(pgids: &[i32], limite: Duration) {
    for &pgid in pgids {
        senal(pgid, libc::SIGINT);
    }
    if !esperar(pgids, limite) {
        for &pgid in pgids {
            senal(pgid, libc::SIGKILL);
        }
    }
}

fn senal(pgid: i32, senal: libc::c_int) {
    // SAFETY: kill solo recibe enteros; un pid negativo apunta al grupo completo.
    unsafe {
        libc::kill(-pgid, senal);
    }
}

fn vivo(pgid: i32) -> bool {
    // SAFETY: la señal 0 solo comprueba si el grupo existe.
    unsafe { libc::kill(-pgid, 0) == 0 }
}

fn esperar(pgids: &[i32], limite: Duration) -> bool {
    let hasta = Instant::now() + limite;
    while Instant::now() < hasta {
        if !pgids.iter().any(|&p| vivo(p)) {
            return true;
        }
        thread::sleep(Duration::from_millis(100));
    }
    !pgids.iter().any(|&p| vivo(p))
}

/// Quita colores ANSI y caracteres de control; de una línea reescrita con `\r`
/// (barras de progreso) se queda con lo último que se mostró.
pub fn limpiar(entrada: &str) -> String {
    let mut texto = String::with_capacity(entrada.len());
    let mut chars = entrada.chars();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.next() {
                Some('[') => {
                    for c in chars.by_ref() {
                        if ('\x40'..='\x7e').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\t' => texto.push_str("    "),
            '\r' => texto.push('\r'),
            c if c.is_control() => {}
            c => texto.push(c),
        }
    }
    texto
        .rsplit('\r')
        .find(|s| !s.trim().is_empty())
        .unwrap_or("")
        .trim_end()
        .to_string()
}

/// Encuentra la primera URL local (localhost, 127.0.0.1, 0.0.0.0) de una línea.
pub fn extraer_url(texto: &str) -> Option<String> {
    const LOCALES: &[&str] = &["localhost", "127.0.0.1", "0.0.0.0", "[::1]", "[::]"];
    for (inicio, _) in texto.match_indices("http") {
        let resto = &texto[inicio..];
        if !resto.starts_with("http://") && !resto.starts_with("https://") {
            continue;
        }
        let fin = resto
            .find(|c: char| c.is_whitespace() || "\"'<>".contains(c))
            .unwrap_or(resto.len());
        let url = resto[..fin].trim_end_matches(['.', ',', ')', ']', ';']);
        let Some(host) = url
            .split_once("://")
            .and_then(|(_, r)| r.split(['/', '?']).next())
        else {
            continue;
        };
        let local = LOCALES
            .iter()
            .any(|l| host == *l || host.strip_prefix(l).is_some_and(|p| p.starts_with(':')));
        if local {
            return Some(
                url.replacen("0.0.0.0", "localhost", 1)
                    .replacen("[::]", "localhost", 1),
            );
        }
    }
    None
}

/// Si el shell avisa de que no encontró un programa, devuelve su nombre.
/// Cubre bash (`x: command not found`), zsh (`command not found: x`) y fish
/// (`Unknown command: x`).
pub fn programa_no_encontrado(texto: &str) -> Option<String> {
    let texto = texto.trim();
    let nombre = if let Some(resto) = texto
        .rsplit_once("command not found: ")
        .or_else(|| texto.rsplit_once("Unknown command: "))
        .map(|(_, r)| r)
    {
        resto
    } else {
        let antes = texto.strip_suffix(": command not found")?;
        antes.rsplit(": ").next()?
    };
    let nombre = nombre.trim().trim_matches(['\'', '"', '`']);
    (!nombre.is_empty() && !nombre.contains(' ')).then(|| nombre.to_string())
}

/// Si la línea avisa de que un puerto ya está en uso, devuelve `Some` con el
/// puerto, si se puede saber cuál.
pub fn puerto_ocupado(texto: &str) -> Option<Option<u16>> {
    let minusculas = texto.to_lowercase();
    let ocupado = [
        "eaddrinuse",
        "address already in use",
        "port is already in use",
        "port already in use",
        "is already in use",
    ]
    .iter()
    .any(|m| minusculas.contains(m))
        || (minusculas.contains("port") && minusculas.contains("in use"));
    if !ocupado {
        return None;
    }
    // El último número de 2 a 5 cifras tras `:` o «port», que es donde suele ir.
    let mut candidato = None;
    let bytes = texto.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let inicio = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let antes = texto[..inicio].trim_end();
            let tras_marca = antes.ends_with(':')
                || antes.ends_with(',')
                || antes.to_lowercase().ends_with("port")
                || antes.ends_with("puerto");
            if tras_marca
                && (2..=5).contains(&(i - inicio))
                && let Ok(p) = texto[inicio..i].parse::<u16>()
                && p > 0
            {
                candidato = Some(p);
            }
        } else {
            i += 1;
        }
    }
    Some(candidato)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limpia_colores_y_progreso() {
        assert_eq!(limpiar("\x1b[32m✓\x1b[0m listo\n"), "✓ listo");
        assert_eq!(limpiar("10%\r50%\r100%\n"), "100%");
        assert_eq!(
            limpiar("\x1b]8;;http://x\x07enlace\x1b]8;;\x07\n"),
            "enlace"
        );
        assert_eq!(limpiar("a\tb\r\n"), "a    b");
    }

    #[test]
    fn extrae_urls_locales() {
        assert_eq!(
            extraer_url("  ➜  Local:   http://localhost:5173/").as_deref(),
            Some("http://localhost:5173/")
        );
        assert_eq!(
            extraer_url("Uvicorn running on http://0.0.0.0:8000 (Press CTRL+C to quit)").as_deref(),
            Some("http://localhost:8000")
        );
        assert_eq!(
            extraer_url("Now listening on: https://127.0.0.1:7001.").as_deref(),
            Some("https://127.0.0.1:7001")
        );
        assert_eq!(extraer_url("Docs: https://vite.dev/guide"), None);
        assert_eq!(extraer_url("http://localhostfoo.com"), None);
    }

    #[test]
    fn ejecuta_y_entrega_salida_y_codigo() {
        use futures::{StreamExt, executor::block_on};
        let dir = tempfile::TempDir::new().unwrap();
        let ej = iniciar(dir.path(), "echo hola; echo error >&2; exit 3", &[]).unwrap();
        let eventos: Vec<Evento> = block_on(ej.eventos.collect());
        let mut salidas: Vec<(String, bool)> = eventos
            .iter()
            .filter_map(|e| match e {
                Evento::Salida { texto, error } => Some((texto.clone(), *error)),
                _ => None,
            })
            .collect();
        salidas.sort();
        assert_eq!(salidas, [("error".into(), true), ("hola".into(), false)]);
        assert!(matches!(
            eventos.last(),
            Some(Evento::Termino(Fin::Codigo(3)))
        ));
    }

    #[test]
    fn pasa_las_variables_de_entorno() {
        use futures::{StreamExt, executor::block_on};
        let dir = tempfile::TempDir::new().unwrap();
        let entorno = [("SALUDO".to_string(), "hola mundo".to_string())];
        let ej = iniciar(dir.path(), "echo \"$SALUDO\"", &entorno).unwrap();
        let eventos: Vec<Evento> = block_on(ej.eventos.collect());
        assert!(
            eventos
                .iter()
                .any(|e| matches!(e, Evento::Salida { texto, .. } if texto == "hola mundo"))
        );
    }

    #[test]
    fn reconoce_programas_que_faltan() {
        assert_eq!(
            programa_no_encontrado("/usr/bin/bash: line 1: just: command not found").as_deref(),
            Some("just")
        );
        assert_eq!(
            programa_no_encontrado("zsh:1: command not found: pnpm").as_deref(),
            Some("pnpm")
        );
        assert_eq!(
            programa_no_encontrado("fish: Unknown command: deno").as_deref(),
            Some("deno")
        );
        assert_eq!(programa_no_encontrado("GET /x 404 not found"), None);
    }

    #[test]
    fn reconoce_puertos_ocupados() {
        assert_eq!(
            puerto_ocupado("Error: listen EADDRINUSE: address already in use :::3000"),
            Some(Some(3000))
        );
        assert_eq!(
            puerto_ocupado("OSError: [Errno 98] Address already in use"),
            Some(None)
        );
        assert_eq!(
            puerto_ocupado("Port 5173 is in use, trying another one..."),
            Some(Some(5173))
        );
        assert_eq!(
            puerto_ocupado(
                "ERROR: [Errno 98] error while attempting to bind on address ('0.0.0.0', 8000): address already in use"
            ),
            Some(Some(8000))
        );
        assert_eq!(
            puerto_ocupado(
                "Failed to bind to address http://127.0.0.1:5000: address already in use."
            ),
            Some(Some(5000))
        );
        assert_eq!(puerto_ocupado("GET /api 200 12ms"), None);
    }

    #[test]
    fn detener_mata_al_grupo_entero() {
        use futures::{StreamExt, executor::block_on};
        let dir = tempfile::TempDir::new().unwrap();
        // Un hijo que ignora SIGINT: obliga a escalar la señal.
        let ej = iniciar(dir.path(), "trap '' INT; sleep 60 & wait", &[]).unwrap();
        thread::sleep(Duration::from_millis(300));
        let inicio = Instant::now();
        detener_todos(&[ej.pgid], Duration::from_millis(500));
        let eventos: Vec<Evento> = block_on(ej.eventos.collect());
        assert!(matches!(eventos.last(), Some(Evento::Termino(_))));
        // Los nietos huérfanos los recoge systemd un instante después.
        assert!(esperar(&[ej.pgid], Duration::from_secs(1)));
        assert!(inicio.elapsed() < Duration::from_secs(5));
    }
}
