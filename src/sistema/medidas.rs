//! Cuánta CPU y memoria usa un grupo de procesos y en qué puertos escucha.

use std::{collections::HashMap, fs, io::Read, os::unix::fs::MetadataExt, time::Duration};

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
#[cfg(test)]
pub fn medir(pgid: i32) -> Option<Uso> {
    medir_grupos(&[pgid], false).pop()?.0
}

/// Mide varios grupos de procesos de una sola pasada por `/proc`: para cada
/// grupo de `pgids`, en el mismo orden, su consumo y, con `con_puertos`, los
/// puertos TCP en los que escucha.
pub fn medir_grupos(pgids: &[i32], con_puertos: bool) -> Vec<(Option<Uso>, Option<Vec<u16>>)> {
    let pagina = pagina();
    let mut usos = vec![Uso::default(); pgids.len()];
    let mut miembros: Vec<Vec<i32>> = vec![Vec::new(); pgids.len()];
    let mut stat = String::with_capacity(512);
    for pid in pids() {
        stat.clear();
        let leido = fs::File::open(format!("/proc/{pid}/stat"))
            .and_then(|mut f| f.read_to_string(&mut stat));
        let Some((grupo, ticks, rss)) = leido.ok().and_then(|_| leer_stat(&stat)) else {
            continue;
        };
        let Some(k) = pgids.iter().position(|&g| g == grupo) else {
            continue;
        };
        let uso = &mut usos[k];
        uso.ticks += ticks;
        uso.memoria += rss * pagina;
        uso.procesos += 1;
        if con_puertos {
            miembros[k].push(pid);
        }
    }
    let inodos = if con_puertos {
        escuchando()
    } else {
        HashMap::new()
    };
    usos.into_iter()
        .zip(miembros)
        .map(|(uso, pids)| {
            let puertos = con_puertos.then(|| puertos_de(&pids, &inodos));
            ((uso.procesos > 0).then_some(uso), puertos)
        })
        .collect()
}

/// De `/proc/<pid>/stat` saca (grupo, utime + stime, rss en páginas). El nombre
/// del proceso va entre paréntesis y puede tener espacios, así que se corta en el último `)`.
fn leer_stat(stat: &str) -> Option<(i32, u64, u64)> {
    let mut campos = stat[stat.rfind(')')? + 2..].split_ascii_whitespace();
    // Tras el nombre: estado(0) ppid(1) pgrp(2) … utime(11) stime(12) … rss(21).
    let grupo = campos.nth(2)?.parse().ok()?;
    let utime: u64 = campos.nth(8)?.parse().ok()?;
    let stime: u64 = campos.next()?.parse().ok()?;
    let rss = campos.nth(8)?.parse().ok()?;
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

/// Sockets TCP en escucha: inodo → puerto, leídos de `/proc/net/tcp*`.
fn escuchando() -> HashMap<u64, u16> {
    let mut inodos = HashMap::new();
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
    inodos
}

/// Los pid de `/proc` (solo los que se pueden leer).
fn pids() -> impl Iterator<Item = i32> {
    fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
}

/// Inodos de los sockets que tiene abiertos un proceso.
fn sockets(pid: i32) -> impl Iterator<Item = u64> {
    fs::read_dir(format!("/proc/{pid}/fd"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|fd| {
            let destino = fs::read_link(fd.path()).ok()?;
            destino
                .to_str()?
                .strip_prefix("socket:[")?
                .strip_suffix(']')?
                .parse()
                .ok()
        })
}

/// Grupo de un proceso y cuándo arrancó (en ticks desde que arrancó el sistema):
/// el pid y el momento juntos lo identifican aunque el pid se recicle.
pub fn grupo_e_inicio(pid: i32) -> Option<(i32, u64)> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let mut campos = stat[stat.rfind(')')? + 2..].split_ascii_whitespace();
    // Tras el nombre: … pgrp(2) … starttime(19).
    let grupo = campos.nth(2)?.parse().ok()?;
    let inicio = campos.nth(16)?.parse().ok()?;
    Some((grupo, inicio))
}

/// Los procesos de este usuario en el grupo `pgid`, con su momento de arranque.
pub fn procesos_de_grupo(pgid: i32) -> Vec<(i32, u64)> {
    // SAFETY: getuid no tiene efectos.
    let uid = unsafe { libc::getuid() };
    pids()
        .filter_map(|pid| {
            let (grupo, inicio) = grupo_e_inicio(pid)?;
            let mio = fs::metadata(format!("/proc/{pid}")).is_ok_and(|m| m.uid() == uid);
            (grupo == pgid && mio).then_some((pid, inicio))
        })
        .collect()
}

fn grupo_de(pid: i32) -> Option<i32> {
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| leer_stat(&s))
        .map(|(g, _, _)| g)
}

/// Puertos TCP en escucha de estos procesos, según los sockets que tienen
/// abiertos y los que están en escucha (`inodos`, de [`escuchando`]).
fn puertos_de(pids: &[i32], inodos: &HashMap<u64, u16>) -> Vec<u16> {
    if inodos.is_empty() {
        return Vec::new();
    }
    let mut puertos = Vec::new();
    for &pid in pids {
        for inodo in sockets(pid) {
            if let Some(&p) = inodos.get(&inodo)
                && !puertos.contains(&p)
            {
                puertos.push(p);
            }
        }
    }
    puertos.sort_unstable();
    puertos
}

/// El proceso que escucha en un puerto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dueno {
    pub pid: i32,
    pub grupo: Option<i32>,
    /// Nombre corto del programa (`node`, `python3`…).
    pub nombre: String,
}

/// Quién escucha en `puerto`. Solo encuentra procesos de este usuario: los de
/// otros usuarios no dejan ver sus sockets.
pub fn dueno_puerto(puerto: u16) -> Option<Dueno> {
    let inodos: Vec<u64> = escuchando()
        .into_iter()
        .filter(|&(_, p)| p == puerto)
        .map(|(i, _)| i)
        .collect();
    if inodos.is_empty() {
        return None;
    }
    let pid = pids().find(|&pid| sockets(pid).any(|i| inodos.contains(&i)))?;
    let nombre = fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|n| n.trim().to_string())
        .unwrap_or_else(|_| format!("pid {pid}"));
    Some(Dueno {
        pid,
        grupo: grupo_de(pid),
        nombre,
    })
}

/// ¿Hay algo escuchando en `puerto`?
pub fn puerto_en_uso(puerto: u16) -> bool {
    escuchando().values().any(|&p| p == puerto)
}

/// Pide a un proceso que termine (SIGTERM).
pub fn terminar(pid: i32) -> Result<(), String> {
    // SAFETY: kill solo recibe enteros.
    if unsafe { libc::kill(pid, libc::SIGTERM) } == 0 {
        Ok(())
    } else {
        Err(crate::tr!(
            "No se pudo cerrar el proceso {pid}: {}",
            "Could not close process {pid}: {}",
            std::io::Error::last_os_error()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn encuentra_quien_escucha_en_un_puerto() {
        let oyente = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let puerto = oyente.local_addr().unwrap().port();
        assert!(puerto_en_uso(puerto));
        let dueno = dueno_puerto(puerto).expect("el puerto es de este proceso");
        assert_eq!(dueno.pid, std::process::id() as i32);
        drop(oyente);
        assert!(!puerto_en_uso(puerto));
        assert_eq!(dueno_puerto(puerto), None);
    }

    #[test]
    fn grupo_e_inicio_de_un_hijo() {
        use std::os::unix::process::CommandExt;
        let mut hijo = std::process::Command::new("sleep")
            .arg("5")
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = hijo.id() as i32;
        let (grupo, inicio) = grupo_e_inicio(pid).unwrap();
        assert_eq!(grupo, pid);
        assert!(inicio > 0);
        assert_eq!(procesos_de_grupo(pid), vec![(pid, inicio)]);
        hijo.kill().unwrap();
        hijo.wait().unwrap();
        assert!(procesos_de_grupo(pid).is_empty());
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
