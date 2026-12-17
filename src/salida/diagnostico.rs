//! Lo que se puede deducir de una línea de salida: la URL del servidor, un
//! puerto ocupado o un programa que no está instalado.

/// Encuentra la primera URL local (localhost, 127.0.0.1, 0.0.0.0) de una línea.
pub fn extraer_url(texto: &str) -> Option<String> {
    const LOCALES: &[&str] = &["localhost", "127.0.0.1", "0.0.0.0", "[::1]", "[::]"];
    for (inicio, _) in texto.match_indices("http") {
        let resto = &texto[inicio..];
        if !resto.starts_with("http://") && !resto.starts_with("https://") {
            continue;
        }
        let fin = resto
            .find(|c: char| c.is_whitespace() || "\"'<>".contains(c))
            .unwrap_or(resto.len());
        let mut url = resto[..fin].trim_end_matches(['.', ',', ')', ';']);
        // Un `]` final cierra el host IPv6 (`http://[::1]`) o es puntuación.
        while url.ends_with(']') && url.matches(']').count() > url.matches('[').count() {
            url = url[..url.len() - 1].trim_end_matches(['.', ',', ')', ';']);
        }
        let Some((esquema, tras_esquema)) = url.split_once("://") else {
            continue;
        };
        let host = tras_esquema.split(['/', '?']).next().unwrap_or_default();
        let Some(local) = LOCALES
            .iter()
            .find(|l| host == **l || host.strip_prefix(**l).is_some_and(|p| p.starts_with(':')))
        else {
            continue;
        };
        // Las direcciones «todas» no se pueden abrir: se cambian por localhost,
        // solo en el host (no en la ruta ni en la consulta).
        return Some(match *local {
            "0.0.0.0" | "[::]" => format!("{esquema}://localhost{}", &tras_esquema[local.len()..]),
            _ => url.to_string(),
        });
    }
    None
}

/// Si el shell avisa de que no encontró un programa, devuelve su nombre.
/// Cubre bash (`x: command not found`), zsh (`command not found: x`), fish
/// (`Unknown command: x`) y cmd de Windows, en inglés y en español (`'x' is
/// not recognized as an internal or external command,`).
pub fn programa_no_encontrado(texto: &str) -> Option<String> {
    let texto = texto.trim();
    let de_cmd = [
        " is not recognized as an internal or external command",
        " no se reconoce como un comando interno o externo",
    ]
    .iter()
    .find_map(|aviso| texto.split_once(aviso).map(|(antes, _)| antes));
    let nombre = if let Some(antes) = de_cmd {
        antes
    } else if let Some(resto) = texto
        .rsplit_once("command not found: ")
        .or_else(|| texto.rsplit_once("Unknown command: "))
        .map(|(_, r)| r)
    {
        resto
    } else {
        let antes = texto.strip_suffix(": command not found")?;
        antes.rsplit(": ").next()?
    };
    let nombre = nombre.trim().trim_matches(['\'', '"', '`', '«', '»']);
    (!nombre.is_empty() && !nombre.contains(' ')).then(|| nombre.to_string())
}

/// Si la línea avisa de que un puerto ya está en uso, devuelve `Some` con el
/// puerto, si se puede saber cuál.
pub fn puerto_ocupado(texto: &str) -> Option<Option<u16>> {
    // Todos los avisos dicen «use» o, en Windows, traen el error 10048
    // (WSAEADDRINUSE): sin eso no hace falta pasar a minúsculas.
    let con_use = texto
        .as_bytes()
        .windows(3)
        .any(|w| w.eq_ignore_ascii_case(b"use"));
    if !con_use && !texto.contains("10048") {
        return None;
    }
    let minusculas = texto.to_lowercase();
    let ocupado = [
        "eaddrinuse",
        "address already in use",
        "port is already in use",
        "port already in use",
        "is already in use",
        "10048",
        "only one usage of each socket address",
    ]
    .iter()
    .any(|m| minusculas.contains(m))
        || (minusculas.contains("port") && minusculas.contains("in use"));
    if !ocupado {
        return None;
    }
    // El último número de 2 a 5 cifras tras `:` o «port», que es donde suele ir.
    let mut candidato = None;
    let bytes = texto.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let inicio = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let antes = texto[..inicio].trim_end();
            let tras_marca = antes.ends_with(':')
                || antes.ends_with(',')
                || termina_con(antes, "port")
                || termina_con(antes, "puerto");
            if tras_marca
                && (2..=5).contains(&(i - inicio))
                && let Ok(p) = texto[inicio..i].parse::<u16>()
                && p > 0
            {
                candidato = Some(p);
            }
        } else {
            i += 1;
        }
    }
    Some(candidato)
}

/// ¿`texto` termina con `final_` (en ASCII), sin distinguir mayúsculas?
fn termina_con(texto: &str, final_: &str) -> bool {
    let (t, f) = (texto.as_bytes(), final_.as_bytes());
    t.len() >= f.len() && t[t.len() - f.len()..].eq_ignore_ascii_case(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extrae_urls_locales() {
        assert_eq!(
            extraer_url("  ➜  Local:   http://localhost:5173/").as_deref(),
            Some("http://localhost:5173/")
        );
        assert_eq!(
            extraer_url("Uvicorn running on http://0.0.0.0:8000 (Press CTRL+C to quit)").as_deref(),
            Some("http://localhost:8000")
        );
        assert_eq!(
            extraer_url("Now listening on: https://127.0.0.1:7001.").as_deref(),
            Some("https://127.0.0.1:7001")
        );
        assert_eq!(extraer_url("Docs: https://vite.dev/guide"), None);
        assert_eq!(extraer_url("http://localhostfoo.com"), None);
        assert_eq!(
            extraer_url("Listening on http://[::1]").as_deref(),
            Some("http://[::1]")
        );
        assert_eq!(
            extraer_url("(at http://[::]:4000/?ip=0.0.0.0])").as_deref(),
            Some("http://localhost:4000/?ip=0.0.0.0")
        );
    }

    #[test]
    fn reconoce_programas_que_faltan() {
        assert_eq!(
            programa_no_encontrado("/usr/bin/bash: line 1: just: command not found").as_deref(),
            Some("just")
        );
        assert_eq!(
            programa_no_encontrado("zsh:1: command not found: pnpm").as_deref(),
            Some("pnpm")
        );
        assert_eq!(
            programa_no_encontrado("fish: Unknown command: deno").as_deref(),
            Some("deno")
        );
        assert_eq!(
            programa_no_encontrado("'pnpm' is not recognized as an internal or external command,")
                .as_deref(),
            Some("pnpm")
        );
        assert_eq!(
            programa_no_encontrado("\"deno\" no se reconoce como un comando interno o externo,")
                .as_deref(),
            Some("deno")
        );
        assert_eq!(programa_no_encontrado("GET /x 404 not found"), None);
    }

    #[test]
    fn reconoce_puertos_ocupados() {
        assert_eq!(
            puerto_ocupado("Error: listen EADDRINUSE: address already in use :::3000"),
            Some(Some(3000))
        );
        assert_eq!(
            puerto_ocupado("OSError: [Errno 98] Address already in use"),
            Some(None)
        );
        assert_eq!(
            puerto_ocupado("Port 5173 is in use, trying another one..."),
            Some(Some(5173))
        );
        assert_eq!(
            puerto_ocupado(
                "ERROR: [Errno 98] error while attempting to bind on address ('0.0.0.0', 8000): address already in use"
            ),
            Some(Some(8000))
        );
        assert_eq!(
            puerto_ocupado(
                "Failed to bind to address http://127.0.0.1:5000: address already in use."
            ),
            Some(Some(5000))
        );
        // Python y uvicorn en Windows.
        assert_eq!(
            puerto_ocupado(
                "ERROR: [WinError 10048] error while attempting to bind on address ('127.0.0.1', 8000): only one usage of each socket address (protocol/network address/port) is normally permitted"
            ),
            Some(Some(8000))
        );
        assert_eq!(
            puerto_ocupado(
                "OSError: [WinError 10048] Solo se permite un uso de cada dirección de socket"
            ),
            Some(None)
        );
        assert_eq!(puerto_ocupado("GET /api 200 12ms"), None);
    }
}
