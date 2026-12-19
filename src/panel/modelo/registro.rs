use gpui::SharedString;

use crate::{
    formato,
    salida::resaltado::{self, Nivel, Resaltado, Traza},
};

const MAX_LINEAS: usize = 10_000;
const VISIBLES_DE_TRAZA: usize = 2;
const MIN_PLEGADAS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pliegue {
    inicio: usize,
    fin: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::panel) enum TipoLinea {
    Normal,
    Error,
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

    pub(in crate::panel) fn nivel(&self) -> Option<Nivel> {
        (self.tipo != TipoLinea::Sistema).then_some(self.resaltado.nivel)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::panel) enum Filtro {
    #[default]
    Todo,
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

#[derive(Default)]
struct Indice {
    numeros: Vec<usize>,
    largos: Vec<usize>,
    mas_larga: usize,
}

impl Indice {
    fn agregar(&mut self, numero: usize, largo: usize) {
        if self.numeros.is_empty() || largo > self.largos[self.mas_larga] {
            self.mas_larga = self.numeros.len();
        }
        self.numeros.push(numero);
        self.largos.push(largo);
    }

    fn vaciar(&mut self) {
        self.numeros.clear();
        self.largos.clear();
        self.mas_larga = 0;
    }

    fn quitar(&mut self, numero: usize) {
        if let Ok(i) = self.numeros.binary_search(&numero) {
            self.numeros.remove(i);
            self.largos.remove(i);
            if i < self.mas_larga {
                self.mas_larga -= 1;
            } else if i == self.mas_larga {
                self.buscar_mas_larga();
            }
        }
    }

    fn recortar(&mut self, base: usize) {
        let n = self.numeros.partition_point(|&numero| numero < base);
        self.numeros.drain(..n);
        self.largos.drain(..n);
        if self.mas_larga >= n {
            self.mas_larga -= n;
        } else {
            self.buscar_mas_larga();
        }
    }

    fn buscar_mas_larga(&mut self) {
        self.mas_larga = mas_larga(self.largos.iter().copied()).0;
    }
}

fn mas_larga(largos: impl Iterator<Item = usize>) -> (usize, usize) {
    largos.enumerate().fold((0, 0), |(i, max), (j, largo)| {
        if j == 0 || largo > max {
            (j, largo)
        } else {
            (i, max)
        }
    })
}

#[derive(Default)]
pub(in crate::panel) struct Registro {
    lineas: Vec<Linea>,
    base: usize,
    mas_larga: usize,
    largo_max: usize,
    errores: usize,
    avisos: usize,
    con_avisos: Indice,
    con_errores: Indice,
    todo: Indice,
    pliegues: Vec<Pliegue>,
    abiertos: std::collections::HashSet<usize>,
    traza: Option<(usize, usize, bool)>,
    cabecera_al_reves: bool,
}

impl Registro {
    pub(in crate::panel) fn agregar(&mut self, texto: String, tipo: TipoLinea) -> usize {
        self.agregar_linea(Linea::nueva(texto, tipo))
    }

    pub(in crate::panel) fn agregar_linea(&mut self, linea: Linea) -> usize {
        let mut descartadas = 0;
        if self.lineas.len() >= MAX_LINEAS {
            descartadas = MAX_LINEAS / 10;
            self.descartar(descartadas);
        }
        self.anotar(self.lineas.len(), &linea);
        self.lineas.push(linea);
        descartadas
    }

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
        self.todo.agregar(numero, largo);
        self.seguir_traza(numero, linea);
    }

    fn seguir_traza(&mut self, numero: usize, linea: &Linea) {
        let al_reves_si_empieza = self.cabecera_al_reves;
        self.cabecera_al_reves = linea.texto.contains("most recent call last");
        let traza = match (linea.tipo, linea.resaltado.traza, self.traza) {
            (TipoLinea::Sistema, ..) | (_, Traza::No, _) => None,
            (_, Traza::Marco | Traza::Sangria, Some((desde, n, al_reves)))
                if desde + n == numero =>
            {
                Some((desde, n + 1, al_reves))
            }
            (_, Traza::Marco, _) => Some((numero, 1, al_reves_si_empieza)),
            (_, Traza::Sangria, _) => None,
        };
        self.traza = traza;
        let Some((desde, n, al_reves)) = traza else {
            return;
        };
        let ocultas = n.saturating_sub(VISIBLES_DE_TRAZA);
        if ocultas < MIN_PLEGADAS {
            return;
        }
        let (inicio, fin, nueva_oculta) = if al_reves {
            (desde, desde + ocultas, desde + ocultas - 1)
        } else {
            let inicio = desde + VISIBLES_DE_TRAZA;
            (inicio, numero + 1, numero)
        };
        let abierto = self.abiertos.contains(&inicio);
        match self.pliegues.last_mut() {
            Some(p) if p.inicio == inicio => {
                p.fin = fin;
                if !abierto {
                    self.todo.quitar(nueva_oculta);
                }
            }
            _ => {
                self.pliegues.push(Pliegue { inicio, fin });
                if !abierto {
                    for oculta in inicio..fin {
                        self.todo.quitar(oculta);
                    }
                }
            }
        }
    }

    pub(in crate::panel) fn pliegue_tras(&self, numero: usize) -> Option<(usize, usize, bool)> {
        let i = self
            .pliegues
            .binary_search_by_key(&(numero + 1), |p| p.inicio)
            .ok()?;
        let p = self.pliegues[i];
        Some((
            p.inicio,
            p.fin - p.inicio,
            self.abiertos.contains(&p.inicio),
        ))
    }

    pub(in crate::panel) fn alternar_pliegue(&mut self, inicio: usize) {
        if !self.abiertos.remove(&inicio) {
            self.abiertos.insert(inicio);
        }
        self.rehacer_todo();
    }

    pub(in crate::panel) fn mostrar(&mut self, numero: usize) -> bool {
        let Some(p) = self
            .pliegues
            .iter()
            .find(|p| p.inicio <= numero && numero < p.fin)
        else {
            return false;
        };
        if !self.abiertos.insert(p.inicio) {
            return false;
        }
        self.rehacer_todo();
        true
    }

    fn rehacer_todo(&mut self) {
        self.todo.vaciar();
        let mut pliegues = self.pliegues.iter().peekable();
        for (i, l) in self.lineas.iter().enumerate() {
            let numero = self.base + i;
            while pliegues.peek().is_some_and(|p| p.fin <= numero) {
                pliegues.next();
            }
            let oculta = pliegues
                .peek()
                .is_some_and(|p| p.inicio <= numero && !self.abiertos.contains(&p.inicio));
            if !oculta {
                self.todo.agregar(numero, l.texto.len());
            }
        }
    }

    fn descartar(&mut self, cuantas: usize) {
        let base = self.base + cuantas;
        let cruza = self.traza.is_some_and(|(desde, ..)| desde < base)
            || self
                .pliegues
                .iter()
                .any(|p| p.inicio < base && base < p.fin);
        for l in self.lineas.drain(..cuantas) {
            match l.nivel() {
                Some(Nivel::Error) => self.errores -= 1,
                Some(Nivel::Aviso) => self.avisos -= 1,
                _ => {}
            }
        }
        self.base = base;
        if cruza {
            self.recontar();
            return;
        }
        self.pliegues.retain(|p| p.fin > base);
        self.abiertos.retain(|&inicio| inicio >= base);
        self.con_avisos.recortar(base);
        self.con_errores.recortar(base);
        self.todo.recortar(base);
        if self.mas_larga >= cuantas {
            self.mas_larga -= cuantas;
        } else {
            (self.mas_larga, self.largo_max) = mas_larga(self.lineas.iter().map(|l| l.texto.len()));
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
        self.todo.vaciar();
        self.pliegues.clear();
        self.traza = None;
        self.cabecera_al_reves = false;
    }

    pub(in crate::panel) fn limpiar(&mut self) {
        self.base += self.lineas.len();
        self.lineas.clear();
        self.vaciar_cuentas();
        self.abiertos.clear();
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

    pub(in crate::panel) fn base(&self) -> usize {
        self.base
    }

    pub(in crate::panel) fn fin(&self) -> usize {
        self.base + self.lineas.len()
    }

    pub(in crate::panel) fn linea(&self, numero: usize) -> Option<&Linea> {
        self.lineas.get(numero.checked_sub(self.base)?)
    }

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
            Filtro::Todo if self.todo.numeros.len() == self.lineas.len() => None,
            Filtro::Todo => Some(&self.todo),
            Filtro::Avisos => Some(&self.con_avisos),
            Filtro::Errores => Some(&self.con_errores),
        }
    }

    pub(in crate::panel) fn cantidad(&self, filtro: Filtro) -> usize {
        self.indice(filtro)
            .map_or(self.lineas.len(), |ix| ix.numeros.len())
    }

    pub(in crate::panel) fn mas_larga(&self, filtro: Filtro) -> usize {
        self.indice(filtro)
            .map_or(self.mas_larga, |ix| ix.mas_larga)
    }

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

    pub(in crate::panel) fn posicion_visible(&self, indice: usize, filtro: Filtro) -> usize {
        match self.indice(filtro) {
            None => indice,
            Some(ix) => {
                let numero = self.base + indice.min(self.lineas.len());
                ix.numeros.partition_point(|&n| n < numero)
            }
        }
    }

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
    fn pliega_las_trazas_largas() {
        let mut r = Registro::default();
        r.agregar("TypeError: boom".into(), TipoLinea::Error);
        for i in 1..=6 {
            r.agregar(format!("    at f{i} (/app/x.js:{i}:1)"), TipoLinea::Error);
        }
        r.agregar("siguiente".into(), TipoLinea::Normal);
        assert_eq!(r.cantidad(Filtro::Todo), 4);
        assert_eq!(r.pliegue_tras(2), Some((3, 4, false)));
        assert_eq!(r.indice_visible(Filtro::Todo, 3), Some(7));
        assert_eq!(r.posicion_visible(7, Filtro::Todo), 3);
        r.alternar_pliegue(3);
        assert_eq!(r.cantidad(Filtro::Todo), 8);
        assert_eq!(r.pliegue_tras(2), Some((3, 4, true)));
        r.alternar_pliegue(3);
        assert!(r.mostrar(5));
        assert!(!r.mostrar(5));
        assert_eq!(r.cantidad(Filtro::Todo), 8);
    }

    #[test]
    fn trazas_cortas_y_de_python() {
        let mut r = Registro::default();
        r.agregar("Error".into(), TipoLinea::Error);
        for i in 0..3 {
            r.agregar(format!("    at f{i} (x.js:1:1)"), TipoLinea::Error);
        }
        assert_eq!(r.cantidad(Filtro::Todo), 4);

        let mut r = Registro::default();
        r.agregar(
            "Traceback (most recent call last):".into(),
            TipoLinea::Error,
        );
        for i in 0..3 {
            r.agregar(
                format!("  File \"/app/m{i}.py\", line {i}, in f"),
                TipoLinea::Error,
            );
            r.agregar(format!("    f{i}()"), TipoLinea::Error);
        }
        r.agregar("ValueError: x".into(), TipoLinea::Error);
        assert_eq!(r.pliegue_tras(0), Some((1, 4, false)));
        assert_eq!(r.cantidad(Filtro::Todo), 4);
        assert_eq!(r.indice_visible(Filtro::Todo, 1), Some(5));
        let mut r = Registro::default();
        r.agregar("{".into(), TipoLinea::Normal);
        for _ in 0..6 {
            r.agregar("    \"a\": 1,".into(), TipoLinea::Normal);
        }
        assert_eq!(r.cantidad(Filtro::Todo), 7);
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

    fn foto(r: &Registro) -> Vec<String> {
        let indices = [&r.todo, &r.con_avisos, &r.con_errores]
            .map(|ix| format!("{:?} {:?} {}", ix.numeros, ix.largos, ix.mas_larga));
        let mut foto = vec![
            format!("{:?}", r.pliegues),
            format!(
                "{} {} {} {} {:?}",
                r.errores, r.avisos, r.mas_larga, r.largo_max, r.traza
            ),
        ];
        foto.extend(indices);
        foto
    }

    fn llenar(r: &mut Registro, cuantas: usize) {
        for i in 0..cuantas {
            let texto = match i % 50 {
                10 => "TypeError: boom".to_string(),
                11..=18 => format!("    at f{i} (/app/x.js:{i}:1)"),
                20 => "warning: hmm".to_string(),
                _ => format!("línea {i} {}", "x".repeat(i % 17)),
            };
            r.agregar(texto, TipoLinea::Normal);
        }
    }

    #[test]
    fn descartar_en_el_sitio_equivale_a_recontar() {
        let mut r = Registro::default();
        llenar(&mut r, MAX_LINEAS);
        r.alternar_pliegue(MAX_LINEAS - 50 + 12);
        llenar(&mut r, 3_456);
        assert!(r.base() > 0);
        let en_el_sitio = foto(&r);
        r.recontar();
        assert_eq!(en_el_sitio, foto(&r));
    }

    #[test]
    fn una_traza_que_cruza_el_corte_se_recuenta() {
        let mut r = Registro::default();
        for i in 0..MAX_LINEAS - 3 {
            r.agregar(format!("línea {i}"), TipoLinea::Normal);
        }
        r.agregar("TypeError: boom".into(), TipoLinea::Error);
        for i in 0..MAX_LINEAS / 10 + 20 {
            r.agregar(format!("    at f{i} (/app/x.js:1:1)"), TipoLinea::Error);
        }
        for filtro in [Filtro::Todo, Filtro::Avisos, Filtro::Errores] {
            for pos in 0..r.cantidad(filtro) {
                let i = r.indice_visible(filtro, pos).unwrap();
                assert_eq!(r.posicion_visible(i, filtro), pos);
            }
        }
    }

    #[test]
    fn plegar_una_traza_mantiene_la_mas_larga() {
        let mut r = Registro::default();
        r.agregar("TypeError: boom".into(), TipoLinea::Error);
        for i in 1..=6 {
            let relleno = if i == 4 {
                "y".repeat(200)
            } else {
                String::new()
            };
            r.agregar(
                format!("    at f{i}{relleno} (/app/x.js:{i}:1)"),
                TipoLinea::Error,
            );
        }
        r.agregar(
            "la última, más larga que las visibles de la traza".into(),
            TipoLinea::Normal,
        );
        assert_eq!(r.cantidad(Filtro::Todo), 4);
        let larga = r.indice_visible(Filtro::Todo, r.mas_larga(Filtro::Todo));
        assert_eq!(larga, Some(7));
        r.alternar_pliegue(3);
        let larga = r.indice_visible(Filtro::Todo, r.mas_larga(Filtro::Todo));
        assert_eq!(larga, Some(4));
    }
}
