use std::ops::Range;

struct Consulta<'a> {
    texto: &'a str,
    exacta: bool,
    ascii: bool,
    buscada: Vec<char>,
    letras: Vec<(usize, char)>,
}

impl<'a> Consulta<'a> {
    fn nueva(texto: &'a str) -> Self {
        let exacta = texto.chars().any(char::is_uppercase);
        Consulta {
            texto,
            exacta,
            ascii: texto.is_ascii(),
            buscada: if exacta {
                Vec::new()
            } else {
                texto.chars().flat_map(char::to_lowercase).collect()
            },
            letras: Vec::new(),
        }
    }

    fn buscar(&mut self, texto: &str, mut encontrada: impl FnMut(Range<usize>)) {
        if self.texto.is_empty() {
            return;
        }
        if self.exacta {
            for (i, m) in texto.match_indices(self.texto) {
                encontrada(i..i + m.len());
            }
            return;
        }
        if self.ascii && texto.is_ascii() {
            coincidencias_ascii(texto.as_bytes(), self.texto.as_bytes(), encontrada);
            return;
        }
        let buscada = &self.buscada;
        let letras = &mut self.letras;
        letras.clear();
        letras.extend(texto.char_indices());
        let mut i = 0;
        'fuera: while i < letras.len() {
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
            encontrada(inicio..fin);
            i = j.max(i + 1);
        }
    }
}

#[cfg(test)]
pub fn coincidencias(texto: &str, consulta: &str) -> Vec<Range<usize>> {
    let mut resultado = Vec::new();
    Consulta::nueva(consulta).buscar(texto, |r| resultado.push(r));
    resultado
}

fn coincidencias_ascii(texto: &[u8], consulta: &[u8], mut encontrada: impl FnMut(Range<usize>)) {
    let (n, m) = (texto.len(), consulta.len());
    let primera = consulta[0].to_ascii_lowercase();
    let mut i = 0;
    while i + m <= n {
        if texto[i].to_ascii_lowercase() == primera
            && texto[i..i + m].eq_ignore_ascii_case(consulta)
        {
            encontrada(i..i + m);
            i += m;
        } else {
            i += 1;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resultado {
    pub linea: usize,
    pub rango: Range<usize>,
}

#[derive(Debug, Default)]
pub struct Busqueda {
    pub consulta: String,
    pub resultados: Vec<Resultado>,
    pub actual: Option<usize>,
}

impl Busqueda {
    pub fn recalcular<'a>(&mut self, base: usize, lineas: impl IntoIterator<Item = &'a str>) {
        let anterior = self.actual.and_then(|i| self.resultados.get(i)).cloned();
        self.resultados.clear();
        self.agregar(base, lineas);
        self.actual = match anterior {
            Some(a) => self
                .resultados
                .iter()
                .position(|r| r.linea >= a.linea)
                .or(self.resultados.len().checked_sub(1)),
            None => self.resultados.len().checked_sub(1),
        };
    }

    pub fn agregar<'a>(&mut self, base: usize, lineas: impl IntoIterator<Item = &'a str>) {
        let vacia = self.resultados.is_empty();
        let mut consulta = Consulta::nueva(&self.consulta);
        let resultados = &mut self.resultados;
        for (i, texto) in lineas.into_iter().enumerate() {
            consulta.buscar(texto, |rango| {
                resultados.push(Resultado {
                    linea: base + i,
                    rango,
                })
            });
        }
        if vacia && !self.resultados.is_empty() && self.actual.is_none() {
            self.actual = Some(self.resultados.len() - 1);
        }
    }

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
