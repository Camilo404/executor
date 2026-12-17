//! Guarda la lista de carpetas, lo elegido para cada una y las preferencias en
//! `~/.config/executor/config.json` (o en `$EXECUTOR_CONFIG`). Si todavía no
//! existe, se lee la de `~/.config/procesos-dev/`, el nombre anterior de la app.

use std::{fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub proyectos: Vec<ProyectoGuardado>,
    #[serde(default)]
    pub preferencias: Preferencias,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProyectoGuardado {
    pub ruta: PathBuf,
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
    /// Vuelve a arrancar el proceso si termina con error.
    #[serde(default, skip_serializing_if = "no")]
    pub reinicio_automatico: bool,
    /// Arranca el proceso al abrir la app.
    #[serde(default, skip_serializing_if = "no")]
    pub al_abrir: bool,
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

pub fn cargar() -> Config {
    let mut config: Config = ruta()
        .and_then(|r| fs::read_to_string(r).ok())
        .or_else(|| ruta_anterior().and_then(|r| fs::read_to_string(r).ok()))
        .and_then(|texto| serde_json::from_str(&texto).ok())
        .unwrap_or_default();
    let p = &mut config.preferencias;
    if !p.tamano_letra.is_finite() {
        p.tamano_letra = tamano_por_defecto();
    }
    p.tamano_letra = p.tamano_letra.clamp(TAMANO_MINIMO, TAMANO_MAXIMO);
    config
}

pub fn guardar(config: &Config) -> io::Result<()> {
    let ruta = ruta().ok_or_else(|| io::Error::other("no hay carpeta de configuración"))?;
    if let Some(carpeta) = ruta.parent() {
        fs::create_dir_all(carpeta)?;
    }
    let temporal = ruta.with_extension("json.tmp");
    fs::write(&temporal, serde_json::to_string_pretty(config)?)?;
    fs::rename(temporal, ruta)
}

/// Lee `CLAVE=valor` separadas por espacios, con comillas simples o dobles para
/// valores con espacios. Devuelve las variables válidas y las piezas que no lo son.
pub fn leer_entorno(texto: &str) -> (Vec<(String, String)>, Vec<String>) {
    let mut variables = Vec::new();
    let mut invalidas = Vec::new();
    for pieza in partir_como_shell(texto) {
        match pieza.split_once('=') {
            Some((clave, valor)) if clave_valida(clave) => {
                variables.push((clave.to_string(), valor.to_string()))
            }
            _ => invalidas.push(pieza),
        }
    }
    (variables, invalidas)
}

fn clave_valida(clave: &str) -> bool {
    let mut chars = clave.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn partir_como_shell(texto: &str) -> Vec<String> {
    let mut piezas = Vec::new();
    let mut actual = String::new();
    let mut hay_pieza = false;
    let mut comilla: Option<char> = None;
    let mut chars = texto.chars();
    while let Some(c) = chars.next() {
        match (comilla, c) {
            (Some(q), c) if c == q => comilla = None,
            (Some('"'), '\\') => {
                if let Some(siguiente) = chars.next() {
                    actual.push(siguiente);
                }
            }
            (Some(_), c) => actual.push(c),
            (None, '"' | '\'') => {
                comilla = Some(c);
                hay_pieza = true;
            }
            (None, '\\') => {
                if let Some(siguiente) = chars.next() {
                    actual.push(siguiente);
                    hay_pieza = true;
                }
            }
            (None, c) if c.is_whitespace() => {
                if hay_pieza {
                    piezas.push(std::mem::take(&mut actual));
                    hay_pieza = false;
                }
            }
            (None, c) => {
                actual.push(c);
                hay_pieza = true;
            }
        }
    }
    if hay_pieza {
        piezas.push(actual);
    }
    piezas
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entorno_con_comillas_y_errores() {
        let (vars, malas) =
            leer_entorno(r#"PORT=3000  MSG="hola mundo" X='a b' 1A=2 suelto E= R=a\ b"#);
        assert_eq!(
            vars,
            [
                ("PORT".into(), "3000".into()),
                ("MSG".into(), "hola mundo".into()),
                ("X".into(), "a b".into()),
                ("E".into(), "".into()),
                ("R".into(), "a b".into()),
            ]
        );
        assert_eq!(malas, ["1A=2", "suelto"]);
    }

    #[test]
    fn entorno_vacio() {
        assert_eq!(leer_entorno("   "), (vec![], vec![]));
    }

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
    }

    #[test]
    fn no_guarda_campos_vacios() {
        let c = Config {
            proyectos: vec![ProyectoGuardado {
                ruta: "/x".into(),
                ..Default::default()
            }],
            preferencias: Preferencias::default(),
        };
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.contains(r#"{"ruta":"/x"}"#), "{json}");
    }
}
