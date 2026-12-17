//! Procesos en Windows. No hay grupos de procesos ni señales como en Linux:
//!
//! - **Grupo**: cada comando corre en un *job* de Windows, que reúne al shell y
//!   a todo lo que lance. El job se crea con `KILL_ON_JOB_CLOSE`: cuando
//!   Executor lo suelta, o cuando Executor termina de cualquier forma (aunque se
//!   cuelgue o lo maten), Windows cierra todo lo que quedaba dentro. Por eso en
//!   Windows no hace falta anotar en disco los procesos en marcha.
//! - **Shell**: `cmd.exe /D /S /C "<línea>"` (o el de `%COMSPEC%`), sin ventana.
//!   Toma el PATH del entorno de Executor, que es el de la sesión del usuario.
//! - **Ctrl+C**: el comando corre en su propia consola, sin ventana. Para
//!   detenerlo, Executor se une un momento a esa consola y le manda Ctrl+C (y
//!   luego Ctrl+Break), que reciben todos sus procesos, como en una terminal.
//!   Si no responden, se cierra el job entero.
//!
//! El id del «grupo» es el pid del shell: así el resto de la app lo trata
//! igual que el `pgid` de Linux.

use std::{
    ffi::c_void,
    io, iter, mem,
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::Path,
    process::{Child, Command, ExitStatus},
    ptr,
    sync::{
        Arc, Mutex, Once,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::{
            Console::{
                ATTACH_PARENT_PROCESS, AttachConsole, CTRL_BREAK_EVENT, CTRL_C_EVENT, FreeConsole,
                GenerateConsoleCtrlEvent, GetConsoleWindow, SetConsoleCtrlHandler,
            },
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
                JOBOBJECT_BASIC_PROCESS_ID_LIST, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JobObjectBasicAccountingInformation, JobObjectBasicProcessIdList,
                JobObjectExtendedLimitInformation, QueryInformationJobObject,
                SetInformationJobObject, TerminateJobObject,
            },
            Threading::{CREATE_NO_WINDOW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    },
    core::BOOL,
};

use super::Fin;

/// Lo que devuelve un proceso que terminó con Ctrl+C (`STATUS_CONTROL_C_EXIT`).
const SALIDA_CTRL_C: u32 = 0xC000_013A;

// ---------------------------------------------------------------- jobs

/// Un job de Windows. Al soltar el último [`Arc`] se cierra, y con él lo que
/// siga corriendo dentro.
pub(crate) struct Job(HANDLE);

// SAFETY: un HANDLE de job se puede usar desde cualquier hilo.
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: el handle es nuestro y se cierra una sola vez.
        unsafe { CloseHandle(self.0) };
    }
}

impl Job {
    fn nuevo() -> io::Result<Job> {
        // SAFETY: sin atributos ni nombre; se comprueba el handle devuelto.
        let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Job(handle);
        // SAFETY: la estructura es de datos planos; todo a cero es válido.
        let mut limites: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { mem::zeroed() };
        limites.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: se pasa la estructura que corresponde a la clase pedida, con su tamaño.
        let ok = unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&raw const limites).cast::<c_void>(),
                mem::size_of_val(&limites) as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    /// Tiempo de CPU (en intervalos de 100 ns) y procesos vivos del job.
    pub(crate) fn contabilidad(&self) -> Option<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION> {
        // SAFETY: la estructura es de datos planos; todo a cero es válido.
        let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { mem::zeroed() };
        // SAFETY: se pasa la estructura que corresponde a la clase pedida, con su tamaño.
        let ok = unsafe {
            QueryInformationJobObject(
                self.0,
                JobObjectBasicAccountingInformation,
                (&raw mut info).cast::<c_void>(),
                mem::size_of_val(&info) as u32,
                ptr::null_mut(),
            )
        };
        (ok != 0).then_some(info)
    }

    /// Los pid de los procesos que siguen en el job.
    pub(crate) fn pids(&self) -> Vec<u32> {
        // La lista va tras dos u32 de cabecera (8 bytes); se pide con un
        // búfer de `usize` para que quede bien alineada.
        let cabecera = 8 / mem::size_of::<usize>();
        let mut capacidad = 32;
        loop {
            let mut bufer = vec![0usize; cabecera + capacidad];
            // SAFETY: el búfer es más grande que la estructura y está alineado.
            let ok = unsafe {
                QueryInformationJobObject(
                    self.0,
                    JobObjectBasicProcessIdList,
                    bufer.as_mut_ptr().cast::<c_void>(),
                    (bufer.len() * mem::size_of::<usize>()) as u32,
                    ptr::null_mut(),
                )
            };
            // SAFETY: el búfer empieza con la cabecera de la estructura.
            let lista = unsafe { &*bufer.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>() };
            let (total, enviados) = (
                lista.NumberOfAssignedProcesses as usize,
                lista.NumberOfProcessIdsInList as usize,
            );
            if total > enviados && capacidad < 4096 {
                capacidad = total + 16;
                continue;
            }
            if ok == 0 && enviados == 0 {
                return Vec::new();
            }
            return bufer[cabecera..cabecera + enviados.min(capacidad)]
                .iter()
                .map(|&pid| pid as u32)
                .collect();
        }
    }

    /// ¿El proceso `pid` está en este job?
    pub(crate) fn contiene(&self, pid: u32) -> bool {
        // SAFETY: OpenProcess devuelve null si no se puede abrir; se cierra abajo.
        let proceso = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if proceso.is_null() {
            return false;
        }
        let mut dentro: BOOL = 0;
        // SAFETY: los dos handles son válidos y `dentro` vive en esta pila.
        let ok = unsafe { IsProcessInJob(proceso, self.0, &mut dentro) };
        // SAFETY: el handle se abrió arriba.
        unsafe { CloseHandle(proceso) };
        ok != 0 && dentro != 0
    }

    fn cerrar_todo(&self) {
        // SAFETY: el handle es válido mientras exista `self`.
        unsafe { TerminateJobObject(self.0, 1) };
    }
}

/// Los jobs de los comandos en marcha, con el pid del shell de cada uno.
static JOBS: Mutex<Vec<(i32, Arc<Job>)>> = Mutex::new(Vec::new());

fn con_jobs<R>(f: impl FnOnce(&mut Vec<(i32, Arc<Job>)>) -> R) -> R {
    f(&mut JOBS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// El job del comando cuyo shell es `pgid`.
pub(crate) fn job(pgid: i32) -> Option<Arc<Job>> {
    con_jobs(|jobs| {
        jobs.iter()
            .find(|(g, _)| *g == pgid)
            .map(|(_, j)| j.clone())
    })
}

/// Todos los jobs en marcha.
pub(crate) fn jobs() -> Vec<(i32, Arc<Job>)> {
    con_jobs(|jobs| jobs.clone())
}

// ---------------------------------------------------------------- arrancar

pub(super) fn comando(dir: &Path, linea: &str) -> Command {
    let shell = std::env::var_os("COMSPEC").unwrap_or_else(|| "cmd.exe".into());
    let mut comando = Command::new(shell);
    // `/S` hace que cmd quite solo las comillas de los extremos y deje la
    // línea tal cual, con sus propias comillas. `/D` no corre el AutoRun.
    comando
        .args(["/D", "/S", "/C"])
        .raw_arg(format!("\"{linea}\""))
        .current_dir(dir)
        .creation_flags(CREATE_NO_WINDOW);
    comando
}

/// Mete el shell recién lanzado en un job nuevo. Lo que el shell lance desde
/// ahora queda dentro (no puede salirse: el job no lo permite).
pub(super) fn agrupar(hijo: &mut Child) -> io::Result<i32> {
    let pgid = hijo.id() as i32;
    let asignado = Job::nuevo().and_then(|job| {
        // SAFETY: el handle del hijo es válido mientras viva `hijo`.
        let ok = unsafe { AssignProcessToJobObject(job.0, hijo.as_raw_handle() as HANDLE) };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(job)
        }
    });
    match asignado {
        Ok(job) => {
            con_jobs(|jobs| jobs.push((pgid, Arc::new(job))));
            Ok(pgid)
        }
        Err(e) => {
            // Sin job no se podría detener lo que lance: mejor no dejarlo correr.
            let _ = hijo.kill();
            let _ = hijo.wait();
            Err(e)
        }
    }
}

/// El shell terminó: se suelta su job, y Windows cierra lo que quedara dentro.
pub(super) fn soltar(pgid: i32) {
    let job = con_jobs(|jobs| {
        let i = jobs.iter().position(|(g, _)| *g == pgid)?;
        Some(jobs.remove(i))
    });
    drop(job);
}

pub(super) fn fin(estado: ExitStatus) -> Fin {
    match estado.code() {
        // Ctrl+C: se cuenta como la señal SIGINT, igual que en Linux.
        Some(c) if c as u32 == SALIDA_CTRL_C => Fin::Senal(2),
        Some(c) => Fin::Codigo(c),
        None => Fin::Codigo(-1),
    }
}

// ---------------------------------------------------------------- detener

/// Ctrl+C a la consola del comando. Devuelve `false` si no se pudo mandar.
pub(super) fn interrumpir(pgid: i32) -> bool {
    enviar(pgid, CTRL_C_EVENT)
}

/// Ctrl+Break, que no se puede ignorar tan fácil como Ctrl+C.
pub(super) fn terminar(pgid: i32) -> bool {
    enviar(pgid, CTRL_BREAK_EVENT)
}

pub(super) fn matar(pgid: i32) {
    if let Some(job) = job(pgid) {
        job.cerrar_todo();
    }
}

pub(super) fn vivo(pgid: i32) -> bool {
    job(pgid)
        .and_then(|j| j.contabilidad())
        .is_some_and(|info| info.ActiveProcesses > 0)
}

/// Tras un Ctrl+C, el cmd que corre un `.cmd` (`npm`, `pnpm`…) pregunta
/// «¿Desea terminar el trabajo por lotes (S/N)?» y se queda esperando. Si en
/// el job solo quedan shells así, el programa ya terminó: se cierran.
pub(super) fn rematar_si_solo_quedan_shells(pgid: i32) {
    let Some(job) = job(pgid) else {
        return;
    };
    let nombres: Vec<String> = job
        .pids()
        .into_iter()
        .filter_map(crate::sistema::nombre_de_proceso)
        .collect();
    let solo_shells = !nombres.is_empty()
        && nombres
            .iter()
            .all(|n| n.eq_ignore_ascii_case("cmd") || n.eq_ignore_ascii_case("conhost"));
    if solo_shells {
        job.cerrar_todo();
    }
}

/// Para que no se crucen dos envíos: la consola a la que está unido Executor
/// es una sola para todo el proceso.
static CONSOLA: Mutex<()> = Mutex::new(());

/// Se une a la consola del comando, le manda el evento y la suelta.
fn enviar(pgid: i32, evento: u32) -> bool {
    let Some(job) = job(pgid) else {
        return false;
    };
    vigilar_consola();
    let otros = job.pids();
    let _consola = CONSOLA.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: llamadas de consola sin punteros; la consola propia (si Executor
    // se abrió desde una terminal) se recupera al final.
    unsafe {
        let tenia_consola = !GetConsoleWindow().is_null();
        FreeConsole();
        let mut enviado = false;
        // El shell primero; si ya terminó, cualquier otro comparte su consola.
        for pid in iter::once(pgid as u32).chain(otros) {
            if AttachConsole(pid) != 0 {
                // Unirse a una consola deja solo el manejador por defecto, que
                // cerraría Executor con el eco: se vuelve a poner el propio.
                poner_manejador();
                // El evento llega a todos los de la consola, Executor incluido.
                ignorar_eventos_un_momento();
                ECO.store(false, Ordering::SeqCst);
                enviado = GenerateConsoleCtrlEvent(evento, 0) != 0;
                // Se espera el eco antes de soltar la consola: si llegara
                // después, podría encontrar otra vez solo el manejador por defecto.
                if enviado {
                    esperar_eco(Duration::from_secs(1));
                }
                FreeConsole();
                break;
            }
        }
        if tenia_consola {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
        poner_manejador();
        enviado
    }
}

/// Espera, como mucho `limite`, a que llegue a Executor el eco del evento.
fn esperar_eco(limite: Duration) {
    let hasta = std::time::Instant::now() + limite;
    while !ECO.load(Ordering::SeqCst) && std::time::Instant::now() < hasta {
        std::thread::sleep(Duration::from_millis(5));
    }
}

// ---------------------------------------------------------------- la consola de Executor

/// Hasta cuándo (ms desde 1970) Executor ignora los Ctrl+C que le llegan:
/// son los que acaba de mandar a un comando.
static IGNORAR_HASTA: AtomicU64 = AtomicU64::new(0);

/// Ya llegó el eco del último evento que se mandó.
static ECO: AtomicBool = AtomicBool::new(false);

fn ahora_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn ignorar_eventos_un_momento() {
    let hasta = ahora_ms() + Duration::from_secs(2).as_millis() as u64;
    IGNORAR_HASTA.store(hasta, Ordering::SeqCst);
}

/// Atiende los eventos de consola de Executor: si es el eco de un Ctrl+C que
/// mandó a un comando, lo ignora; si es de verdad (Ctrl+C en la terminal desde
/// la que se abrió, o se cierra esa terminal), detiene los procesos y sale,
/// como con SIGINT o SIGTERM en Linux.
unsafe extern "system" fn al_evento(_tipo: u32) -> BOOL {
    if ahora_ms() <= IGNORAR_HASTA.load(Ordering::SeqCst) {
        ECO.store(true, Ordering::SeqCst);
        return 1;
    }
    super::detener_al_salir();
    std::process::exit(SALIDA_CTRL_C as i32);
}

/// Instala el manejador de eventos de consola. Hace falta antes de mandar el
/// primer Ctrl+C: sin él, el eco cerraría Executor.
pub(crate) fn vigilar_consola() {
    static UNA_VEZ: Once = Once::new();
    UNA_VEZ.call_once(poner_manejador);
}

/// Deja `al_evento` instalado una sola vez: lo quita (si estaba) y lo pone.
fn poner_manejador() {
    // SAFETY: `al_evento` vive todo el programa.
    unsafe {
        SetConsoleCtrlHandler(Some(al_evento), 0);
        SetConsoleCtrlHandler(Some(al_evento), 1);
    }
}
