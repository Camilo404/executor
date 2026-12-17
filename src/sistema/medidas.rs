//! Cuánta CPU y memoria usa un grupo de procesos y en qué puertos escucha.

use std::{collections::HashMap, fs, time::Duration};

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
