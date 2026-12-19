use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CambioDePuerto {
    pub linea: String,
    pub como: Option<String>,
}

const OPCIONES: &[(&[&str], &str)] = &[
    (&["vite"], "--port {}"),
    (&["vite", "dev"], "--port {}"),
    (&["vite", "serve"], "--port {}"),
    (&["ng", "serve"], "--port {}"),
    (&["ng", "dev"], "--port {}"),
    (&["astro", "dev"], "--port {}"),
    (&["react-router", "dev"], "--port {}"),
    (&["remix", "vite:dev"], "--port {}"),
    (&["expo", "start"], "--port {}"),
    (&["storybook", "dev"], "--port {}"),
    (&["uvicorn"], "--port {}"),
    (&["fastapi", "dev"], "--port {}"),
    (&["fastapi", "run"], "--port {}"),
    (&["flask", "run"], "--port {}"),
    (&["streamlit", "run"], "--server.port {}"),
    (&["artisan", "serve"], "--port={}"),
    (&["hugo", "server"], "--port {}"),
    (&["jekyll", "serve"], "--port {}"),
    (&["trunk", "serve"], "--port {}"),
    (&["runserver"], "{}"),
    (&["http.server"], "{}"),
];

const POR_DEFECTO: &[(&[&str], u16)] = &[
    (&["runserver"], 8000),
    (&["http.server"], 8000),
    (&["uvicorn"], 8000),
    (&["fastapi", "dev"], 8000),
    (&["fastapi", "run"], 8000),
    (&["flask", "run"], 5000),
    (&["artisan", "serve"], 8000),
    (&["streamlit", "run"], 8501),
    (&["hugo", "server"], 1313),
    (&["jekyll", "serve"], 4000),
    (&["ng", "serve"], 4200),
    (&["astro", "dev"], 4321),
];

const VARIOS: &[&str] = &[
    "&&",
    "||",
    ";",
    "|",
    "&",
    "concurrently",
    "run-p",
    "run-s",
    "npm-run-all",
    "turbo",
    "nx",
];

pub fn cambiar(linea: &str, guion: Option<&str>, ocupado: u16, nuevo: u16) -> CambioDePuerto {
    let solo_entorno = CambioDePuerto {
        linea: linea.to_string(),
        como: None,
    };
    if let Some(cambiada) = reemplazar_puerto(linea, ocupado, nuevo) {
        return CambioDePuerto {
            linea: cambiada,
            como: Some(format!("{ocupado} → {nuevo}")),
        };
    }
    let texto = guion.unwrap_or(linea);
    let palabras: Vec<&str> = texto.split_whitespace().collect();
    if guion.is_some_and(|g| reemplazar_puerto(g, ocupado, nuevo).is_some())
        || palabras.iter().any(|p| VARIOS.contains(p))
    {
        return solo_entorno;
    }
    let Some(opcion) = opcion(&palabras) else {
        return solo_entorno;
    };
    if !opcion.starts_with('-') && guion.is_some() {
        return solo_entorno;
    }
    let opcion = opcion.replace("{}", &nuevo.to_string());
    let linea = match guion {
        Some(_) if linea.split_whitespace().next() == Some("npm") => {
            format!("{linea} -- {opcion}")
        }
        _ => format!("{linea} {opcion}"),
    };
    CambioDePuerto {
        linea,
        como: Some(opcion),
    }
}

pub fn de_la_linea(linea: &str, guion: Option<&str>) -> Option<u16> {
    let texto = guion.unwrap_or(linea);
    for parte in [linea, texto] {
        let mut numeros: Vec<u16> = parte
            .split([' ', ':', '=', '\'', '"'])
            .filter_map(|p| p.parse::<u16>().ok())
            .filter(|n| *n >= 1024)
            .collect();
        numeros.dedup();
        if let [n] = numeros.as_slice() {
            return Some(*n);
        }
    }
    let palabras: Vec<&str> = texto.split_whitespace().collect();
    if palabras.iter().any(|p| VARIOS.contains(p)) {
        return None;
    }
    let nombres = nombres(&palabras);
    POR_DEFECTO
        .iter()
        .find(|(patron, _)| nombres.windows(patron.len()).any(|w| w == *patron))
        .map(|(_, puerto)| *puerto)
}

fn nombres<'a>(palabras: &[&'a str]) -> Vec<&'a str> {
    palabras
        .iter()
        .map(|p| p.rsplit(['/', '\\']).next().unwrap_or(p))
        .collect()
}

fn opcion(palabras: &[&str]) -> Option<&'static str> {
    let nombres = nombres(palabras);
    let mut mejor: Option<(usize, &str)> = None;
    for (inicio, _) in nombres.iter().enumerate() {
        for (patron, opcion) in OPCIONES {
            let encaja = nombres[inicio..].starts_with(patron);
            if encaja && mejor.is_none_or(|(largo, _)| patron.len() > largo) {
                mejor = Some((patron.len(), opcion));
            }
        }
    }
    let (_, opcion) = mejor?;
    let es_vite_sin_servidor = nombres
        .windows(2)
        .any(|w| w[0] == "vite" && matches!(w[1], "build" | "preview" | "optimize"));
    (!es_vite_sin_servidor).then_some(opcion)
}

fn reemplazar_puerto(linea: &str, ocupado: u16, nuevo: u16) -> Option<String> {
    let buscado = ocupado.to_string();
    let antes_valido = |c: char| matches!(c, ' ' | ':' | '=' | '\'' | '"');
    let despues_valido = |c: char| matches!(c, ' ' | '/' | '\'' | '"' | ';' | '&' | '|');
    let mut salida = String::with_capacity(linea.len());
    let mut resto = linea;
    let mut cambio = false;
    while let Some(i) = resto.find(&buscado) {
        let (antes, desde) = resto.split_at(i);
        let despues = &desde[buscado.len()..];
        let borde_antes = salida
            .chars()
            .last()
            .into_iter()
            .chain(antes.chars().last())
            .last()
            .is_none_or(antes_valido);
        let borde_despues = despues.chars().next().is_none_or(despues_valido);
        salida.push_str(antes);
        if borde_antes && borde_despues {
            salida.push_str(&nuevo.to_string());
            cambio = true;
        } else {
            salida.push_str(&buscado);
        }
        resto = despues;
    }
    salida.push_str(resto);
    cambio.then_some(salida)
}

pub fn guion(dir: &Path, linea: &str) -> Option<String> {
    let palabras: Vec<&str> = linea.split_whitespace().collect();
    let script = match palabras.as_slice() {
        [gestor, "run", script, ..] if ["npm", "pnpm", "yarn", "bun"].contains(gestor) => script,
        _ => return None,
    };
    let script = script.trim_matches(['\'', '"']);
    let texto = std::fs::read_to_string(dir.join("package.json")).ok()?;
    let pkg: serde_json::Value = serde_json::from_str(texto.trim_start_matches('\u{feff}')).ok()?;
    pkg.get("scripts")?
        .get(script)?
        .as_str()
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cambio(linea: &str, guion: Option<&str>) -> (String, Option<String>) {
        let c = cambiar(linea, guion, 3000, 3001);
        (c.linea, c.como)
    }

    #[test]
    fn cambia_el_puerto_escrito_en_la_linea() {
        let c = cambiar("python3 -m http.server 8765", None, 8765, 8766);
        assert_eq!(c.linea, "python3 -m http.server 8766");
        assert_eq!(c.como.as_deref(), Some("8765 → 8766"));
        let c = cambiar("uv run manage.py runserver 0.0.0.0:8000", None, 8000, 8001);
        assert_eq!(c.linea, "uv run manage.py runserver 0.0.0.0:8001");
        assert_eq!(
            cambio("uvicorn main:app --port=3000 --reload", None).0,
            "uvicorn main:app --port=3001 --reload"
        );
        assert_eq!(cambio("serve --port 30000", None).0, "serve --port 30000");
    }

    #[test]
    fn anade_la_opcion_a_las_herramientas_que_no_leen_port() {
        assert_eq!(
            cambio("uv run uvicorn main:app --reload", None),
            (
                "uv run uvicorn main:app --reload --port 3001".into(),
                Some("--port 3001".into())
            )
        );
        assert_eq!(
            cambio("python manage.py runserver", None).0,
            "python manage.py runserver 3001"
        );
        assert_eq!(
            cambio("php artisan serve", None).0,
            "php artisan serve --port=3001"
        );
        assert_eq!(
            cambio("uv run streamlit run app.py", None).0,
            "uv run streamlit run app.py --server.port 3001"
        );
    }

    #[test]
    fn a_traves_de_un_script_de_package_json() {
        assert_eq!(
            cambio("npm run dev", Some("vite")).0,
            "npm run dev -- --port 3001"
        );
        assert_eq!(
            cambio("pnpm run start", Some("ng serve")).0,
            "pnpm run start --port 3001"
        );
        assert_eq!(
            cambio("bun run dev", Some("./node_modules/.bin/vite --host")).0,
            "bun run dev --port 3001"
        );
    }

    #[test]
    fn deja_solo_port_cuando_no_sabe_como() {
        assert_eq!(
            cambio("pnpm run dev", Some("next dev")),
            ("pnpm run dev".into(), None)
        );
        assert_eq!(
            cambio("node server.js", None),
            ("node server.js".into(), None)
        );
        assert_eq!(
            cambio("npm run dev", Some("concurrently \"vite\" \"tsc -w\"")).1,
            None
        );
        assert_eq!(cambio("npm run dev", Some("vite && tsc")).1, None);
        assert_eq!(cambio("npm run dev", Some("vite --port 3000")).1, None);
        assert_eq!(cambio("npm run x", Some("vite build --watch")).1, None);
    }

    #[test]
    fn sabe_en_que_puerto_va_a_escuchar() {
        assert_eq!(de_la_linea("python3 -m http.server 8765", None), Some(8765));
        assert_eq!(de_la_linea("uv run manage.py runserver", None), Some(8000));
        assert_eq!(
            de_la_linea("uv run manage.py runserver 0.0.0.0:8001", None),
            Some(8001)
        );
        assert_eq!(de_la_linea("pnpm run dev", Some("astro dev")), Some(4321));
        assert_eq!(
            de_la_linea("pnpm run dev", Some("next dev -p 3005")),
            Some(3005)
        );
        assert_eq!(de_la_linea("node server.js", None), None);
        assert_eq!(de_la_linea("serve --port 3000 --api 4000", None), None);
    }

    #[test]
    fn lee_el_script_que_lanza_la_linea() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"scripts":{"dev":"vite --host","start:dev":"nest start --watch"}}"#,
        )
        .unwrap();
        assert_eq!(
            guion(dir.path(), "pnpm run dev").as_deref(),
            Some("vite --host")
        );
        assert_eq!(
            guion(dir.path(), "npm run 'start:dev'").as_deref(),
            Some("nest start --watch")
        );
        assert_eq!(guion(dir.path(), "pnpm run otro"), None);
        assert_eq!(guion(dir.path(), "cargo run"), None);
    }
}
