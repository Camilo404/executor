//! En qué rama está la carpeta de un proyecto, cuántos cambios tiene sin
//! confirmar y cómo va frente a su rama del remoto; cambiar de rama, buscar
//! cambios en el remoto (fetch) y traerlos (pull). La rama se lee de
//! `.git/HEAD` (barato); lo demás, con `git`.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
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

/// La rama frente a la suya del remoto (`origin/main`): commits que tiene el
/// remoto y aquí no (por traer) y al revés (por subir), según el último fetch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sincronia {
    pub remota: String,
    pub por_traer: usize,
    pub por_subir: usize,
}

/// Lo que dice `git status` de la carpeta.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Estado {
    /// Archivos con cambios sin confirmar (nuevos incluidos), solo dentro de
    /// la carpeta, para no contar los del resto del monorepo.
    pub cambios: usize,
    /// `None` si la rama no sigue a ninguna del remoto.
    pub sincronia: Option<Sincronia>,
}

/// Lee `git status --porcelain=v2 --branch`.
fn interpretar_estado(texto: &str) -> Estado {
    let mut estado = Estado::default();
    let (mut remota, mut ab) = (None, None);
    for linea in texto.lines() {
        if let Some(r) = linea.strip_prefix("# branch.upstream ") {
            remota = Some(r.trim().to_string());
        } else if let Some(cuentas) = linea.strip_prefix("# branch.ab ") {
            // `+1 -2`: uno por subir, dos por traer.
            let mut partes = cuentas.split_whitespace();
            let subir = partes
                .next()
                .and_then(|p| p.trim_start_matches('+').parse().ok());
            let traer = partes
                .next()
                .and_then(|p| p.trim_start_matches('-').parse().ok());
            ab = subir.zip(traer);
        } else if !linea.is_empty() && !linea.starts_with('#') && !linea.starts_with('!') {
            estado.cambios += 1;
        }
    }
    estado.sincronia = remota.map(|remota| {
        let (por_subir, por_traer) = ab.unwrap_or_default();
        Sincronia {
            remota,
            por_traer,
            por_subir,
        }
    });
    estado
}

/// Cambios sin confirmar y sincronía con el remoto. `None` si git no está o falla.
pub fn estado(dir: &Path) -> Option<Estado> {
    let mut comando = Command::new("git");
    comando
        .args(["status", "--porcelain=v2", "--branch", "--", "."])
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
    salida
        .status
        .success()
        .then(|| interpretar_estado(&String::from_utf8_lossy(&salida.stdout)))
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

/// Corre `git` sin que pueda quedarse esperando una contraseña: sin terminal
/// para preguntar y, si pasa de `limite`, se corta. Devuelve su stderr si falla.
fn git_con_limite(dir: &Path, args: &[&str], limite: Duration) -> Result<(), String> {
    let mut hijo = git(dir, args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stderr = hijo.stderr.take().expect("stderr");
    let lector = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        bytes
    });
    let hasta = Instant::now() + limite;
    let fin = loop {
        match hijo.try_wait() {
            Ok(Some(fin)) => break Some(fin),
            Ok(None) if Instant::now() >= hasta => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                break None;
            }
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e.to_string()),
        }
    };
    let stderr = lector.join().unwrap_or_default();
    match fin {
        Some(fin) if fin.success() => Ok(()),
        Some(_) => Err(motivo_remoto(&stderr)),
        None => Err(format!(
            "git no terminó en {} s (¿pide una contraseña o no hay red?)",
            limite.as_secs()
        )),
    }
}

/// Busca cambios en el remoto (`git fetch`), para saber qué hay por traer.
pub fn buscar(dir: &Path) -> Result<(), String> {
    git_con_limite(
        dir,
        &["fetch", "--quiet", "--prune"],
        Duration::from_secs(60),
    )
}

/// Lo que trajo un pull.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Traido {
    pub commits: usize,
    /// Los archivos que cambiaron, como los da git (relativos a la raíz del repositorio).
    pub archivos: Vec<String>,
}

impl Traido {
    /// Los archivos de dependencias que cambiaron (lockfiles, manifiestos):
    /// habrá que instalarlas antes de reiniciar.
    pub fn dependencias(&self) -> Vec<&str> {
        const ARCHIVOS: &[&str] = &[
            "package.json",
            "package-lock.json",
            "pnpm-lock.yaml",
            "yarn.lock",
            "bun.lock",
            "bun.lockb",
            "deno.lock",
            "Cargo.toml",
            "Cargo.lock",
            "requirements.txt",
            "pyproject.toml",
            "uv.lock",
            "poetry.lock",
            "Pipfile.lock",
            "Gemfile.lock",
            "go.mod",
            "go.sum",
            "composer.lock",
            "mix.lock",
            "pubspec.lock",
        ];
        let mut nombres: Vec<&str> = self
            .archivos
            .iter()
            .filter_map(|a| a.rsplit('/').next())
            .filter(|n| ARCHIVOS.contains(n))
            .collect();
        nombres.dedup();
        nombres
    }
}

/// Trae los cambios de la rama del remoto, solo si se puede avanzar sin
/// fusionar (`--ff-only`): nunca crea un commit de fusión ni deja conflictos.
pub fn traer(dir: &Path) -> Result<Traido, String> {
    let cabeza = || -> Option<String> {
        let salida = git(dir, &["rev-parse", "HEAD"]).output().ok()?;
        salida
            .status
            .success()
            .then(|| String::from_utf8_lossy(&salida.stdout).trim().to_string())
    };
    let antes = cabeza().ok_or("no se pudo leer el commit actual")?;
    git_con_limite(
        dir,
        &["pull", "--ff-only", "--quiet", "--no-rebase"],
        Duration::from_secs(120),
    )?;
    let despues = cabeza().ok_or("no se pudo leer el commit actual")?;
    if antes == despues {
        return Ok(Traido::default());
    }
    let rango = format!("{antes}..{despues}");
    let texto = |args: &[&str]| {
        git(dir, args)
            .output()
            .ok()
            .map(|s| String::from_utf8_lossy(&s.stdout).into_owned())
            .unwrap_or_default()
    };
    Ok(Traido {
        commits: texto(&["rev-list", "--count", &rango])
            .trim()
            .parse()
            .unwrap_or(0),
        archivos: texto(&["diff", "--name-only", &rango])
            .lines()
            .map(str::to_string)
            .collect(),
    })
}

/// El motivo de un fetch o un pull que falló, en palabras claras para los
/// casos de siempre; si no, lo que dijo git.
fn motivo_remoto(stderr: &[u8]) -> String {
    let texto = String::from_utf8_lossy(stderr).to_lowercase();
    let es = |frases: &[&str]| frases.iter().any(|f| texto.contains(f));
    if es(&[
        "not possible to fast-forward",
        "diverging branches",
        "have diverged",
    ]) {
        crate::tr!(
            "tu rama y la del remoto se separaron (las dos tienen commits que la otra no): fusiona o rebasa desde la terminal",
            "your branch and the remote's have diverged (each has commits the other lacks): merge or rebase from the terminal"
        )
    } else if es(&["no tracking information", "no upstream"]) {
        crate::tr!(
            "esta rama no sigue a ninguna del remoto (git branch --set-upstream-to)",
            "this branch doesn't track a remote branch (git branch --set-upstream-to)"
        )
    } else if es(&[
        "would be overwritten",
        "uncommitted changes",
        "unstaged changes",
    ]) {
        crate::tr!(
            "tienes cambios sin confirmar en archivos que llegan del remoto: confírmalos o guárdalos (git stash) antes",
            "you have uncommitted changes in files coming from the remote: commit or stash them first"
        )
    } else if es(&[
        "could not read username",
        "authentication failed",
        "permission denied",
        "terminal prompts disabled",
    ]) {
        crate::tr!(
            "el remoto pide credenciales: configúralas (llave SSH o gestor de credenciales) y vuelve a intentar",
            "the remote asks for credentials: set them up (SSH key or credential manager) and try again"
        )
    } else if es(&[
        "could not resolve host",
        "network is unreachable",
        "connection timed out",
    ]) {
        crate::tr!("no hay conexión con el remoto", "can't reach the remote")
    } else {
        motivo(stderr)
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
    fn lee_cambios_y_sincronia() {
        let texto = "# branch.oid 1234\n# branch.head main\n# branch.upstream origin/main\n# branch.ab +1 -3\n1 .M N... 100644 100644 100644 a b src/a.rs\n? nuevo.txt\n! ignorado.log\n";
        assert_eq!(
            interpretar_estado(texto),
            Estado {
                cambios: 2,
                sincronia: Some(Sincronia {
                    remota: "origin/main".into(),
                    por_traer: 3,
                    por_subir: 1,
                }),
            }
        );
        let sin_remota = interpretar_estado("# branch.oid 1\n# branch.head x\n");
        assert_eq!(sin_remota, Estado::default());
    }

    #[test]
    fn detecta_dependencias_que_cambiaron() {
        let t = Traido {
            commits: 2,
            archivos: vec![
                "src/a.rs".into(),
                "apps/web/pnpm-lock.yaml".into(),
                "requirements.txt".into(),
            ],
        };
        assert_eq!(t.dependencias(), ["pnpm-lock.yaml", "requirements.txt"]);
    }

    #[test]
    fn explica_los_fallos_de_siempre() {
        let separadas = motivo_remoto(b"hint: x\nfatal: Not possible to fast-forward, aborting.\n");
        assert!(
            separadas.contains("separaron") || separadas.contains("diverged"),
            "{separadas}"
        );
        let otro = motivo_remoto(b"fatal: algo raro\n");
        assert_eq!(otro, "algo raro");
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
    fn busca_y_trae_solo_si_se_puede_avanzar() {
        let dir = tempfile::TempDir::new().unwrap();
        let correr = |d: &Path, args: &[&str]| {
            git(d, args)
                .env("GIT_AUTHOR_NAME", "x")
                .env("GIT_AUTHOR_EMAIL", "x@x")
                .env("GIT_COMMITTER_NAME", "x")
                .env("GIT_COMMITTER_EMAIL", "x@x")
                .output()
                .is_ok_and(|o| o.status.success())
        };
        let raiz = dir.path();
        if !correr(raiz, &["init", "-q", "--bare", "-b", "main", "remoto.git"]) {
            return; // sin git no hay nada que probar
        }
        let (aqui, otro) = (raiz.join("aqui"), raiz.join("otro"));
        assert!(correr(raiz, &["clone", "-q", "remoto.git", "aqui"]));
        fs::write(aqui.join("a.txt"), "1").unwrap();
        assert!(correr(&aqui, &["add", "."]));
        assert!(correr(&aqui, &["commit", "-q", "-m", "uno"]));
        assert!(correr(&aqui, &["push", "-q", "-u", "origin", "main"]));
        assert!(correr(raiz, &["clone", "-q", "remoto.git", "otro"]));
        fs::write(otro.join("Cargo.lock"), "x").unwrap();
        assert!(correr(&otro, &["add", "."]));
        assert!(correr(&otro, &["commit", "-q", "-m", "dos"]));
        assert!(correr(&otro, &["push", "-q"]));

        buscar(&aqui).unwrap();
        let s = estado(&aqui).unwrap().sincronia.unwrap();
        assert_eq!(
            (s.remota.as_str(), s.por_traer, s.por_subir),
            ("origin/main", 1, 0)
        );
        let traido = traer(&aqui).unwrap();
        assert_eq!(traido.commits, 1);
        assert_eq!(traido.dependencias(), ["Cargo.lock"]);
        assert_eq!(traer(&aqui).unwrap(), Traido::default());

        // Las dos ramas con commits propios: no avanza y lo explica.
        fs::write(otro.join("b.txt"), "remoto").unwrap();
        assert!(correr(&otro, &["add", "."]));
        assert!(correr(&otro, &["commit", "-q", "-m", "tres"]));
        assert!(correr(&otro, &["push", "-q"]));
        fs::write(aqui.join("c.txt"), "local").unwrap();
        assert!(correr(&aqui, &["add", "."]));
        assert!(correr(&aqui, &["commit", "-q", "-m", "local"]));
        let error = traer(&aqui).unwrap_err();
        assert!(
            error.contains("separaron") || error.contains("diverged"),
            "{error}"
        );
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
