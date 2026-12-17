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

#[cfg(test)]
mod tests {
    use super::*;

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
