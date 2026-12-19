use std::{
    os::unix::process::{CommandExt, ExitStatusExt},
    path::Path,
    process::{Child, Command, ExitStatus},
};

use super::Fin;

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

pub(super) fn agrupar(hijo: &mut Child) -> std::io::Result<i32> {
    Ok(hijo.id() as i32)
}

pub(super) fn soltar(_pgid: i32) {}

pub(super) fn fin(estado: ExitStatus) -> Fin {
    estado
        .code()
        .map(Fin::Codigo)
        .or(estado.signal().map(Fin::Senal))
        .unwrap_or(Fin::Codigo(-1))
}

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

pub(super) fn rematar_si_solo_quedan_shells(_pgid: i32) {}

fn senal(pgid: i32, senal: libc::c_int) {
    unsafe {
        libc::kill(-pgid, senal);
    }
}

pub(super) fn vivo(pgid: i32) -> bool {
    unsafe { libc::kill(-pgid, 0) == 0 }
}
