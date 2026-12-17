//! Búsqueda aproximada para la paleta de comandos: «ejtw» encuentra «Ejecutar
//! tienda-web». No distingue mayúsculas ni tildes, y premia las letras seguidas y
//! las que empiezan palabra.

use std::ops::Range;

/// Qué tan bien encaja un texto con la consulta y qué letras coinciden.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coincidencia {
    pub puntos: i32,
    /// Rangos de bytes del texto que coinciden, para resaltarlos.
    pub rangos: Vec<Range<usize>>,
}

/// Letra en minúscula y sin tilde, para comparar.
fn plegar(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'á' | 'à' | 'ä' | 'â' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        c => c,
    }
}

/// Puntúa `texto` contra `consulta`. Cada palabra de la consulta tiene que
/// aparecer, en orden de letras, en algún sitio del texto; una consulta vacía
/// encaja con todo.
pub fn puntuar(consulta: &str, texto: &str) -> Option<Coincidencia> {
    let letras: Vec<(usize, char, char)> = texto
        .char_indices()
        .map(|(i, c)| (i, c, plegar(c)))
        .collect();
    let mut total = Coincidencia {
        puntos: 0,
        rangos: Vec::new(),
    };
    for palabra in consulta.split_whitespace() {
        let palabra: Vec<char> = palabra.chars().map(plegar).collect();
        let (puntos, posiciones) = puntuar_palabra(&palabra, &letras)?;
        total.puntos += puntos;
        for k in posiciones {
            let (inicio, c, _) = letras[k];
            total.rangos.push(inicio..inicio + c.len_utf8());
        }
    }
    total.rangos.sort_by_key(|r| r.start);
    total.rangos.dedup();
    // Junta los rangos contiguos.
    let mut juntos: Vec<Range<usize>> = Vec::new();
    for r in total.rangos {
        match juntos.last_mut() {
            Some(ultimo) if ultimo.end == r.start => ultimo.end = r.end,
            _ => juntos.push(r),
        }
    }
    total.rangos = juntos;
    Some(total)
}

fn empieza_palabra(letras: &[(usize, char, char)], k: usize) -> bool {
    if k == 0 {
        return true;
    }
    let (_, antes, _) = letras[k - 1];
    let (_, ahora, _) = letras[k];
    !antes.is_alphanumeric() || (antes.is_lowercase() && ahora.is_uppercase())
}

/// Busca las letras de `palabra` en orden. Prueba a empezar en cada aparición
/// de la primera letra y se queda con la que más puntos da.
fn puntuar_palabra(palabra: &[char], letras: &[(usize, char, char)]) -> Option<(i32, Vec<usize>)> {
    let primera = *palabra.first()?;
    let mut mejor: Option<(i32, Vec<usize>)> = None;
    for inicio in (0..letras.len()).filter(|&k| letras[k].2 == primera) {
        let mut posiciones = vec![inicio];
        let mut k = inicio + 1;
        for &c in &palabra[1..] {
            // Prefiere seguir pegado; si no, la próxima que empiece palabra; si no, la próxima.
            let siguiente = if letras.get(k).is_some_and(|l| l.2 == c) {
                Some(k)
            } else {
                let resto = k..letras.len();
                resto
                    .clone()
                    .find(|&j| letras[j].2 == c && empieza_palabra(letras, j))
                    .or_else(|| resto.into_iter().find(|&j| letras[j].2 == c))
            };
            let Some(j) = siguiente else {
                posiciones.clear();
                break;
            };
            posiciones.push(j);
            k = j + 1;
        }
        if posiciones.is_empty() {
            continue;
        }
        let puntos = puntos_de(&posiciones, letras);
        if mejor.as_ref().is_none_or(|(m, _)| puntos > *m) {
            mejor = Some((puntos, posiciones));
        }
    }
    mejor
}

fn puntos_de(posiciones: &[usize], letras: &[(usize, char, char)]) -> i32 {
    let mut puntos = 0;
    for (n, &k) in posiciones.iter().enumerate() {
        puntos += 1;
        if empieza_palabra(letras, k) {
            puntos += 8;
        }
        if n > 0 {
            let salto = k - posiciones[n - 1];
            if salto == 1 {
                puntos += 6;
            } else {
                puntos -= (salto as i32 - 1).min(6);
            }
        }
    }
    // Mejor cuanto antes empieza.
    puntos - (posiciones[0] as i32).min(10)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trozos(consulta: &str, texto: &str) -> Vec<String> {
        puntuar(consulta, texto)
            .unwrap()
            .rangos
            .into_iter()
            .map(|r| texto[r].to_string())
            .collect()
    }

    #[test]
    fn vacia_encaja_con_todo() {
        assert_eq!(puntuar("", "lo que sea").map(|c| c.rangos.len()), Some(0));
    }

    #[test]
    fn sin_mayusculas_ni_tildes() {
        assert!(puntuar("ejecucion", "Ejecución").is_some());
        assert!(puntuar("DOC", "documentación").is_some());
        assert!(puntuar("xyz", "documentación").is_none());
    }

    #[test]
    fn letras_en_orden_y_por_palabras() {
        assert_eq!(trozos("ejtw", "Ejecutar tienda-web"), ["Ej", "t", "w"]);
        assert_eq!(trozos("web tienda", "tienda-web"), ["tienda", "web"]);
        assert!(puntuar("we ti", "tienda").is_none());
    }

    #[test]
    fn prefiere_inicios_de_palabra_y_letras_seguidas() {
        let pegado = puntuar("api", "api-pagos").unwrap().puntos;
        let suelto = puntuar("api", "abrir panel inicial").unwrap().puntos;
        let enterrado = puntuar("api", "rapidito").unwrap().puntos;
        assert!(pegado > suelto, "{pegado} > {suelto}");
        assert!(suelto > enterrado, "{suelto} > {enterrado}");
    }
}
