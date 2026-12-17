//! Variables de entorno escritas a mano en los ajustes de un proyecto.

/// Lee `CLAVE=valor` separadas por espacios, con comillas simples o dobles para
/// valores con espacios. Devuelve las variables válidas y las piezas que no lo son.
pub fn leer_entorno(texto: &str) -> (Vec<(String, String)>, Vec<String>) {
    let mut variables = Vec::new();
    let mut invalidas = Vec::new();
    for pieza in partir_como_shell(texto) {
        match pieza.split_once('=') {
            Some((clave, valor)) if clave_valida(clave) => {
                variables.push((clave.to_string(), valor.to_string()))
            }
            _ => invalidas.push(pieza),
        }
    }
    (variables, invalidas)
}

pub(super) fn clave_valida(clave: &str) -> bool {
    let mut chars = clave.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// ¿La barra invertida escapa a `siguiente`? Entre comillas simples, nunca.
/// En Windows es el separador de las rutas (`RUTA=C:\tools`): solo escapa
/// comillas y espacios. En Linux, como en un shell: fuera de comillas, todo;
/// entre comillas dobles, solo `"`, `\`, `$` y `` ` ``.
fn escapa(comilla: Option<char>, siguiente: Option<char>) -> bool {
    let Some(s) = siguiente else {
        return false;
    };
    match comilla {
        Some('\'') => false,
        _ if cfg!(windows) => matches!(s, '"' | '\'') || s.is_whitespace(),
        Some(_) => matches!(s, '"' | '\\' | '$' | '`'),
        None => true,
    }
}

fn partir_como_shell(texto: &str) -> Vec<String> {
    let mut piezas = Vec::new();
    let mut actual = String::new();
    let mut hay_pieza = false;
    let mut comilla: Option<char> = None;
    let mut chars = texto.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && escapa(comilla, chars.peek().copied())
            && let Some(siguiente) = chars.next()
        {
            actual.push(siguiente);
            hay_pieza = true;
            continue;
        }
        match (comilla, c) {
            (Some(q), c) if c == q => comilla = None,
            (Some(_), c) => actual.push(c),
            (None, '"' | '\'') => {
                comilla = Some(c);
                hay_pieza = true;
            }
            (None, c) if c.is_whitespace() => {
                if hay_pieza {
                    piezas.push(std::mem::take(&mut actual));
                    hay_pieza = false;
                }
            }
            (None, c) => {
                actual.push(c);
                hay_pieza = true;
            }
        }
    }
    if hay_pieza {
        piezas.push(actual);
    }
    piezas
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entorno_con_comillas_y_errores() {
        let (vars, malas) =
            leer_entorno(r#"PORT=3000  MSG="hola mundo" X='a b' 1A=2 suelto E= R=a\ b"#);
        assert_eq!(
            vars,
            [
                ("PORT".into(), "3000".into()),
                ("MSG".into(), "hola mundo".into()),
                ("X".into(), "a b".into()),
                ("E".into(), "".into()),
                ("R".into(), "a b".into()),
            ]
        );
        assert_eq!(malas, ["1A=2", "suelto"]);
    }

    #[test]
    fn barra_invertida_en_rutas_de_windows() {
        let (vars, _) = leer_entorno(r#"RUTA=C:\tools\bin DOS="C:\a b\x" C=\"y\""#);
        let esperado: [(&str, &str); 3] = if cfg!(windows) {
            [
                ("RUTA", r"C:\tools\bin"),
                ("DOS", r"C:\a b\x"),
                ("C", r#""y""#),
            ]
        } else {
            [
                ("RUTA", "C:toolsbin"),
                ("DOS", r"C:\a b\x"),
                ("C", r#""y""#),
            ]
        };
        let vars: Vec<(&str, &str)> = vars.iter().map(|(c, v)| (c.as_str(), v.as_str())).collect();
        assert_eq!(vars, esperado);
    }

    #[test]
    fn entorno_vacio() {
        assert_eq!(leer_entorno("   "), (vec![], vec![]));
    }
}
