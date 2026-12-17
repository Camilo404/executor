//! Detecta qué hay en una carpeta y cómo se ejecuta.
//!
//! Cada detector mira archivos conocidos (package.json, Cargo.toml, go.mod, ...)
//! y agrega comandos candidatos. El primer comando de la lista es el recomendado.

mod lenguajes;
mod node;
mod python;
mod tareas;

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comando {
    /// Nombre corto para el botón (p. ej. `dev`, `cargo run`).
    pub etiqueta: String,
    /// Línea que se ejecuta en el shell.
    pub linea: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Deteccion {
    pub tecnologias: Vec<String>,
    pub comandos: Vec<Comando>,
    /// Comando para instalar las dependencias de Node cuando falta `node_modules`.
    pub instalar: Option<String>,
}

impl Deteccion {
    pub fn resumen(&self) -> String {
        if self.tecnologias.is_empty() {
            crate::idioma::t("Sin detectar", "Not detected").into()
        } else {
            self.tecnologias.join(" · ")
        }
    }

    /// Devuelve el comando de instalación si el proyecto lo necesita antes de arrancar.
    pub fn necesita_instalar(&self, dir: &Path) -> Option<&str> {
        self.instalar
            .as_deref()
            .filter(|_| !node::hay_node_modules(dir))
    }

    fn tecnologia(&mut self, nombre: &str) {
        if !self.tecnologias.iter().any(|t| t == nombre) {
            self.tecnologias.push(nombre.into());
        }
    }

    fn comando(&mut self, etiqueta: impl Into<String>, linea: impl Into<String>) {
        let linea = linea.into();
        if !self.comandos.iter().any(|c| c.linea == linea) {
            self.comandos.push(Comando {
                etiqueta: etiqueta.into(),
                linea,
            });
        }
    }
}

/// Los detectores, en orden: el primero que agrega un comando lo recomienda.
const DETECTORES: &[fn(&Path, &mut Deteccion)] = &[
    node::node,
    node::deno,
    lenguajes::rust,
    lenguajes::go,
    python::python,
    lenguajes::dotnet,
    lenguajes::java,
    lenguajes::php,
    lenguajes::ruby,
    lenguajes::elixir,
    lenguajes::flutter,
    lenguajes::zig,
    lenguajes::swift,
    lenguajes::hugo,
    lenguajes::jekyll,
    tareas::make,
    tareas::just,
    tareas::taskfile,
    tareas::procfile,
    tareas::compose,
];

pub fn detectar(dir: &Path) -> Deteccion {
    let mut d = Deteccion::default();
    for detector in DETECTORES {
        detector(dir, &mut d);
    }
    if d.comandos.is_empty() && dir.join("index.html").is_file() {
        d.tecnologia(crate::idioma::t("HTML estático", "Static HTML"));
        d.comando(
            crate::idioma::t("servidor", "server"),
            format!("{PYTHON} -m http.server 8000"),
        );
    }
    d
}

// ---------------------------------------------------------------- utilidades

fn leer_json(ruta: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(ruta).ok()?).ok()
}

fn subcarpetas(dir: &Path) -> Vec<PathBuf> {
    let mut carpetas: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && !nombre_de(p).starts_with('.')
                && !matches!(
                    nombre_de(p).as_str(),
                    "node_modules" | "bin" | "obj" | "target"
                )
        })
        .collect();
    carpetas.sort();
    carpetas
}

fn archivos_con_extension(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let mut archivos: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == extension))
        .collect();
    archivos.sort();
    archivos
}

fn nombre_de(ruta: &Path) -> String {
    ruta.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Python sin entorno virtual: `python3` en Linux; en Windows `python`, porque
/// allí `python3` suele ser el atajo que abre la Microsoft Store.
const PYTHON: &str = if cfg!(windows) { "python" } else { "python3" };

/// Ruta relativa para escribir en la línea de comandos: `./mvnw` en Linux,
/// `.\mvnw` en Windows, donde cmd no acepta `/` en el nombre del programa.
fn ruta_shell(partes: &[&str]) -> String {
    partes.join(if cfg!(windows) { "\\" } else { "/" })
}

/// ¿Hay un programa `nombre` en `dir`? En Windows también vale `nombre.exe`.
fn hay_programa(dir: &Path, nombre: &str) -> bool {
    dir.join(nombre).is_file() || (cfg!(windows) && dir.join(format!("{nombre}.exe")).is_file())
}

/// Cita un argumento para el shell solo si hace falta: entre comillas simples
/// para los shells de Linux, entre dobles para cmd.
pub fn citar(arg: &str) -> String {
    let seguros = if cfg!(windows) {
        "-_.:/@+=,\\"
    } else {
        "-_.:/@+=,"
    };
    let seguro = !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || seguros.contains(c));
    if seguro {
        arg.to_string()
    } else if cfg!(windows) {
        format!("\"{}\"", arg.replace('"', "\\\""))
    } else {
        format!("'{}'", arg.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod prueba {
    use std::fs;

    use tempfile::TempDir;

    use super::Deteccion;

    pub fn carpeta(archivos: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new().unwrap();
        for (ruta, contenido) in archivos {
            let ruta = dir.path().join(ruta);
            fs::create_dir_all(ruta.parent().unwrap()).unwrap();
            fs::write(ruta, contenido).unwrap();
        }
        dir
    }

    pub fn lineas(d: &Deteccion) -> Vec<&str> {
        d.comandos.iter().map(|c| c.linea.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prueba::carpeta;

    #[test]
    fn carpeta_vacia_no_tiene_comandos() {
        let dir = carpeta(&[]);
        let d = detectar(dir.path());
        assert!(d.comandos.is_empty());
        assert_eq!(d.resumen(), "Sin detectar");
    }

    #[test]
    fn citar_solo_cuando_hace_falta() {
        assert_eq!(citar("start:dev"), "start:dev");
        if cfg!(windows) {
            assert_eq!(citar("mi script"), "\"mi script\"");
            assert_eq!(citar(r#"di "hola""#), r#""di \"hola\"""#);
            assert_eq!(citar(r"src\Api"), r"src\Api");
        } else {
            assert_eq!(citar("mi script"), "'mi script'");
            assert_eq!(citar("it's"), r"'it'\''s'");
        }
    }
}
