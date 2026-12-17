//! En qué rama está la carpeta de un proyecto y cuántos cambios tiene sin
//! confirmar. La rama se lee de `.git/HEAD` (barato); los cambios, con `git status`.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// La carpeta `.git` del repositorio que contiene `dir` (subiendo por sus
/// padres, para los proyectos dentro de un monorepo). En un worktree o un
/// submódulo, `.git` es un archivo con `gitdir: <ruta>`.
fn carpeta_git(dir: &Path) -> Option<PathBuf> {
    dir.ancestors().find_map(|d| {
        let git = d.join(".git");
        if git.is_dir() {
            return Some(git);
        }
        let texto = fs::read_to_string(&git).ok()?;
        let destino = texto.trim().strip_prefix("gitdir:")?.trim();
        Some(d.join(destino))
    })
}

/// La rama actual, o los primeros 7 caracteres del commit si está suelta
/// (detached HEAD). `None` si la carpeta no está en un repositorio.
pub fn rama(dir: &Path) -> Option<String> {
    let head = fs::read_to_string(carpeta_git(dir)?.join("HEAD")).ok()?;
    rama_de_head(&head)
}

fn rama_de_head(head: &str) -> Option<String> {
    let head = head.trim();
    match head.strip_prefix("ref:") {
        Some(referencia) => {
            let referencia = referencia.trim();
            Some(
                referencia
                    .strip_prefix("refs/heads/")
                    .unwrap_or(referencia)
                    .to_string(),
            )
        }
        None if head.len() >= 7 && head.chars().all(|c| c.is_ascii_hexdigit()) => {
            Some(head[..7].to_string())
        }
        None => None,
    }
}

/// Cuántos archivos tienen cambios sin confirmar (nuevos incluidos), según
/// `git status`. Solo dentro de `dir`, para no contar los del resto del
/// monorepo. `None` si git no está o falla.
pub fn cambios(dir: &Path) -> Option<usize> {
    let mut comando = Command::new("git");
    comando
        .args(["status", "--porcelain", "--", "."])
        .current_dir(dir)
        // Que mirar no bloquee el índice mientras el usuario hace commit.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(
        &mut comando,
        windows_sys::Win32::System::Threading::CREATE_NO_WINDOW,
    );
    let salida = comando.output().ok()?;
    salida.status.success().then(|| {
        salida
            .stdout
            .split(|b| *b == b'\n')
            .filter(|l| !l.is_empty())
            .count()
    })
}

/// Un `git` en `dir`, sin ventana de consola en Windows.
fn git(dir: &Path, args: &[&str]) -> Command {
    let mut comando = Command::new("git");
    comando.args(args).current_dir(dir).stdin(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(
        &mut comando,
        windows_sys::Win32::System::Threading::CREATE_NO_WINDOW,
    );
    comando
}

/// Una rama a la que se puede cambiar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rama {
    /// Como se escribe en `git switch`: `main`, `feature/x`.
    pub nombre: String,
    /// Solo existe en un remoto (`origin/x`): cambiar a ella crea la local.
    pub remoto: Option<String>,
    pub actual: bool,
    /// Fecha del último commit, en segundos desde 1970.
    pub fecha: u64,
}

const FORMATO_RAMAS: &str = "%(HEAD)%09%(refname)%09%(committerdate:unix)";

/// Lee la salida de `git for-each-ref` con [`FORMATO_RAMAS`]: la actual
/// primero, luego las locales y al final las remotas que no tienen copia
/// local, cada grupo de la más reciente a la más vieja.
fn interpretar_ramas(texto: &str) -> Vec<Rama> {
    let mut locales = Vec::new();
    let mut remotas: Vec<Rama> = Vec::new();
    for linea in texto.lines() {
        let mut partes = linea.split('\t');
        let (Some(cabeza), Some(referencia), fecha) = (partes.next(), partes.next(), partes.next())
        else {
            continue;
        };
        let fecha = fecha.and_then(|f| f.trim().parse().ok()).unwrap_or(0);
        if let Some(nombre) = referencia.strip_prefix("refs/heads/") {
            locales.push(Rama {
                nombre: nombre.to_string(),
                remoto: None,
                actual: cabeza.trim() == "*",
                fecha,
            });
        } else if let Some(resto) = referencia.strip_prefix("refs/remotes/")
            && let Some((remoto, nombre)) = resto.split_once('/')
            && nombre != "HEAD"
            && !remotas.iter().any(|r| r.nombre == nombre)
        {
            remotas.push(Rama {
                nombre: nombre.to_string(),
                remoto: Some(remoto.to_string()),
                actual: false,
                fecha,
            });
        }
    }
    remotas.retain(|r| !locales.iter().any(|l| l.nombre == r.nombre));
    locales.sort_by_key(|r| (!r.actual, std::cmp::Reverse(r.fecha)));
    remotas.sort_by_key(|r| std::cmp::Reverse(r.fecha));
    locales.extend(remotas);
    locales
}

/// Las ramas del repositorio de `dir`.
pub fn ramas(dir: &Path) -> Result<Vec<Rama>, String> {
    let salida = git(
        dir,
        &[
            "for-each-ref",
            &format!("--format={FORMATO_RAMAS}"),
            "refs/heads",
            "refs/remotes",
        ],
    )
    .output()
    .map_err(|e| e.to_string())?;
    if !salida.status.success() {
        return Err(motivo(&salida.stderr));
    }
    Ok(interpretar_ramas(&String::from_utf8_lossy(&salida.stdout)))
}

/// Cambia a la rama `nombre` (con `crear`, la crea desde la actual). Si git se
/// niega (cambios que chocan, un nombre que no vale), devuelve su motivo.
pub fn cambiar(dir: &Path, nombre: &str, crear: bool) -> Result<(), String> {
    // Un nombre que empiece con `-` se leería como una opción de git.
    if nombre.is_empty() || nombre.starts_with('-') {
        return Err(format!("«{nombre}» no es un nombre de rama válido"));
    }
    let args: &[&str] = if crear {
        &["switch", "-c", nombre]
    } else {
        &["switch", nombre]
    };
    let salida = git(dir, args).output().map_err(|e| e.to_string())?;
    if salida.status.success() {
        Ok(())
    } else {
        Err(motivo(&salida.stderr))
    }
}

/// Lo que dice git al fallar, sin los consejos (`hint:`) ni las listas de archivos.
fn motivo(stderr: &[u8]) -> String {
    let texto = String::from_utf8_lossy(stderr);
    let lineas: Vec<&str> = texto
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("hint:"))
        .collect();
    let primera = lineas
        .iter()
        .find(|l| l.starts_with("error:") || l.starts_with("fatal:"))
        .or(lineas.first())
        .copied()
        .unwrap_or("git falló");
    primera
        .trim_start_matches("error:")
        .trim_start_matches("fatal:")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordena_las_ramas() {
        let texto = " \trefs/heads/vieja\t100\n\
                     *\trefs/heads/main\t200\n\
                     \trefs/heads/nueva\t300\n\
                     \trefs/remotes/origin/HEAD\t200\n\
                     \trefs/remotes/origin/main\t200\n\
                     \trefs/remotes/origin/feature/x\t250\n\
                     \trefs/remotes/upstream/feature/x\t240\n";
        let leidas = interpretar_ramas(texto);
        let resumen: Vec<(String, Option<String>, bool)> = leidas
            .into_iter()
            .map(|r| (r.nombre, r.remoto, r.actual))
            .collect();
        assert_eq!(
            resumen,
            [
                ("main".into(), None, true),
                ("nueva".into(), None, false),
                ("vieja".into(), None, false),
                ("feature/x".into(), Some("origin".into()), false),
            ]
        );
    }

    #[test]
    fn el_motivo_de_git_sin_consejos() {
        let stderr = b"error: Your local changes to the following files would be overwritten by checkout:\n\tsrc/main.rs\nPlease commit your changes or stash them before you switch branches.\nAborting\n";
        assert_eq!(
            motivo(stderr),
            "Your local changes to the following files would be overwritten by checkout:"
        );
        assert_eq!(
            motivo(b"hint: algo\nfatal: invalid reference: x\n"),
            "invalid reference: x"
        );
    }

    #[test]
    fn cambia_y_crea_ramas_en_un_repositorio_de_verdad() {
        let dir = tempfile::TempDir::new().unwrap();
        let d = dir.path();
        let correr = |args: &[&str]| {
            let ok = git(d, args)
                .env("GIT_AUTHOR_NAME", "x")
                .env("GIT_AUTHOR_EMAIL", "x@x")
                .env("GIT_COMMITTER_NAME", "x")
                .env("GIT_COMMITTER_EMAIL", "x@x")
                .output()
                .map(|o| o.status.success());
            ok.unwrap_or(false)
        };
        // Sin git instalado no hay nada que probar.
        if !correr(&["init", "-q", "-b", "main"]) {
            return;
        }
        fs::write(d.join("a.txt"), "1").unwrap();
        assert!(correr(&["add", "."]));
        assert!(correr(&["commit", "-q", "-m", "uno"]));
        cambiar(d, "otra", true).unwrap();
        assert_eq!(rama(d).as_deref(), Some("otra"));
        cambiar(d, "main", false).unwrap();
        assert_eq!(rama(d).as_deref(), Some("main"));
        let nombres: Vec<String> = ramas(d).unwrap().into_iter().map(|r| r.nombre).collect();
        assert_eq!(nombres[0], "main");
        assert!(nombres.contains(&"otra".to_string()));
        assert!(cambiar(d, "no-existe", false).is_err());
        assert!(cambiar(d, "-x", false).is_err());
    }

    #[test]
    fn lee_la_rama_del_head() {
        assert_eq!(
            rama_de_head("ref: refs/heads/main\n").as_deref(),
            Some("main")
        );
        assert_eq!(
            rama_de_head("ref: refs/heads/feature/x").as_deref(),
            Some("feature/x")
        );
        assert_eq!(
            rama_de_head("3f2a9c1d0e8b7a6c5d4e3f2a1b0c9d8e7f6a5b4c").as_deref(),
            Some("3f2a9c1")
        );
        assert_eq!(rama_de_head("basura"), None);
    }

    #[test]
    fn sube_hasta_el_repositorio_y_sigue_los_worktrees() {
        let dir = tempfile::TempDir::new().unwrap();
        let repo = dir.path().join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::write(repo.join(".git/HEAD"), "ref: refs/heads/desarrollo\n").unwrap();
        let paquete = repo.join("apps/web");
        fs::create_dir_all(&paquete).unwrap();
        assert_eq!(rama(&paquete).as_deref(), Some("desarrollo"));

        let arbol = dir.path().join("arbol");
        let datos = repo.join(".git/worktrees/arbol");
        fs::create_dir_all(&arbol).unwrap();
        fs::create_dir_all(&datos).unwrap();
        fs::write(datos.join("HEAD"), "ref: refs/heads/arreglo\n").unwrap();
        fs::write(arbol.join(".git"), format!("gitdir: {}\n", datos.display())).unwrap();
        assert_eq!(rama(&arbol).as_deref(), Some("arreglo"));

        assert_eq!(rama(dir.path()), None);
    }
}
