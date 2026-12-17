//! Búsqueda de texto en el registro. Ignora mayúsculas salvo que la consulta
//! tenga alguna («mayúsculas inteligentes», como en los editores).

use std::ops::Range;

/// Rangos (en bytes) donde aparece `consulta` dentro de `texto`, sin solaparse.
pub fn coincidencias(texto: &str, consulta: &str) -> Vec<Range<usize>> {
    if consulta.is_empty() {
        return Vec::new();
    }
    let exacta = consulta.chars().any(char::is_uppercase);
    if exacta {
        return texto
            .match_indices(consulta)
            .map(|(i, m)| i..i + m.len())
            .collect();
    }
    if consulta.is_ascii() && texto.is_ascii() {
        return coincidencias_ascii(texto.as_bytes(), consulta.as_bytes());
    }
    let buscada: Vec<char> = consulta.chars().flat_map(char::to_lowercase).collect();
    let letras: Vec<(usize, char)> = texto.char_indices().collect();
    let mut resultado = Vec::new();
    let mut i = 0;
    'fuera: while i < letras.len() {
        // Compara letra a letra en minúsculas (una letra puede dar varias, como İ).
        let mut j = i;
        let mut k = 0;
        while k < buscada.len() {
            let Some(&(_, c)) = letras.get(j) else {
                break 'fuera;
            };
            let mut coincide = true;
            for m in c.to_lowercase() {
                if buscada.get(k) == Some(&m) {
                    k += 1;
                } else {
                    coincide = false;
                    break;
                }
            }
            if !coincide {
                i += 1;
                continue 'fuera;
            }
            j += 1;
        }
        let inicio = letras[i].0;
        let fin = letras.get(j).map_or(texto.len(), |(b, _)| *b);
        resultado.push(inicio..fin);
        i = j.max(i + 1);
    }
    resultado
}

/// Lo mismo que [`coincidencias`] sin distinguir mayúsculas, para texto ASCII:
/// sin pasar por `char` ni pedir memoria más que para el resultado.
fn coincidencias_ascii(texto: &[u8], consulta: &[u8]) -> Vec<Range<usize>> {
    let mut resultado = Vec::new();
    let (n, m) = (texto.len(), consulta.len());
    let primera = consulta[0].to_ascii_lowercase();
    let mut i = 0;
    while i + m <= n {
        if texto[i].to_ascii_lowercase() == primera
            && texto[i..i + m].eq_ignore_ascii_case(consulta)
        {
            resultado.push(i..i + m);
            i += m;
        } else {
            i += 1;
        }
    }
    resultado
}

/// Una coincidencia: línea absoluta del registro y rango dentro de ella.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resultado {
    pub linea: usize,
    pub rango: Range<usize>,
}

#[derive(Debug, Default)]
pub struct Busqueda {
    pub consulta: String,
    pub resultados: Vec<Resultado>,
    /// Índice en `resultados` de la coincidencia elegida.
    pub actual: Option<usize>,
}

impl Busqueda {
    /// Vuelve a buscar en todas las líneas; `base` es la línea absoluta de la primera.
    pub fn recalcular<'a>(&mut self, base: usize, lineas: impl IntoIterator<Item = &'a str>) {
        let anterior = self.actual.and_then(|i| self.resultados.get(i)).cloned();
        self.resultados.clear();
        self.agregar(base, lineas);
        // Se queda en la misma coincidencia si sigue existiendo, o en la última.
        self.actual = match anterior {
            Some(a) => self
                .resultados
                .iter()
                .position(|r| r.linea >= a.linea)
                .or(self.resultados.len().checked_sub(1)),
            None => self.resultados.len().checked_sub(1),
        };
    }

    /// Busca solo en líneas nuevas que llegaron al registro.
    pub fn agregar<'a>(&mut self, base: usize, lineas: impl IntoIterator<Item = &'a str>) {
        let vacia = self.resultados.is_empty();
        for (i, texto) in lineas.into_iter().enumerate() {
            for rango in coincidencias(texto, &self.consulta) {
                self.resultados.push(Resultado {
                    linea: base + i,
                    rango,
                });
            }
        }
        if vacia && !self.resultados.is_empty() && self.actual.is_none() {
            self.actual = Some(self.resultados.len() - 1);
        }
    }

    /// Olvida las coincidencias de líneas que el registro ya descartó.
    pub fn recortar(&mut self, base: usize) {
        let antes = self.resultados.len();
        self.resultados.retain(|r| r.linea >= base);
        let quitadas = antes - self.resultados.len();
        self.actual = self.actual.map(|a| a.saturating_sub(quitadas));
        if self.resultados.is_empty() {
            self.actual = None;
        }
    }

    pub fn siguiente(&mut self, paso: isize) -> Option<&Resultado> {
        let total = self.resultados.len();
        if total == 0 {
            return None;
        }
        let i = match self.actual {
            Some(i) => (i as isize + paso).rem_euclid(total as isize) as usize,
            None if paso < 0 => total - 1,
            None => 0,
        };
        self.actual = Some(i);
        self.resultados.get(i)
    }

    pub fn elegida(&self) -> Option<&Resultado> {
        self.actual.and_then(|i| self.resultados.get(i))
    }

    /// Coincidencias de una línea, en orden.
    pub fn en_linea(&self, linea: usize) -> Vec<Range<usize>> {
        let desde = self.resultados.partition_point(|r| r.linea < linea);
        self.resultados[desde..]
            .iter()
            .take_while(|r| r.linea == linea)
            .map(|r| r.rango.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sin_mayusculas_ignora_el_caso() {
        let t = "Error: error ERROR";
        assert_eq!(coincidencias(t, "error"), vec![0..5, 7..12, 13..18]);
        assert_eq!(coincidencias(t, "Error"), vec![0..5]);
        assert!(coincidencias(t, "").is_empty());
    }

    #[test]
    fn con_acentos_y_sin_solaparse() {
        assert_eq!(coincidencias("SEÑAL señal", "señal"), vec![0..6, 7..13]);
        assert_eq!(coincidencias("aaaa", "aa"), vec![0..2, 2..4]);
        assert!(coincidencias("ab", "abc").is_empty());
    }

    #[test]
    fn el_camino_ascii_coincide_con_el_general() {
        let lineas = [
            "GET /api/users 200 12ms",
            "Error: error ERROR errOR",
            "aaaaa",
            "",
            "abc",
        ];
        for consulta in ["error", "a", "aa", "users 2", "abcd", "c"] {
            for texto in lineas {
                // Un carácter no ASCII al final obliga a tomar el camino general.
                let general: Vec<_> = coincidencias(&format!("{texto}ñ"), consulta)
                    .into_iter()
                    .filter(|r| r.end <= texto.len())
                    .collect();
                assert_eq!(
                    coincidencias(texto, consulta),
                    general,
                    "{texto:?} {consulta:?}"
                );
            }
        }
    }

    #[test]
    fn navega_en_circulo_y_recorta() {
        let mut b = Busqueda {
            consulta: "x".into(),
            ..Default::default()
        };
        b.recalcular(10, ["x", "a", "x x"]);
        assert_eq!(b.resultados.len(), 3);
        assert_eq!(b.actual, Some(2));
        assert_eq!(b.siguiente(1).map(|r| r.linea), Some(10));
        assert_eq!(b.siguiente(-1).map(|r| r.linea), Some(12));
        assert_eq!(b.en_linea(12), vec![0..1, 2..3]);
        b.recortar(11);
        assert_eq!(b.resultados.len(), 2);
        assert_eq!(b.elegida().map(|r| r.linea), Some(12));
        b.agregar(13, ["sin", "xx"]);
        assert_eq!(b.resultados.len(), 4);
    }
}
