mod registro;

pub(super) use registro::{Filtro, Linea, Registro, TipoLinea};

use std::{
    cell::Cell,
    collections::VecDeque,
    path::PathBuf,
    time::{Duration, Instant},
};

use gpui::{SharedString, Task};

use crate::{
    config::{ComandoPropio, GrupoGuardado, MiembroGuardado, ProyectoGuardado},
    deteccion::Deteccion,
    historial,
    idioma::t,
    proceso::{Entrada, Fin},
    salida::listo::Senal,
    sistema::{Dueno, Uso},
    tr,
    ui::color,
};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Estado {
    Detenido,
    Iniciando,
    Ejecutando,
    Deteniendo,
    Termino(Fin),
    Error(String),
    Reintentando(Instant),
    EnEspera(String),
}

impl Estado {
    pub(super) fn color(&self) -> u32 {
        match self {
            Estado::Ejecutando => color::VERDE,
            Estado::Iniciando | Estado::EnEspera(_) => color::ACENTO,
            Estado::Deteniendo | Estado::Reintentando(_) => color::AMARILLO,
            Estado::Termino(Fin::Codigo(0)) | Estado::Detenido => color::TENUE,
            Estado::Termino(_) | Estado::Error(_) => color::ROJO,
        }
    }

    pub(super) fn latido(&self) -> Option<u64> {
        match self {
            Estado::Ejecutando => Some(1800),
            Estado::Iniciando | Estado::EnEspera(_) => Some(900),
            Estado::Deteniendo | Estado::Reintentando(_) => Some(700),
            _ => None,
        }
    }

    pub(super) fn texto(&self) -> String {
        match self {
            Estado::Detenido => t("Detenido", "Stopped").into(),
            Estado::Iniciando => t("Iniciando…", "Starting…").into(),
            Estado::Ejecutando => t("Ejecutando", "Running").into(),
            Estado::Deteniendo => t("Deteniendo…", "Stopping…").into(),
            Estado::Termino(Fin::Codigo(0)) => t("Terminó", "Finished").into(),
            Estado::Termino(Fin::Codigo(c)) => tr!("Falló (código {c})", "Failed (code {c})"),
            Estado::Termino(Fin::Senal(s)) => {
                tr!("Terminó por señal {s}", "Ended by signal {s}")
            }
            Estado::Error(_) => t("No se pudo iniciar", "Could not start").into(),
            Estado::EnEspera(dependencia) => {
                tr!("Espera a «{dependencia}»", "Waiting for “{dependencia}”")
            }
            Estado::Reintentando(cuando) => {
                let faltan = cuando.saturating_duration_since(Instant::now()).as_secs() + 1;
                tr!("Reinicia en {faltan}s", "Restarting in {faltan}s")
            }
        }
    }
}

pub(super) struct Tunel {
    pub(super) pgid: i32,
    pub(super) puerto: u16,
    pub(super) url: Option<String>,
    pub(super) herramienta: Option<&'static str>,
    pub(super) ultimas: VecDeque<String>,
    pub(super) _lector: Task<()>,
}

pub(super) struct MapaPuertos {
    pub(super) filas: Option<Vec<crate::sistema::Escucha>>,
    pub(super) confirmar: Option<i32>,
    pub(super) _repaso: Task<()>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OtroPuerto {
    pub(super) ocupado: u16,
    pub(super) nuevo: u16,
    pub(super) comando: String,
}

pub(super) struct Ultima {
    pub(super) cuando: Instant,
    pub(super) duro: Duration,
    pub(super) estado: Estado,
}

pub(super) const MUESTRAS: usize = 32;

#[derive(Default)]
pub(super) struct Medidas {
    pub(super) uso: Option<Uso>,
    pub(super) cpu: Option<f32>,
    pub(super) medido: Option<Instant>,
    pub(super) puertos: Vec<u16>,
    pub(super) historial: VecDeque<(f32, u64)>,
}

impl Medidas {
    pub(super) fn anotar(&mut self, cpu: f32, memoria: u64) {
        if self.historial.len() == MUESTRAS {
            self.historial.pop_front();
        }
        self.historial.push_back((cpu, memoria));
    }

    pub(super) fn pico_memoria(&self) -> Option<u64> {
        self.historial.iter().map(|(_, m)| *m).max()
    }

    pub(super) fn curva_cpu(&self) -> Vec<f32> {
        let tope = self.historial.iter().map(|(c, _)| *c).fold(20., f32::max);
        self.historial.iter().map(|(c, _)| c / tope).collect()
    }

    pub(super) fn curva_memoria(&self) -> Vec<f32> {
        let minimo = self.historial.iter().map(|(_, b)| *b).min().unwrap_or(0) as f32;
        let maximo = self.pico_memoria().unwrap_or(0) as f32;
        let rango = maximo - minimo;
        self.historial
            .iter()
            .map(|(_, b)| {
                if rango <= maximo * 0.02 {
                    0.5
                } else {
                    0.25 + 0.75 * (*b as f32 - minimo) / rango
                }
            })
            .collect()
    }
}

pub(super) struct Proyecto {
    pub(super) id: usize,
    pub(super) ruta: PathBuf,
    pub(super) clave: Option<String>,
    pub(super) carpeta: SharedString,
    pub(super) alias: Option<String>,
    pub(super) deteccion: Deteccion,
    pub(super) revision_instalar: Cell<Option<(Instant, bool)>>,
    pub(super) propios: Vec<ComandoPropio>,
    pub(super) comando: Option<String>,
    pub(super) entorno: String,
    pub(super) archivos_entorno: Vec<String>,
    pub(super) listo: String,
    pub(super) despues_de: String,
    pub(super) reinicio_automatico: bool,
    pub(super) al_abrir: bool,
    pub(super) al_guardar: bool,
    pub(super) _vigia: Option<(crate::vigia::Vigia, Task<()>)>,
    pub(super) estado: Estado,
    pub(super) registro: Registro,
    pub(super) sin_leer: (usize, usize),
    pub(super) url: Option<String>,
    pub(super) puerto_ocupado: Option<Option<u16>>,
    pub(super) falta_programa: Option<String>,
    pub(super) dueno_puerto: Option<Dueno>,
    pub(super) otro_puerto: Option<OtroPuerto>,
    pub(super) tunel: Option<Tunel>,
    pub(super) pgid: Option<i32>,
    pub(super) entrada: Option<Entrada>,
    pub(super) historial_entrada: Vec<String>,
    pub(super) reiniciar: bool,
    pub(super) inicio: Option<Instant>,
    pub(super) listo_en: Option<Duration>,
    pub(super) fallos_salud: u32,
    pub(super) primer_fallo: Option<Instant>,
    pub(super) no_responde: Option<Instant>,
    pub(super) ultima_salida: Option<Instant>,
    pub(super) compilando: bool,
    pub(super) ultima: Option<Ultima>,
    pub(super) anterior: Option<(std::time::SystemTime, String)>,
    pub(super) rama: Option<String>,
    pub(super) cambios: Option<usize>,
    pub(super) sincronia: Option<crate::sistema::git::Sincronia>,
    pub(super) git_ocupado: bool,
    pub(super) reintentos: u32,
    pub(super) medidas: Medidas,
    pub(super) _reintento: Option<Task<()>>,
    pub(super) _lector: Option<Task<()>>,
}

pub(super) struct HistorialPrevio {
    lineas: Vec<Linea>,
    cuando: std::time::SystemTime,
    como: String,
}

impl HistorialPrevio {
    pub(super) fn leer(ruta: &std::path::Path, clave: Option<&str>) -> Option<Self> {
        let anterior = historial::leer(ruta, clave).filter(|a| !a.lineas.is_empty())?;
        let lineas = anterior
            .lineas
            .into_iter()
            .map(|l| {
                let tipo = match l.tipo {
                    historial::Tipo::Normal => TipoLinea::Normal,
                    historial::Tipo::Error => TipoLinea::Error,
                    historial::Tipo::Sistema => TipoLinea::Sistema,
                };
                let resaltado = match tipo {
                    TipoLinea::Sistema => Default::default(),
                    _ => crate::salida::resaltado::analizar(&l.texto),
                };
                Linea::analizada(l.texto, tipo, resaltado, l.hora.into())
            })
            .collect();
        Some(HistorialPrevio {
            lineas,
            cuando: anterior.cuando,
            como: anterior.como,
        })
    }
}

const VIGENCIA_INSTALAR: Duration = Duration::from_secs(2);

impl Proyecto {
    pub(super) fn instalar_pendiente(&self) -> Option<&str> {
        let ahora = Instant::now();
        match self.revision_instalar.get() {
            Some((cuando, falta)) if ahora.duration_since(cuando) < VIGENCIA_INSTALAR => {
                self.deteccion.instalar.as_deref().filter(|_| falta)
            }
            _ => {
                let instalar = self.deteccion.necesita_instalar(&self.ruta);
                self.revision_instalar
                    .set(Some((ahora, instalar.is_some())));
                instalar
            }
        }
    }

    pub(super) fn nombre(&self) -> SharedString {
        match &self.alias {
            Some(a) if !a.trim().is_empty() => a.trim().to_string().into(),
            _ => self.carpeta.clone(),
        }
    }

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

    pub(super) fn senal(&self) -> Senal {
        let senal = match (&self.deteccion.repo, self.listo.trim()) {
            (Some(repo), "") => Senal::leer(repo.listo.as_deref().unwrap_or_default()),
            _ => Senal::leer(&self.listo),
        };
        match (senal, &self.otro_puerto) {
            (Senal::Puerto(p), Some(o)) if p == o.ocupado => Senal::Puerto(o.nuevo),
            (Senal::Http(url), Some(o)) => {
                Senal::Http(url.replacen(&format!(":{}", o.ocupado), &format!(":{}", o.nuevo), 1))
            }
            (senal, _) => senal,
        }
    }

    pub(super) fn puerto_esperado(&self) -> Option<u16> {
        if let Some(o) = &self.otro_puerto {
            return Some(o.nuevo);
        }
        match self.senal() {
            Senal::Puerto(n) => return Some(n),
            Senal::Http(url) => {
                let puerto = url
                    .split("://")
                    .nth(1)
                    .and_then(|r| r.split(['/', '?']).next())
                    .and_then(|a| a.rsplit_once(':'))
                    .and_then(|(_, p)| p.parse().ok());
                if puerto.is_some() {
                    return puerto;
                }
            }
            _ => {}
        }
        let (manuales, _) = crate::config::leer_entorno(&self.entorno);
        let del_repo = self
            .deteccion
            .repo
            .iter()
            .flat_map(|r| r.entorno.iter().cloned());
        let port = manuales
            .into_iter()
            .chain(del_repo)
            .find(|(clave, _)| clave == "PORT")
            .and_then(|(_, valor)| valor.parse().ok());
        port.or_else(|| {
            let linea = self.comando_activo()?;
            let guion = crate::deteccion::puerto::guion(&self.ruta, linea);
            crate::deteccion::puerto::de_la_linea(linea, guion.as_deref())
        })
    }

    pub(super) fn dependencias(&self) -> Vec<String> {
        let propias: Vec<String> = self
            .despues_de
            .split(',')
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .collect();
        if !propias.is_empty() {
            return propias;
        }
        self.deteccion
            .repo
            .as_ref()
            .map(|r| r.despues_de.clone())
            .unwrap_or_default()
    }

    pub(super) fn archivos_entorno_efectivos(&self) -> Vec<String> {
        let mut archivos: Vec<String> = self
            .deteccion
            .repo
            .iter()
            .flat_map(|r| r.archivos_entorno.iter().cloned())
            .collect();
        for a in &self.archivos_entorno {
            if !archivos.contains(a) {
                archivos.push(a.clone());
            }
        }
        archivos
    }

    pub(super) fn iniciando(&self) -> bool {
        self.estado == Estado::Iniciando
    }

    pub(super) fn con_entorno(&self) -> bool {
        !self.entorno.trim().is_empty()
            || !self.archivos_entorno_efectivos().is_empty()
            || self
                .deteccion
                .repo
                .as_ref()
                .is_some_and(|r| !r.entorno.is_empty())
    }

    pub(super) fn corriendo(&self) -> bool {
        self.pgid.is_some()
    }

    pub(super) fn esperando(&self) -> bool {
        matches!(self.estado, Estado::Reintentando(_) | Estado::EnEspera(_))
    }

    pub(super) fn cancelar_reintento(&mut self) {
        self._reintento = None;
        self.reintentos = 0;
        self.estado = Estado::Detenido;
    }

    pub(super) fn direccion(&self) -> Option<String> {
        self.url.clone().or_else(|| {
            self.medidas
                .puertos
                .first()
                .map(|p| format!("http://localhost:{p}"))
        })
    }

    pub(super) fn limpiar(&mut self) {
        self.registro.limpiar();
        self.sin_leer = (0, 0);
        self.puerto_ocupado = None;
        self.dueno_puerto = None;
        self.falta_programa = None;
    }

    pub(super) fn corrio_en_esta_sesion(&self) -> bool {
        self.ultima.is_some() || self.corriendo()
    }

    pub(super) fn para_historial(&self) -> historial::Anterior {
        let como = if self.corriendo() {
            t(
                "seguía en marcha al cerrar Executor",
                "was still running when Executor closed",
            )
            .to_string()
        } else {
            match &self.estado {
                Estado::Detenido => t("se detuvo", "stopped").into(),
                Estado::Termino(Fin::Codigo(0)) => t("terminó bien", "finished fine").into(),
                otro => otro.texto().to_lowercase(),
            }
        };
        let lineas = self.registro.lineas();
        let desde = lineas.len().saturating_sub(historial::MAX_LINEAS);
        historial::Anterior {
            cuando: std::time::SystemTime::now(),
            como,
            lineas: lineas[desde..]
                .iter()
                .map(|l| historial::Guardada {
                    tipo: match l.tipo {
                        TipoLinea::Normal => historial::Tipo::Normal,
                        TipoLinea::Error => historial::Tipo::Error,
                        TipoLinea::Sistema => historial::Tipo::Sistema,
                    },
                    hora: l.hora.to_string(),
                    texto: l.texto.to_string(),
                })
                .collect(),
        }
    }

    pub(super) fn poner_historial(&mut self, previo: Option<HistorialPrevio>) {
        let Some(previo) = previo else {
            return;
        };
        for linea in previo.lineas {
            self.registro.agregar_linea(linea);
        }
        let cuando = crate::formato::fecha_corta(previo.cuando);
        self.registro.agregar(
            tr!(
                "── Hasta aquí, la sesión anterior · {cuando} · {} ──",
                "── End of the previous session · {cuando} · {} ──",
                previo.como
            ),
            TipoLinea::Sistema,
        );
        self.anterior = Some((previo.cuando, previo.como));
    }

    pub(super) fn guardado(&self) -> ProyectoGuardado {
        ProyectoGuardado {
            ruta: self.ruta.clone(),
            clave: self.clave.clone(),
            comando: self.comando.clone(),
            alias: self.alias.clone().filter(|a| !a.trim().is_empty()),
            propios: self.propios.clone(),
            entorno: self.entorno.clone(),
            archivos_entorno: self.archivos_entorno.clone(),
            listo: self.listo.trim().to_string(),
            despues_de: self.despues_de.trim().to_string(),
            reinicio_automatico: self.reinicio_automatico,
            al_abrir: self.al_abrir,
            al_guardar: self.al_guardar,
        }
    }
}

pub(super) struct Grupo {
    pub(super) id: usize,
    pub(super) nombre: String,
    pub(super) miembros: Vec<usize>,
    pub(super) arranque: Option<Arranque>,
}

pub(super) struct Arranque {
    pub(super) paso: usize,
    pub(super) lanzado: bool,
    pub(super) inicio: Instant,
}

impl Grupo {
    pub(super) fn nombre(&self) -> SharedString {
        match self.nombre.trim() {
            "" => t("Grupo sin nombre", "Unnamed group").into(),
            nombre => nombre.to_string().into(),
        }
    }

    pub(super) fn guardado(&self, proyectos: &[Proyecto]) -> GrupoGuardado {
        GrupoGuardado {
            nombre: self.nombre.trim().to_string(),
            proyectos: self
                .miembros
                .iter()
                .filter_map(|id| proyectos.iter().find(|p| p.id == *id))
                .map(|p| match &p.clave {
                    Some(clave) => MiembroGuardado::Entrada {
                        ruta: p.ruta.clone(),
                        clave: clave.clone(),
                    },
                    None => MiembroGuardado::Ruta(p.ruta.clone()),
                })
                .collect(),
        }
    }
}

pub(super) struct EditorGrupo {
    pub(super) id: usize,
    pub(super) confirmar_borrar: bool,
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

pub(super) struct Paleta {
    pub(super) elegido: usize,
    pub(super) scroll: gpui::UniformListScrollHandle,
    pub(super) resultados: std::rc::Rc<Vec<Resultado>>,
    pub(super) modo: ModoPaleta,
}

#[derive(Clone, Default)]
pub(super) enum ModoPaleta {
    #[default]
    General,
    Comandos {
        proyecto: usize,
    },
    Ramas {
        proyecto: usize,
        ramas: std::rc::Rc<Vec<crate::sistema::git::Rama>>,
    },
}

pub(super) struct Resultado {
    pub(super) entrada: EntradaPaleta,
    pub(super) rangos: Vec<std::ops::Range<usize>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum AccionPaleta {
    IrA(usize),
    Ejecutar(usize),
    Detener(usize),
    Reiniciar(usize),
    LiberarPuerto(usize),
    Puertos,
    Compartir(usize),
    TraerCambios(usize),
    BuscarCambios(usize),
    CopiarEnlace(usize),
    CerrarEnlace(usize),
    UsarOtroPuerto(usize),
    VolverAlPuerto(usize),
    Navegador(String),
    Abrir(Abrir),
    Agregar,
    EjecutarTodos,
    DetenerTodos,
    Ajustes,
    Limpiar,
    Exportar,
    Horas,
    Notificaciones,
    Colores,
    SiguienteError,
    Atajos,
    NuevoGrupo,
    Ramas,
    Comandos,
    ElegirComando {
        proyecto: usize,
        linea: String,
    },
    NuevoComando(usize),
    EditarComando {
        proyecto: usize,
        linea: String,
    },
    BorrarComando {
        proyecto: usize,
        linea: String,
    },
    Detectar(usize),
    CambiarRama {
        proyecto: usize,
        nombre: String,
        crear: bool,
    },
    OtroALaVez(usize),
    ArrancarGrupo(usize),
    DetenerGrupo(usize),
    EditarGrupo(usize),
    Idioma(Option<crate::idioma::Idioma>),
    BuscarActualizaciones,
    Actualizar,
    ReiniciarApp,
}

pub(super) struct Actualizacion {
    pub(super) release: crate::actualizacion::Release,
    pub(super) estado: EstadoActualizacion,
}

#[derive(Clone, PartialEq)]
pub(super) enum EstadoActualizacion {
    Disponible,
    Descargando,
    Instalando(std::path::PathBuf),
    Instalada,
    Error(String),
}

pub(super) struct EntradaPaleta {
    pub(super) titulo: String,
    pub(super) detalle: SharedString,
    pub(super) proyecto: Option<(SharedString, Estado)>,
    pub(super) icono: crate::ui::Icono,
    pub(super) accion: AccionPaleta,
}

pub(super) struct Formulario {
    pub(super) proyecto: usize,
    pub(super) original: Option<String>,
    pub(super) error: Option<SharedString>,
}

#[derive(Clone, Copy)]
pub(super) enum OpcionProyecto {
    Reinicio,
    AlAbrir,
    AlGuardar,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Abrir {
    Carpeta,
    Terminal,
    Editor,
}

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
    fn el_historial_de_medidas_tiene_tope() {
        let mut m = Medidas::default();
        for i in 0..(MUESTRAS as u64 + 5) {
            m.anotar(i as f32, i * 10);
        }
        assert_eq!(m.historial.len(), MUESTRAS);
        assert_eq!(m.historial.front(), Some(&(5., 50)));
        assert_eq!(m.pico_memoria(), Some((MUESTRAS as u64 + 4) * 10));
    }

    #[test]
    fn curvas_de_las_minigraficas() {
        let mut m = Medidas::default();
        for (cpu, memoria) in [(5., 100), (10., 200), (50., 300)] {
            m.anotar(cpu, memoria);
        }
        assert_eq!(m.curva_cpu(), [0.1, 0.2, 1.]);
        assert_eq!(m.curva_memoria(), [0.25, 0.625, 1.]);
        let mut ceros = Medidas::default();
        ceros.anotar(0., 0);
        ceros.anotar(0., 0);
        assert_eq!(ceros.curva_cpu(), [0., 0.]);
        assert_eq!(ceros.curva_memoria(), [0.5, 0.5]);
    }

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
}
