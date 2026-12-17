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

fn clave_valida(clave: &str) -> bool {
    let mut chars = clave.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn partir_como_shell(texto: &str) -> Vec<String> {
    let mut piezas = Vec::new();
    let mut actual = String::new();
    let mut hay_pieza = false;
    let mut comilla: Option<char> = None;
    let mut chars = texto.chars();
    while let Some(c) = chars.next() {
        match (comilla, c) {
            (Some(q), c) if c == q => comilla = None,
            (Some('"'), '\\') => {
                if let Some(siguiente) = chars.next() {
                    actual.push(siguiente);
                }
            }
            (Some(_), c) => actual.push(c),
            (None, '"' | '\'') => {
                comilla = Some(c);
                hay_pieza = true;
            }
            (None, '\\') => {
                if let Some(siguiente) = chars.next() {
                    actual.push(siguiente);
                    hay_pieza = true;
                }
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
    fn entorno_vacio() {
        assert_eq!(leer_entorno("   "), (vec![], vec![]));
    }
}
