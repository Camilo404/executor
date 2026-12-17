//! Los archivos `.env` de la carpeta de un proyecto: cuáles hay y qué
//! variables traen. Se aplican solo los que se eligen en los ajustes.

use std::{fs, path::Path};

use super::entorno::clave_valida;

/// Sufijos de archivos que son plantillas o secretos cifrados, no variables.
const NO_SON_ENTORNO: &[&str] = &[
    "example", "sample", "template", "dist", "schema", "vault", "keys", "swp", "bak",
];

/// ¿`nombre` es un archivo de variables: `.env`, `.env.local`, `.env.development`…?
pub fn es_archivo_entorno(nombre: &str) -> bool {
    let Some(resto) = nombre.strip_prefix(".env") else {
        return false;
    };
    if resto.is_empty() {
        return true;
    }
    // `.envrc` (direnv) es un script, no una lista de variables.
    let Some(sufijo) = resto.strip_prefix('.') else {
        return false;
    };
    !sufijo.is_empty()
        && !sufijo.contains(['/', '\\'])
        && !sufijo.split('.').any(|s| NO_SON_ENTORNO.contains(&s))
}

/// Los archivos de variables de `dir`, en el orden en que se aplican.
pub fn archivos_en(dir: &Path) -> Vec<String> {
    let Ok(entradas) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut nombres: Vec<String> = entradas
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| es_archivo_entorno(n))
        .collect();
    ordenar(&mut nombres);
    nombres
}

/// Ordena como Vite y Next: `.env` < `.env.local` < `.env.<modo>` <
/// `.env.<modo>.local`. Los de después pisan a los de antes.
pub fn ordenar(nombres: &mut [String]) {
    nombres.sort_by_cached_key(|n| {
        let partes: Vec<&str> = n.split('.').skip(2).collect();
        let local = partes.last() == Some(&"local");
        let modo = partes[..partes.len() - usize::from(local)].join(".");
        (!modo.is_empty(), modo, local)
    });
}

/// Lee las variables de los archivos `nombres` de `dir`, en su orden. Devuelve
/// también los que no se pudieron leer, con el motivo.
pub fn cargar(dir: &Path, nombres: &[String]) -> (Vec<(String, String)>, Vec<String>) {
    let mut ordenados: Vec<String> = nombres
        .iter()
        .filter(|n| es_archivo_entorno(n))
        .cloned()
        .collect();
    ordenar(&mut ordenados);
    let mut variables = Vec::new();
    let mut fallos = Vec::new();
    for nombre in ordenados {
        match fs::read_to_string(dir.join(&nombre)) {
            Ok(texto) => {
                for (clave, valor) in leer(&texto) {
                    poner(&mut variables, clave, valor);
                }
            }
            Err(e) => fallos.push(format!("{nombre}: {e}")),
        }
    }
    (variables, fallos)
}

/// Agrega la variable o, si ya estaba, cambia su valor (sin moverla).
pub fn poner(variables: &mut Vec<(String, String)>, clave: String, valor: String) {
    match variables.iter_mut().find(|(k, _)| *k == clave) {
        Some(v) => v.1 = valor,
        None => variables.push((clave, valor)),
    }
}

/// Lee un archivo `.env`: `CLAVE=valor` por línea, con `export` delante o no,
/// comentarios con `#`, y valores entre comillas que pueden ocupar varias
/// líneas. Entre comillas dobles, `\n` es un salto de línea. No expande `${VAR}`.
pub fn leer(texto: &str) -> Vec<(String, String)> {
    let texto = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let mut variables = Vec::new();
    let mut lineas = texto.lines();
    while let Some(linea) = lineas.next() {
        let linea = linea.trim_start();
        if linea.is_empty() || linea.starts_with('#') {
            continue;
        }
        let linea = linea
            .strip_prefix("export ")
            .map(str::trim_start)
            .unwrap_or(linea);
        let Some((clave, valor)) = linea.split_once('=') else {
            continue;
        };
        let clave = clave.trim();
        if !clave_valida(clave) {
            continue;
        }
        let valor = valor.trim_start();
        let valor = match valor.chars().next() {
            Some(c @ ('"' | '\'' | '`')) => entre_comillas(&valor[1..], c, &mut lineas),
            _ => sin_comentario(valor).trim_end().to_string(),
        };
        poner(&mut variables, clave.to_string(), valor);
    }
    variables
}

/// Un valor sin comillas termina donde empieza un comentario (` #`).
fn sin_comentario(valor: &str) -> &str {
    valor
        .char_indices()
        .find(|&(i, c)| c == '#' && valor[..i].ends_with([' ', '\t']))
        .map_or(valor, |(i, _)| &valor[..i])
}

/// El valor que empieza tras la comilla `comilla`, hasta la que lo cierra,
/// aunque esté en otra línea. Si no se cierra, hasta el final del archivo.
fn entre_comillas<'a>(
    inicio: &'a str,
    comilla: char,
    lineas: &mut impl Iterator<Item = &'a str>,
) -> String {
    let mut crudo = String::new();
    let mut resto = inicio;
    loop {
        if let Some(fin) = cierre(resto, comilla) {
            crudo.push_str(&resto[..fin]);
            break;
        }
        crudo.push_str(resto);
        match lineas.next() {
            Some(siguiente) => {
                crudo.push('\n');
                resto = siguiente;
            }
            None => break,
        }
    }
    if comilla == '"' {
        desescapar(&crudo)
    } else {
        crudo
    }
}

/// Posición de la comilla que cierra; entre dobles, sin contar las escapadas.
fn cierre(texto: &str, comilla: char) -> Option<usize> {
    let mut escapada = false;
    for (i, c) in texto.char_indices() {
        if escapada {
            escapada = false;
        } else if c == '\\' && comilla == '"' {
            escapada = true;
        } else if c == comilla {
            return Some(i);
        }
    }
    None
}

/// `\n`, `\r`, `\t`, `\"` y `\\`; cualquier otra barra se queda como está.
fn desescapar(texto: &str) -> String {
    let mut limpio = String::with_capacity(texto.len());
    let mut chars = texto.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            limpio.push(c);
            continue;
        }
        match chars.peek() {
            Some('n') => limpio.push('\n'),
            Some('r') => limpio.push('\r'),
            Some('t') => limpio.push('\t'),
            Some(&c @ ('"' | '\\')) => limpio.push(c),
            _ => {
                limpio.push('\\');
                continue;
            }
        }
        chars.next();
    }
    limpio
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pares(v: &[(String, String)]) -> Vec<(&str, &str)> {
        v.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()
    }

    #[test]
    fn reconoce_los_archivos_de_variables() {
        for si in [".env", ".env.local", ".env.development", ".env.test.local"] {
            assert!(es_archivo_entorno(si), "{si}");
        }
        for no in [
            ".envrc",
            ".env.example",
            ".env.local.example",
            ".env.sample",
            ".env.vault",
            ".env.",
            "env",
            ".environment",
        ] {
            assert!(!es_archivo_entorno(no), "{no}");
        }
    }

    #[test]
    fn ordena_como_vite() {
        let mut nombres: Vec<String> = [
            ".env.production",
            ".env.development.local",
            ".env.local",
            ".env",
            ".env.development",
        ]
        .map(String::from)
        .into();
        ordenar(&mut nombres);
        assert_eq!(
            nombres,
            [
                ".env",
                ".env.local",
                ".env.development",
                ".env.development.local",
                ".env.production",
            ]
        );
    }

    #[test]
    fn lee_un_archivo_env() {
        let texto = "\u{feff}# comentario\n\
            PORT=3000\n\
            export DEBUG = true\n\
            URL=http://x/#ancla # y un comentario\n\
            VACIA=\n\
            SIMPLES='sin $expandir # ni comentario'\n\
            DOBLES=\"linea\\ncon \\\"comillas\\\" y \\\\d\"\n\
            VARIAS=\"primera\n\
            segunda\"\n\
            1MALA=x\n\
            suelta\n\
            PORT=4000\n";
        assert_eq!(
            pares(&leer(texto)),
            [
                ("PORT", "4000"),
                ("DEBUG", "true"),
                ("URL", "http://x/#ancla"),
                ("VACIA", ""),
                ("SIMPLES", "sin $expandir # ni comentario"),
                ("DOBLES", "linea\ncon \"comillas\" y \\d"),
                ("VARIAS", "primera\nsegunda"),
            ]
        );
    }

    #[test]
    fn comillas_sin_cerrar_llegan_al_final() {
        assert_eq!(pares(&leer("A=\"abierta\nB=2")), [("A", "abierta\nB=2")]);
    }

    #[test]
    fn carga_en_orden_y_avisa_de_los_que_faltan() {
        let dir = tempfile::TempDir::new().unwrap();
        fs::write(dir.path().join(".env"), "A=1\nB=1\n").unwrap();
        fs::write(dir.path().join(".env.local"), "B=2\nC=2\n").unwrap();
        fs::write(dir.path().join(".env.example"), "A=plantilla\n").unwrap();
        fs::write(dir.path().join(".envrc"), "use flake\n").unwrap();
        assert_eq!(archivos_en(dir.path()), [".env", ".env.local"]);

        let pedidos = [".env.local", ".env", ".env.produccion", "../.env"].map(String::from);
        let (variables, fallos) = cargar(dir.path(), &pedidos);
        assert_eq!(pares(&variables), [("A", "1"), ("B", "2"), ("C", "2")]);
        assert_eq!(fallos.len(), 1);
        assert!(fallos[0].starts_with(".env.produccion: "), "{fallos:?}");
    }
}
