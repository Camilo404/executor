//! `executor.toml`: lo que un repositorio dice de sí mismo, para que todo el
//! equipo herede los mismos comandos, entorno y señal de listo:
//!
//! ```toml
//! ready = "5173"                     # como «Listo cuando»: auto, un puerto, un texto o una URL
//! env_files = [".env", ".env.local"]
//! depends_on = ["db", "migrations"]  # como «Arranca después de»: lo que arranca antes
//!
//! [env]
//! PORT = 5173
//!
//! [[commands]]
//! name = "dev"
//! run = "pnpm dev --host"
//! ```
//!
//! Sus comandos van primero. Lo que cada persona pone en los ajustes del
//! proyecto manda sobre lo del archivo.

use std::{collections::BTreeMap, path::Path};

use serde::Deserialize;

use super::Deteccion;

pub const ARCHIVO: &str = "executor.toml";

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Archivo {
    #[serde(default)]
    commands: Vec<ComandoRepo>,
    #[serde(default)]
    env: BTreeMap<String, toml::Value>,
    #[serde(default)]
    env_files: Vec<String>,
    ready: Option<String>,
    #[serde(default)]
    depends_on: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ComandoRepo {
    name: Option<String>,
    run: String,
}

/// Lo que el archivo pone por defecto en el proyecto.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AjustesRepo {
    pub entorno: Vec<(String, String)>,
    pub archivos_entorno: Vec<String>,
    pub listo: Option<String>,
    /// Los proyectos que arrancan antes, por nombre.
    pub despues_de: Vec<String>,
    /// El archivo existe pero no se pudo leer: por qué.
    pub error: Option<String>,
}

/// Un valor de `[env]` como texto: `5173`, `true` y `"x"` valen igual.
fn como_texto(valor: &toml::Value) -> Option<String> {
    match valor {
        toml::Value::String(s) => Some(s.clone()),
        toml::Value::Integer(n) => Some(n.to_string()),
        toml::Value::Float(n) => Some(n.to_string()),
        toml::Value::Boolean(b) => Some(b.to_string()),
        _ => None,
    }
}

pub(super) fn executor_toml(dir: &Path, d: &mut Deteccion) {
    let Some(texto) = super::leer_texto(&dir.join(ARCHIVO)) else {
        return;
    };
    let archivo: Archivo = match toml::from_str(&texto) {
        Ok(a) => a,
        Err(e) => {
            let motivo = match e.span() {
                Some(tramo) => {
                    let linea = texto[..tramo.start.min(texto.len())].lines().count().max(1);
                    crate::tr!("línea {linea}: {}", "line {linea}: {}", e.message())
                }
                None => e.message().to_string(),
            };
            d.repo = Some(AjustesRepo {
                error: Some(motivo),
                ..Default::default()
            });
            return;
        }
    };
    d.tecnologia(ARCHIVO);
    for c in archivo.commands.iter().filter(|c| !c.run.trim().is_empty()) {
        let etiqueta = c
            .name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| c.run.trim().to_string());
        d.comando(etiqueta, c.run.trim());
    }
    d.repo = Some(AjustesRepo {
        entorno: archivo
            .env
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), como_texto(v)?)))
            .collect(),
        archivos_entorno: archivo.env_files,
        listo: archivo.ready.filter(|r| !r.trim().is_empty()),
        despues_de: archivo
            .depends_on
            .into_iter()
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .collect(),
        error: None,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detectar_con(texto: &str) -> Deteccion {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(dir.path().join(ARCHIVO), texto).unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"scripts":{"dev":"vite"}}"#,
        )
        .unwrap();
        super::super::detectar(dir.path())
    }

    #[test]
    fn lee_lo_que_arranca_antes() {
        let d = detectar_con(r#"depends_on = ["db", " migraciones ", ""]"#);
        assert_eq!(d.repo.unwrap().despues_de, ["db", "migraciones"]);
    }

    #[test]
    fn sus_comandos_van_primero_y_trae_entorno() {
        let d = detectar_con(
            r#"
            ready = "5173"
            env_files = [".env.local"]
            [env]
            PORT = 5173
            DEBUG = true
            NOMBRE = "x"
            [[commands]]
            name = "todo"
            run = "pnpm dev --host"
            [[commands]]
            run = "pnpm storybook"
            "#,
        );
        let comandos: Vec<_> = d
            .comandos
            .iter()
            .map(|c| (c.etiqueta.as_str(), c.linea.as_str()))
            .collect();
        assert_eq!(comandos[0], ("todo", "pnpm dev --host"));
        assert_eq!(comandos[1], ("pnpm storybook", "pnpm storybook"));
        // Lo que se detecta por su cuenta sigue después.
        assert!(comandos.len() > 2, "{comandos:?}");
        assert_eq!(d.tecnologias[0], ARCHIVO);
        let repo = d.repo.unwrap();
        assert_eq!(
            repo.entorno,
            [
                ("DEBUG".into(), "true".into()),
                ("NOMBRE".into(), "x".into()),
                ("PORT".into(), "5173".into()),
            ]
        );
        assert_eq!(repo.archivos_entorno, [".env.local"]);
        assert_eq!(repo.listo.as_deref(), Some("5173"));
        assert_eq!(repo.error, None);
    }

    #[test]
    fn un_archivo_mal_escrito_se_avisa() {
        let d = detectar_con("[[commands]]\nname = \"dev\"\n");
        let error = d.repo.unwrap().error.unwrap();
        assert!(error.contains("run"), "{error}");
        // Sin comandos propios, queda lo detectado.
        assert_eq!(d.comandos[0].etiqueta, "dev");
        let d = detectar_con("comandos = 1\n");
        assert!(d.repo.unwrap().error.is_some());
    }
}
