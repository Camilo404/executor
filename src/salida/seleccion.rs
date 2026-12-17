//! Selección de texto en el registro, como en una terminal: por caracteres y a
//! través de varias líneas. Las líneas se numeran de forma absoluta (contando las
//! que ya se descartaron) para que la selección no se mueva cuando el registro
//! recorta las más viejas.

use std::ops::Range;

/// Posición en el registro: línea absoluta y byte dentro de ella.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Punto {
    pub linea: usize,
    pub byte: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seleccion {
    pub proyecto: usize,
    pub ancla: Punto,
    pub cursor: Punto,
    pub arrastrando: bool,
}

impl Seleccion {
    pub fn nueva(proyecto: usize, ancla: Punto, cursor: Punto) -> Self {
        Self {
            proyecto,
            ancla,
            cursor,
            arrastrando: true,
        }
    }

    pub fn vacia(&self) -> bool {
        self.ancla == self.cursor
    }

    fn extremos(&self) -> (Punto, Punto) {
        (self.ancla.min(self.cursor), self.ancla.max(self.cursor))
    }

    /// Parte seleccionada de una línea de `largo` bytes, si la hay.
    pub fn en_linea(&self, linea: usize, largo: usize) -> Option<Range<usize>> {
        let (ini, fin) = self.extremos();
        if self.vacia() || linea < ini.linea || linea > fin.linea {
            return None;
        }
        let desde = if linea == ini.linea { ini.byte } else { 0 };
        let hasta = if linea == fin.linea { fin.byte } else { largo };
        Some(desde.min(largo)..hasta.min(largo))
    }

    /// Texto seleccionado. `base` es la línea absoluta de `lineas[0]`.
    pub fn texto<'a>(&self, base: usize, lineas: impl IntoIterator<Item = &'a str>) -> String {
        let (ini, fin) = self.extremos();
        lineas
            .into_iter()
            .enumerate()
            .map(|(i, l)| (base + i, l))
            .filter(|(n, _)| (ini.linea..=fin.linea).contains(n))
            .filter_map(|(n, l)| self.en_linea(n, l.len()).and_then(|r| l.get(r)))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Palabra (todo lo que no es espacio) alrededor de `byte`, para el doble clic.
pub fn palabra(texto: &str, byte: usize) -> Range<usize> {
    let mut byte = byte.min(texto.len());
    while !texto.is_char_boundary(byte) {
        byte -= 1;
    }
    let inicio = texto[..byte]
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(i, c)| i + c.len_utf8());
    let fin = texto[byte..]
        .char_indices()
        .find(|(_, c)| c.is_whitespace())
        .map_or(texto.len(), |(i, _)| byte + i);
    inicio..fin
}

/// Cómo se marca un tramo, además de su clase de realce.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marca {
    pub seleccionado: bool,
    /// Coincide con la búsqueda.
    pub coincidencia: bool,
    /// Es la coincidencia en la que está parada la búsqueda.
    pub actual: bool,
}

/// Parte una línea en tramos sin solapes que combinan el realce de sintaxis con
/// la selección y las coincidencias de la búsqueda: `(rango, clase, marca)`.
/// Solo devuelve tramos con algo que pintar.
pub fn cortar<C: Copy>(
    tramos: &[(Range<usize>, C)],
    seleccion: Option<Range<usize>>,
    coincidencias: &[Range<usize>],
    actual: Option<Range<usize>>,
) -> Vec<(Range<usize>, Option<C>, Marca)> {
    let seleccion = seleccion.filter(|s| !s.is_empty());
    // Lo normal: sin selección ni búsqueda, los tramos de realce tal cual (ya
    // vienen ordenados y sin solapes).
    if seleccion.is_none() && coincidencias.is_empty() && actual.is_none() {
        return tramos
            .iter()
            .filter(|(r, _)| !r.is_empty())
            .map(|(r, c)| (r.clone(), Some(*c), Marca::default()))
            .collect();
    }
    let mut cortes: Vec<usize> = tramos.iter().flat_map(|(r, _)| [r.start, r.end]).collect();
    cortes.extend(seleccion.iter().flat_map(|s| [s.start, s.end]));
    cortes.extend(coincidencias.iter().flat_map(|c| [c.start, c.end]));
    cortes.extend(actual.iter().flat_map(|c| [c.start, c.end]));
    cortes.sort_unstable();
    cortes.dedup();
    let cubre = |r: &Range<usize>, t: &Range<usize>| r.start <= t.start && t.end <= r.end;
    cortes
        .windows(2)
        .filter_map(|par| {
            let rango = par[0]..par[1];
            let clase = tramos
                .iter()
                .find(|(r, _)| cubre(r, &rango))
                .map(|(_, c)| *c);
            let marca = Marca {
                seleccionado: seleccion.as_ref().is_some_and(|s| cubre(s, &rango)),
                coincidencia: coincidencias.iter().any(|c| cubre(c, &rango)),
                actual: actual.as_ref().is_some_and(|c| cubre(c, &rango)),
            };
            (clase.is_some() || marca != Marca::default()).then_some((rango, clase, marca))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn punto(linea: usize, byte: usize) -> Punto {
        Punto { linea, byte }
    }

    #[test]
    fn texto_de_varias_lineas_en_cualquier_sentido() {
        let lineas = ["uno dos", "tres", "cuatro cinco"];
        // Arrastrando hacia arriba: el ancla queda abajo.
        let s = Seleccion::nueva(0, punto(12, 6), punto(10, 4));
        assert_eq!(s.texto(10, lineas), "dos\ntres\ncuatro");
    }

    #[test]
    fn respeta_las_lineas_descartadas() {
        let s = Seleccion::nueva(0, punto(5, 0), punto(6, 3));
        // `lineas[0]` es la línea absoluta 5.
        assert_eq!(s.texto(5, ["hola", "adiós"]), "hola\nadi");
        assert_eq!(s.en_linea(4, 10), None);
    }

    #[test]
    fn clic_sin_arrastre_no_selecciona() {
        let s = Seleccion::nueva(0, punto(1, 3), punto(1, 3));
        assert!(s.vacia());
        assert_eq!(s.en_linea(1, 10), None);
        assert_eq!(s.texto(0, ["a", "bcdef"]), "");
    }

    #[test]
    fn palabra_con_acentos() {
        let t = "GET /api/señal 200";
        assert_eq!(&t[palabra(t, 6)], "/api/señal");
        assert_eq!(&t[palabra(t, 0)], "GET");
        assert_eq!(&t[palabra(t, t.len())], "200");
    }

    #[test]
    fn cortar_combina_realce_y_seleccion() {
        // «GET /api 200»: realces en GET y 200, selección «T /a».
        let tramos = [(0..3, 'm'), (9..12, 'n')];
        let sel = Marca {
            seleccionado: true,
            ..Default::default()
        };
        assert_eq!(
            cortar(&tramos, Some(2..6), &[], None),
            vec![
                (0..2, Some('m'), Marca::default()),
                (2..3, Some('m'), sel),
                (3..6, None, sel),
                (9..12, Some('n'), Marca::default()),
            ]
        );
        assert_eq!(
            cortar(&tramos, None, &[], None),
            vec![
                (0..3, Some('m'), Marca::default()),
                (9..12, Some('n'), Marca::default())
            ]
        );
    }

    #[test]
    fn cortar_con_coincidencias() {
        let tramos = [(0..3, 'm')];
        let coincide = Marca {
            coincidencia: true,
            ..Default::default()
        };
        let actual = Marca {
            coincidencia: true,
            actual: true,
            ..Default::default()
        };
        assert_eq!(
            cortar(&tramos, None, &[1..2, 5..7], Some(5..7)),
            vec![
                (0..1, Some('m'), Marca::default()),
                (1..2, Some('m'), coincide),
                (2..3, Some('m'), Marca::default()),
                (5..7, None, actual),
            ]
        );
    }
}
