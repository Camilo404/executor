//! Cuándo un proceso que arranca está listo: cuando escucha en un puerto, cuando
//! muestra su dirección o cuando dice algo como «ready in 300 ms».

use super::diagnostico;

/// Lo que se espera para dar un proceso por listo, según sus ajustes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Senal {
    /// Una URL local o una frase conocida en la salida, o un puerto en escucha.
    Auto,
    /// Que algo escuche en ese puerto (sea del proceso o, como con Docker, de otro).
    Puerto(u16),
    /// Que la salida contenga este texto (en minúsculas).
    Texto(String),
    /// Que esta URL (`http://…`) conteste con 2xx o 3xx. Después, se sigue
    /// preguntando para saber si deja de responder.
    Http(String),
}

/// Por qué se dio por listo, para contarlo en el registro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Motivo {
    Url(String),
    Frase,
    Puerto(u16),
    /// La URL de la sonda contestó con este código.
    Http(String, u16),
}

impl Senal {
    /// Lee lo escrito en los ajustes: vacío o `auto`, un puerto (`5432` o
    /// `:5432`), una URL que tiene que contestar (`http://localhost:3000/health`)
    /// o, si no, un texto que tiene que aparecer en la salida.
    pub fn leer(texto: &str) -> Senal {
        let texto = texto.trim();
        if texto.is_empty() || texto.eq_ignore_ascii_case("auto") {
            return Senal::Auto;
        }
        if texto.len() > "http://".len() && texto[.."http://".len()].eq_ignore_ascii_case("http://")
        {
            return Senal::Http(format!("http://{}", &texto["http://".len()..]));
        }
        match texto.strip_prefix(':').unwrap_or(texto).parse::<u16>() {
            Ok(puerto) if puerto > 0 => Senal::Puerto(puerto),
            _ => Senal::Texto(texto.to_lowercase()),
        }
    }

    /// ¿Esta línea de la salida dice que ya está listo?
    pub fn en_linea(&self, linea: &str) -> Option<Motivo> {
        match self {
            Senal::Auto => diagnostico::extraer_url(linea)
                .map(Motivo::Url)
                .or_else(|| frase_de_listo(linea).then_some(Motivo::Frase)),
            Senal::Texto(texto) => linea
                .to_lowercase()
                .contains(texto)
                .then_some(Motivo::Frase),
            Senal::Puerto(_) | Senal::Http(_) => None,
        }
    }
}

/// Frases con las que los servidores, bases de datos y herramientas en modo
/// «watch» avisan de que ya atienden.
const FRASES: &[&str] = &[
    "ready in",
    "ready on",
    "ready to accept connections",
    "ready for connections",
    "waiting for connections",
    "listening on",
    "listening at",
    "server listening",
    "server is listening",
    "server running",
    "server is running",
    "server started",
    "started server",
    "running on http",
    "application startup complete",
    "compiled successfully",
    "watching for file changes",
    "press ctrl+c to quit",
    "press ctrl-c to quit",
    "press ctrl+c to stop",
    "press ctrl-c to stop",
    "metro waiting on",
    // Tailwind y esbuild en modo «watch»: «Done in 120ms.»
    "done in ",
];

/// En qué punto de una compilación está el proceso, según una línea.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fase {
    Compilando,
    Compilado,
}

/// Lo que dicen las herramientas al empezar a compilar…
const COMPILANDO: &[&str] = &[
    "generating browser application bundles",
    "building...",
    "building…",
    "compiling...",
    "compiling…",
    "wait  - compiling",
    "webpack: compiling",
    "webpack compiling",
    "bundling",
    "rebuilding",
    "starting compilation",
];

/// …y al terminar, bien o mal.
const COMPILADO: &[&str] = &[
    "bundle generation complete",
    "compiled successfully",
    "compiled with warnings",
    "compiled client and server",
    "failed to compile",
    "compilation complete",
    "build at:",
    "built in",
    "webpack compiled",
    "finished `",
    "found 0 errors",
    "done in ",
];

/// Si la línea dice que empieza o termina una compilación. Los servidores
/// como el de Angular (webpack) abren su puerto antes de compilar: mientras
/// compilan, escuchar en el puerto no quiere decir que estén listos.
pub fn fase(linea: &str) -> Option<Fase> {
    let l = linea.to_lowercase();
    if COMPILADO.iter().any(|f| l.contains(f)) {
        Some(Fase::Compilado)
    } else if COMPILANDO.iter().any(|f| l.contains(f))
        // `Compiling serde v1.0` de cargo también cuenta.
        || l.trim_start().starts_with("compiling ")
    {
        Some(Fase::Compilando)
    } else {
        None
    }
}

/// ¿La línea tiene una de las frases de [`FRASES`] o, como Spring Boot,
/// «Started App in 2.3 seconds»?
pub fn frase_de_listo(linea: &str) -> bool {
    let l = linea.to_lowercase();
    FRASES.iter().any(|f| l.contains(f))
        || (l.contains("started ") && l.contains(" in ") && l.contains(" seconds"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_la_senal_de_los_ajustes() {
        assert_eq!(Senal::leer(""), Senal::Auto);
        assert_eq!(Senal::leer(" Auto "), Senal::Auto);
        assert_eq!(Senal::leer("5432"), Senal::Puerto(5432));
        assert_eq!(Senal::leer(":3000"), Senal::Puerto(3000));
        assert_eq!(Senal::leer("0"), Senal::Texto("0".into()));
        assert_eq!(
            Senal::leer("Compiled OK"),
            Senal::Texto("compiled ok".into())
        );
        // La ruta conserva sus mayúsculas.
        assert_eq!(
            Senal::leer(" HTTP://localhost:3000/Health "),
            Senal::Http("http://localhost:3000/Health".into())
        );
    }

    #[test]
    fn reconoce_servidores_listos() {
        for linea in [
            "  VITE v5.4.1  ready in 312 ms",
            " ✓ Ready in 2.1s",
            "INFO:     Application startup complete.",
            "* Listening on http://127.0.0.1:3000",
            "2024-01-01 LOG:  database system is ready to accept connections",
            "[Server] mysqld: ready for connections.",
            " * Running on http://127.0.0.1:5000",
            "webpack compiled successfully in 812 ms",
            "Started DemoApplication in 3.456 seconds (process running for 3.9)",
            "[12:00:00 AM] Found 0 errors. Watching for file changes.",
            "Done in 120ms.",
        ] {
            assert!(Senal::Auto.en_linea(linea).is_some(), "{linea}");
        }
        for linea in [
            "Compiling serde v1.0.200",
            "> vite",
            "error: could not compile `app`",
            "GET /api 200 12ms",
        ] {
            assert_eq!(Senal::Auto.en_linea(linea), None, "{linea}");
        }
    }

    #[test]
    fn sigue_las_compilaciones() {
        // El log de `ng serve` con webpack: abre el puerto en plena compilación.
        let angular = [
            (
                "- Generating browser application bundles (phase: setup)...",
                Some(Fase::Compilando),
            ),
            (
                "✔ Browser application bundle generation complete.",
                Some(Fase::Compilado),
            ),
            (
                "Build at: 2026-12-17T21:57:14.396Z - Hash: 03bff1c - Time: 15094ms",
                Some(Fase::Compilado),
            ),
            ("main.js | main | 5.16 MB | 1.32 MB", None),
            ("   Compiling serde v1.0.200", Some(Fase::Compilando)),
            (
                "    Finished `dev` profile [unoptimized] target(s) in 4.2s",
                Some(Fase::Compilado),
            ),
            ("Failed to compile.", Some(Fase::Compilado)),
        ];
        for (linea, esperado) in angular {
            assert_eq!(fase(linea), esperado, "{linea}");
        }
    }

    #[test]
    fn la_url_cuenta_como_listo() {
        assert_eq!(
            Senal::Auto.en_linea("  ➜  Local:   http://localhost:5173/"),
            Some(Motivo::Url("http://localhost:5173/".into()))
        );
    }

    #[test]
    fn senal_propia_por_texto_o_puerto() {
        let propia = Senal::leer("Bot conectado");
        assert_eq!(
            propia.en_linea("[INFO] BOT CONECTADO como @x"),
            Some(Motivo::Frase)
        );
        // Con una señal propia, las frases conocidas ya no cuentan.
        assert_eq!(propia.en_linea("Listening on :8080"), None);
        assert_eq!(Senal::Puerto(5432).en_linea("ready in 3 ms"), None);
    }
}
