//! Cuánta CPU y memoria usa un grupo de procesos y en qué puertos escucha.
//!
//! En Linux se lee de `/proc`; en Windows, del job que agrupa los procesos de
//! cada proyecto y de la tabla TCP del sistema. Fuera de este módulo se habla
//! de «grupo» en los dos: el `pgid` de Linux o el pid del shell al que
//! [`crate::proceso`] le asoció su job en Windows.

#[cfg(unix)]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use linux as plataforma;
#[cfg(windows)]
use windows as plataforma;

use std::time::Duration;

pub use plataforma::{
    dueno_puerto, en_escucha, grupo_e_inicio, medir_grupos, memoria_total, procesos_de_grupo,
    puerto_en_uso, terminar, ticks_por_segundo,
};
#[cfg(windows)]
pub use windows::nombre_de_proceso;

/// El primer puerto desde `desde` en el que no escucha nadie (mira hasta 100).
pub fn puerto_libre(desde: u16) -> Option<u16> {
    (desde.max(1)..=desde.saturating_add(99)).find(|p| !puerto_en_uso(*p))
}

/// Consumo de un grupo de procesos en un momento dado.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Uso {
    /// Tiempo de CPU acumulado, en las unidades de [`ticks_por_segundo`]: ticks
    /// del reloj del kernel en Linux, intervalos de 100 ns en Windows.
    pub ticks: u64,
    /// Memoria residente, en bytes.
    pub memoria: u64,
    pub procesos: usize,
}

/// El proceso que escucha en un puerto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dueno {
    pub pid: i32,
    pub grupo: Option<i32>,
    /// Nombre corto del programa (`node`, `python3`…).
    pub nombre: String,
}

/// Un puerto TCP en el que algo escucha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Escucha {
    pub puerto: u16,
    /// Solo acepta conexiones de esta máquina (127.0.0.1 o ::1), no de la red.
    pub local: bool,
    /// Quién escucha, si se puede saber (los procesos de otros usuarios no se ven).
    pub dueno: Option<Dueno>,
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

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn encuentra_quien_escucha_en_un_puerto() {
        let oyente = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let puerto = oyente.local_addr().unwrap().port();
        assert!(puerto_en_uso(puerto));
        let dueno = dueno_puerto(puerto).expect("el puerto es de este proceso");
        assert_eq!(dueno.pid, std::process::id() as i32);
        let escucha = en_escucha()
            .into_iter()
            .find(|e| e.puerto == puerto)
            .expect("está en la lista");
        assert!(escucha.local);
        assert_eq!(
            escucha.dueno.map(|d| d.pid),
            Some(std::process::id() as i32)
        );
        drop(oyente);
        assert!(!puerto_en_uso(puerto));
        assert_eq!(dueno_puerto(puerto), None);
    }
}
