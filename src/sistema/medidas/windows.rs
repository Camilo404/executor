//! Medidas en Windows: la CPU y los procesos de cada grupo salen de su job
//! (ver `proceso/windows.rs`), la memoria de cada proceso, y los puertos de la
//! tabla TCP del sistema, que dice qué pid escucha en cada uno.

use std::{ffi::c_void, mem, path::Path, ptr};

use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, FILETIME, HANDLE, NO_ERROR},
    NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
        TCP_TABLE_OWNER_PID_LISTENER,
    },
    System::{
        ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::{
            GetProcessTimes, OpenProcess, PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, PROCESS_VM_READ,
            QueryFullProcessImageNameW, TerminateProcess,
        },
    },
};

use super::{Dueno, Escucha, Uso};
use crate::proceso;

/// Un proceso abierto; se cierra al soltarlo.
struct Proceso(HANDLE);

impl Proceso {
    fn abrir(pid: u32, acceso: PROCESS_ACCESS_RIGHTS) -> Option<Proceso> {
        // SAFETY: OpenProcess devuelve null si no se puede abrir.
        let handle = unsafe { OpenProcess(acceso, 0, pid) };
        (!handle.is_null()).then_some(Proceso(handle))
    }
}

impl Drop for Proceso {
    fn drop(&mut self) {
        // SAFETY: el handle se abrió en `abrir` y se cierra una sola vez.
        unsafe { CloseHandle(self.0) };
    }
}

/// Suma lo que usan todos los procesos del grupo `pgid`.
#[cfg(test)]
pub fn medir(pgid: i32) -> Option<Uso> {
    medir_grupos(&[pgid], false).pop()?.0
}

/// Para cada grupo de `pgids`, en el mismo orden, su consumo y, con
/// `con_puertos`, los puertos TCP en los que escucha.
pub fn medir_grupos(pgids: &[i32], con_puertos: bool) -> Vec<(Option<Uso>, Option<Vec<u16>>)> {
    let escuchando = if con_puertos {
        escuchando()
    } else {
        Vec::new()
    };
    pgids
        .iter()
        .map(|&pgid| {
            let job = proceso::job(pgid);
            let pids = job.as_ref().map(|j| j.pids()).unwrap_or_default();
            let puertos = con_puertos.then(|| {
                let mut puertos: Vec<u16> = escuchando
                    .iter()
                    .filter(|(pid, _)| pids.contains(pid))
                    .map(|&(_, p)| p)
                    .collect();
                puertos.sort_unstable();
                puertos.dedup();
                puertos
            });
            let uso = job.filter(|_| !pids.is_empty()).map(|job| {
                let ticks = job.contabilidad().map_or(0, |i| {
                    (i.TotalUserTime.max(0) + i.TotalKernelTime.max(0)) as u64
                });
                Uso {
                    ticks,
                    memoria: pids.iter().filter_map(|&pid| memoria_de(pid)).sum(),
                    procesos: pids.len(),
                }
            });
            (uso, puertos)
        })
        .collect()
}

/// Memoria en uso (el *working set*) de un proceso, en bytes.
fn memoria_de(pid: u32) -> Option<u64> {
    let proceso = Proceso::abrir(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ)?;
    // SAFETY: la estructura es de datos planos; todo a cero es válido.
    let mut contadores: PROCESS_MEMORY_COUNTERS = unsafe { mem::zeroed() };
    contadores.cb = mem::size_of_val(&contadores) as u32;
    // SAFETY: se pasa la estructura con su tamaño.
    let ok = unsafe { K32GetProcessMemoryInfo(proceso.0, &mut contadores, contadores.cb) };
    (ok != 0).then_some(contadores.WorkingSetSize as u64)
}

/// Los tiempos de los procesos de Windows van en intervalos de 100 ns.
pub fn ticks_por_segundo() -> f64 {
    10_000_000.
}

/// Memoria total del equipo en bytes, para saber cuánto es mucho.
pub fn memoria_total() -> Option<u64> {
    // SAFETY: la estructura es de datos planos; todo a cero es válido.
    let mut estado: MEMORYSTATUSEX = unsafe { mem::zeroed() };
    estado.dwLength = mem::size_of_val(&estado) as u32;
    // SAFETY: se pasa la estructura con su tamaño en `dwLength`.
    let ok = unsafe { GlobalMemoryStatusEx(&mut estado) };
    (ok != 0).then_some(estado.ullTotalPhys)
}

/// Sockets TCP en escucha, IPv4 e IPv6: (pid, puerto).
fn escuchando() -> Vec<(u32, u16)> {
    escuchando_con_direccion()
        .into_iter()
        .map(|(pid, puerto, _)| (pid, puerto))
        .collect()
}

/// Como [`escuchando`], y además si cada socket escucha solo en esta máquina
/// (127.0.0.1 o ::1).
fn escuchando_con_direccion() -> Vec<(u32, u16, bool)> {
    const AF_INET: u32 = 2;
    const AF_INET6: u32 = 23;
    let mut lista: Vec<(u32, u16, bool)> = filas::<MIB_TCPROW_OWNER_PID>(&tabla_tcp(AF_INET))
        .into_iter()
        // La dirección va en el orden de la red: el primer byte es el primero en memoria.
        .map(|f| {
            let local = f.dwLocalAddr.to_ne_bytes()[0] == 127;
            (f.dwOwningPid, puerto(f.dwLocalPort), local)
        })
        .collect();
    lista.extend(
        filas::<MIB_TCP6ROW_OWNER_PID>(&tabla_tcp(AF_INET6))
            .into_iter()
            .map(|f| {
                let local = std::net::Ipv6Addr::from(f.ucLocalAddr).is_loopback();
                (f.dwOwningPid, puerto(f.dwLocalPort), local)
            }),
    );
    lista
}

/// El puerto va en los 16 bits bajos, en el orden de la red.
fn puerto(campo: u32) -> u16 {
    u16::from_be(campo as u16)
}

/// La tabla de sockets en escucha de una familia, tal como la da Windows: un
/// `u32` con el número de filas y las filas detrás.
fn tabla_tcp(familia: u32) -> Vec<u32> {
    let mut tamano = 0u32;
    // La tabla puede crecer entre la consulta del tamaño y la lectura.
    for _ in 0..4 {
        let mut bufer = vec![0u32; (tamano as usize).div_ceil(4).max(1)];
        tamano = (bufer.len() * 4) as u32;
        // SAFETY: el búfer tiene `tamano` bytes; Windows escribe dentro.
        let resultado = unsafe {
            GetExtendedTcpTable(
                bufer.as_mut_ptr().cast::<c_void>(),
                &mut tamano,
                0,
                familia,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        match resultado {
            NO_ERROR => return bufer,
            ERROR_INSUFFICIENT_BUFFER => continue,
            _ => return Vec::new(),
        }
    }
    Vec::new()
}

fn filas<T: Copy>(tabla: &[u32]) -> Vec<T> {
    let Some(&n) = tabla.first() else {
        return Vec::new();
    };
    let caben = (tabla.len() * 4).saturating_sub(4) / mem::size_of::<T>();
    let base = tabla.as_ptr().cast::<u8>();
    (0..(n as usize).min(caben))
        // SAFETY: cada fila está dentro del búfer (ver `caben`); se lee sin
        // suponer alineación.
        .map(|i| unsafe { ptr::read_unaligned(base.add(4 + i * mem::size_of::<T>()).cast::<T>()) })
        .collect()
}

/// Nombre del programa de un proceso, sin carpeta ni extensión (`node`,
/// `python`…). `None` si ya no existe o no se puede abrir.
pub fn nombre_de_proceso(pid: u32) -> Option<String> {
    let proceso = Proceso::abrir(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut bufer = [0u16; 1024];
    let mut largo = bufer.len() as u32;
    // SAFETY: el búfer tiene `largo` caracteres; Windows dice cuántos escribió.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            proceso.0,
            PROCESS_NAME_WIN32,
            bufer.as_mut_ptr(),
            &mut largo,
        )
    };
    if ok == 0 {
        return None;
    }
    let ruta = String::from_utf16_lossy(&bufer[..largo as usize]);
    Path::new(&ruta)
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
}

/// El momento en que arrancó un proceso, en intervalos de 100 ns desde 1601:
/// el pid y el momento juntos lo identifican aunque el pid se recicle. En
/// Windows no hay grupos de procesos, así que el grupo es el propio pid.
pub fn grupo_e_inicio(pid: i32) -> Option<(i32, u64)> {
    let proceso = Proceso::abrir(pid as u32, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut tiempos = [FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    }; 4];
    let [creado, salida, kernel, usuario] = &mut tiempos;
    // SAFETY: cuatro FILETIME de esta pila.
    let ok = unsafe { GetProcessTimes(proceso.0, creado, salida, kernel, usuario) };
    let inicio = (u64::from(creado.dwHighDateTime) << 32) | u64::from(creado.dwLowDateTime);
    (ok != 0).then_some((pid, inicio))
}

/// Los procesos del grupo `pgid` (los de su job), con su momento de arranque.
pub fn procesos_de_grupo(pgid: i32) -> Vec<(i32, u64)> {
    proceso::job(pgid)
        .map(|job| job.pids())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|pid| grupo_e_inicio(pid as i32))
        .collect()
}

/// El grupo de Executor (el job) en el que está `pid`, si está en alguno.
fn grupo_de(pid: u32) -> Option<i32> {
    proceso::jobs()
        .into_iter()
        .find(|(_, job)| job.contiene(pid))
        .map(|(pgid, _)| pgid)
}

/// Quién escucha en `puerto`.
pub fn dueno_puerto(puerto: u16) -> Option<Dueno> {
    let (pid, _) = escuchando().into_iter().find(|&(_, p)| p == puerto)?;
    Some(Dueno {
        pid: pid as i32,
        grupo: grupo_de(pid),
        nombre: nombre_de_proceso(pid).unwrap_or_else(|| format!("pid {pid}")),
    })
}

/// Todos los puertos en escucha, de menor a mayor, con quién escucha.
pub fn en_escucha() -> Vec<Escucha> {
    let mut escuchas: Vec<Escucha> = Vec::new();
    for (pid, puerto, local) in escuchando_con_direccion() {
        match escuchas.iter_mut().find(|e| e.puerto == puerto) {
            // El mismo puerto en IPv4 e IPv6: es local solo si lo es en los dos.
            Some(e) => e.local &= local,
            None => escuchas.push(Escucha {
                puerto,
                local,
                // El pid 0 es el «proceso inactivo» del sistema, el 4 el núcleo.
                dueno: (pid > 4).then(|| Dueno {
                    pid: pid as i32,
                    grupo: grupo_de(pid),
                    nombre: nombre_de_proceso(pid).unwrap_or_else(|| format!("pid {pid}")),
                }),
            }),
        }
    }
    escuchas.sort_by_key(|e| e.puerto);
    escuchas
}

/// ¿Hay algo escuchando en `puerto`?
pub fn puerto_en_uso(puerto: u16) -> bool {
    escuchando().iter().any(|&(_, p)| p == puerto)
}

/// Cierra un proceso. Windows no tiene un aviso como SIGTERM para cualquier
/// proceso, así que se cierra a la fuerza.
pub fn terminar(pid: i32) -> Result<(), String> {
    let error = || {
        crate::tr!(
            "No se pudo cerrar el proceso {pid}: {}",
            "Could not close process {pid}: {}",
            std::io::Error::last_os_error()
        )
    };
    let proceso = Proceso::abrir(pid as u32, PROCESS_TERMINATE).ok_or_else(error)?;
    // SAFETY: el handle se abrió con permiso para terminar el proceso.
    if unsafe { TerminateProcess(proceso.0, 1) } != 0 {
        Ok(())
    } else {
        Err(error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombre_y_arranque_de_este_proceso() {
        let pid = std::process::id();
        assert!(nombre_de_proceso(pid).is_some_and(|n| n.starts_with("executor")));
        let (grupo, inicio) = grupo_e_inicio(pid as i32).unwrap();
        assert_eq!(grupo, pid as i32);
        assert!(inicio > 0);
        assert!(memoria_de(pid).is_some_and(|m| m > 0));
        assert!(memoria_total().is_some_and(|m| m > 0));
    }

    #[test]
    fn mide_el_job_de_un_comando() {
        use futures::{StreamExt, executor::block_on};
        let dir = tempfile::TempDir::new().unwrap();
        let ej = proceso::iniciar(dir.path(), "ping -n 3 127.0.0.1 >nul", &[], false).unwrap();
        let uso = medir(ej.pgid).expect("el job tiene procesos");
        assert!(uso.procesos >= 1 && uso.memoria > 0);
        assert!(!procesos_de_grupo(ej.pgid).is_empty());
        let _: Vec<_> = block_on(ej.eventos.collect());
        assert_eq!(medir(ej.pgid), None);
    }
}
