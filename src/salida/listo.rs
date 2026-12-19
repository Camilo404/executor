use super::diagnostico;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Senal {
    Auto,
    Puerto(u16),
    Texto(String),
    Http(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Motivo {
    Url(String),
    Frase,
    Puerto(u16),
    Http(String, u16),
}

impl Senal {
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

    pub fn en_linea(&self, linea: &str, minusculas: &str) -> Option<Motivo> {
        match self {
            Senal::Auto => diagnostico::extraer_url(linea)
                .map(Motivo::Url)
                .or_else(|| frase_de_listo(minusculas).then_some(Motivo::Frase)),
            Senal::Texto(texto) => minusculas.contains(texto.as_str()).then_some(Motivo::Frase),
            Senal::Puerto(_) | Senal::Http(_) => None,
        }
    }
}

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
    "done in ",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fase {
    Compilando,
    Compilado,
}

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

pub fn fase(l: &str) -> Option<Fase> {
    if COMPILADO.iter().any(|f| l.contains(f)) {
        Some(Fase::Compilado)
    } else if COMPILANDO.iter().any(|f| l.contains(f)) || l.trim_start().starts_with("compiling ") {
        Some(Fase::Compilando)
    } else {
        None
    }
}

fn frase_de_listo(l: &str) -> bool {
    FRASES.iter().any(|f| l.contains(f))
        || (l.contains("started ") && l.contains(" in ") && l.contains(" seconds"))
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Senal {
        fn en(&self, linea: &str) -> Option<Motivo> {
            self.en_linea(linea, &linea.to_lowercase())
        }
    }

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
            assert!(Senal::Auto.en(linea).is_some(), "{linea}");
        }
        for linea in [
            "Compiling serde v1.0.200",
            "> vite",
            "error: could not compile `app`",
            "GET /api 200 12ms",
        ] {
            assert_eq!(Senal::Auto.en(linea), None, "{linea}");
        }
    }

    #[test]
    fn sigue_las_compilaciones() {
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
            assert_eq!(fase(&linea.to_lowercase()), esperado, "{linea}");
        }
    }

    #[test]
    fn la_url_cuenta_como_listo() {
        assert_eq!(
            Senal::Auto.en("  ➜  Local:   http://localhost:5173/"),
            Some(Motivo::Url("http://localhost:5173/".into()))
        );
    }

    #[test]
    fn senal_propia_por_texto_o_puerto() {
        let propia = Senal::leer("Bot conectado");
        assert_eq!(
            propia.en("[INFO] BOT CONECTADO como @x"),
            Some(Motivo::Frase)
        );
        assert_eq!(propia.en("Listening on :8080"), None);
        assert_eq!(Senal::Puerto(5432).en("ready in 3 ms"), None);
    }
}
