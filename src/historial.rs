//! El registro de cada proyecto guardado en disco, para verlo al volver a abrir
//! Executor («¿por qué se cayó ayer?»). Se guardan como mucho [`MAX_LINEAS`]
//! por proyecto, como texto: una cabecera y una línea por línea del registro.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const MAX_LINEAS: usize = 2_000;
const CABECERA: &str = "executor-registro 1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    Normal,
    Error,
    Sistema,
}

impl Tipo {
    fn letra(self) -> char {
        match self {
            Tipo::Normal => 'N',
            Tipo::Error => 'E',
            Tipo::Sistema => 'S',
        }
    }

    fn de_letra(c: &str) -> Option<Tipo> {
        match c {
            "N" => Some(Tipo::Normal),
            "E" => Some(Tipo::Error),
            "S" => Some(Tipo::Sistema),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guardada {
    pub tipo: Tipo,
    pub hora: String,
    pub texto: String,
}

/// Lo que quedó de la sesión anterior de un proyecto.
#[derive(Debug, PartialEq, Eq)]
pub struct Anterior {
    /// Cuándo terminó la última ejecución.
    pub cuando: SystemTime,
    /// Cómo terminó, en palabras («terminó con código 1»).
    pub como: String,
    pub lineas: Vec<Guardada>,
}

/// Carpeta de los registros: junto a la configuración, para que
/// `EXECUTOR_CONFIG` también aparte los registros de una instancia de prueba.
fn carpeta() -> Option<PathBuf> {
    match std::env::var_os("EXECUTOR_CONFIG") {
        Some(config) => Path::new(&config).parent().map(|d| d.join("registros")),
        None => dirs::state_dir()
            .or_else(dirs::data_local_dir)
            .map(|d| d.join("executor").join("registros")),
    }
}

/// Nombre del archivo de un proyecto: la carpeta (para reconocerlo) y un
/// resumen de la ruta completa (para no confundir dos `web`).
fn nombre_archivo(proyecto: &Path, clave: Option<&str>) -> String {
    let hash = proyecto
        .to_string_lossy()
        .bytes()
        .chain(
            clave
                .into_iter()
                .flat_map(|c| std::iter::once(0).chain(c.bytes())),
        )
        .fold(0xcbf2_9ce4_8422_2325_u64, |a, b| {
            (a ^ b as u64).wrapping_mul(0x0100_0000_01b3)
        });
    let carpeta: String = proyecto
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    format!("{carpeta}-{hash:016x}.log")
}

fn escribir(anterior: &Anterior) -> String {
    let segundos = anterior
        .cuando
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let como = anterior.como.replace(['\t', '\n'], " ");
    let mut texto = format!("{CABECERA}\t{segundos}\t{como}\n");
    let desde = anterior.lineas.len().saturating_sub(MAX_LINEAS);
    for l in &anterior.lineas[desde..] {
        let linea = l.texto.replace('\n', " ");
        texto.push_str(&format!("{}\t{}\t{linea}\n", l.tipo.letra(), l.hora));
    }
    texto
}

fn interpretar(texto: &str) -> Option<Anterior> {
    let mut lineas = texto.lines();
    let mut cabecera = lineas.next()?.splitn(3, '\t');
    if cabecera.next()? != CABECERA {
        return None;
    }
    let segundos: u64 = cabecera.next()?.parse().ok()?;
    let como = cabecera.next().unwrap_or_default().to_string();
    let lineas = lineas
        .filter_map(|l| {
            let mut partes = l.splitn(3, '\t');
            let tipo = Tipo::de_letra(partes.next()?)?;
            let hora = partes.next()?.to_string();
            let texto = partes.next().unwrap_or_default().to_string();
            Some(Guardada { tipo, hora, texto })
        })
        .collect();
    Some(Anterior {
        cuando: UNIX_EPOCH + Duration::from_secs(segundos),
        como,
        lineas,
    })
}

/// Guarda el registro del proyecto (las últimas [`MAX_LINEAS`] líneas),
/// escribiendo antes en un temporal para no dejar un archivo a medias.
pub fn guardar(proyecto: &Path, clave: Option<&str>, anterior: &Anterior) -> io::Result<()> {
    let dir = carpeta().ok_or_else(|| io::Error::other("sin carpeta de datos"))?;
    guardar_en(&dir, proyecto, clave, anterior)
}

fn guardar_en(
    dir: &Path,
    proyecto: &Path,
    clave: Option<&str>,
    anterior: &Anterior,
) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let destino = dir.join(nombre_archivo(proyecto, clave));
    // Dos procesos que terminan a la vez no comparten el temporal.
    static CONTADOR: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = CONTADOR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temporal = destino.with_extension(format!("log.{}-{n}.tmp", std::process::id()));
    fs::write(&temporal, escribir(anterior))?;
    fs::rename(&temporal, destino)
}

pub fn leer(proyecto: &Path, clave: Option<&str>) -> Option<Anterior> {
    leer_de(&carpeta()?, proyecto, clave)
}

fn leer_de(dir: &Path, proyecto: &Path, clave: Option<&str>) -> Option<Anterior> {
    interpretar(&fs::read_to_string(dir.join(nombre_archivo(proyecto, clave))).ok()?)
}

/// Al quitar un proyecto de la lista, su registro guardado sobra.
pub fn borrar(proyecto: &Path, clave: Option<&str>) {
    if let Some(dir) = carpeta() {
        let _ = fs::remove_file(dir.join(nombre_archivo(proyecto, clave)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linea(tipo: Tipo, texto: &str) -> Guardada {
        Guardada {
            tipo,
            hora: "18:02:11".into(),
            texto: texto.into(),
        }
    }

    #[test]
    fn guarda_y_lee_lo_mismo() {
        let dir = tempfile::TempDir::new().unwrap();
        let proyecto = Path::new("/home/x/mi web");
        let anterior = Anterior {
            cuando: UNIX_EPOCH + Duration::from_secs(1_765_990_000),
            como: "terminó con código 1".into(),
            lineas: vec![
                linea(Tipo::Sistema, "$ npm run dev"),
                linea(Tipo::Normal, "a\tb"),
                linea(Tipo::Error, "Error: boom"),
            ],
        };
        guardar_en(dir.path(), proyecto, None, &anterior).unwrap();
        let leido = leer_de(dir.path(), proyecto, None).unwrap();
        assert_eq!(leido, anterior);
        assert!(nombre_archivo(proyecto, None).starts_with("mi_web-"));
        // Otra carpeta con el mismo nombre, u otra entrada de la misma, no lo pisan.
        assert_ne!(
            nombre_archivo(proyecto, None),
            nombre_archivo(Path::new("/y/mi web"), None)
        );
        assert_ne!(
            nombre_archivo(proyecto, None),
            nombre_archivo(proyecto, Some("tailwind"))
        );
        assert_eq!(leer_de(dir.path(), Path::new("/otra"), None), None);
        assert_eq!(leer_de(dir.path(), proyecto, Some("tailwind")), None);
    }

    #[test]
    fn guarda_solo_las_ultimas_lineas() {
        let lineas = (0..MAX_LINEAS + 10)
            .map(|i| linea(Tipo::Normal, &i.to_string()))
            .collect();
        let anterior = Anterior {
            cuando: UNIX_EPOCH,
            como: String::new(),
            lineas,
        };
        let leido = interpretar(&escribir(&anterior)).unwrap();
        assert_eq!(leido.lineas.len(), MAX_LINEAS);
        assert_eq!(leido.lineas[0].texto, "10");
    }

    #[test]
    fn un_archivo_ajeno_no_se_lee() {
        assert_eq!(interpretar("hola\nN\t1\tx"), None);
        assert_eq!(interpretar(""), None);
    }
}
