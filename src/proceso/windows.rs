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

const SALIDA_CTRL_C: u32 = 0xC000_013A;

pub(crate) struct Job(HANDLE);

unsafe impl Send for Job {}
unsafe impl Sync for Job {}

impl Drop for Job {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

impl Job {
    fn nuevo() -> io::Result<Job> {
        let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Job(handle);
        let mut limites: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { mem::zeroed() };
        limites.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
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

    pub(crate) fn contabilidad(&self) -> Option<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION> {
        let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { mem::zeroed() };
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

    pub(crate) fn pids(&self) -> Vec<u32> {
        let cabecera = 8 / mem::size_of::<usize>();
        let mut capacidad = 32;
        loop {
            let mut bufer = vec![0usize; cabecera + capacidad];
            let ok = unsafe {
                QueryInformationJobObject(
                    self.0,
                    JobObjectBasicProcessIdList,
                    bufer.as_mut_ptr().cast::<c_void>(),
                    (bufer.len() * mem::size_of::<usize>()) as u32,
                    ptr::null_mut(),
                )
            };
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

    pub(crate) fn contiene(&self, pid: u32) -> bool {
        let proceso = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if proceso.is_null() {
            return false;
        }
        let mut dentro: BOOL = 0;
        let ok = unsafe { IsProcessInJob(proceso, self.0, &mut dentro) };
        unsafe { CloseHandle(proceso) };
        ok != 0 && dentro != 0
    }

    fn cerrar_todo(&self) {
        unsafe { TerminateJobObject(self.0, 1) };
    }
}

static JOBS: Mutex<Vec<(i32, Arc<Job>)>> = Mutex::new(Vec::new());

fn con_jobs<R>(f: impl FnOnce(&mut Vec<(i32, Arc<Job>)>) -> R) -> R {
    f(&mut JOBS.lock().unwrap_or_else(|e| e.into_inner()))
}

pub(crate) fn job(pgid: i32) -> Option<Arc<Job>> {
    con_jobs(|jobs| {
        jobs.iter()
            .find(|(g, _)| *g == pgid)
            .map(|(_, j)| j.clone())
    })
}

pub(crate) fn jobs() -> Vec<(i32, Arc<Job>)> {
    con_jobs(|jobs| jobs.clone())
}

pub(super) fn comando(dir: &Path, linea: &str) -> Command {
    let shell = std::env::var_os("COMSPEC").unwrap_or_else(|| "cmd.exe".into());
    let mut comando = Command::new(shell);
    comando
        .args(["/D", "/S", "/C"])
        .raw_arg(format!("\"{linea}\""))
        .current_dir(dir)
        .creation_flags(CREATE_NO_WINDOW);
    comando
}

pub(super) fn agrupar(hijo: &mut Child) -> io::Result<i32> {
    let pgid = hijo.id() as i32;
    let asignado = Job::nuevo().and_then(|job| {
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
            let _ = hijo.kill();
            let _ = hijo.wait();
            Err(e)
        }
    }
}

pub(super) fn soltar(pgid: i32) {
    let job = con_jobs(|jobs| {
        let i = jobs.iter().position(|(g, _)| *g == pgid)?;
        Some(jobs.remove(i))
    });
    drop(job);
}

pub(super) fn fin(estado: ExitStatus) -> Fin {
    match estado.code() {
        Some(c) if c as u32 == SALIDA_CTRL_C => Fin::Senal(2),
        Some(c) => Fin::Codigo(c),
        None => Fin::Codigo(-1),
    }
}

pub(super) fn interrumpir(pgid: i32) -> bool {
    enviar(pgid, CTRL_C_EVENT)
}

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

static CONSOLA: Mutex<()> = Mutex::new(());

fn enviar(pgid: i32, evento: u32) -> bool {
    let Some(job) = job(pgid) else {
        return false;
    };
    vigilar_consola();
    let otros = job.pids();
    let _consola = CONSOLA.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        let tenia_consola = !GetConsoleWindow().is_null();
        FreeConsole();
        let mut enviado = false;
        for pid in iter::once(pgid as u32).chain(otros) {
            if AttachConsole(pid) != 0 {
                poner_manejador();
                ignorar_eventos_un_momento();
                ECO.store(false, Ordering::SeqCst);
                enviado = GenerateConsoleCtrlEvent(evento, 0) != 0;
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

fn esperar_eco(limite: Duration) {
    let hasta = std::time::Instant::now() + limite;
    while !ECO.load(Ordering::SeqCst) && std::time::Instant::now() < hasta {
        std::thread::sleep(Duration::from_millis(5));
    }
}

static IGNORAR_HASTA: AtomicU64 = AtomicU64::new(0);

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

unsafe extern "system" fn al_evento(_tipo: u32) -> BOOL {
    if ahora_ms() <= IGNORAR_HASTA.load(Ordering::SeqCst) {
        ECO.store(true, Ordering::SeqCst);
        return 1;
    }
    super::detener_al_salir();
    std::process::exit(SALIDA_CTRL_C as i32);
}

pub(crate) fn vigilar_consola() {
    static UNA_VEZ: Once = Once::new();
    UNA_VEZ.call_once(poner_manejador);
}

fn poner_manejador() {
    unsafe {
        SetConsoleCtrlHandler(Some(al_evento), 0);
        SetConsoleCtrlHandler(Some(al_evento), 1);
    }
}
