//! Python: Django, FastAPI, Flask, Streamlit, scripts de `pyproject` y pytest,
//! con `uv`, `poetry` o el entorno virtual.

use std::path::Path;

use super::{Deteccion, PYTHON, hay_programa, leer_texto, ruta_shell};

/// Dónde deja los programas un entorno virtual.
const BIN_VENV: &str = if cfg!(windows) { "Scripts" } else { "bin" };

/// Las carpetas donde se suele crear el entorno virtual.
const VENVS: [&str; 3] = [".venv", "venv", "env"];

pub(super) fn python(dir: &Path, d: &mut Deteccion) {
    let pyproject = leer_texto(&dir.join("pyproject.toml"));
    let texto = [
        leer_texto(&dir.join("requirements.txt")),
        pyproject.clone(),
        leer_texto(&dir.join("Pipfile")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("\n")
    .to_lowercase();
    let django = dir.join("manage.py").is_file();
    if texto.is_empty() && !django {
        return;
    }
    let depende_de = |paquete: &str| menciona(&texto, paquete);
    let py = interprete_python(dir);
    let mut reconocido = false;
    if depende_de("streamlit") {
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
    if depende_de("fastapi") {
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
    if depende_de("flask") {
        d.tecnologia("Flask");
        d.comando("flask run", format!("{py} -m flask run --debug"));
        reconocido = true;
    }
    let scripts = pyproject
        .as_deref()
        .map(scripts_pyproject)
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
    if depende_de("pytest") {
        d.comando("pytest", format!("{py} -m pytest"));
    }
}

/// ¿Aparece `paquete` como nombre completo? `flask-cors` no cuenta como
/// `flask`, pero `flask>=3`, `"flask"`, `fastapi[standard]` o
/// `[tool.pytest.ini_options]` sí cuentan.
fn menciona(texto: &str, paquete: &str) -> bool {
    texto
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .any(|palabra| palabra == paquete)
}

/// Nombres de `[project.scripts]` (o `[tool.poetry.scripts]`) de un pyproject.toml.
fn scripts_pyproject(texto: &str) -> Vec<String> {
    let mut dentro = false;
    let mut nombres = Vec::new();
    for linea in texto.lines().map(str::trim) {
        if linea.starts_with('[') {
            // Puede llevar un comentario detrás: `[project.scripts]  # cli`.
            let cabecera = linea.split('#').next().unwrap_or_default().trim_end();
            dentro = matches!(cabecera, "[project.scripts]" | "[tool.poetry.scripts]");
        } else if dentro
            && !linea.starts_with('#')
            && let Some((clave, _)) = linea.split_once('=')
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
    nombres
}

fn comando_script_python(dir: &Path, nombre: &str) -> String {
    if dir.join("uv.lock").exists() {
        return format!("uv run {nombre}");
    }
    match VENVS
        .iter()
        .find(|v| hay_programa(&dir.join(v).join(BIN_VENV), nombre))
    {
        Some(venv) => ruta_shell(&[venv, BIN_VENV, nombre]),
        None => nombre.to_string(),
    }
}

fn interprete_python(dir: &Path) -> String {
    if dir.join("uv.lock").exists() {
        return "uv run python".into();
    }
    if let Some(venv) = VENVS
        .iter()
        .find(|v| hay_programa(&dir.join(v).join(BIN_VENV), "python"))
    {
        return ruta_shell(&[venv, BIN_VENV, "python"]);
    }
    if dir.join("poetry.lock").exists() {
        return "poetry run python".into();
    }
    PYTHON.into()
}

#[cfg(test)]
mod tests {
    use super::super::{
        PYTHON, detectar,
        prueba::{carpeta, lineas},
    };

    /// Un programa del entorno virtual: el archivo que se crea y cómo se escribe
    /// en la línea de comandos.
    fn del_venv(nombre: &str) -> (String, String) {
        if cfg!(windows) {
            (
                format!(".venv/Scripts/{nombre}.exe"),
                format!(r".venv\Scripts\{nombre}"),
            )
        } else {
            (format!(".venv/bin/{nombre}"), format!(".venv/bin/{nombre}"))
        }
    }

    #[test]
    fn django_usa_el_entorno_virtual() {
        let (archivo, python) = del_venv("python");
        let dir = carpeta(&[
            ("manage.py", ""),
            ("requirements.txt", "Django==5.2\n"),
            (archivo.as_str(), ""),
        ]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Django"]);
        assert_eq!(lineas(&d), [format!("{python} manage.py runserver")]);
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
        assert_eq!(lineas(&d), [format!("{PYTHON} -m streamlit run app.py")]);
    }

    #[test]
    fn scripts_de_pyproject_usan_uv_venv_o_el_nombre() {
        let pyproject = "[project]\nname = \"x\"\n\n[project.scripts]\nmi-cli = \"x:main\"\n# c\notro = \"x:otro\"\n\n[tool.ruff]\nline = 1\n";
        let uv = carpeta(&[("pyproject.toml", pyproject), ("uv.lock", "")]);
        assert_eq!(
            lineas(&detectar(uv.path())),
            ["uv run mi-cli", "uv run otro"]
        );
        let (archivo, mi_cli) = del_venv("mi-cli");
        let venv = carpeta(&[("pyproject.toml", pyproject), (archivo.as_str(), "")]);
        let d = detectar(venv.path());
        assert_eq!(d.tecnologias, ["Python"]);
        assert_eq!(lineas(&d), [mi_cli.as_str(), "otro"]);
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
            [
                format!("{PYTHON} -m flask run --debug"),
                format!("{PYTHON} -m pytest")
            ]
        );
    }

    #[test]
    fn un_paquete_con_el_nombre_dentro_no_cuenta() {
        let dir = carpeta(&[
            (
                "requirements.txt",
                "Django>=5\nflask-cors==4\nfastapi[standard]\n",
            ),
            ("manage.py", ""),
        ]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Django", "FastAPI"]);
    }

    #[test]
    fn cabecera_de_scripts_con_comentario() {
        let dir = carpeta(&[
            (
                "pyproject.toml",
                "[project.scripts]  # cli\nmi-cli = \"x:main\"\n",
            ),
            ("uv.lock", ""),
        ]);
        assert_eq!(lineas(&detectar(dir.path())), ["uv run mi-cli"]);
    }
}
