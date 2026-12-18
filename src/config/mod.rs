//! Guarda la lista de carpetas, lo elegido para cada una y las preferencias en
//! `~/.config/executor/config.json` (o en `$EXECUTOR_CONFIG`). Si todavía no
//! existe, se lee la de `~/.config/procesos-dev/`, el nombre anterior de la app.

pub mod dotenv;
mod entorno;

pub use entorno::leer_entorno;

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::{Deserialize, Serialize};

use crate::idioma::Idioma;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub proyectos: Vec<ProyectoGuardado>,
    #[serde(default)]
    pub preferencias: Preferencias,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grupos: Vec<GrupoGuardado>,
}

/// Proyectos que se arrancan juntos, en orden: cada uno cuando el anterior está listo.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GrupoGuardado {
    pub nombre: String,
    /// Sus proyectos, en el orden de arranque.
    #[serde(default)]
    pub proyectos: Vec<MiembroGuardado>,
}

/// Un proyecto de un grupo: su carpeta o, si hay varias entradas de la misma
/// carpeta (cada una con su comando), la carpeta y la clave de la entrada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MiembroGuardado {
    Ruta(PathBuf),
    Entrada { ruta: PathBuf, clave: String },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProyectoGuardado {
    pub ruta: PathBuf,
    /// Distingue las entradas de una misma carpeta que corren otro comando a la vez.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clave: Option<String>,
    /// Comando elegido a mano. Si no hay, se usa el recomendado por la detección.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comando: Option<String>,
    /// Nombre para mostrar en lugar del de la carpeta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    /// Comandos escritos a mano, además de los detectados.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub propios: Vec<ComandoPropio>,
    /// Variables de entorno, como se escriben en el shell: `PORT=3000 DEBUG=1`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub entorno: String,
    /// Archivos `.env` de la carpeta que se cargan antes de `entorno`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub archivos_entorno: Vec<String>,
    /// Cuándo se considera listo: vacío (automático), un puerto, un texto de la salida o una URL.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub listo: String,
    /// Proyectos que tienen que estar listos antes de arrancarlo, por nombre y
    /// separados por comas: `db, migraciones`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub despues_de: String,
    /// Vuelve a arrancar el proceso si termina con error.
    #[serde(default, skip_serializing_if = "no")]
    pub reinicio_automatico: bool,
    /// Arranca el proceso al abrir la app.
    #[serde(default, skip_serializing_if = "no")]
    pub al_abrir: bool,
    /// Lo reinicia cuando cambia un archivo de la carpeta.
    #[serde(default, skip_serializing_if = "no")]
    pub al_guardar: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComandoPropio {
    pub etiqueta: String,
    pub linea: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preferencias {
    /// Tamaño de letra del registro, en píxeles.
    #[serde(default = "tamano_por_defecto")]
    pub tamano_letra: f32,
    /// Muestra la hora a la que llegó cada línea.
    #[serde(default)]
    pub horas: bool,
    /// Avisa con una notificación del escritorio cuando un proceso falla.
    #[serde(default = "si")]
    pub notificaciones: bool,
    /// Idioma elegido a mano. Si no hay, se usa el del sistema.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idioma: Option<Idioma>,
    /// Pide a los programas sus propios colores (si no, se resalta a mano).
    #[serde(default = "si")]
    pub colores: bool,
    /// Ancho y alto de la ventana la última vez.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ventana: Option<(f32, f32)>,
}

impl Default for Preferencias {
    fn default() -> Self {
        Self {
            tamano_letra: tamano_por_defecto(),
            horas: false,
            notificaciones: true,
            colores: true,
            idioma: None,
            ventana: None,
        }
    }
}

pub const TAMANO_MINIMO: f32 = 9.;
pub const TAMANO_MAXIMO: f32 = 20.;

fn tamano_por_defecto() -> f32 {
    12.
}

fn si() -> bool {
    true
}

fn no(b: &bool) -> bool {
    !*b
}

fn ruta() -> Option<PathBuf> {
    std::env::var_os("EXECUTOR_CONFIG")
        .map(PathBuf::from)
        .or_else(|| dirs::config_dir().map(|d| d.join("executor").join("config.json")))
}

/// Configuración de cuando la app se llamaba «Procesos dev».
fn ruta_anterior() -> Option<PathBuf> {
    if std::env::var_os("EXECUTOR_CONFIG").is_some() {
        return None;
    }
    dirs::config_dir().map(|d| d.join("procesos-dev").join("config.json"))
}

/// Lee la configuración. Si el archivo existe pero no se puede leer (está
/// cortado, o es de una versión más nueva), lo aparta con otro nombre antes de
/// seguir con los valores por defecto, para que el siguiente guardado no lo
/// pise: devuelve también adónde lo movió.
pub fn cargar() -> (Config, Option<PathBuf>) {
    let (mut config, apartado) = match ruta().and_then(|r| Some((fs::read_to_string(&r).ok()?, r)))
    {
        Some((texto, ruta)) => match serde_json::from_str(&texto) {
            Ok(config) => (config, None),
            Err(_) => (Config::default(), apartar(&ruta)),
        },
        None => (
            ruta_anterior()
                .and_then(|r| fs::read_to_string(r).ok())
                .and_then(|texto| serde_json::from_str(&texto).ok())
                .unwrap_or_default(),
            None,
        ),
    };
    let p = &mut config.preferencias;
    if !p.tamano_letra.is_finite() {
        p.tamano_letra = tamano_por_defecto();
    }
    p.tamano_letra = p.tamano_letra.clamp(TAMANO_MINIMO, TAMANO_MAXIMO);
    (config, apartado)
}

/// Solo el idioma elegido, sin tocar nada si el archivo no se puede leer:
/// para que la línea de comandos hable como la ventana.
pub fn idioma_guardado() -> Option<Idioma> {
    let texto = fs::read_to_string(ruta()?).ok()?;
    serde_json::from_str::<Config>(&texto)
        .ok()?
        .preferencias
        .idioma
}

/// Renombra `config.json` a `config.json.ilegible-<fecha>`.
fn apartar(ruta: &Path) -> Option<PathBuf> {
    let mut nombre = ruta.file_name()?.to_os_string();
    nombre.push(format!(
        ".ilegible-{}",
        crate::formato::marca_archivo(SystemTime::now())
    ));
    let destino = ruta.with_file_name(nombre);
    fs::rename(ruta, &destino).ok().map(|()| destino)
}

pub fn guardar(config: &Config) -> io::Result<()> {
    let ruta = ruta().ok_or_else(|| {
        io::Error::other(crate::idioma::t(
            "no hay carpeta de configuración",
            "no configuration folder",
        ))
    })?;
    if let Some(carpeta) = ruta.parent() {
        fs::create_dir_all(carpeta)?;
    }
    let temporal = ruta.with_extension("json.tmp");
    let escrito = fs::write(&temporal, serde_json::to_string_pretty(config)?)
        .and_then(|()| fs::rename(&temporal, ruta));
    if escrito.is_err() {
        let _ = fs::remove_file(&temporal);
    }
    escrito
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_antigua_se_lee_con_valores_por_defecto() {
        let c: Config =
            serde_json::from_str(r#"{"proyectos":[{"ruta":"/x","comando":"npm run dev"}]}"#)
                .unwrap();
        assert_eq!(c.proyectos[0].comando.as_deref(), Some("npm run dev"));
        assert!(c.proyectos[0].propios.is_empty());
        assert!(!c.proyectos[0].reinicio_automatico);
        assert!(c.preferencias.notificaciones);
        assert_eq!(c.preferencias.tamano_letra, 12.);
        assert!(c.proyectos[0].archivos_entorno.is_empty());
        assert!(c.proyectos[0].listo.is_empty());
        assert!(c.grupos.is_empty());
    }

    #[test]
    fn grupos_con_rutas_sueltas_o_entradas() {
        let c: Config = serde_json::from_str(
            r#"{"grupos":[{"nombre":"x","proyectos":["/a",{"ruta":"/a","clave":"tw"}]}]}"#,
        )
        .unwrap();
        assert_eq!(
            c.grupos[0].proyectos,
            [
                MiembroGuardado::Ruta("/a".into()),
                MiembroGuardado::Entrada {
                    ruta: "/a".into(),
                    clave: "tw".into()
                }
            ]
        );
    }

    #[test]
    fn no_guarda_campos_vacios() {
        let c = Config {
            proyectos: vec![ProyectoGuardado {
                ruta: "/x".into(),
                ..Default::default()
            }],
            preferencias: Preferencias::default(),
            grupos: Vec::new(),
        };
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.contains(r#"{"ruta":"/x"}"#), "{json}");
        assert!(!json.contains("grupos"), "{json}");
    }

    #[test]
    fn aparta_el_archivo_sin_pisar_nada() {
        let dir = tempfile::TempDir::new().unwrap();
        let ruta = dir.path().join("config.json");
        fs::write(&ruta, "{ cortado").unwrap();
        let apartado = apartar(&ruta).unwrap();
        assert!(!ruta.exists());
        assert_eq!(fs::read_to_string(&apartado).unwrap(), "{ cortado");
        assert!(
            apartado
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("config.json.ilegible-")
        );
    }
}
