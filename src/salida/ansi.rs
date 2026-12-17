//! Las secuencias ANSI de una línea de salida: se quitan del texto, y de las de
//! color (SGR) se guarda qué tramo pinta cada una, con los colores ajustados al
//! tema oscuro de la app. Las demás (mover el cursor, títulos, enlaces OSC 8)
//! se descartan.

use std::ops::Range;

/// Cómo pinta el programa un tramo de texto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Estilo {
    /// Color del texto, `0xRRGGBB`.
    pub color: Option<u32>,
    pub negrita: bool,
    pub tenue: bool,
    pub cursiva: bool,
    pub subrayado: bool,
}

/// Los 16 colores básicos (0–7 y sus versiones claras 8–15), elegidos para
/// leerse bien sobre el fondo del registro.
const BASICOS: [u32; 16] = [
    0x5f667c, 0xf87171, 0x4ade80, 0xfbbf24, 0x60a5fa, 0xc084fc, 0x67e8f9,
    0xc9cedd, // normales
    0x7d849a, 0xfca5a5, 0x86efac, 0xfde68a, 0x93c5fd, 0xd8b4fe, 0xa5f3fc, 0xeceef5, // claros
];

/// Uno de los 256 colores de xterm.
fn color_256(n: u8) -> u32 {
    match n {
        0..=15 => BASICOS[n as usize],
        16..=231 => {
            let n = n - 16;
            let nivel = |c: u8| if c == 0 { 0 } else { 55 + 40 * c as u32 };
            (nivel(n / 36) << 16) | (nivel(n / 6 % 6) << 8) | nivel(n % 6)
        }
        232..=255 => {
            let g = 8 + 10 * (n - 232) as u32;
            (g << 16) | (g << 8) | g
        }
    }
}

impl Estilo {
    /// Aplica los parámetros de una secuencia `ESC [ … m`.
    fn aplicar(&mut self, parametros: &str) {
        // `38:2::r:g:b` (con dos puntos) es la forma de ITU; se trata como `;`.
        let numeros: Vec<u32> = parametros
            .split([';', ':'])
            .map(|p| p.parse().unwrap_or(0))
            .collect();
        let mut i = 0;
        while i < numeros.len() {
            match numeros[i] {
                0 => *self = Estilo::default(),
                1 => self.negrita = true,
                2 => self.tenue = true,
                3 => self.cursiva = true,
                4 => self.subrayado = true,
                22 => (self.negrita, self.tenue) = (false, false),
                23 => self.cursiva = false,
                24 => self.subrayado = false,
                c @ 30..=37 => self.color = Some(BASICOS[(c - 30) as usize]),
                c @ 90..=97 => self.color = Some(BASICOS[(c - 90 + 8) as usize]),
                39 => self.color = None,
                // 38;5;n y 38;2;r;g;b: color del texto. 48 (fondo) se salta.
                cual @ (38 | 48) => {
                    let color = match numeros.get(i + 1) {
                        Some(5) => {
                            let n = numeros.get(i + 2).copied();
                            i += 2;
                            n.map(|n| color_256(n.min(255) as u8))
                        }
                        Some(2) => {
                            // Con dos puntos puede venir un espacio de color vacío.
                            let desde = if numeros.len() > i + 5 && parametros.contains("::") {
                                i + 3
                            } else {
                                i + 2
                            };
                            let rgb = numeros.get(desde..desde + 3).map(|c| {
                                (c[0].min(255) << 16) | (c[1].min(255) << 8) | c[2].min(255)
                            });
                            i = desde + 2;
                            rgb
                        }
                        _ => None,
                    };
                    if cual == 38 && color.is_some() {
                        self.color = color;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
}

/// Un trozo de línea entre dos `\r`, con sus tramos de color.
#[derive(Default)]
struct Trozo {
    texto: String,
    tramos: Vec<(Range<usize>, Estilo)>,
}

impl Trozo {
    fn empujar(&mut self, c: char, estilo: Estilo) {
        let inicio = self.texto.len();
        self.texto.push(c);
        if estilo == Estilo::default() {
            return;
        }
        match self.tramos.last_mut() {
            Some((r, e)) if r.end == inicio && *e == estilo => r.end = self.texto.len(),
            _ => self.tramos.push((inicio..self.texto.len(), estilo)),
        }
    }
}

/// Quita las secuencias ANSI y los caracteres de control de una línea, y
/// devuelve el texto con los tramos que el programa pintó. De una línea
/// reescrita con `\r` (una barra de progreso) queda el último trozo con texto.
pub fn limpiar(entrada: &str) -> (String, Vec<(Range<usize>, Estilo)>) {
    let mut trozos = vec![Trozo::default()];
    let mut estilo = Estilo::default();
    let mut chars = entrada.chars().peekable();
    while let Some(c) = chars.next() {
        let trozo = trozos.last_mut().expect("siempre hay uno");
        match c {
            '\x1b' => match chars.next() {
                Some('[') => {
                    let mut parametros = String::new();
                    for c in chars.by_ref() {
                        if ('\x40'..='\x7e').contains(&c) {
                            if c == 'm' {
                                estilo.aplicar(&parametros);
                            }
                            break;
                        }
                        parametros.push(c);
                    }
                }
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\t' => {
                for _ in 0..4 {
                    trozo.empujar(' ', estilo);
                }
            }
            '\r' => trozos.push(Trozo::default()),
            c if c.is_control() => {}
            c => trozo.empujar(c, estilo),
        }
    }
    let Some(mut trozo) = trozos
        .into_iter()
        .rev()
        .find(|t| !t.texto.trim().is_empty())
    else {
        return (String::new(), Vec::new());
    };
    let largo = trozo.texto.trim_end().len();
    trozo.texto.truncate(largo);
    trozo.tramos.retain_mut(|(r, _)| {
        r.end = r.end.min(largo);
        r.start < r.end
    });
    (trozo.texto, trozo.tramos)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verde() -> Estilo {
        Estilo {
            color: Some(BASICOS[2]),
            ..Default::default()
        }
    }

    #[test]
    fn colores_basicos_y_reinicio() {
        let (texto, tramos) = limpiar("\x1b[32m✓\x1b[0m listo \x1b[1;31merror\x1b[m\n");
        assert_eq!(texto, "✓ listo error");
        assert_eq!(
            tramos,
            [
                (0..3, verde()),
                (
                    10..15,
                    Estilo {
                        color: Some(BASICOS[1]),
                        negrita: true,
                        ..Default::default()
                    }
                ),
            ]
        );
    }

    #[test]
    fn colores_de_256_y_de_24_bits() {
        let (_, tramos) = limpiar("\x1b[38;5;196ma\x1b[38;2;10;20;30mb\x1b[38:2::1:2:3mc");
        let colores: Vec<_> = tramos.iter().map(|(_, e)| e.color.unwrap()).collect();
        assert_eq!(colores, [0xff0000, 0x0a141e, 0x010203]);
        assert_eq!(color_256(244), 0x808080);
    }

    #[test]
    fn el_fondo_y_lo_que_no_es_color_no_pintan() {
        let (texto, tramos) = limpiar("\x1b[48;5;21m\x1b[2Kfondo\x1b[0m");
        assert_eq!(texto, "fondo");
        assert!(tramos.is_empty());
    }

    #[test]
    fn progreso_con_retorno_de_carro() {
        let (texto, tramos) = limpiar("\x1b[32m10%\r50%\r\x1b[1m100%\x1b[0m  \r\n");
        assert_eq!(texto, "100%");
        // El verde sigue vigente en los trozos siguientes.
        assert_eq!(
            tramos,
            [(
                0..4,
                Estilo {
                    negrita: true,
                    ..verde()
                }
            )]
        );
    }

    #[test]
    fn sin_colores_queda_igual_que_antes() {
        assert_eq!(limpiar("a\tb\r\n"), ("a    b".into(), vec![]));
        assert_eq!(
            limpiar("\x1b]8;;http://x\x07enlace\x1b]8;;\x07\n").0,
            "enlace"
        );
        assert_eq!(limpiar("\r\r").0, "");
    }
}
