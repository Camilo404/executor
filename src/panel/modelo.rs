//! Los datos del panel: cada proyecto con su estado, su registro de salida y
//! sus medidas. Aquí no se dibuja nada.

use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

use gpui::{SharedString, Task};

use crate::{
    config::{ComandoPropio, ProyectoGuardado},
    deteccion::Deteccion,
    formato,
    proceso::Fin,
    salida::resaltado::{self, Nivel, Resaltado},
    sistema::Uso,
    ui::color,
};

pub(super) const MAX_LINEAS: usize = 10_000;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Estado {
    Detenido,
    Ejecutando,
    Deteniendo,
    Termino(Fin),
    Error(String),
    /// Se cayó y vuelve a arrancar en ese momento.
    Reintentando(Instant),
}

impl Estado {
    pub(super) fn color(&self) -> u32 {
        match self {
            Estado::Ejecutando => color::VERDE,
            Estado::Deteniendo | Estado::Reintentando(_) => color::AMARILLO,
            Estado::Termino(Fin::Codigo(0)) | Estado::Detenido => color::TENUE,
            Estado::Termino(_) | Estado::Error(_) => color::ROJO,
        }
    }

    /// Cada cuánto late el punto de estado, si late.
    pub(super) fn latido(&self) -> Option<u64> {
        match self {
            Estado::Ejecutando => Some(1800),
            Estado::Deteniendo | Estado::Reintentando(_) => Some(700),
            _ => None,
        }
    }

    pub(super) fn texto(&self) -> String {
        match self {
            Estado::Detenido => "Detenido".into(),
            Estado::Ejecutando => "Ejecutando".into(),
            Estado::Deteniendo => "Deteniendo…".into(),
            Estado::Termino(Fin::Codigo(0)) => "Terminó".into(),
            Estado::Termino(Fin::Codigo(c)) => format!("Falló (código {c})"),
            Estado::Termino(Fin::Senal(s)) => format!("Terminó por señal {s}"),
            Estado::Error(_) => "No se pudo iniciar".into(),
            Estado::Reintentando(cuando) => {
                let faltan = cuando.saturating_duration_since(Instant::now()).as_secs() + 1;
                format!("Reinicia en {faltan}s")
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum TipoLinea {
    Normal,
    Error,
    Sistema,
}

pub(super) struct Linea {
    pub(super) texto: SharedString,
    pub(super) tipo: TipoLinea,
    pub(super) resaltado: Resaltado,
    pub(super) hora: SharedString,
}

impl Linea {
    pub(super) fn nivel(&self) -> Option<Nivel> {
        (self.tipo != TipoLinea::Sistema).then_some(self.resaltado.nivel)
    }
}

/// Qué líneas del registro se ven.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Filtro {
    #[default]
    Todo,
    /// Avisos y errores.
    Avisos,
    Errores,
}

impl Filtro {
    pub(super) fn deja(&self, l: &Linea) -> bool {
        match (self, l.nivel()) {
            (Filtro::Todo, _) | (_, None) => true,
            (Filtro::Avisos, Some(n)) => n != Nivel::Normal,
            (Filtro::Errores, Some(n)) => n == Nivel::Error,
        }
    }
}

/// Cómo acabó la última ejecución.
pub(super) struct Ultima {
    pub(super) cuando: Instant,
    pub(super) duro: Duration,
    pub(super) estado: Estado,
}

/// Lo que se ve de una ejecución en curso: consumo y puertos.
#[derive(Default)]
pub(super) struct Medidas {
    pub(super) uso: Option<Uso>,
    pub(super) cpu: Option<f32>,
    pub(super) medido: Option<Instant>,
    pub(super) puertos: Vec<u16>,
}

pub(super) struct Proyecto {
    pub(super) id: usize,
    pub(super) ruta: PathBuf,
    pub(super) carpeta: SharedString,
    pub(super) alias: Option<String>,
    pub(super) deteccion: Deteccion,
    pub(super) propios: Vec<ComandoPropio>,
    /// Comando elegido a mano; si es `None` se usa el primero disponible.
    pub(super) comando: Option<String>,
    pub(super) entorno: String,
    pub(super) reinicio_automatico: bool,
    pub(super) al_abrir: bool,
    pub(super) estado: Estado,
    pub(super) lineas: Vec<Linea>,
    /// Índice de la línea más larga, para medir el ancho del registro.
    pub(super) mas_larga: usize,
    /// Líneas ya descartadas por el tope: `lineas[0]` es la línea absoluta `base`.
    pub(super) base: usize,
    pub(super) errores: usize,
    pub(super) avisos: usize,
    /// Errores y avisos que llegaron sin que nadie mirara.
    pub(super) sin_leer: (usize, usize),
    pub(super) url: Option<String>,
    /// El proceso avisó de que un puerto está ocupado (con el número si se supo).
    pub(super) puerto_ocupado: Option<Option<u16>>,
    /// El shell no encontró este programa (código 127).
    pub(super) falta_programa: Option<String>,
    pub(super) pgid: Option<i32>,
    pub(super) reiniciar: bool,
    pub(super) inicio: Option<Instant>,
    pub(super) ultima: Option<Ultima>,
    pub(super) reintentos: u32,
    pub(super) medidas: Medidas,
    pub(super) _reintento: Option<Task<()>>,
    pub(super) _lector: Option<Task<()>>,
}

impl Proyecto {
    pub(super) fn nombre(&self) -> SharedString {
        match &self.alias {
            Some(a) if !a.trim().is_empty() => a.trim().to_string().into(),
            _ => self.carpeta.clone(),
        }
    }

    /// Detectados y propios: `(etiqueta, línea, propio)`.
    pub(super) fn comandos(&self) -> impl Iterator<Item = (&str, &str, bool)> {
        self.deteccion
            .comandos
            .iter()
            .map(|c| (c.etiqueta.as_str(), c.linea.as_str(), false))
            .chain(
                self.propios
                    .iter()
                    .map(|c| (c.etiqueta.as_str(), c.linea.as_str(), true)),
            )
    }

    pub(super) fn existe_comando(&self, linea: &str) -> bool {
        self.comandos().any(|(_, l, _)| l == linea)
    }

    pub(super) fn comando_activo(&self) -> Option<&str> {
        self.comando
            .as_deref()
            .filter(|c| self.existe_comando(c))
            .or(self.comandos().next().map(|(_, l, _)| l))
    }

    pub(super) fn corriendo(&self) -> bool {
        self.pgid.is_some()
    }

    pub(super) fn esperando(&self) -> bool {
        matches!(self.estado, Estado::Reintentando(_))
    }

    /// Dirección para abrir en el navegador: la que dijo el proceso o, si no, el
    /// primer puerto en el que escucha.
    pub(super) fn direccion(&self) -> Option<String> {
        self.url.clone().or_else(|| {
            self.medidas
                .puertos
                .first()
                .map(|p| format!("http://localhost:{p}"))
        })
    }

    pub(super) fn agregar_linea(&mut self, texto: String, tipo: TipoLinea) -> usize {
        let mut descartadas = 0;
        if self.lineas.len() >= MAX_LINEAS {
            descartadas = MAX_LINEAS / 10;
            self.lineas.drain(..descartadas);
            self.base += descartadas;
            self.recontar();
        }
        let largo = texto.len();
        let resaltado = match tipo {
            TipoLinea::Sistema => Resaltado::default(),
            _ => resaltado::analizar(&texto),
        };
        if tipo != TipoLinea::Sistema {
            match resaltado.nivel {
                Nivel::Error => self.errores += 1,
                Nivel::Aviso => self.avisos += 1,
                Nivel::Normal => {}
            }
        }
        self.lineas.push(Linea {
            texto: texto.into(),
            tipo,
            resaltado,
            hora: formato::hora_local(SystemTime::now()).into(),
        });
        if self
            .lineas
            .get(self.mas_larga)
            .is_none_or(|l| largo > l.texto.len())
        {
            self.mas_larga = self.lineas.len() - 1;
        }
        descartadas
    }

    fn recontar(&mut self) {
        self.mas_larga = self
            .lineas
            .iter()
            .enumerate()
            .max_by_key(|(_, l)| l.texto.len())
            .map_or(0, |(i, _)| i);
        self.errores = 0;
        self.avisos = 0;
        for l in &self.lineas {
            match l.nivel() {
                Some(Nivel::Error) => self.errores += 1,
                Some(Nivel::Aviso) => self.avisos += 1,
                _ => {}
            }
        }
    }

    pub(super) fn limpiar(&mut self) {
        self.base += self.lineas.len();
        self.lineas.clear();
        self.mas_larga = 0;
        self.errores = 0;
        self.avisos = 0;
        self.sin_leer = (0, 0);
        self.puerto_ocupado = None;
        self.falta_programa = None;
    }

    pub(super) fn guardado(&self) -> ProyectoGuardado {
        ProyectoGuardado {
            ruta: self.ruta.clone(),
            comando: self.comando.clone(),
            alias: self.alias.clone().filter(|a| !a.trim().is_empty()),
            propios: self.propios.clone(),
            entorno: self.entorno.clone(),
            reinicio_automatico: self.reinicio_automatico,
            al_abrir: self.al_abrir,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum TipoAviso {
    Info,
    Exito,
    Alerta,
}

impl TipoAviso {
    pub(super) fn color(&self) -> u32 {
        match self {
            TipoAviso::Info => color::ACENTO,
            TipoAviso::Exito => color::VERDE,
            TipoAviso::Alerta => color::AMARILLO,
        }
    }
}

pub(super) struct Aviso {
    pub(super) texto: SharedString,
    pub(super) tipo: TipoAviso,
}

/// El formulario para escribir un comando propio.
pub(super) struct Formulario {
    pub(super) proyecto: usize,
    /// Línea del comando que se está editando, si no es uno nuevo.
    pub(super) original: Option<String>,
    pub(super) error: Option<SharedString>,
}

#[derive(Clone, Copy)]
pub(super) enum OpcionProyecto {
    Reinicio,
    AlAbrir,
}

#[derive(Clone, Copy)]
pub(super) enum Abrir {
    Carpeta,
    Terminal,
    Editor,
}

/// Nombre corto para un comando escrito a mano: sin el gestor ni `run`.
pub(super) fn etiqueta_de(linea: &str) -> String {
    let palabras: Vec<&str> = linea.split_whitespace().collect();
    let sin_gestor = match palabras.as_slice() {
        [g, "run", resto @ ..]
            if !resto.is_empty() && ["npm", "pnpm", "yarn", "bun"].contains(g) =>
        {
            resto
        }
        todo => todo,
    };
    recortar(&sin_gestor.join(" "), 24)
}

pub(super) fn recortar(texto: &str, maximo: usize) -> String {
    if texto.chars().count() <= maximo {
        texto.to_string()
    } else {
        let corto: String = texto.chars().take(maximo - 1).collect();
        format!("{}…", corto.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etiquetas_de_comandos_propios() {
        assert_eq!(
            etiqueta_de("pnpm run dev -- --port 4000"),
            "dev -- --port 4000"
        );
        assert_eq!(etiqueta_de("docker compose up db"), "docker compose up db");
        assert_eq!(
            etiqueta_de("python3 -m http.server 8000 --bind 127.0.0.1"),
            "python3 -m http.server…"
        );
    }

    #[test]
    fn filtros_por_nivel() {
        let linea = |texto: &str, tipo| Linea {
            texto: texto.to_string().into(),
            tipo,
            resaltado: resaltado::analizar(texto),
            hora: "".into(),
        };
        let error = linea("error: boom", TipoLinea::Normal);
        let aviso = linea("warning: hmm", TipoLinea::Normal);
        let normal = linea("todo bien", TipoLinea::Normal);
        let sistema = linea("$ error", TipoLinea::Sistema);
        assert!(Filtro::Errores.deja(&error) && !Filtro::Errores.deja(&aviso));
        assert!(Filtro::Avisos.deja(&aviso) && !Filtro::Avisos.deja(&normal));
        assert!(Filtro::Errores.deja(&sistema));
    }
}
