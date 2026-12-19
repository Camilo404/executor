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

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GrupoGuardado {
    pub nombre: String,
    #[serde(default)]
    pub proyectos: Vec<MiembroGuardado>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MiembroGuardado {
    Ruta(PathBuf),
    Entrada { ruta: PathBuf, clave: String },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProyectoGuardado {
    pub ruta: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clave: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comando: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub propios: Vec<ComandoPropio>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub entorno: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub archivos_entorno: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub listo: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub despues_de: String,
    #[serde(default, skip_serializing_if = "no")]
    pub reinicio_automatico: bool,
    #[serde(default, skip_serializing_if = "no")]
    pub al_abrir: bool,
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
    #[serde(default = "tamano_por_defecto")]
    pub tamano_letra: f32,
    #[serde(default)]
    pub horas: bool,
    #[serde(default = "si")]
    pub notificaciones: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idioma: Option<Idioma>,
    #[serde(default = "si")]
    pub colores: bool,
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

fn ruta_anterior() -> Option<PathBuf> {
    if std::env::var_os("EXECUTOR_CONFIG").is_some() {
        return None;
    }
    dirs::config_dir().map(|d| d.join("procesos-dev").join("config.json"))
}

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

pub fn idioma_guardado() -> Option<Idioma> {
    let texto = fs::read_to_string(ruta()?).ok()?;
    serde_json::from_str::<Config>(&texto)
        .ok()?
        .preferencias
        .idioma
}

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
