//! Arranca y detiene comandos en su propio grupo de procesos, y entrega su salida
//! línea a línea por un canal.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::process::{CommandExt, ExitStatusExt},
    path::Path,
    process::{ChildStdin, Command, Stdio},
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::SharedString;

use crate::{
    formato,
    huerfanos::{self, Grupo},
    salida::resaltado::{self, Resaltado},
};

/// Grupos de procesos en marcha, para poder detenerlos todos al salir. Se
/// anotan también en disco, por si Executor termina sin poder cerrarlos.
static ACTIVOS: Mutex<Vec<Grupo>> = Mutex::new(Vec::new());

pub fn activos() -> Vec<i32> {
    ACTIVOS
        .lock()
        .map(|a| a.iter().map(|g| g.pgid).collect())
        .unwrap_or_default()
}

/// Cambia la lista de grupos activos y la anota en disco (con la lista
/// bloqueada, para que las escrituras queden en orden).
fn cambiar_activos(cambio: impl FnOnce(&mut Vec<Grupo>)) {
    if let Ok(mut activos) = ACTIVOS.lock() {
        cambio(&mut activos);
        huerfanos::anotar(&activos);
    }
}

/// Al salir: detiene todo lo que está en marcha (espera como mucho 5 s) y deja
/// anotados solo los grupos que sigan vivos (normalmente ninguno, y el archivo se borra).
pub fn detener_al_salir() {
    detener_todos(&activos(), Duration::from_secs(5));
    cambiar_activos(|activos| activos.retain(|g| vivo(g.pgid)));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fin {
    Codigo(i32),
    Senal(i32),
}

pub enum Evento {
    /// Una línea ya limpia, con su realce y la hora en que llegó: se preparan en
    /// el hilo que lee, para que la ventana solo tenga que guardarla.
    Salida {
        texto: String,
        error: bool,
        resaltado: Resaltado,
        hora: SharedString,
    },
    Termino(Fin),
}

pub struct Ejecucion {
    /// Id del grupo de procesos: el shell y todo lo que lance.
    pub pgid: i32,
    pub eventos: UnboundedReceiver<Evento>,
    pub entrada: Entrada,
}

/// La entrada estándar del proceso. Se escribe desde un hilo aparte para que un
/// proceso que no lee nunca bloquee la ventana; al soltarla, el proceso recibe EOF.
pub struct Entrada(mpsc::Sender<Vec<u8>>);

impl Entrada {
    fn nueva(mut stdin: ChildStdin) -> Self {
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        thread::spawn(move || {
            for bytes in rx {
                if stdin.write_all(&bytes).and_then(|_| stdin.flush()).is_err() {
                    break;
                }
            }
        });
        Entrada(tx)
    }

    /// Envía una línea (se le agrega el salto). Devuelve `false` si el proceso
    /// ya cerró su entrada.
    pub fn enviar_linea(&self, texto: &str) -> bool {
        let mut bytes = texto.as_bytes().to_vec();
        bytes.push(b'\n');
        self.0.send(bytes).is_ok()
    }
}

/// Ejecuta `linea` en un login shell del usuario, para que cargue su PATH
/// (mise, nvm, etc.) y respete las versiones fijadas en la carpeta.
///
/// La entrada estándar queda abierta: así se le pueden mandar teclas al proceso
/// (`r` para recargar Vite, por ejemplo) y los modos «watch» que terminan al
/// recibir EOF (esbuild, por ejemplo) siguen vivos.
pub fn iniciar(dir: &Path, linea: &str, entorno: &[(String, String)]) -> io::Result<Ejecucion> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    let mut hijo = Command::new(shell)
        .arg("-lc")
        .arg(linea)
        .current_dir(dir)
        .stdin(Stdio::piped())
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
    // El shell todavía no se recogió con `wait`, así que su `/proc` existe.
    if let Some(grupo) = Grupo::de(pgid) {
        cambiar_activos(|activos| activos.push(grupo));
    }
    let entrada = Entrada::nueva(hijo.stdin.take().expect("stdin"));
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
        cambiar_activos(|activos| activos.retain(|g| g.pgid != pgid));
        let _ = tx.unbounded_send(Evento::Termino(fin));
    });
    Ok(Ejecucion {
        pgid,
        eventos: rx,
        entrada,
    })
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
                    let evento = Evento::Salida {
                        resaltado: resaltado::analizar(&texto),
                        hora: formato::hora_actual(),
                        texto,
                        error,
                    };
                    if tx.unbounded_send(evento).is_err() {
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

/// Cierra un grupo que dejó una sesión anterior de Executor: SIGTERM, y SIGKILL
/// si a los 3 s sigue vivo. Mientras tanto cuenta como activo, así también se
/// cierra si Executor se cierra antes, y sigue anotado si vuelve a caerse.
pub fn cerrar_huerfano(grupo: Grupo) {
    cambiar_activos(|activos| activos.push(grupo));
    senal(grupo.pgid, libc::SIGTERM);
    thread::spawn(move || {
        if !esperar(&[grupo.pgid], Duration::from_secs(3)) {
            senal(grupo.pgid, libc::SIGKILL);
            esperar(&[grupo.pgid], Duration::from_secs(1));
        }
        cambiar_activos(|activos| activos.retain(|g| *g != grupo));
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
    fn ejecuta_y_entrega_salida_y_codigo() {
        use futures::{StreamExt, executor::block_on};
        let dir = tempfile::TempDir::new().unwrap();
        let ej = iniciar(dir.path(), "echo hola; echo error >&2; exit 3", &[]).unwrap();
        let eventos: Vec<Evento> = block_on(ej.eventos.collect());
        let mut salidas: Vec<(String, bool)> = eventos
            .iter()
            .filter_map(|e| match e {
                Evento::Salida { texto, error, .. } => Some((texto.clone(), *error)),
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
    fn manda_lineas_a_la_entrada() {
        use futures::{StreamExt, executor::block_on};
        let dir = tempfile::TempDir::new().unwrap();
        let ej = iniciar(dir.path(), "read x; echo \"recibido $x\"", &[]).unwrap();
        assert!(ej.entrada.enviar_linea("hola"));
        let eventos: Vec<Evento> = block_on(ej.eventos.collect());
        assert!(
            eventos
                .iter()
                .any(|e| matches!(e, Evento::Salida { texto, .. } if texto == "recibido hola"))
        );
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
    fn cierra_un_grupo_huerfano_aunque_ignore_ctrl_c() {
        use std::os::unix::process::CommandExt;
        // Como el shell de un proyecto: un hijo en segundo plano ignora SIGINT.
        let mut hijo = Command::new("sh")
            .args(["-c", "trap '' INT; sleep 60 & wait"])
            .process_group(0)
            .spawn()
            .unwrap();
        thread::sleep(Duration::from_millis(200));
        let grupo = Grupo::de(hijo.id() as i32).unwrap();
        cerrar_huerfano(grupo);
        assert!(activos().contains(&grupo.pgid));
        let _ = hijo.wait();
        assert!(esperar(&[grupo.pgid], Duration::from_secs(2)));
        thread::sleep(Duration::from_millis(200));
        assert!(!activos().contains(&grupo.pgid));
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
