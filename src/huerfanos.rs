//! Los grupos de procesos que lanzó Executor, anotados en disco mientras corren.
//! Si Executor termina sin poder cerrarlos (se colgó, lo mataron con `kill -9`),
//! al abrirse otra vez cierra los que sigan vivos.
//!
//! Cada instancia escribe su propio archivo, con su pid de nombre, en
//! `$XDG_RUNTIME_DIR/executor/`: así no toca los procesos de otra instancia que
//! sigue abierta. Esa carpeta se vacía al cerrar la sesión o reiniciar, y el
//! archivo guarda además el arranque del sistema, por si no hay `XDG_RUNTIME_DIR`.
//!
//! En Windows no se anota nada: cada comando corre en un job que Windows
//! cierra, con todo lo que tenga dentro, en cuanto Executor termina.

use std::{
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use crate::sistema;

/// Un grupo lanzado por Executor: su id y cuándo arrancó su líder (el shell),
/// para no confundirlo con otro grupo que reciba el mismo número más adelante.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grupo {
    pub pgid: i32,
    pub inicio: u64,
}

impl Grupo {
    /// El grupo cuyo líder es `pgid`, si el proceso todavía existe.
    pub fn de(pgid: i32) -> Option<Self> {
        let (_, inicio) = sistema::grupo_e_inicio(pgid)?;
        Some(Grupo { pgid, inicio })
    }

    /// Cuántos procesos de este usuario siguen en el grupo. Da 0 si el número
    /// ya es de otro grupo: su líder arrancó en otro momento, o hay procesos
    /// que arrancaron antes que el líder que se anotó.
    fn vivos(&self) -> usize {
        let miembros = sistema::procesos_de_grupo(self.pgid);
        let es_el_mismo = miembros.iter().all(|&(pid, inicio)| {
            inicio >= self.inicio && (pid != self.pgid || inicio == self.inicio)
        });
        if es_el_mismo { miembros.len() } else { 0 }
    }
}

fn carpeta() -> Option<PathBuf> {
    // Las pruebas lanzan procesos de verdad: que no se anoten en la carpeta real.
    if cfg!(test) || cfg!(windows) {
        return None;
    }
    Some(
        dirs::runtime_dir()
            .or_else(dirs::state_dir)?
            .join("executor"),
    )
}

/// Identifica este arranque del sistema: tras reiniciar, ningún grupo anotado
/// sigue vivo. No cambia mientras Executor corre: se lee una vez.
fn arranque() -> &'static str {
    static ARRANQUE: OnceLock<String> = OnceLock::new();
    ARRANQUE.get_or_init(|| {
        fs::read_to_string("/proc/sys/kernel/random/boot_id")
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    })
}

/// Esta instancia de Executor: pid y momento de arranque (se lee una vez).
fn yo() -> (i32, u64) {
    static YO: OnceLock<(i32, u64)> = OnceLock::new();
    *YO.get_or_init(|| {
        let pid = std::process::id().cast_signed();
        (pid, sistema::grupo_e_inicio(pid).map_or(0, |(_, i)| i))
    })
}

/// Anota los grupos que esta instancia tiene en marcha; sin ninguno, borra su archivo.
pub fn anotar(grupos: &[Grupo]) {
    if let Some(dir) = carpeta()
        && let Err(e) = anotar_en(&dir, yo(), grupos)
    {
        eprintln!("executor: no se pudieron anotar los procesos en marcha: {e}");
    }
}

fn anotar_en(dir: &Path, (pid, inicio): (i32, u64), grupos: &[Grupo]) -> io::Result<()> {
    let archivo = dir.join(pid.to_string());
    if grupos.is_empty() {
        return match fs::remove_file(&archivo) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    fs::create_dir_all(dir)?;
    let mut texto = format!("arranque {}\ndueno {pid} {inicio}\n", arranque());
    for g in grupos {
        let _ = writeln!(texto, "grupo {} {}", g.pgid, g.inicio);
    }
    // Se escribe aparte y se renombra, para que nunca quede a medias.
    let temporal = dir.join(format!(".{pid}.tmp"));
    fs::write(&temporal, texto)?;
    fs::rename(temporal, archivo)
}

/// Al abrir: cierra los grupos que dejaron instancias que ya no corren.
/// Devuelve cuántos procesos seguían vivos en ellos.
pub fn cerrar_los_que_quedaron() -> usize {
    let Some(dir) = carpeta() else {
        return 0;
    };
    let mut procesos = 0;
    for (grupo, vivos) in recoger_en(&dir, yo().0) {
        procesos += vivos;
        crate::proceso::cerrar_huerfano(grupo);
    }
    procesos
}

/// Los grupos que siguen vivos de instancias que ya no corren, con cuántos
/// procesos tiene cada uno. Borra los archivos de esas instancias.
fn recoger_en(dir: &Path, mi_pid: i32) -> Vec<(Grupo, usize)> {
    let Ok(entradas) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let este_arranque = arranque();
    let mut quedaron = Vec::new();
    for entrada in entradas.flatten() {
        let ruta = entrada.path();
        let Some(dueno) = ruta
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.parse::<i32>().ok())
        else {
            continue;
        };
        if dueno == mi_pid {
            continue;
        }
        let Ok(texto) = fs::read_to_string(&ruta) else {
            continue;
        };
        let anotado = leer(&texto);
        // Si la instancia sigue abierta, sus procesos son suyos.
        let sigue_abierta = anotado.dueno.is_some_and(|(pid, inicio)| {
            sistema::grupo_e_inicio(pid).is_some_and(|(_, i)| i == inicio)
        });
        if sigue_abierta {
            continue;
        }
        if anotado.arranque == este_arranque {
            for grupo in anotado.grupos {
                let vivos = grupo.vivos();
                if vivos > 0 {
                    quedaron.push((grupo, vivos));
                }
            }
        }
        let _ = fs::remove_file(&ruta);
    }
    quedaron
}

#[derive(Default)]
struct Anotado {
    arranque: String,
    dueno: Option<(i32, u64)>,
    grupos: Vec<Grupo>,
}

fn leer(texto: &str) -> Anotado {
    let mut anotado = Anotado::default();
    for linea in texto.lines() {
        let mut partes = linea.split_whitespace();
        let clave = partes.next();
        let mut numeros = partes.clone().map(str::parse::<u64>);
        let pid = numeros.next().and_then(|n| i32::try_from(n.ok()?).ok());
        let par = (pid, numeros.next().and_then(Result::ok));
        match (clave, par) {
            (Some("arranque"), _) => {
                anotado.arranque = partes.collect::<Vec<_>>().join(" ");
            }
            (Some("dueno"), (Some(pid), Some(inicio))) => {
                anotado.dueno = Some((pid, inicio));
            }
            (Some("grupo"), (Some(pgid), Some(inicio))) => {
                anotado.grupos.push(Grupo { pgid, inicio });
            }
            _ => {}
        }
    }
    anotado
}

#[cfg(all(test, unix))]
mod tests {
    use std::{
        os::unix::process::CommandExt,
        process::{Child, Command},
    };

    use super::*;

    /// Un `sleep` en su propio grupo, como los que lanza Executor.
    fn grupo_suelto() -> (Child, Grupo) {
        let hijo = Command::new("sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
        let grupo = Grupo::de(hijo.id() as i32).unwrap();
        (hijo, grupo)
    }

    fn terminar(mut hijo: Child) {
        let _ = hijo.kill();
        let _ = hijo.wait();
    }

    /// Un pid que no existe: el de un Executor que ya se cerró.
    const DUENO_MUERTO: (i32, u64) = (i32::MAX - 7, 1);

    #[test]
    fn recoge_los_grupos_de_una_instancia_que_ya_no_corre() {
        let dir = tempfile::TempDir::new().unwrap();
        let (hijo, grupo) = grupo_suelto();
        anotar_en(dir.path(), DUENO_MUERTO, &[grupo]).unwrap();
        assert_eq!(recoger_en(dir.path(), 1), vec![(grupo, 1)]);
        assert!(
            fs::read_dir(dir.path()).unwrap().next().is_none(),
            "el archivo se borra"
        );
        terminar(hijo);
    }

    #[test]
    fn no_toca_los_de_una_instancia_abierta() {
        let dir = tempfile::TempDir::new().unwrap();
        let (hijo, grupo) = grupo_suelto();
        // El proceso de pruebas hace de otra instancia de Executor que sigue abierta.
        anotar_en(dir.path(), yo(), &[grupo]).unwrap();
        assert!(recoger_en(dir.path(), 1).is_empty());
        assert!(dir.path().join(yo().0.to_string()).exists());
        // Y la propia instancia no se recoge a sí misma.
        anotar_en(dir.path(), DUENO_MUERTO, &[grupo]).unwrap();
        assert!(recoger_en(dir.path(), DUENO_MUERTO.0).is_empty());
        terminar(hijo);
    }

    #[test]
    fn ignora_grupos_muertos_o_con_el_numero_reciclado() {
        let dir = tempfile::TempDir::new().unwrap();
        let (hijo, grupo) = grupo_suelto();
        let (muerto, grupo_muerto) = grupo_suelto();
        terminar(muerto);
        // El mismo número, pero con un líder que arrancó en otro momento.
        let reciclado = Grupo {
            inicio: grupo.inicio + 1,
            ..grupo
        };
        anotar_en(dir.path(), DUENO_MUERTO, &[grupo_muerto, reciclado]).unwrap();
        assert!(recoger_en(dir.path(), 1).is_empty());
        terminar(hijo);
    }

    #[test]
    fn de_otro_arranque_del_sistema_no_cierra_nada() {
        let dir = tempfile::TempDir::new().unwrap();
        let (hijo, grupo) = grupo_suelto();
        let ruta = dir.path().join(DUENO_MUERTO.0.to_string());
        fs::write(
            &ruta,
            format!(
                "arranque otro\ndueno {} {}\ngrupo {} {}\n",
                DUENO_MUERTO.0, DUENO_MUERTO.1, grupo.pgid, grupo.inicio
            ),
        )
        .unwrap();
        assert!(recoger_en(dir.path(), 1).is_empty());
        assert!(!ruta.exists());
        terminar(hijo);
    }

    #[test]
    fn sin_grupos_borra_el_archivo() {
        let dir = tempfile::TempDir::new().unwrap();
        let (hijo, grupo) = grupo_suelto();
        anotar_en(dir.path(), DUENO_MUERTO, &[grupo]).unwrap();
        anotar_en(dir.path(), DUENO_MUERTO, &[]).unwrap();
        assert!(fs::read_dir(dir.path()).unwrap().next().is_none());
        terminar(hijo);
    }
}
