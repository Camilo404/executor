//! El enlace público de un proyecto: un túnel de cloudflared (sin cuenta, el
//! preferido) o de ngrok hacia su puerto local. Aquí solo se arma la línea que
//! lo abre y se lee su salida; lo lanza [`crate::proceso`] como a cualquier
//! comando, así que se cierra al salir de Executor y cuenta en los huérfanos.

/// Lo que imprime la línea cuando no hay ninguna de las dos herramientas.
pub const SIN_HERRAMIENTA: &str = "executor-sin-tunel";

/// La línea que abre el túnel hacia `puerto` con la primera herramienta que
/// esté instalada. Se busca en el PATH del shell de inicio de sesión, donde las
/// deja mise, Homebrew o el gestor de paquetes.
pub fn linea(puerto: u16) -> String {
    let cloudflared = format!("cloudflared tunnel --no-autoupdate --url http://localhost:{puerto}");
    let ngrok = format!("ngrok http {puerto} --log stdout");
    if cfg!(windows) {
        format!(
            "(where cloudflared >nul 2>nul && {cloudflared}) || \
             (where ngrok >nul 2>nul && {ngrok}) || \
             (echo {SIN_HERRAMIENTA} & exit /b 127)"
        )
    } else {
        // Con `sh`, aunque el shell de la persona sea fish.
        format!(
            "sh -c 'if command -v cloudflared >/dev/null 2>&1; then exec {cloudflared}; \
             elif command -v ngrok >/dev/null 2>&1; then exec {ngrok}; \
             else echo {SIN_HERRAMIENTA}; exit 127; fi'"
        )
    }
}

/// La URL pública, si esta línea de la salida del túnel la trae. cloudflared
/// la dibuja en un recuadro (`|  https://a-b-c.trycloudflare.com  |`); ngrok,
/// con `--log stdout`, la deja en `url=https://abcd.ngrok-free.app`.
pub fn url(linea: &str) -> Option<String> {
    linea
        .split(|c: char| c.is_whitespace() || matches!(c, '|' | '"' | '\''))
        .filter_map(|pieza| pieza.find("https://").map(|i| &pieza[i..]))
        .find(|url| {
            let host = url["https://".len()..]
                .split(['/', ':'])
                .next()
                .unwrap_or("");
            host.ends_with(".trycloudflare.com") || host.contains(".ngrok")
        })
        .map(|url| url.trim_end_matches(['/', '.', ',']).to_string())
}

/// La herramienta que abrió el túnel, por lo que dice su salida.
pub fn herramienta(linea: &str) -> Option<&'static str> {
    let l = linea.to_lowercase();
    if l.contains("cloudflared") || l.contains("trycloudflare") {
        Some("cloudflared")
    } else if l.contains("ngrok") {
        Some("ngrok")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encuentra_la_url_de_cloudflared_y_ngrok() {
        assert_eq!(
            url(
                "2026-12-18T10:00:00Z INF |  https://river-calm-owl.trycloudflare.com                    |"
            ),
            Some("https://river-calm-owl.trycloudflare.com".into())
        );
        assert_eq!(
            url(
                r#"t=2026-12-18 lvl=info msg="started tunnel" obj=tunnels name=command_line addr=http://localhost:3000 url=https://a1b2.ngrok-free.app"#
            ),
            Some("https://a1b2.ngrok-free.app".into())
        );
        // Otras direcciones que imprimen (términos, documentación, el puerto local) no.
        assert_eq!(
            url("INF By using this, you agree to https://www.cloudflare.com/website-terms/"),
            None
        );
        assert_eq!(
            url("Requesting new quick Tunnel on trycloudflare.com..."),
            None
        );
        assert_eq!(url("addr=http://localhost:3000"), None);
    }

    #[test]
    fn la_linea_prueba_cloudflared_y_luego_ngrok() {
        let l = linea(5173);
        let cf = l.find("cloudflared tunnel --no-autoupdate --url http://localhost:5173");
        let ng = l.find("ngrok http 5173 --log stdout");
        assert!(cf.is_some() && ng.is_some() && cf < ng, "{l}");
        assert!(l.contains(SIN_HERRAMIENTA));
        assert_eq!(
            herramienta("INF Starting tunnel tunnelID=… cloudflared"),
            Some("cloudflared")
        );
    }
}
