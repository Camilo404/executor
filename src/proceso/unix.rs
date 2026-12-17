//! Procesos en Linux: un login shell en su propio grupo de procesos, y señales
//! al grupo entero.

use std::{
    os::unix::process::{CommandExt, ExitStatusExt},
    path::Path,
    process::{Child, Command, ExitStatus},
};

use super::Fin;

/// `$SHELL -lc "<línea>"`: el login shell carga el PATH del usuario (mise,
/// nvm, etc.) y respeta las versiones fijadas en la carpeta.
pub(super) fn comando(dir: &Path, linea: &str) -> Command {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    let mut comando = Command::new(shell);
    comando
        .arg("-lc")
        .arg(linea)
        .current_dir(dir)
        .process_group(0);
    comando
}

/// El grupo ya existe desde `spawn` (`process_group(0)`): su id es el del shell.
pub(super) fn agrupar(hijo: &mut Child) -> std::io::Result<i32> {
    Ok(hijo.id() as i32)
}

/// Lo que quedaba del grupo cuando terminó el shell sigue a su aire, como en
/// una terminal.
pub(super) fn soltar(_pgid: i32) {}

pub(super) fn fin(estado: ExitStatus) -> Fin {
    estado
        .code()
        .map(Fin::Codigo)
        .or(estado.signal().map(Fin::Senal))
        .unwrap_or(Fin::Codigo(-1))
}

/// Como Ctrl+C en una terminal: SIGINT a todo el grupo. Las señales siempre
/// se pueden mandar, así que devuelve `true`.
pub(super) fn interrumpir(pgid: i32) -> bool {
    senal(pgid, libc::SIGINT);
    true
}

pub(super) fn terminar(pgid: i32) -> bool {
    senal(pgid, libc::SIGTERM);
    true
}

pub(super) fn matar(pgid: i32) {
    senal(pgid, libc::SIGKILL);
}

/// En Linux nada se queda esperando tras un Ctrl+C.
pub(super) fn rematar_si_solo_quedan_shells(_pgid: i32) {}

fn senal(pgid: i32, senal: libc::c_int) {
    // SAFETY: kill solo recibe enteros; un pid negativo apunta al grupo completo.
    unsafe {
        libc::kill(-pgid, senal);
    }
}

pub(super) fn vivo(pgid: i32) -> bool {
    // SAFETY: la señal 0 solo comprueba si el grupo existe.
    unsafe { libc::kill(-pgid, 0) == 0 }
}
