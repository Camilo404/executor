//! Ejecutores de tareas: Makefile, justfile, Taskfile, Procfile y Docker Compose.

use std::{fs, path::Path};

use super::{Deteccion, citar};

// ---------------------------------------------------------------- Make, Docker

pub(super) fn make(dir: &Path, d: &mut Deteccion) {
    const OBJETIVOS: &[&str] = &["dev", "run", "start", "serve", "up", "watch"];
    let Some(makefile) = ["Makefile", "makefile", "GNUmakefile"]
        .iter()
        .find_map(|f| fs::read_to_string(dir.join(f)).ok())
    else {
        return;
    };
    let definidos = objetivos_make(&makefile);
    let mut alguno = false;
    for objetivo in OBJETIVOS.iter().filter(|o| definidos.contains(o)) {
        d.comando(format!("make {objetivo}"), format!("make {objetivo}"));
        alguno = true;
    }
    if alguno && d.tecnologias.is_empty() {
        d.tecnologia("Make");
    }
}

/// Objetivos definidos en un Makefile, sin contar variables (`X := y`, `X ?= y`),
/// recetas (líneas con sangría) ni objetivos especiales (`.PHONY`).
fn objetivos_make(texto: &str) -> Vec<&str> {
    let mut objetivos = Vec::new();
    for linea in texto.lines() {
        if linea.is_empty() || linea.starts_with(char::is_whitespace) || linea.starts_with('#') {
            continue;
        }
        let Some((cabecera, resto)) = linea.split_once(':') else {
            continue;
        };
        if cabecera.contains('=') || resto.trim_start_matches(':').starts_with('=') {
            continue;
        }
        objetivos.extend(cabecera.split_whitespace().filter(|o| !o.starts_with('.')));
    }
    objetivos
}

pub(super) fn compose(dir: &Path, d: &mut Deteccion) {
    const ARCHIVOS: &[&str] = &[
        "compose.yaml",
        "compose.yml",
        "docker-compose.yaml",
        "docker-compose.yml",
    ];
    if ARCHIVOS.iter().any(|f| dir.join(f).is_file()) {
        d.tecnologia("Docker Compose");
        d.comando("compose up", "docker compose up");
    }
}

// ---------------------------------------------------------------- just, Task, Procfile

/// Nombres de tareas ordenados: primero los que suelen levantar el entorno.
fn ordenar_tareas(mut nombres: Vec<String>) -> Vec<String> {
    const PREFERIDAS: &[&str] = &["dev", "run", "start", "serve", "watch"];
    let mut vistos: Vec<String> = Vec::new();
    nombres.retain(|n| {
        let nuevo = !vistos.contains(n);
        vistos.push(n.clone());
        nuevo
    });
    nombres.sort_by_key(|n| {
        PREFERIDAS
            .iter()
            .position(|p| p == n)
            .unwrap_or(PREFERIDAS.len())
    });
    nombres
}

pub(super) fn just(dir: &Path, d: &mut Deteccion) {
    let Some(texto) = ["justfile", "Justfile", ".justfile"]
        .iter()
        .find_map(|f| fs::read_to_string(dir.join(f)).ok())
    else {
        return;
    };
    let recetas = ordenar_tareas(recetas_just(&texto));
    for receta in &recetas {
        let linea = format!("just {}", citar(receta));
        d.comando(linea.clone(), linea);
    }
    if !recetas.is_empty() && d.tecnologias.is_empty() {
        d.tecnologia("just");
    }
}

/// Recetas públicas de un justfile.
fn recetas_just(texto: &str) -> Vec<String> {
    const IGNORADAS: &[&str] = &["set ", "alias ", "export ", "import ", "mod "];
    let mut recetas = Vec::new();
    let mut privada = false;
    for linea in texto.lines() {
        if linea.is_empty() || linea.starts_with(char::is_whitespace) || linea.starts_with('#') {
            continue;
        }
        if linea.starts_with('[') {
            privada |= linea.contains("private");
            continue;
        }
        let era_privada = std::mem::take(&mut privada);
        if IGNORADAS.iter().any(|p| linea.starts_with(p)) {
            continue;
        }
        let linea = linea.strip_prefix('@').unwrap_or(linea);
        let nombre: String = linea
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || "_-".contains(*c))
            .collect();
        let resto = linea[nombre.len()..].trim_start();
        let es_receta = !nombre.is_empty()
            && !nombre.starts_with('_')
            && !resto.starts_with(":=")
            && !resto.starts_with('=')
            && resto.contains(':');
        if es_receta && !era_privada {
            recetas.push(nombre);
        }
    }
    recetas
}

pub(super) fn taskfile(dir: &Path, d: &mut Deteccion) {
    let Some(texto) = ["Taskfile.yml", "Taskfile.yaml"]
        .iter()
        .find_map(|f| fs::read_to_string(dir.join(f)).ok())
    else {
        return;
    };
    let tareas = ordenar_tareas(tareas_taskfile(&texto));
    for tarea in &tareas {
        let linea = format!("task {}", citar(tarea));
        d.comando(linea.clone(), linea);
    }
    if !tareas.is_empty() && d.tecnologias.is_empty() {
        d.tecnologia("Task");
    }
}

/// Claves directamente bajo `tasks:`, sin necesitar un parser de YAML.
fn tareas_taskfile(texto: &str) -> Vec<String> {
    let mut en_tareas = false;
    let mut sangria = None;
    let mut tareas = Vec::new();
    for linea in texto.lines().map(str::trim_end) {
        let t = linea.trim_start();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let nivel = linea.len() - t.len();
        if nivel == 0 {
            en_tareas = t.strip_prefix("tasks:").is_some_and(|r| {
                let r = r.trim();
                r.is_empty() || r.starts_with('#')
            });
            sangria = None;
            continue;
        }
        if !en_tareas || *sangria.get_or_insert(nivel) != nivel || t.starts_with('-') {
            continue;
        }
        let clave = match t.strip_suffix(':') {
            Some(c) => c,
            None => match t.split_once(": ") {
                Some((c, _)) => c,
                None => continue,
            },
        };
        let clave = clave.trim().trim_matches(['"', '\'']);
        if !clave.is_empty() && !clave.contains(char::is_whitespace) {
            tareas.push(clave.to_string());
        }
    }
    tareas
}

pub(super) fn procfile(dir: &Path, d: &mut Deteccion) {
    let mut alguno = false;
    for archivo in ["Procfile.dev", "Procfile"] {
        let Ok(texto) = fs::read_to_string(dir.join(archivo)) else {
            continue;
        };
        for linea in texto.lines().map(str::trim) {
            let Some((nombre, orden)) = linea.split_once(':') else {
                continue;
            };
            let orden = orden.trim();
            let valido = !nombre.is_empty()
                && nombre
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c));
            if valido && !orden.is_empty() {
                d.comando(nombre, orden);
                alguno = true;
            }
        }
    }
    if alguno && d.tecnologias.is_empty() {
        d.tecnologia("Procfile");
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        Comando, detectar,
        prueba::{carpeta, lineas},
    };

    #[test]
    fn compose_y_make_se_suman_como_alternativas() {
        let dir = carpeta(&[
            ("Cargo.toml", "[package]"),
            ("compose.yaml", ""),
            ("Makefile", ".PHONY: dev\ndev:\n\tcargo watch\nlint:\n"),
        ]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Rust", "Docker Compose"]);
        assert_eq!(
            lineas(&d),
            ["cargo run", "cargo test", "make dev", "docker compose up"]
        );
    }

    #[test]
    fn makefile_ignora_variables_y_objetivos_especiales() {
        let dir = carpeta(&[(
            "Makefile",
            "run := 1\nSTART ?= x\nURL = a:b\nSERVE ::= y\n.PHONY: dev\ndev: build\n\techo hi\n",
        )]);
        let d = detectar(dir.path());
        assert_eq!(lineas(&d), ["make dev"]);
        let solo_variables = carpeta(&[("Makefile", "run := 1\nstart ?= 2\n")]);
        assert!(detectar(solo_variables.path()).comandos.is_empty());
    }

    #[test]
    fn justfile_lista_recetas_publicas_con_preferidas_primero() {
        let dir = carpeta(&[(
            "justfile",
            "set shell := [\"bash\", \"-c\"]\nalias b := build\nexport X := 1\nversion := \"1\"\n\n# comentario\nbuild:\n    cargo build\n[private]\nhelper:\n    echo\n_oculta:\n    echo\n[no-cd]\n@dev port=\"80\":\n    echo\ntest arg *rest: build\n    echo\n",
        )]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["just"]);
        assert_eq!(lineas(&d), ["just dev", "just build", "just test"]);
    }

    #[test]
    fn just_no_es_tecnologia_si_ya_hay_otra() {
        let dir = carpeta(&[("Cargo.toml", "[package]"), ("Justfile", "run:\n  x\n")]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Rust"]);
        assert_eq!(lineas(&d), ["cargo run", "cargo test", "just run"]);
    }

    #[test]
    fn taskfile_lee_las_tareas_del_primer_nivel() {
        let dir = carpeta(&[(
            "Taskfile.yml",
            "version: '3'\n\nvars:\n  NOMBRE: x\n\ntasks:\n  build:\n    cmds:\n      - go build\n  # nota\n  serve:\n    desc: sirve\n    cmds:\n      - go run .\n  \"lint\": echo hola\nenv:\n  otra:\n",
        )]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Task"]);
        assert_eq!(lineas(&d), ["task serve", "task build", "task lint"]);
    }

    #[test]
    fn procfile_genera_un_comando_por_proceso() {
        let dir = carpeta(&[(
            "Procfile",
            "# procesos\nweb: bundle exec puma -p 3000\nworker: bin/jobs --verbose\n",
        )]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Procfile"]);
        assert_eq!(
            d.comandos,
            [
                Comando {
                    etiqueta: "web".into(),
                    linea: "bundle exec puma -p 3000".into()
                },
                Comando {
                    etiqueta: "worker".into(),
                    linea: "bin/jobs --verbose".into()
                }
            ]
        );
    }

    #[test]
    fn procfile_dev_va_primero() {
        let dir = carpeta(&[
            ("Procfile.dev", "css: tailwind -w\n"),
            ("Procfile", "web: x\n"),
        ]);
        assert_eq!(lineas(&detectar(dir.path())), ["tailwind -w", "x"]);
    }
}
