//! El registro de salida de un proyecto: las líneas que llegaron, con su realce,
//! su hora y su nivel. Guarda como mucho [`MAX_LINEAS`]; al pasarse descarta las
//! más viejas, y cada línea conserva su número absoluto (el de la primera que
//! queda es [`Registro::base`]).

use gpui::SharedString;

use crate::{
    formato,
    salida::resaltado::{self, Nivel, Resaltado},
};

const MAX_LINEAS: usize = 10_000;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::panel) enum TipoLinea {
    Normal,
    Error,
    /// Mensajes de Executor (comando, fin del proceso…): sin realce ni nivel.
    Sistema,
}

pub(in crate::panel) struct Linea {
    pub(in crate::panel) texto: SharedString,
    pub(in crate::panel) tipo: TipoLinea,
    pub(in crate::panel) resaltado: Resaltado,
    pub(in crate::panel) hora: SharedString,
}

impl Linea {
    fn nueva(texto: String, tipo: TipoLinea) -> Self {
        let resaltado = match tipo {
            TipoLinea::Sistema => Resaltado::default(),
            _ => resaltado::analizar(&texto),
        };
        Self::analizada(texto, tipo, resaltado, formato::hora_actual())
    }

    /// Una línea con su realce y su hora ya calculados.
    pub(in crate::panel) fn analizada(
        texto: String,
        tipo: TipoLinea,
        resaltado: Resaltado,
        hora: SharedString,
    ) -> Self {
        Linea {
            texto: texto.into(),
            tipo,
            resaltado,
            hora,
        }
    }

    /// Nivel de la línea; las de sistema no tienen.
    pub(in crate::panel) fn nivel(&self) -> Option<Nivel> {
        (self.tipo != TipoLinea::Sistema).then_some(self.resaltado.nivel)
    }
}

/// Qué líneas del registro se ven.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::panel) enum Filtro {
    #[default]
    Todo,
    /// Avisos y errores.
    Avisos,
    Errores,
}

impl Filtro {
    pub(in crate::panel) fn deja(&self, l: &Linea) -> bool {
        match (self, l.nivel()) {
            (Filtro::Todo, _) | (_, None) => true,
            (Filtro::Avisos, Some(n)) => n != Nivel::Normal,
            (Filtro::Errores, Some(n)) => n == Nivel::Error,
        }
    }
}

/// Las líneas que deja ver un filtro, al día con cada línea que llega para no
/// recorrer el registro entero en cada dibujo.
#[derive(Default)]
struct Indice {
    /// Números absolutos, en orden.
    numeros: Vec<usize>,
    /// Posición en `numeros` de la más larga, y su largo.
    mas_larga: usize,
    largo: usize,
}

impl Indice {
    fn agregar(&mut self, numero: usize, largo: usize) {
        if self.numeros.is_empty() || largo > self.largo {
            self.mas_larga = self.numeros.len();
            self.largo = largo;
        }
        self.numeros.push(numero);
    }

    fn vaciar(&mut self) {
        self.numeros.clear();
        self.mas_larga = 0;
        self.largo = 0;
    }
}

#[derive(Default)]
pub(in crate::panel) struct Registro {
    lineas: Vec<Linea>,
    /// Número absoluto de `lineas[0]`: cuántas se descartaron o limpiaron antes.
    base: usize,
    /// Índice de la línea más larga, para medir el ancho del registro, y su largo.
    mas_larga: usize,
    largo_max: usize,
    errores: usize,
    avisos: usize,
    /// Lo que dejan ver `Filtro::Avisos` y `Filtro::Errores`.
    con_avisos: Indice,
    con_errores: Indice,
}

impl Registro {
    /// Agrega una línea al final y la analiza aquí mismo. Devuelve cuántas se
    /// descartaron del principio por el tope.
    pub(in crate::panel) fn agregar(&mut self, texto: String, tipo: TipoLinea) -> usize {
        self.agregar_linea(Linea::nueva(texto, tipo))
    }

    /// Agrega una línea ya analizada (la salida de los procesos se analiza en
    /// el hilo que la lee). Devuelve cuántas se descartaron del principio.
    pub(in crate::panel) fn agregar_linea(&mut self, linea: Linea) -> usize {
        let mut descartadas = 0;
        if self.lineas.len() >= MAX_LINEAS {
            descartadas = MAX_LINEAS / 10;
            self.lineas.drain(..descartadas);
            self.base += descartadas;
            self.recontar();
        }
        self.anotar(self.lineas.len(), &linea);
        self.lineas.push(linea);
        descartadas
    }

    /// Cuenta la línea que va a quedar en `lineas[indice]`.
    fn anotar(&mut self, indice: usize, linea: &Linea) {
        let numero = self.base + indice;
        let largo = linea.texto.len();
        match linea.nivel() {
            Some(Nivel::Error) => self.errores += 1,
            Some(Nivel::Aviso) => self.avisos += 1,
            _ => {}
        }
        if Filtro::Avisos.deja(linea) {
            self.con_avisos.agregar(numero, largo);
        }
        if Filtro::Errores.deja(linea) {
            self.con_errores.agregar(numero, largo);
        }
        if indice == 0 || largo > self.largo_max {
            self.mas_larga = indice;
            self.largo_max = largo;
        }
    }

    fn recontar(&mut self) {
        let lineas = std::mem::take(&mut self.lineas);
        self.vaciar_cuentas();
        for (i, l) in lineas.iter().enumerate() {
            self.anotar(i, l);
        }
        self.lineas = lineas;
    }

    fn vaciar_cuentas(&mut self) {
        self.mas_larga = 0;
        self.largo_max = 0;
        self.errores = 0;
        self.avisos = 0;
        self.con_avisos.vaciar();
        self.con_errores.vaciar();
    }

    /// Vacía el registro; los números absolutos siguen contando desde donde iban.
    pub(in crate::panel) fn limpiar(&mut self) {
        self.base += self.lineas.len();
        self.lineas.clear();
        self.vaciar_cuentas();
    }

    pub(in crate::panel) fn lineas(&self) -> &[Linea] {
        &self.lineas
    }

    pub(in crate::panel) fn textos(&self) -> impl Iterator<Item = &str> {
        self.lineas.iter().map(|l| l.texto.as_ref())
    }

    pub(in crate::panel) fn len(&self) -> usize {
        self.lineas.len()
    }

    pub(in crate::panel) fn is_empty(&self) -> bool {
        self.lineas.is_empty()
    }

    /// Número absoluto de la primera línea que queda.
    pub(in crate::panel) fn base(&self) -> usize {
        self.base
    }

    /// Número absoluto que tendrá la próxima línea.
    pub(in crate::panel) fn fin(&self) -> usize {
        self.base + self.lineas.len()
    }

    /// La línea con ese número absoluto, si todavía está.
    pub(in crate::panel) fn linea(&self, numero: usize) -> Option<&Linea> {
        self.lineas.get(numero.checked_sub(self.base)?)
    }

    /// Las líneas desde el número absoluto `numero` (o desde la primera que quede).
    pub(in crate::panel) fn desde(&self, numero: usize) -> &[Linea] {
        &self.lineas[numero.saturating_sub(self.base).min(self.lineas.len())..]
    }

    pub(in crate::panel) fn errores(&self) -> usize {
        self.errores
    }

    pub(in crate::panel) fn avisos(&self) -> usize {
        self.avisos
    }

    fn indice(&self, filtro: Filtro) -> Option<&Indice> {
        match filtro {
            Filtro::Todo => None,
            Filtro::Avisos => Some(&self.con_avisos),
            Filtro::Errores => Some(&self.con_errores),
        }
    }

    /// Cuántas líneas deja ver el filtro.
    pub(in crate::panel) fn cantidad(&self, filtro: Filtro) -> usize {
        self.indice(filtro)
            .map_or(self.lineas.len(), |ix| ix.numeros.len())
    }

    /// Posición entre las visibles de la más larga.
    pub(in crate::panel) fn mas_larga(&self, filtro: Filtro) -> usize {
        self.indice(filtro)
            .map_or(self.mas_larga, |ix| ix.mas_larga)
    }

    /// Índice (en `lineas()`) de la que ocupa `posicion` entre las visibles.
    pub(in crate::panel) fn indice_visible(
        &self,
        filtro: Filtro,
        posicion: usize,
    ) -> Option<usize> {
        match self.indice(filtro) {
            None => (posicion < self.lineas.len()).then_some(posicion),
            Some(ix) => ix.numeros.get(posicion).map(|n| n - self.base),
        }
    }

    /// Posición entre las visibles de la línea con índice `indice` en `lineas()`.
    pub(in crate::panel) fn posicion_visible(&self, indice: usize, filtro: Filtro) -> usize {
        match self.indice(filtro) {
            None => indice,
            Some(ix) => {
                let numero = self.base + indice.min(self.lineas.len());
                ix.numeros.partition_point(|&n| n < numero)
            }
        }
    }

    /// Índice (en `lineas()`) del error más cercano después de `desde`
    /// (`paso` > 0) o antes (`paso` < 0), sin contar `desde`. Si no hay más en
    /// esa dirección, da la vuelta. Sin `desde`, empieza por el principio o el final.
    pub(in crate::panel) fn salto_error(&self, desde: Option<usize>, paso: isize) -> Option<usize> {
        let es_error = |i: &usize| self.lineas[*i].nivel() == Some(Nivel::Error);
        let n = self.lineas.len();
        if paso >= 0 {
            let inicio = desde.map_or(0, |d| d + 1).min(n);
            (inicio..n).chain(0..inicio).find(es_error)
        } else {
            let fin = desde.unwrap_or(n).min(n);
            (0..fin).rev().chain((fin..n).rev()).find(es_error)
        }
    }

    /// La última línea de error, para contar qué falló.
    pub(in crate::panel) fn ultimo_error(&self) -> Option<&Linea> {
        self.lineas
            .iter()
            .rev()
            .find(|l| l.nivel() == Some(Nivel::Error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linea(texto: &str, tipo: TipoLinea) -> Linea {
        Linea::nueva(texto.to_string(), tipo)
    }

    #[test]
    fn filtros_por_nivel() {
        let error = linea("error: boom", TipoLinea::Normal);
        let aviso = linea("warning: hmm", TipoLinea::Normal);
        let normal = linea("todo bien", TipoLinea::Normal);
        let sistema = linea("$ error", TipoLinea::Sistema);
        assert!(Filtro::Errores.deja(&error) && !Filtro::Errores.deja(&aviso));
        assert!(Filtro::Avisos.deja(&aviso) && !Filtro::Avisos.deja(&normal));
        assert!(Filtro::Errores.deja(&sistema));
    }

    #[test]
    fn cuenta_niveles_sin_las_de_sistema() {
        let mut r = Registro::default();
        r.agregar("error: boom".into(), TipoLinea::Normal);
        r.agregar("warning: hmm".into(), TipoLinea::Error);
        r.agregar("$ error".into(), TipoLinea::Sistema);
        r.agregar("todo bien".into(), TipoLinea::Normal);
        assert_eq!((r.errores(), r.avisos(), r.len()), (1, 1, 4));
        assert_eq!(r.cantidad(Filtro::Errores), 2);
        assert_eq!(r.cantidad(Filtro::Avisos), 3);
        assert_eq!(
            r.ultimo_error().map(|l| l.texto.as_ref()),
            Some("error: boom")
        );
    }

    #[test]
    fn el_tope_descarta_las_viejas_y_conserva_los_numeros() {
        let mut r = Registro::default();
        r.agregar("error: la primera".into(), TipoLinea::Normal);
        for i in 1..MAX_LINEAS {
            assert_eq!(r.agregar(format!("línea {i}"), TipoLinea::Normal), 0);
        }
        let descartadas = r.agregar("la que se pasa".into(), TipoLinea::Normal);
        assert_eq!(descartadas, MAX_LINEAS / 10);
        assert_eq!(r.base(), descartadas);
        assert_eq!(r.fin(), MAX_LINEAS + 1);
        assert_eq!(r.errores(), 0, "el error descartado ya no cuenta");
        assert!(r.linea(0).is_none());
        let primera = r.linea(descartadas).unwrap();
        assert_eq!(primera.texto.as_ref(), format!("línea {descartadas}"));
        assert_eq!(r.desde(MAX_LINEAS).len(), 1);
    }

    /// Los índices que se llevan al día dan lo mismo que recorrer todo, también
    /// después de que el tope descarte líneas.
    #[test]
    fn los_indices_de_los_filtros_siguen_al_registro() {
        let mut r = Registro::default();
        let muestras = [
            "todo bien",
            "error: boom",
            "warning: hmm",
            "una línea normal y larga",
        ];
        for i in 0..MAX_LINEAS + 2_345 {
            let tipo = if i % 7 == 0 {
                TipoLinea::Sistema
            } else {
                TipoLinea::Normal
            };
            r.agregar(format!("{} {}", muestras[i % 4], "x".repeat(i % 13)), tipo);
        }
        for filtro in [Filtro::Todo, Filtro::Avisos, Filtro::Errores] {
            let esperadas: Vec<usize> = (0..r.len())
                .filter(|&i| filtro.deja(&r.lineas()[i]))
                .collect();
            assert_eq!(r.cantidad(filtro), esperadas.len());
            for (pos, &i) in esperadas.iter().enumerate() {
                assert_eq!(r.indice_visible(filtro, pos), Some(i));
                assert_eq!(r.posicion_visible(i, filtro), pos);
            }
            let larga = r.indice_visible(filtro, r.mas_larga(filtro)).unwrap();
            let maximo = esperadas
                .iter()
                .map(|&i| r.lineas()[i].texto.len())
                .max()
                .unwrap();
            assert_eq!(r.lineas()[larga].texto.len(), maximo);
        }
        let (errores, avisos) = r.lineas().iter().fold((0, 0), |(e, a), l| match l.nivel() {
            Some(Nivel::Error) => (e + 1, a),
            Some(Nivel::Aviso) => (e, a + 1),
            _ => (e, a),
        });
        assert_eq!((r.errores(), r.avisos()), (errores, avisos));
    }

    #[test]
    fn salta_entre_errores_dando_la_vuelta() {
        let mut r = Registro::default();
        for texto in ["a", "error: uno", "b", "error: dos", "c"] {
            r.agregar(texto.into(), TipoLinea::Normal);
        }
        assert_eq!(r.salto_error(None, 1), Some(1));
        assert_eq!(r.salto_error(Some(1), 1), Some(3));
        assert_eq!(r.salto_error(Some(3), 1), Some(1));
        assert_eq!(r.salto_error(None, -1), Some(3));
        assert_eq!(r.salto_error(Some(3), -1), Some(1));
        assert_eq!(r.salto_error(Some(1), -1), Some(3));
        assert_eq!(Registro::default().salto_error(None, 1), None);
    }

    #[test]
    fn limpiar_sigue_la_numeracion_y_recalcula_la_mas_larga() {
        let mut r = Registro::default();
        r.agregar("corta".into(), TipoLinea::Normal);
        r.agregar("una bastante más larga".into(), TipoLinea::Normal);
        assert_eq!(r.mas_larga(Filtro::Todo), 1);
        r.limpiar();
        assert!(r.is_empty());
        assert_eq!((r.base(), r.fin()), (2, 2));
        r.agregar("warning: otra".into(), TipoLinea::Normal);
        assert_eq!(r.linea(2).map(|l| l.texto.as_ref()), Some("warning: otra"));
        assert_eq!(r.cantidad(Filtro::Avisos), 1);
        assert_eq!(r.indice_visible(Filtro::Avisos, 0), Some(0));
        assert_eq!(r.indice_visible(Filtro::Avisos, 1), None);
        assert_eq!(r.mas_larga(Filtro::Avisos), 0);
        assert_eq!(r.posicion_visible(1, Filtro::Avisos), 1);
    }
}
