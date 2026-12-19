use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

pub fn en_path(nombre: &str) -> Option<PathBuf> {
    if nombre.contains('/') || (cfg!(windows) && nombre.contains('\\')) {
        return ejecutable(PathBuf::from(nombre));
    }
    env::var_os("PATH")
        .and_then(|path| env::split_paths(&path).find_map(|d| ejecutable(d.join(nombre))))
}

fn ejecutable(ruta: PathBuf) -> Option<PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let ejecutable =
            fs::metadata(&ruta).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        ejecutable.then_some(ruta)
    }
    #[cfg(not(unix))]
    con_pathext(ruta)
}

#[cfg(not(unix))]
fn con_pathext(ruta: PathBuf) -> Option<PathBuf> {
    let es_archivo = |r: &Path| fs::symlink_metadata(r).is_ok_and(|m| !m.is_dir());
    let extensiones = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    let extensiones: Vec<&str> = extensiones.split(';').filter(|e| !e.is_empty()).collect();
    let tiene_extension = ruta.extension().is_some_and(|e| {
        let e = format!(".{}", e.to_string_lossy());
        extensiones.iter().any(|x| x.eq_ignore_ascii_case(&e))
    });
    if tiene_extension {
        return es_archivo(&ruta).then_some(ruta);
    }
    extensiones.iter().find_map(|e| {
        let mut con = ruta.clone().into_os_string();
        con.push(e.to_ascii_lowercase());
        let con = PathBuf::from(con);
        es_archivo(&con).then_some(con)
    })
}

fn nombre_programa(programa: &str) -> String {
    Path::new(programa)
        .file_stem()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Consola {
    Propia,
    Ninguna,
}

fn lanzar(programa: &str, args: &[String], dir: &Path, consola: Consola) -> Result<(), String> {
    let ruta = en_path(programa).unwrap_or_else(|| PathBuf::from(programa));
    let mut comando = match consola {
        #[cfg(windows)]
        Consola::Propia => en_ventana_de_consola(&ruta, args, dir),
        _ => {
            let mut comando = Command::new(&ruta);
            comando.args(args);
            #[cfg(windows)]
            std::os::windows::process::CommandExt::creation_flags(
                &mut comando,
                windows_sys::Win32::System::Threading::CREATE_NO_WINDOW,
            );
            comando
        }
    };
    comando
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut hijo = comando.spawn().map_err(|e| {
        crate::tr!(
            "No se pudo abrir {programa}: {e}",
            "Could not open {programa}: {e}"
        )
    })?;
    thread::spawn(move || hijo.wait());
    Ok(())
}

#[cfg(windows)]
fn en_ventana_de_consola(ruta: &Path, args: &[String], dir: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    let mut linea = format!(
        "start \"\" /D {} {}",
        citar_cmd(&dir.to_string_lossy()),
        citar_cmd(&ruta.to_string_lossy())
    );
    for arg in args {
        linea.push(' ');
        linea.push_str(&citar_cmd(arg));
    }
    let shell = env::var_os("COMSPEC").unwrap_or_else(|| "cmd.exe".into());
    let mut comando = Command::new(shell);
    comando
        .args(["/D", "/S", "/C"])
        .raw_arg(format!("\"{linea}\""))
        .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    comando
}

#[cfg_attr(not(windows), allow(dead_code))]
fn citar_cmd(arg: &str) -> String {
    if !arg.is_empty()
        && !arg.contains([' ', '\t', '&', '|', '<', '>', '^', '(', ')', ',', ';', '='])
    {
        arg.to_string()
    } else {
        format!("\"{}\"", arg.replace('"', "\"\""))
    }
}

#[cfg(unix)]
const TERMINALES: &[&str] = &[
    "xdg-terminal-exec",
    "ghostty",
    "alacritty",
    "kitty",
    "foot",
    "wezterm",
    "gnome-terminal",
    "konsole",
    "xfce4-terminal",
    "xterm",
];

#[cfg(windows)]
const TERMINALES: &[&str] = &["wt", "pwsh", "powershell", "cmd"];

fn programa_de_env(variable: &str) -> Option<Vec<String>> {
    let valor = env::var(variable).ok()?;
    let partes: Vec<String> = valor.split_whitespace().map(String::from).collect();
    en_path(partes.first()?)?;
    Some(partes)
}

fn terminal() -> Result<Vec<String>, String> {
    programa_de_env("TERMINAL")
        .or_else(|| {
            TERMINALES
                .iter()
                .find(|t| en_path(t).is_some())
                .map(|t| vec![t.to_string()])
        })
        .ok_or_else(|| {
            crate::idioma::t("No se encontró ninguna terminal", "No terminal found").into()
        })
}

pub fn abrir_terminal(dir: &Path) -> Result<(), String> {
    let partes = terminal()?;
    let mut args = partes[1..].to_vec();
    let consola = match nombre_programa(&partes[0]).as_str() {
        "wt" => {
            args.extend(["-d".into(), dir.to_string_lossy().into_owned()]);
            Consola::Ninguna
        }
        "pwsh" | "powershell" | "cmd" => Consola::Propia,
        _ => Consola::Ninguna,
    };
    lanzar(&partes[0], &args, dir, consola)
}

pub fn en_terminal(dir: &Path, comando: &[String]) -> Result<(), String> {
    let partes = terminal()?;
    let mut args = partes[1..].to_vec();
    match nombre_programa(&partes[0]).as_str() {
        "xdg-terminal-exec" => {}
        "wt" => args.extend(["-d".into(), dir.to_string_lossy().into_owned()]),
        "pwsh" | "powershell" | "cmd" => {
            return lanzar(&comando[0], &comando[1..], dir, Consola::Propia);
        }
        "gnome-terminal" => args.push("--".into()),
        _ => args.push("-e".into()),
    }
    args.extend(comando.iter().cloned());
    lanzar(&partes[0], &args, dir, Consola::Ninguna)
}

pub fn abrir_carpeta(dir: &Path) -> Result<(), String> {
    let explorador = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    lanzar(
        explorador,
        &[dir.to_string_lossy().into_owned()],
        dir,
        Consola::Ninguna,
    )
}

const EDITORES: &[(&str, Salto)] = &[
    ("code", Salto::Goto),
    ("cursor", Salto::Goto),
    ("codium", Salto::Goto),
    ("zed", Salto::DosPuntos),
    ("zeditor", Salto::DosPuntos),
    ("subl", Salto::DosPuntos),
];

#[derive(Clone, Copy)]
enum Salto {
    Goto,
    DosPuntos,
    Mas,
}

fn editor() -> Option<(Vec<String>, Salto, bool)> {
    if let Some(partes) = programa_de_env("EXECUTOR_EDITOR") {
        let salto = salto_de(&partes[0]);
        let terminal = matches!(salto, Salto::Mas);
        return Some((partes, salto, terminal));
    }
    if let Some((nombre, salto)) = EDITORES.iter().find(|(e, _)| en_path(e).is_some()) {
        return Some((vec![nombre.to_string()], *salto, false));
    }
    ["VISUAL", "EDITOR"]
        .into_iter()
        .find_map(programa_de_env)
        .map(|partes| (partes, Salto::Mas, true))
}

fn salto_de(programa: &str) -> Salto {
    let nombre = nombre_programa(programa);
    EDITORES
        .iter()
        .find(|(e, _)| *e == nombre)
        .map_or(Salto::Mas, |(_, s)| *s)
}

pub fn abrir_en_editor(
    dir: &Path,
    ruta: &Path,
    linea: Option<u32>,
    columna: Option<u32>,
) -> Result<(), String> {
    let (partes, salto, terminal) = editor().ok_or(crate::idioma::t(
        "No se encontró ningún editor",
        "No editor found",
    ))?;
    let ruta = ruta.to_string_lossy().into_owned();
    let mut args = partes[1..].to_vec();
    match (salto, linea) {
        (Salto::Goto, Some(l)) => {
            args.push("-g".into());
            args.push(format!("{ruta}:{l}:{}", columna.unwrap_or(1)));
        }
        (Salto::DosPuntos, Some(l)) => args.push(format!("{ruta}:{l}:{}", columna.unwrap_or(1))),
        (Salto::Mas, Some(l)) => {
            args.push(format!("+{l}"));
            args.push(ruta);
        }
        (_, None) => args.push(ruta),
    }
    if terminal {
        let mut comando = vec![partes[0].clone()];
        comando.extend(args);
        en_terminal(dir, &comando)
    } else {
        lanzar(&partes[0], &args, dir, Consola::Ninguna)
    }
}

pub fn ruta_con_linea(texto: &str) -> (&str, Option<u32>, Option<u32>) {
    let texto = texto.trim_end_matches(':');
    let mut piezas = texto.rsplitn(3, ':');
    let ultima = piezas.next().unwrap_or(texto);
    let media = piezas.next();
    let primera = piezas.next();
    match (
        primera,
        media.and_then(|m| m.parse().ok()),
        ultima.parse().ok(),
    ) {
        (Some(ruta), Some(l), Some(c)) => (ruta, Some(l), Some(c)),
        _ => match (media, ultima.parse().ok()) {
            (Some(_), Some(l)) => (&texto[..texto.len() - ultima.len() - 1], Some(l), None),
            _ => (texto, None, None),
        },
    }
}

pub fn resolver_ruta(dir: &Path, texto: &str) -> Option<PathBuf> {
    let texto = texto.strip_prefix("file://").unwrap_or(texto);
    let texto = match texto.strip_prefix('/') {
        Some(resto) if cfg!(windows) && es_unidad(resto) => resto,
        _ => texto,
    };
    let ruta = if let Some(resto) = texto.strip_prefix("~/") {
        dirs::home_dir()?.join(resto)
    } else {
        let p = Path::new(texto);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            dir.join(p)
        }
    };
    ruta.exists().then_some(ruta)
}

fn es_unidad(texto: &str) -> bool {
    let b = texto.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn separa_ruta_linea_y_columna() {
        assert_eq!(
            ruta_con_linea("src/main.rs:12:5"),
            ("src/main.rs", Some(12), Some(5))
        );
        assert_eq!(
            ruta_con_linea("src/main.rs:12"),
            ("src/main.rs", Some(12), None)
        );
        assert_eq!(
            ruta_con_linea("src/main.rs:12:"),
            ("src/main.rs", Some(12), None)
        );
        assert_eq!(ruta_con_linea("src/main.rs"), ("src/main.rs", None, None));
        assert_eq!(ruta_con_linea("/a/b.ts:x"), ("/a/b.ts:x", None, None));
        assert_eq!(
            ruta_con_linea(r"C:\proyecto\src\app.ts:12:5"),
            (r"C:\proyecto\src\app.ts", Some(12), Some(5))
        );
        assert_eq!(
            ruta_con_linea(r"C:\proyecto\app.ts:12"),
            (r"C:\proyecto\app.ts", Some(12), None)
        );
        assert_eq!(
            ruta_con_linea(r"C:\proyecto\app.ts"),
            (r"C:\proyecto\app.ts", None, None)
        );
    }

    #[test]
    fn cita_para_cmd_solo_si_hace_falta() {
        assert_eq!(citar_cmd("+12"), "+12");
        assert_eq!(
            citar_cmd(r"C:\Mis proyectos\app"),
            r#""C:\Mis proyectos\app""#
        );
        assert_eq!(citar_cmd("a&b"), r#""a&b""#);
        assert_eq!(citar_cmd(""), r#""""#);
    }

    #[test]
    fn nombre_del_programa() {
        assert_eq!(nombre_programa("/usr/bin/code"), "code");
        assert_eq!(nombre_programa("zed"), "zed");
        assert!(es_unidad("C:/x") && es_unidad(r"d:\x") && !es_unidad("/x") && !es_unidad("C:"));
    }

    #[cfg(windows)]
    #[test]
    fn en_windows_busca_con_las_extensiones_de_pathext() {
        let cmd = en_path("cmd").expect("cmd está en el PATH");
        assert!(cmd.to_string_lossy().to_lowercase().ends_with("cmd.exe"));
        assert_eq!(nombre_programa(&cmd.to_string_lossy()), "cmd");
        let dir = tempfile::TempDir::new().unwrap();
        fs::write(dir.path().join("code"), "").unwrap();
        fs::write(dir.path().join("code.cmd"), "").unwrap();
        let ruta = dir.path().join("code");
        assert_eq!(ejecutable(ruta.clone()), Some(dir.path().join("code.cmd")));
    }

    #[test]
    fn resuelve_rutas_relativas() {
        let dir = tempfile::TempDir::new().unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        fs::write(dir.path().join("src/a.rs"), "").unwrap();
        assert_eq!(
            resolver_ruta(dir.path(), "./src/a.rs"),
            Some(dir.path().join("./src/a.rs"))
        );
        assert!(resolver_ruta(dir.path(), "src/no.rs").is_none());
    }
}
