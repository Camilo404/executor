//! Python: Django, FastAPI, Flask, Streamlit, scripts de `pyproject` y pytest,
//! con `uv`, `poetry` o el entorno virtual.

use std::{fs, path::Path};

use super::Deteccion;

pub(super) fn python(dir: &Path, d: &mut Deteccion) {
    let dependencias = ["requirements.txt", "pyproject.toml", "Pipfile"]
        .iter()
        .filter_map(|f| fs::read_to_string(dir.join(f)).ok())
        .collect::<String>()
        .to_lowercase();
    let django = dir.join("manage.py").is_file();
    if dependencias.is_empty() && !django {
        return;
    }
    let py = interprete_python(dir);
    let mut reconocido = false;
    if dependencias.contains("streamlit") {
        d.tecnologia("Streamlit");
        let archivo = ["streamlit_app.py", "app.py", "main.py"]
            .iter()
            .find(|f| dir.join(f).is_file())
            .unwrap_or(&"streamlit_app.py");
        d.comando("streamlit", format!("{py} -m streamlit run {archivo}"));
        reconocido = true;
    }
    if django {
        d.tecnologia("Django");
        d.comando("runserver", format!("{py} manage.py runserver"));
        reconocido = true;
    }
    if dependencias.contains("fastapi") {
        d.tecnologia("FastAPI");
        let modulo = [
            ("main.py", "main:app"),
            ("app/main.py", "app.main:app"),
            ("src/main.py", "src.main:app"),
            ("app.py", "app:app"),
        ]
        .iter()
        .find(|(archivo, _)| dir.join(archivo).is_file())
        .map_or("main:app", |(_, m)| m);
        d.comando("uvicorn", format!("{py} -m uvicorn {modulo} --reload"));
        reconocido = true;
    }
    if dependencias.contains("flask") {
        d.tecnologia("Flask");
        d.comando("flask run", format!("{py} -m flask run --debug"));
        reconocido = true;
    }
    let scripts = fs::read_to_string(dir.join("pyproject.toml"))
        .map(|t| scripts_pyproject(&t))
        .unwrap_or_default();
    if !reconocido {
        d.tecnologia("Python");
        for archivo in ["main.py", "app.py"] {
            if dir.join(archivo).is_file() {
                d.comando(archivo, format!("{py} {archivo}"));
            }
        }
    }
    for script in &scripts {
        d.comando(script.as_str(), comando_script_python(dir, script));
    }
    if dependencias.contains("pytest") {
        d.comando("pytest", format!("{py} -m pytest"));
    }
}

/// Nombres de `[project.scripts]` (o `[tool.poetry.scripts]`) de un pyproject.toml.
fn scripts_pyproject(texto: &str) -> Vec<String> {
    let mut dentro = false;
    let mut nombres = Vec::new();
    for linea in texto.lines().map(str::trim) {
        if linea.starts_with('[') {
            dentro = matches!(linea, "[project.scripts]" | "[tool.poetry.scripts]");
        } else if dentro
            && !linea.starts_with('#')
            && let Some((clave, _)) = linea.split_once('=')
        {
            {
                let clave = clave.trim().trim_matches(['"', '\'']);
                let valido = !clave.is_empty()
                    && clave
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
                if valido && !nombres.iter().any(|n| n == clave) {
                    nombres.push(clave.to_string());
                }
            }
        }
    }
    nombres
}

fn comando_script_python(dir: &Path, nombre: &str) -> String {
    if dir.join("uv.lock").exists() {
        return format!("uv run {nombre}");
    }
    match [".venv", "venv", "env"]
        .iter()
        .find(|v| dir.join(v).join("bin").join(nombre).exists())
    {
        Some(venv) => format!("{venv}/bin/{nombre}"),
        None => nombre.to_string(),
    }
}

fn interprete_python(dir: &Path) -> String {
    if dir.join("uv.lock").exists() {
        return "uv run python".into();
    }
    if let Some(venv) = [".venv", "venv", "env"]
        .iter()
        .find(|v| dir.join(v).join("bin/python").exists())
    {
        return format!("{venv}/bin/python");
    }
    if dir.join("poetry.lock").exists() {
        return "poetry run python".into();
    }
    "python3".into()
}

#[cfg(test)]
mod tests {
    use super::super::{
        detectar,
        prueba::{carpeta, lineas},
    };

    #[test]
    fn django_usa_el_entorno_virtual() {
        let dir = carpeta(&[
            ("manage.py", ""),
            ("requirements.txt", "Django==5.2\n"),
            (".venv/bin/python", ""),
        ]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Django"]);
        assert_eq!(lineas(&d), [".venv/bin/python manage.py runserver"]);
    }

    #[test]
    fn fastapi_encuentra_el_modulo() {
        let dir = carpeta(&[
            ("pyproject.toml", "dependencies = [\"fastapi\"]"),
            ("app/main.py", ""),
            ("uv.lock", ""),
        ]);
        assert_eq!(
            lineas(&detectar(dir.path())),
            ["uv run python -m uvicorn app.main:app --reload"]
        );
    }

    #[test]
    fn streamlit_elige_el_primer_archivo_existente() {
        let dir = carpeta(&[("requirements.txt", "streamlit\npandas\n"), ("app.py", "")]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Streamlit"]);
        assert_eq!(lineas(&d), ["python3 -m streamlit run app.py"]);
    }

    #[test]
    fn scripts_de_pyproject_usan_uv_venv_o_el_nombre() {
        let pyproject = "[project]\nname = \"x\"\n\n[project.scripts]\nmi-cli = \"x:main\"\n# c\notro = \"x:otro\"\n\n[tool.ruff]\nline = 1\n";
        let uv = carpeta(&[("pyproject.toml", pyproject), ("uv.lock", "")]);
        assert_eq!(
            lineas(&detectar(uv.path())),
            ["uv run mi-cli", "uv run otro"]
        );
        let venv = carpeta(&[("pyproject.toml", pyproject), (".venv/bin/mi-cli", "")]);
        let d = detectar(venv.path());
        assert_eq!(d.tecnologias, ["Python"]);
        assert_eq!(lineas(&d), [".venv/bin/mi-cli", "otro"]);
    }

    #[test]
    fn pytest_es_la_ultima_alternativa_de_python() {
        let dir = carpeta(&[
            ("pyproject.toml", "dependencies = [\"flask\", \"pytest\"]"),
            ("main.py", ""),
        ]);
        let d = detectar(dir.path());
        assert_eq!(
            lineas(&d),
            ["python3 -m flask run --debug", "python3 -m pytest"]
        );
    }
}
