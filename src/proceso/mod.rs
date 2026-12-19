#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use unix as plataforma;
#[cfg(windows)]
use windows as plataforma;

#[cfg(windows)]
pub(crate) use windows::{job, jobs, vigilar_consola};

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::Path,
    process::{ChildStdin, Stdio},
    sync::{Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::SharedString;

use crate::{
    formato,
    huerfanos::{self, Grupo},
    salida::{
        ansi,
        resaltado::{self, Resaltado},
    },
};

static ACTIVOS: Mutex<Vec<Grupo>> = Mutex::new(Vec::new());

fn lista_activos() -> MutexGuard<'static, Vec<Grupo>> {
    ACTIVOS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn activos() -> Vec<i32> {
    lista_activos().iter().map(|g| g.pgid).collect()
}

fn cambiar_activos(cambio: impl FnOnce(&mut Vec<Grupo>)) {
    let mut activos = lista_activos();
    cambio(&mut activos);
    huerfanos::anotar(&activos);
}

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
    Salida {
        texto: String,
        error: bool,
        resaltado: Resaltado,
        hora: SharedString,
    },
    Termino(Fin),
}

pub struct Ejecucion {
    pub pgid: i32,
    pub eventos: UnboundedReceiver<Evento>,
    pub entrada: Entrada,
}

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

    pub fn enviar_linea(&self, texto: &str) -> bool {
        let mut bytes = texto.as_bytes().to_vec();
        bytes.push(b'\n');
        self.0.send(bytes).is_ok()
    }
}

pub fn iniciar(
    dir: &Path,
    linea: &str,
    entorno: &[(String, String)],
    colores: bool,
) -> io::Result<Ejecucion> {
    let mut comando = plataforma::comando(dir, linea);
    comando
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if colores {
        comando
            .env_remove("NO_COLOR")
            .env("FORCE_COLOR", "1")
            .env("CLICOLOR_FORCE", "1")
            .env("CARGO_TERM_COLOR", "always")
            .env("PY_COLORS", "1");
    } else {
        comando.env("NO_COLOR", "1").env("FORCE_COLOR", "0");
    }
    let mut hijo = comando
        .env("BROWSER", "none")
        .env("PYTHONUNBUFFERED", "1")
        .envs(entorno.iter().map(|(k, v)| (k, v)))
        .spawn()?;
    let pgid = plataforma::agrupar(&mut hijo)?;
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
            Ok(estado) => plataforma::fin(estado),
            Err(_) => Fin::Codigo(-1),
        };
        for lector in lectores {
            let _ = lector.join();
        }
        plataforma::soltar(pgid);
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
                    let (texto, estilos) = ansi::limpiar(&String::from_utf8_lossy(&buf));
                    let evento = Evento::Salida {
                        resaltado: resaltado::con_colores(resaltado::analizar(&texto), estilos),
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

pub fn detener(pgid: i32) {
    let avisado = plataforma::interrumpir(pgid);
    thread::spawn(move || {
        if avisado && esperar(&[pgid], Duration::from_secs(8)) {
            return;
        }
        if plataforma::terminar(pgid) && esperar(&[pgid], Duration::from_secs(3)) {
            return;
        }
        plataforma::matar(pgid);
    });
}

pub fn cerrar_huerfano(grupo: Grupo) {
    cambiar_activos(|activos| activos.push(grupo));
    plataforma::terminar(grupo.pgid);
    thread::spawn(move || {
        if !esperar(&[grupo.pgid], Duration::from_secs(3)) {
            plataforma::matar(grupo.pgid);
            esperar(&[grupo.pgid], Duration::from_secs(1));
        }
        cambiar_activos(|activos| activos.retain(|g| *g != grupo));
    });
}

pub fn detener_todos(pgids: &[i32], limite: Duration) {
    let mut avisados = Vec::with_capacity(pgids.len());
    for &pgid in pgids {
        if plataforma::interrumpir(pgid) {
            avisados.push(pgid);
        } else {
            plataforma::matar(pgid);
        }
    }
    if !esperar(&avisados, limite) {
        for &pgid in &avisados {
            plataforma::matar(pgid);
        }
    }
}

fn vivo(pgid: i32) -> bool {
    plataforma::vivo(pgid)
}

fn esperar(pgids: &[i32], limite: Duration) -> bool {
    let hasta = Instant::now() + limite;
    while Instant::now() < hasta {
        if !pgids.iter().any(|&p| vivo(p)) {
            return true;
        }
        for &p in pgids {
            plataforma::rematar_si_solo_quedan_shells(p);
        }
        thread::sleep(Duration::from_millis(100));
    }
    !pgids.iter().any(|&p| vivo(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segun(unix: &'static str, windows: &'static str) -> &'static str {
        if cfg!(windows) { windows } else { unix }
    }

    #[test]
    fn ejecuta_y_entrega_salida_y_codigo() {
        use futures::{StreamExt, executor::block_on};
        let dir = tempfile::TempDir::new().unwrap();
        let linea = segun(
            "echo hola; echo error >&2; exit 3",
            "echo hola& echo error 1>&2& exit 3",
        );
        let ej = iniciar(dir.path(), linea, &[], false).unwrap();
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
        let linea = segun(
            "read x; echo \"recibido=$x\"",
            "set /p recibido=& set recibido",
        );
        let ej = iniciar(dir.path(), linea, &[], false).unwrap();
        assert!(ej.entrada.enviar_linea("hola"));
        let eventos: Vec<Evento> = block_on(ej.eventos.collect());
        assert!(
            eventos
                .iter()
                .any(|e| matches!(e, Evento::Salida { texto, .. } if texto == "recibido=hola"))
        );
    }

    #[test]
    fn pasa_las_variables_de_entorno() {
        use futures::{StreamExt, executor::block_on};
        let dir = tempfile::TempDir::new().unwrap();
        let entorno = [("SALUDO".to_string(), "hola mundo".to_string())];
        let linea = segun("echo \"$SALUDO\"", "echo %SALUDO%");
        let ej = iniciar(dir.path(), linea, &entorno, false).unwrap();
        let eventos: Vec<Evento> = block_on(ej.eventos.collect());
        assert!(
            eventos
                .iter()
                .any(|e| matches!(e, Evento::Salida { texto, .. } if texto == "hola mundo"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn cierra_un_grupo_huerfano_aunque_ignore_ctrl_c() {
        use std::os::unix::process::CommandExt;
        let mut hijo = std::process::Command::new("sh")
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
        let linea = segun("trap '' INT; sleep 60 & wait", "ping -n 60 127.0.0.1 >nul");
        let ej = iniciar(dir.path(), linea, &[], false).unwrap();
        thread::sleep(Duration::from_millis(300));
        let inicio = Instant::now();
        detener_todos(&[ej.pgid], Duration::from_millis(500));
        let eventos: Vec<Evento> = block_on(ej.eventos.collect());
        assert!(matches!(eventos.last(), Some(Evento::Termino(_))));
        assert!(esperar(&[ej.pgid], Duration::from_secs(1)));
        assert!(inicio.elapsed() < Duration::from_secs(5));
    }

    #[cfg(windows)]
    #[test]
    fn detener_manda_ctrl_c_y_executor_sigue_vivo() {
        use futures::{StreamExt, executor::block_on};
        let dir = tempfile::TempDir::new().unwrap();
        let ej = iniciar(dir.path(), "ping -n 60 127.0.0.1", &[], false).unwrap();
        thread::sleep(Duration::from_millis(500));
        assert!(
            windows::interrumpir(ej.pgid),
            "se unió a la consola del comando"
        );
        assert!(esperar(&[ej.pgid], Duration::from_secs(5)));
        let eventos: Vec<Evento> = block_on(ej.eventos.collect());
        assert!(matches!(eventos.last(), Some(Evento::Termino(_))));
        assert!(windows::job(ej.pgid).is_none(), "el job se soltó");
    }

    #[cfg(windows)]
    #[test]
    fn detener_no_se_queda_en_la_pregunta_del_trabajo_por_lotes() {
        use futures::{StreamExt, executor::block_on};
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("espera.cmd"),
            "@ping -n 60 127.0.0.1 >nul\r\n",
        )
        .unwrap();
        let ej = iniciar(dir.path(), "espera.cmd", &[], false).unwrap();
        thread::sleep(Duration::from_millis(500));
        let inicio = Instant::now();
        detener(ej.pgid);
        let eventos: Vec<Evento> = block_on(ej.eventos.collect());
        assert!(matches!(eventos.last(), Some(Evento::Termino(_))));
        assert!(
            inicio.elapsed() < Duration::from_secs(5),
            "{:?}",
            inicio.elapsed()
        );
    }

    #[cfg(windows)]
    #[test]
    fn al_cerrarse_el_job_windows_cierra_lo_que_tenia() {
        use futures::{StreamExt, executor::block_on};
        let dir = tempfile::TempDir::new().unwrap();
        let ej = iniciar(dir.path(), "ping -n 60 127.0.0.1", &[], false).unwrap();
        thread::sleep(Duration::from_millis(500));
        let job = windows::job(ej.pgid).expect("el job está registrado");
        let pids = job.pids();
        assert!(!pids.is_empty());
        windows::soltar(ej.pgid);
        drop(job);
        let inicio = Instant::now();
        let eventos: Vec<Evento> = block_on(ej.eventos.collect());
        assert!(matches!(eventos.last(), Some(Evento::Termino(_))));
        assert!(
            inicio.elapsed() < Duration::from_secs(10),
            "{:?}",
            inicio.elapsed()
        );
        thread::sleep(Duration::from_millis(300));
        assert!(
            pids.iter()
                .all(|&pid| crate::sistema::nombre_de_proceso(pid).is_none())
        );
    }
}
