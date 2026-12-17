//! El idioma de la interfaz: español o inglés.
//!
//! Al abrir, se toma el de la configuración y, si no hay, el del sistema
//! (`LANGUAGE`, `LC_ALL`, `LC_MESSAGES` y `LANG`, en ese orden). Se cambia desde
//! la paleta de comandos o desde el botón de la barra lateral.
//!
//! Los textos se escriben en los dos idiomas donde se usan: [`t`] para los fijos
//! y [`tr!`](crate::tr) para los que llevan valores.

use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Idioma {
    #[serde(rename = "es")]
    Espanol,
    #[serde(rename = "en")]
    Ingles,
}

impl Idioma {
    /// Nombre del idioma en el propio idioma.
    pub fn nombre(self) -> &'static str {
        match self {
            Idioma::Espanol => "Español",
            Idioma::Ingles => "English",
        }
    }

    /// Código corto para mostrar en un botón.
    pub fn codigo(self) -> &'static str {
        match self {
            Idioma::Espanol => "ES",
            Idioma::Ingles => "EN",
        }
    }

    pub fn otro(self) -> Idioma {
        match self {
            Idioma::Espanol => Idioma::Ingles,
            Idioma::Ingles => Idioma::Espanol,
        }
    }
}

static ACTUAL: AtomicU8 = AtomicU8::new(0);

pub fn actual() -> Idioma {
    match ACTUAL.load(Ordering::Relaxed) {
        1 => Idioma::Ingles,
        _ => Idioma::Espanol,
    }
}

pub fn poner(idioma: Idioma) {
    let n = match idioma {
        Idioma::Espanol => 0,
        Idioma::Ingles => 1,
    };
    ACTUAL.store(n, Ordering::Relaxed);
}

pub fn es_espanol() -> bool {
    actual() == Idioma::Espanol
}

/// El texto en el idioma actual.
pub fn t(es: &'static str, en: &'static str) -> &'static str {
    if es_espanol() { es } else { en }
}

/// Como `format!`, con el texto en español y en inglés:
/// `tr!("Se quitó «{nombre}»", "Removed “{nombre}”")`.
#[macro_export]
macro_rules! tr {
    ($es:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::idioma::es_espanol() {
            format!($es $(, $arg)*)
        } else {
            format!($en $(, $arg)*)
        }
    };
}

/// El idioma del sistema: español si la configuración regional lo es, inglés si no.
pub fn del_sistema() -> Idioma {
    desde_variables(|v| std::env::var(v).ok())
}

fn desde_variables(leer: impl Fn(&str) -> Option<String>) -> Idioma {
    // La primera variable con valor manda, como hace gettext. `LANGUAGE` puede
    // traer una lista de preferencias (`es_CO:en`): vale la primera.
    let valor = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(&leer)
        .map(|v| {
            v.split(':')
                .next()
                .unwrap_or_default()
                .trim()
                .to_lowercase()
        })
        .find(|v| !v.is_empty());
    match valor {
        Some(v)
            if v == "es"
                || v.starts_with("es_")
                || v.starts_with("es-")
                || v.starts_with("es.") =>
        {
            Idioma::Espanol
        }
        _ => Idioma::Ingles,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn con(pares: &[(&str, &str)]) -> Idioma {
        desde_variables(|v| {
            pares
                .iter()
                .find(|(k, _)| *k == v)
                .map(|(_, valor)| valor.to_string())
        })
    }

    #[test]
    fn detecta_espanol_de_cualquier_pais() {
        assert_eq!(con(&[("LANG", "es_CO.UTF-8")]), Idioma::Espanol);
        assert_eq!(con(&[("LANG", "es_ES")]), Idioma::Espanol);
        assert_eq!(con(&[("LANG", "es")]), Idioma::Espanol);
    }

    #[test]
    fn lo_demas_es_ingles() {
        assert_eq!(con(&[("LANG", "en_US.UTF-8")]), Idioma::Ingles);
        assert_eq!(con(&[("LANG", "de_DE.UTF-8")]), Idioma::Ingles);
        assert_eq!(con(&[("LANG", "C.UTF-8")]), Idioma::Ingles);
        assert_eq!(con(&[("LANG", "estonian")]), Idioma::Ingles);
        assert_eq!(con(&[]), Idioma::Ingles);
    }

    #[test]
    fn respeta_el_orden_de_las_variables() {
        assert_eq!(
            con(&[("LANG", "es_CO.UTF-8"), ("LC_ALL", "en_US.UTF-8")]),
            Idioma::Ingles
        );
        assert_eq!(
            con(&[("LANG", "en_US.UTF-8"), ("LC_MESSAGES", "es_MX.UTF-8")]),
            Idioma::Espanol
        );
        assert_eq!(
            con(&[("LANGUAGE", "es_CO:en"), ("LANG", "en_US.UTF-8")]),
            Idioma::Espanol
        );
    }

    #[test]
    fn ignora_variables_vacias() {
        assert_eq!(
            con(&[("LC_ALL", ""), ("LANG", "es_AR.UTF-8")]),
            Idioma::Espanol
        );
    }

    #[test]
    fn se_guarda_con_codigo_corto() {
        assert_eq!(serde_json::to_string(&Idioma::Ingles).unwrap(), r#""en""#);
        assert_eq!(
            serde_json::from_str::<Idioma>(r#""es""#).unwrap(),
            Idioma::Espanol
        );
    }
}
