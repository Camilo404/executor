use std::ops::Range;

use super::ansi::Estilo;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clase {
    Tenue,
    Etiqueta,
    Url,
    Ruta,
    Cadena,
    Numero,
    Metodo,
    Error,
    Aviso,
    Info,
    Exito,
    Ansi(Estilo),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Nivel {
    #[default]
    Normal,
    Error,
    Aviso,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Traza {
    #[default]
    No,
    Marco,
    Sangria,
}

pub fn traza(texto: &str) -> Traza {
    let t = texto.trim_start();
    let sangria = texto.len() - t.len();
    let empieza = |p: &str| t.starts_with(p);
    let numerado = |separador: char| {
        let cifras = t.bytes().take_while(u8::is_ascii_digit).count();
        cifras > 0 && t[cifras..].starts_with(separador)
    };
    if (sangria > 0
        && (empieza("at ")
            || empieza("File \"")
            || empieza("from ")
            || (empieza("... ") && t.ends_with(" more"))
            || (empieza("(") && t.contains(") "))
            || numerado(':')))
        || (empieza("#")
            && t[1..].bytes().next().is_some_and(|b| b.is_ascii_digit())
            && t.contains(' '))
    {
        Traza::Marco
    } else if sangria >= 2 && !empieza("-->") && !empieza("|") {
        Traza::Sangria
    } else {
        Traza::No
    }
}

#[derive(Debug, Default)]
pub struct Resaltado {
    pub nivel: Nivel,
    pub traza: Traza,
    pub tramos: Vec<(Range<usize>, Clase)>,
}

const PROGRESO: &[&str] = &[
    "Compiling",
    "Checking",
    "Finished",
    "Running",
    "Downloaded",
    "Downloading",
    "Building",
    "Built",
    "Fresh",
    "Updating",
    "Installing",
    "Installed",
    "Locking",
    "Adding",
    "Removing",
    "Starting",
    "Started",
    "Serving",
    "Watching",
    "Restarting",
];
const METODOS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
const UNIDADES: &[&str] = &[
    "ms", "s", "m", "h", "us", "µs", "ns", "b", "kb", "mb", "gb", "kib", "mib", "gib", "%", "x",
];

struct Marcas<'a> {
    texto: &'a str,
    ocupado: Vec<bool>,
    tramos: Vec<(Range<usize>, Clase)>,
}

impl<'a> Marcas<'a> {
    fn poner(&mut self, rango: Range<usize>, clase: Clase) -> bool {
        if rango.is_empty() || self.ocupado[rango.clone()].iter().any(|&o| o) {
            return false;
        }
        self.ocupado[rango.clone()].fill(true);
        self.tramos.push((rango, clase));
        true
    }

    fn libre(&self, i: usize) -> bool {
        !self.ocupado[i]
    }
}

pub fn analizar(texto: &str) -> Resaltado {
    let mut m = Marcas {
        texto,
        ocupado: vec![false; texto.len()],
        tramos: Vec::new(),
    };
    urls(&mut m);
    horas(&mut m);
    etiquetas(&mut m);
    cadenas(&mut m);
    palabras(&mut m);

    let mut tramos = m.tramos;
    tramos.sort_by_key(|(r, _)| r.start);
    let nivel = if tramos.iter().any(|(_, c)| *c == Clase::Error) {
        Nivel::Error
    } else if tramos.iter().any(|(_, c)| *c == Clase::Aviso) {
        Nivel::Aviso
    } else {
        Nivel::Normal
    };
    Resaltado {
        nivel,
        traza: traza(texto),
        tramos,
    }
}

pub fn con_colores(r: Resaltado, estilos: Vec<(Range<usize>, Estilo)>) -> Resaltado {
    if estilos.is_empty() {
        return r;
    }
    let solapa = |a: &Range<usize>, b: &Range<usize>| a.start < b.end && b.start < a.end;
    let (enlaces, otros): (Vec<_>, Vec<_>) = r
        .tramos
        .into_iter()
        .partition(|(_, c)| matches!(c, Clase::Url | Clase::Ruta));
    let mut tramos = enlaces.clone();
    for (rango, estilo) in &estilos {
        let mut desde = rango.start;
        for (enlace, _) in enlaces.iter().filter(|(e, _)| solapa(e, rango)) {
            if enlace.start > desde {
                tramos.push((desde..enlace.start, Clase::Ansi(*estilo)));
            }
            desde = desde.max(enlace.end);
        }
        if desde < rango.end {
            tramos.push((desde..rango.end, Clase::Ansi(*estilo)));
        }
    }
    tramos.extend(otros.into_iter().filter(|(t, _)| {
        !estilos.iter().any(|(e, _)| solapa(e, t)) && !enlaces.iter().any(|(e, _)| solapa(e, t))
    }));
    tramos.sort_by_key(|(r, _)| r.start);
    Resaltado {
        nivel: r.nivel,
        traza: r.traza,
        tramos,
    }
}

fn urls(m: &mut Marcas) {
    let texto = m.texto;
    if !texto.contains("://") {
        return;
    }
    let mut desde = 0;
    while let Some(pos) = buscar_url(&texto[desde..]) {
        let inicio = desde + pos;
        let largo = texto[inicio..]
            .find(|c: char| c.is_whitespace() || "\"'<>`)]".contains(c))
            .unwrap_or(texto.len() - inicio);
        let url = texto[inicio..inicio + largo].trim_end_matches(['.', ',', ';', ':']);
        m.poner(inicio..inicio + url.len(), Clase::Url);
        desde = inicio + largo.max(1);
    }
}

fn buscar_url(texto: &str) -> Option<usize> {
    ["http://", "https://", "ws://", "wss://"]
        .iter()
        .filter_map(|e| texto.find(e))
        .min()
}

fn horas(m: &mut Marcas) {
    let b = m.texto.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let antes_ok = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b":./".contains(&b[i - 1]));
        if !antes_ok || !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let fin = fecha(b, i)
            .map(|f| match b.get(f) {
                Some(b'T' | b' ') => hora(b, f + 1).unwrap_or(f),
                _ => f,
            })
            .or_else(|| hora(b, i));
        match fin {
            Some(mut fin) => {
                if b.get(fin) == Some(&b'Z') {
                    fin += 1;
                }
                if b.get(fin) == Some(&b' ')
                    && matches!(b.get(fin + 1), Some(b'A' | b'P' | b'a' | b'p'))
                    && matches!(b.get(fin + 2), Some(b'M' | b'm'))
                {
                    fin += 3;
                }
                m.poner(i..fin, Clase::Tenue);
                i = fin;
            }
            None => {
                while i < b.len() && b[i].is_ascii_alphanumeric() {
                    i += 1;
                }
            }
        }
    }
}

fn digitos(b: &[u8], i: usize, min: usize, max: usize) -> Option<usize> {
    let n = b[i.min(b.len())..]
        .iter()
        .take(max)
        .take_while(|c| c.is_ascii_digit())
        .count();
    (n >= min).then_some(i + n)
}

fn fecha(b: &[u8], i: usize) -> Option<usize> {
    let j = digitos(b, i, 4, 4)?;
    (b.get(j) == Some(&b'-')).then_some(())?;
    let j = digitos(b, j + 1, 2, 2)?;
    (b.get(j) == Some(&b'-')).then_some(())?;
    digitos(b, j + 1, 2, 2)
}

fn hora(b: &[u8], i: usize) -> Option<usize> {
    let j = digitos(b, i, 1, 2)?;
    (b.get(j) == Some(&b':')).then_some(())?;
    let mut j = digitos(b, j + 1, 2, 2)?;
    if b.get(j) == Some(&b':')
        && let Some(k) = digitos(b, j + 1, 2, 2)
    {
        j = k;
        if matches!(b.get(j), Some(b'.' | b','))
            && let Some(k) = digitos(b, j + 1, 1, 9)
        {
            j = k;
        }
    }
    match b.get(j) {
        Some(b'Z') => Some(j),
        Some(c) if c.is_ascii_alphanumeric() => None,
        _ => Some(j),
    }
}

fn etiquetas(m: &mut Marcas) {
    let texto = m.texto;
    let mut desde = 0;
    while let Some(pos) = texto[desde..].find('[') {
        let inicio = desde + pos;
        desde = inicio + 1;
        let Some(largo) = texto[inicio + 1..].find(']') else {
            break;
        };
        let dentro = &texto[inicio + 1..inicio + 1 + largo];
        if dentro.is_empty() || dentro.chars().count() > 30 || dentro.contains('[') {
            continue;
        }
        let clase = clase_de_palabra(dentro).unwrap_or(Clase::Etiqueta);
        m.poner(inicio..inicio + largo + 2, clase);
        desde = inicio + largo + 2;
    }
}

fn cadenas(m: &mut Marcas) {
    let texto = m.texto;
    let mut i = 0;
    while i < texto.len() {
        let c = texto[i..].chars().next().unwrap();
        let abre = matches!(c, '"' | '\'' | '`')
            && texto[..i]
                .chars()
                .next_back()
                .is_none_or(|p| p.is_whitespace() || "([{=:,".contains(p));
        if abre && m.libre(i) {
            let resto = &texto[i + 1..];
            if let Some(largo) = resto.find(c)
                && (1..=160).contains(&largo)
                && resto[largo + 1..]
                    .chars()
                    .next()
                    .is_none_or(|s| !s.is_alphanumeric())
            {
                m.poner(i..i + largo + 2, Clase::Cadena);
                i += largo + 2;
                continue;
            }
        }
        i += c.len_utf8();
    }
}

fn palabras(m: &mut Marcas) {
    let texto = m.texto;
    let hay_metodo = texto.split_whitespace().any(|p| METODOS.contains(&p));
    let mut anterior = "";
    let mut primera = true;
    for (inicio, crudo) in fichas(texto) {
        let sin_izq = crudo.trim_start_matches(['(', '"', '\'', '<', '{']);
        let palabra = sin_izq.trim_end_matches([',', '.', ';', ':', ')', '"', '\'', '>', '}', '!']);
        let inicio = inicio + (crudo.len() - sin_izq.len());
        let palabra = match palabra.find('[') {
            Some(pos) if pos > 0 => &palabra[..pos],
            _ => palabra,
        };
        let rango = inicio..inicio + palabra.len();
        if palabra.is_empty() {
            continue;
        }
        let prefijo = !m.libre(inicio) || palabra.starts_with('[');
        let es_primera = primera && !prefijo;
        primera &= prefijo;
        let negada = matches!(anterior, "0" | "no" | "No" | "without" | "sin");
        anterior = palabra;

        let clase = if es_primera && PROGRESO.contains(&palabra) {
            Some(Clase::Exito)
        } else if hay_metodo && METODOS.contains(&palabra) {
            Some(Clase::Metodo)
        } else if hay_metodo && let Some(c) = codigo_http(palabra) {
            Some(c)
        } else if let Some(c) = clase_de_palabra(palabra) {
            (!negada || !matches!(c, Clase::Error | Clase::Aviso)).then_some(c)
        } else if es_ruta(palabra) {
            Some(Clase::Ruta)
        } else if es_numero(palabra) {
            Some(Clase::Numero)
        } else {
            None
        };
        if let Some(clase) = clase {
            m.poner(rango, clase);
        }
    }
}

fn fichas(texto: &str) -> impl Iterator<Item = (usize, &str)> {
    let inicio = texto.as_ptr() as usize;
    texto
        .split(char::is_whitespace)
        .filter(|f| !f.is_empty())
        .map(move |f| (f.as_ptr() as usize - inicio, f))
}

const MAX_CLAVE: usize = 12;

fn clase_de_palabra(palabra: &str) -> Option<Clase> {
    let p = palabra.trim_end_matches(':');
    let p = p.split_once('[').map_or(p, |(a, _)| a);
    if p.is_empty() || p.len() > MAX_CLAVE {
        return None;
    }
    let mut buf = [0u8; MAX_CLAVE];
    let buf = &mut buf[..p.len()];
    buf.copy_from_slice(p.as_bytes());
    buf.make_ascii_lowercase();
    let p = std::str::from_utf8(buf).ok()?;
    match p {
        "error" | "errors" | "err" | "fatal" | "panic" | "panicked" | "failed" | "failure"
        | "fail" | "exception" | "uncaught" | "critical" | "crit" | "✗" | "✘" | "⨯" => {
            Some(Clase::Error)
        }
        "warn" | "warning" | "warnings" | "deprecated" | "⚠" => Some(Clase::Aviso),
        "info" | "notice" | "➜" | "→" | "▶" | "›" => Some(Clase::Info),
        "debug" | "trace" | "verbose" | "dbg" => Some(Clase::Tenue),
        "ok" | "success" | "successful" | "successfully" | "ready" | "done" | "passed"
        | "compiled" | "listening" | "started" | "✓" | "✔" | "√" => Some(Clase::Exito),
        _ => None,
    }
}

fn codigo_http(palabra: &str) -> Option<Clase> {
    let n: u16 = palabra.parse().ok().filter(|_| palabra.len() == 3)?;
    match n {
        100..=299 => Some(Clase::Exito),
        300..=399 => Some(Clase::Info),
        400..=499 => Some(Clase::Aviso),
        500..=599 => Some(Clase::Error),
        _ => None,
    }
}

fn es_ruta(p: &str) -> bool {
    if p.len() < 2 || !p.contains(['/', '\\']) || p.contains("://") {
        return false;
    }
    let unidad = {
        let b = p.as_bytes();
        b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
    };
    let sin_unidad = if unidad { &p[2..] } else { p };
    let raiz = unidad
        || ["/", "./", "../", "~/", ".\\", "..\\"]
            .iter()
            .any(|r| p.starts_with(r));
    let con_barra = p.contains('/') || p.contains('\\');
    let base = sin_unidad.split(':').next().unwrap_or(sin_unidad);
    let archivo = base.rsplit(['/', '\\']).next().unwrap_or(base);
    let extension = archivo.rsplit_once('.').is_some_and(|(n, e)| {
        !n.is_empty()
            && (1..=5).contains(&e.len())
            && e.chars().all(char::is_alphanumeric)
            && !e.chars().all(|c| c.is_ascii_digit())
    });
    (raiz && p.len() > 2)
        || (con_barra && extension)
        || (con_barra && p.chars().filter(|&c| c == '/').count() >= 2 && !p.contains(' '))
}

fn es_numero(p: &str) -> bool {
    let p = p.strip_prefix(['+', '-']).unwrap_or(p);
    let p = p
        .strip_prefix(['v', 'V'])
        .filter(|r| r.starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or(p);
    let digitos = p
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '_'))
        .unwrap_or(p.len());
    if digitos == 0 || !p.starts_with(|c: char| c.is_ascii_digit()) {
        return false;
    }
    let unidad = &p[digitos..];
    unidad.is_empty() || UNIDADES.iter().any(|u| u.eq_ignore_ascii_case(unidad))
}

#[cfg(test)]
mod tests {

    #[test]
    fn reconoce_las_trazas() {
        use Traza::*;
        for (linea, esperado) in [
            ("    at Object.<anonymous> (/app/x.js:1:7)", Marco),
            (
                "\tat com.x.Y.z(Y.java:12)".replace('\t', "    ").as_str(),
                Marco,
            ),
            ("   at Foo.Bar() in /x.cs:line 12", Marco),
            ("  File \"/app/x.py\", line 3, in <module>", Marco),
            ("    from /x.rb:12:in `block'", Marco),
            ("#0 /var/www/x.php(12): foo()", Marco),
            ("    (elixir 1.15) lib/x.ex:12: Foo.bar/1", Marco),
            ("   12: std::rt::lang_start", Marco),
            ("        ... 12 more", Marco),
            ("    foo()", Sangria),
            ("  --> src/main.rs:4:18", No),
            ("   |", No),
            ("Error: boom", No),
            ("#todo hacer algo", No),
        ] {
            assert_eq!(traza(linea), esperado, "{linea}");
        }
    }

    #[test]
    fn los_colores_del_programa_mandan_salvo_en_los_enlaces() {
        let texto = "GET /x 200 en http://localhost:3000";
        let r = analizar(texto);
        assert!(r.tramos.iter().any(|(_, c)| *c == Clase::Metodo));
        let verde = Estilo {
            color: Some(0x4ade80),
            ..Default::default()
        };
        let r = con_colores(r, vec![(7..texto.len(), verde)]);
        let clases: Vec<_> = r
            .tramos
            .iter()
            .map(|(rango, c)| (rango.clone(), *c))
            .collect();
        assert_eq!(
            clases,
            [
                (0..3, Clase::Metodo),
                (7..14, Clase::Ansi(verde)),
                (14..35, Clase::Url),
            ]
        );
        assert_eq!(r.nivel, Nivel::Normal);
    }

    use super::*;

    fn clases(texto: &str) -> Vec<(&str, Clase)> {
        analizar(texto)
            .tramos
            .into_iter()
            .map(|(r, c)| (&texto[r], c))
            .collect()
    }

    #[test]
    fn linea_de_vite() {
        assert_eq!(
            clases("10:29:27 AM [vite] hmr update /src/App.tsx"),
            vec![
                ("10:29:27 AM", Clase::Tenue),
                ("[vite]", Clase::Etiqueta),
                ("/src/App.tsx", Clase::Ruta),
            ]
        );
    }

    #[test]
    fn url_con_puerto_no_es_hora() {
        assert_eq!(
            clases("  ➜  Local:   http://localhost:5173/"),
            vec![("➜", Clase::Info), ("http://localhost:5173/", Clase::Url)]
        );
    }

    #[test]
    fn niveles_de_linea() {
        assert_eq!(
            analizar("error[E0308]: mismatched types").nivel,
            Nivel::Error
        );
        assert_eq!(
            analizar("[vite] warning: unused import").nivel,
            Nivel::Aviso
        );
        assert_eq!(
            analizar("test result: ok. 5 passed; 0 failed").nivel,
            Nivel::Normal
        );
        assert_eq!(analizar("found 0 errors").nivel, Nivel::Normal);
        assert_eq!(
            analizar("   Compiling executor v0.1.0").nivel,
            Nivel::Normal
        );
    }

    #[test]
    fn progreso_de_cargo() {
        assert_eq!(
            clases("   Compiling executor v0.1.0 (/home/x/executor)"),
            vec![
                ("Compiling", Clase::Exito),
                ("v0.1.0", Clase::Numero),
                ("/home/x/executor", Clase::Ruta),
            ]
        );
    }

    #[test]
    fn progreso_tras_una_etiqueta() {
        assert_eq!(
            clases("[0] Compiling api v1.2.0")
                .into_iter()
                .find(|(t, _)| *t == "Compiling"),
            Some(("Compiling", Clase::Exito))
        );
    }

    #[test]
    fn peticiones_http() {
        assert_eq!(
            clases("GET /api/users 404 12ms"),
            vec![
                ("GET", Clase::Metodo),
                ("/api/users", Clase::Ruta),
                ("404", Clase::Aviso),
                ("12ms", Clase::Numero),
            ]
        );
    }

    #[test]
    fn cadenas_sin_confundir_apostrofos() {
        assert_eq!(
            clases("don't import 'useMemo' here"),
            vec![("'useMemo'", Clase::Cadena)]
        );
    }

    #[test]
    fn rutas_de_windows() {
        assert_eq!(
            clases(r"error TS2304 at C:\proyecto\src\app.ts:12:5"),
            vec![
                ("error", Clase::Error),
                (r"C:\proyecto\src\app.ts:12:5", Clase::Ruta)
            ]
        );
        assert_eq!(
            clases(r"en .\src\main.rs"),
            vec![(r".\src\main.rs", Clase::Ruta)]
        );
    }

    #[test]
    fn linea_y_columna_no_son_hora() {
        assert_eq!(
            clases("Error: connect ECONNREFUSED at ./src/db.ts:8:14"),
            vec![("Error", Clase::Error), ("./src/db.ts:8:14", Clase::Ruta)]
        );
    }

    #[test]
    fn fecha_iso() {
        assert_eq!(
            clases("2026-12-17T10:29:27.123Z INFO server started"),
            vec![
                ("2026-12-17T10:29:27.123Z", Clase::Tenue),
                ("INFO", Clase::Info),
                ("started", Clase::Exito),
            ]
        );
    }

    #[test]
    fn las_palabras_clave_caben_en_el_tope() {
        assert_eq!("successfully".len(), MAX_CLAVE);
        assert_eq!(clase_de_palabra("SUCCESSFULLY:"), Some(Clase::Exito));
        assert_eq!(clase_de_palabra("Error[E0308]"), Some(Clase::Error));
        assert_eq!(clase_de_palabra("⚠"), Some(Clase::Aviso));
        assert_eq!(clase_de_palabra("unsuccessfully"), None);
        assert!(es_numero("12MS") && es_numero("3.5Gib") && !es_numero("12px"));
    }

    #[test]
    fn texto_con_acentos_no_rompe() {
        let r = analizar("señal ñandú «café» 3 años → listo");
        assert!(
            r.tramos
                .iter()
                .all(|(r, _)| r.end <= "señal ñandú «café» 3 años → listo".len())
        );
    }
}
