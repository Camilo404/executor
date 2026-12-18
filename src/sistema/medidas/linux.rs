//! Medidas en Linux: todo sale de `/proc`.

use std::{collections::HashMap, fs, io::Read, os::unix::fs::MetadataExt};

use super::{Dueno, Escucha, Uso};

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
    let mut bufer = Vec::with_capacity(512);
    for pid in pids() {
        let Some(stat) = leer_stat(pid, &mut bufer) else {
            continue;
        };
        let Some(k) = pgids.iter().position(|&g| g == stat.grupo) else {
            continue;
        };
        let uso = &mut usos[k];
        uso.ticks += stat.ticks;
        uso.memoria += stat.rss * pagina;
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

/// Lo que interesa de `/proc/<pid>/stat`.
#[derive(Debug, PartialEq, Eq)]
struct Stat {
    grupo: i32,
    /// utime + stime.
    ticks: u64,
    /// Cuándo arrancó, en ticks desde que arrancó el sistema.
    inicio: u64,
    /// Memoria residente, en páginas.
    rss: u64,
}

/// Lee `/proc/<pid>/stat` en `bufer` (para no reservar memoria por proceso).
fn leer_stat(pid: i32, bufer: &mut Vec<u8>) -> Option<Stat> {
    bufer.clear();
    fs::File::open(format!("/proc/{pid}/stat"))
        .and_then(|mut f| f.read_to_end(bufer))
        .ok()?;
    interpretar_stat(bufer)
}

/// El nombre del proceso va entre paréntesis y puede tener espacios, o bytes
/// que no son UTF-8: se corta en el último `)` y solo se leen los números de
/// después.
fn interpretar_stat(stat: &[u8]) -> Option<Stat> {
    let cierre = stat.iter().rposition(|&b| b == b')')?;
    let resto = std::str::from_utf8(stat.get(cierre + 1..)?).ok()?;
    let mut campos = resto.split_ascii_whitespace();
    // Tras el nombre: estado(0) ppid(1) pgrp(2) … utime(11) stime(12) …
    // starttime(19) vsize(20) rss(21).
    let grupo = campos.nth(2)?.parse().ok()?;
    let utime: u64 = campos.nth(8)?.parse().ok()?;
    let stime: u64 = campos.next()?.parse().ok()?;
    let inicio = campos.nth(6)?.parse().ok()?;
    // Con signo en el kernel: un proceso que termina puede dar números raros.
    let rss = u64::try_from(campos.nth(1)?.parse::<i64>().ok()?).unwrap_or(0);
    Some(Stat {
        grupo,
        ticks: utime + stime,
        inicio,
        rss,
    })
}

fn pagina() -> u64 {
    // SAFETY: sysconf solo lee una constante del sistema.
    let p = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if p > 0 { p as u64 } else { 4096 }
}

/// Ticks del reloj del kernel por segundo: la unidad de [`Uso::ticks`].
pub fn ticks_por_segundo() -> f64 {
    // SAFETY: sysconf solo lee una constante del sistema.
    let t = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if t > 0 { t as f64 } else { 100. }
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
    escuchando_con_direccion()
        .into_iter()
        .map(|(inodo, (puerto, _))| (inodo, puerto))
        .collect()
}

/// Como [`escuchando`], y además si cada socket escucha solo en esta máquina
/// (127.0.0.1 o ::1).
fn escuchando_con_direccion() -> HashMap<u64, (u16, bool)> {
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
            let Some((direccion, puerto)) = campos.get(1).and_then(|d| d.rsplit_once(':')) else {
                continue;
            };
            let puerto = u16::from_str_radix(puerto, 16).ok();
            let inodo = campos.get(9).and_then(|i| i.parse().ok());
            if let (Some(p), Some(i)) = (puerto, inodo) {
                inodos.insert(i, (p, direccion_local(direccion)));
            }
        }
    }
    inodos
}

/// ¿Es de esta máquina sola la dirección, como la escribe `/proc/net/tcp*`?
/// Son palabras de 32 bits en hexadecimal con los bytes en el orden de la red
/// leídos como un número del procesador: `0100007F` es 127.0.0.1.
fn direccion_local(hex: &str) -> bool {
    let bytes: Vec<u8> = hex
        .as_bytes()
        .chunks(8)
        .filter_map(|c| u32::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
        .flat_map(u32::to_ne_bytes)
        .collect();
    match <[u8; 16]>::try_from(bytes.as_slice()) {
        Ok(v6) => {
            let v6 = std::net::Ipv6Addr::from(v6);
            v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        }
        Err(_) => bytes.len() == 4 && bytes[0] == 127,
    }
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
    leer_stat(pid, &mut Vec::new()).map(|s| (s.grupo, s.inicio))
}

/// Los procesos de este usuario en el grupo `pgid`, con su momento de arranque.
pub fn procesos_de_grupo(pgid: i32) -> Vec<(i32, u64)> {
    // SAFETY: getuid no tiene efectos.
    let uid = unsafe { libc::getuid() };
    let mut bufer = Vec::with_capacity(512);
    pids()
        .filter_map(|pid| {
            let stat = leer_stat(pid, &mut bufer).filter(|s| s.grupo == pgid)?;
            let mio = fs::metadata(format!("/proc/{pid}")).is_ok_and(|m| m.uid() == uid);
            mio.then_some((pid, stat.inicio))
        })
        .collect()
}

fn grupo_de(pid: i32) -> Option<i32> {
    leer_stat(pid, &mut Vec::new()).map(|s| s.grupo)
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
    Some(dueno(pid))
}

/// Todos los puertos en escucha, de menor a mayor, con quién escucha si es
/// un proceso que se puede mirar (los de otros usuarios no se ven).
pub fn en_escucha() -> Vec<Escucha> {
    let sockets_en_escucha = escuchando_con_direccion();
    let mut escuchas: Vec<Escucha> = Vec::new();
    for &(puerto, local) in sockets_en_escucha.values() {
        match escuchas.iter_mut().find(|e| e.puerto == puerto) {
            // El mismo puerto en IPv4 e IPv6: es local solo si lo es en los dos.
            Some(e) => e.local &= local,
            None => escuchas.push(Escucha {
                puerto,
                local,
                dueno: None,
            }),
        }
    }
    for pid in pids() {
        for inodo in sockets(pid) {
            let Some(&(puerto, _)) = sockets_en_escucha.get(&inodo) else {
                continue;
            };
            if let Some(e) = escuchas
                .iter_mut()
                .find(|e| e.puerto == puerto && e.dueno.is_none())
            {
                e.dueno = Some(dueno(pid));
            }
        }
    }
    escuchas.sort_by_key(|e| e.puerto);
    escuchas
}

fn dueno(pid: i32) -> Dueno {
    let nombre = fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|n| n.trim().to_string())
        .unwrap_or_else(|_| format!("pid {pid}"));
    Dueno {
        pid,
        grupo: grupo_de(pid),
        nombre,
    }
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
    fn distingue_las_direcciones_de_esta_maquina() {
        assert!(direccion_local("0100007F"));
        assert!(!direccion_local("00000000"));
        assert!(!direccion_local("0101A8C0"));
        assert!(direccion_local("00000000000000000000000001000000"));
        assert!(!direccion_local("00000000000000000000000000000000"));
        // ::ffff:127.0.0.1
        assert!(direccion_local("0000000000000000FFFF00000100007F"));
    }

    #[test]
    fn lee_stat_con_espacios_en_el_nombre() {
        let stat = "1234 (mi (raro) proc) S 1 999 999 0 -1 4194560 100 0 0 0 7 3 0 0 20 0 1 0 5 1000 25 18446744073709551615";
        assert_eq!(
            interpretar_stat(stat.as_bytes()),
            Some(Stat {
                grupo: 999,
                ticks: 10,
                inicio: 5,
                rss: 25
            })
        );
        // Un nombre que no es UTF-8 no impide leer el resto.
        let mut raro = b"1 (\xff\xfe) ".to_vec();
        raro.extend_from_slice(&stat.as_bytes()[stat.rfind(')').unwrap() + 2..]);
        assert_eq!(interpretar_stat(&raro).map(|s| s.grupo), Some(999));
        assert_eq!(interpretar_stat(b"1 (cortado)"), None);
    }

    #[test]
    fn mide_su_propio_grupo() {
        // SAFETY: getpgrp no tiene efectos.
        let grupo = unsafe { libc::getpgrp() };
        let uso = medir(grupo).expect("el proceso de pruebas existe");
        assert!(uso.memoria > 0 && uso.procesos >= 1);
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
}
