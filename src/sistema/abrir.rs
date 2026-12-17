//! Abrir la carpeta, una terminal o el editor, y entender rutas `archivo:línea:columna`.

use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

/// Busca un ejecutable en el PATH.
pub fn en_path(nombre: &str) -> Option<PathBuf> {
    if nombre.contains('/') {
        let ruta = PathBuf::from(nombre);
        return ruta.is_file().then_some(ruta);
    }
    env::var_os("PATH").and_then(|path| {
        env::split_paths(&path)
            .map(|d| d.join(nombre))
            .find(|r| r.is_file())
    })
}

/// Lanza un programa sin esperar a que termine; un hilo recoge su salida para
/// no dejar procesos zombis.
fn lanzar(programa: &str, args: &[String], dir: &Path) -> Result<(), String> {
    let mut hijo = Command::new(programa)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            crate::tr!(
                "No se pudo abrir {programa}: {e}",
                "Could not open {programa}: {e}"
            )
        })?;
    thread::spawn(move || hijo.wait());
    Ok(())
}

/// Terminal del usuario: `$TERMINAL`, `xdg-terminal-exec` o la primera conocida.
fn terminal() -> Option<Vec<String>> {
    if let Ok(t) = env::var("TERMINAL") {
        let partes: Vec<String> = t.split_whitespace().map(String::from).collect();
        if partes.first().is_some_and(|p| en_path(p).is_some()) {
            return Some(partes);
        }
    }
    [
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
    ]
    .iter()
    .find(|t| en_path(t).is_some())
    .map(|t| vec![t.to_string()])
}

pub fn abrir_terminal(dir: &Path) -> Result<(), String> {
    let partes = terminal().ok_or(crate::idioma::t(
        "No se encontró ninguna terminal",
        "No terminal found",
    ))?;
    lanzar(&partes[0], &partes[1..], dir)
}

/// Ejecuta `programa args` dentro de una terminal nueva.
pub fn en_terminal(dir: &Path, comando: &[String]) -> Result<(), String> {
    let partes = terminal().ok_or(crate::idioma::t(
        "No se encontró ninguna terminal",
        "No terminal found",
    ))?;
    let mut args = partes[1..].to_vec();
    // Casi todas aceptan `-e`; xdg-terminal-exec y ghostty también entienden el comando suelto.
    match partes[0].rsplit('/').next() {
        Some("xdg-terminal-exec") => {}
        Some("gnome-terminal") => args.push("--".into()),
        _ => args.push("-e".into()),
    }
    args.extend(comando.iter().cloned());
    lanzar(&partes[0], &args, dir)
}

pub fn abrir_carpeta(dir: &Path) -> Result<(), String> {
    lanzar("xdg-open", &[dir.to_string_lossy().into_owned()], dir)
}

/// Editores gráficos conocidos y cómo pedirles una línea concreta.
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
    /// `code -g archivo:línea:columna`
    Goto,
    /// `zed archivo:línea:columna`
    DosPuntos,
    /// `nvim +línea archivo`
    Mas,
}

/// Editor a usar: `$EXECUTOR_EDITOR`, un editor gráfico instalado o
/// `$VISUAL`/`$EDITOR` dentro de una terminal.
fn editor() -> Option<(Vec<String>, Salto, bool)> {
    if let Ok(e) = env::var("EXECUTOR_EDITOR") {
        let partes: Vec<String> = e.split_whitespace().map(String::from).collect();
        if partes.first().is_some_and(|p| en_path(p).is_some()) {
            let salto = salto_de(&partes[0]);
            let terminal = matches!(salto, Salto::Mas);
            return Some((partes, salto, terminal));
        }
    }
    if let Some((nombre, salto)) = EDITORES.iter().find(|(e, _)| en_path(e).is_some()) {
        return Some((vec![nombre.to_string()], *salto, false));
    }
    for var in ["VISUAL", "EDITOR"] {
        if let Ok(e) = env::var(var) {
            let partes: Vec<String> = e.split_whitespace().map(String::from).collect();
            if partes.first().is_some_and(|p| en_path(p).is_some()) {
                return Some((partes, Salto::Mas, true));
            }
        }
    }
    None
}

fn salto_de(programa: &str) -> Salto {
    let nombre = programa.rsplit('/').next().unwrap_or(programa);
    EDITORES
        .iter()
        .find(|(e, _)| *e == nombre)
        .map_or(Salto::Mas, |(_, s)| *s)
}

/// Abre un archivo (o carpeta) en el editor, en la línea y columna si se dan.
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
        lanzar(&partes[0], &args, dir)
    }
}

/// Separa `src/main.rs:12:5` en ruta, línea y columna.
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

/// Resuelve una ruta vista en el registro contra la carpeta del proyecto.
pub fn resolver_ruta(dir: &Path, texto: &str) -> Option<PathBuf> {
    let texto = texto.trim_start_matches("file://");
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
