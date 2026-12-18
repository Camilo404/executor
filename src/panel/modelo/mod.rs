//! Los datos del panel: cada proyecto con su estado, sus medidas y su
//! [`Registro`] de salida. Aquí no se dibuja nada.

mod registro;

pub(super) use registro::{Filtro, Linea, Registro, TipoLinea};

use std::{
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
    /// En marcha, esperando la señal de que ya atiende (ver [`Senal`]).
    Iniciando,
    Ejecutando,
    Deteniendo,
    Termino(Fin),
    Error(String),
    /// Se cayó y vuelve a arrancar en ese momento.
    Reintentando(Instant),
    /// Espera a que esté lista la dependencia de ese nombre para arrancar
    /// (ver `panel/dependencias.rs`).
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

    /// Cada cuánto late el punto de estado, si late.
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

/// El enlace público de un proyecto: el túnel en marcha y lo que dijo.
pub(super) struct Tunel {
    pub(super) pgid: i32,
    pub(super) puerto: u16,
    /// La URL pública, cuando la herramienta la dice.
    pub(super) url: Option<String>,
    /// cloudflared o ngrok, cuando se sabe cuál.
    pub(super) herramienta: Option<&'static str>,
    /// Las últimas líneas de su salida, por si falla.
    pub(super) ultimas: VecDeque<String>,
    pub(super) _lector: Task<()>,
}

/// La ventana «Puertos en uso», mientras está abierta.
pub(super) struct MapaPuertos {
    /// Lo que escucha, de menor a mayor puerto; `None` hasta la primera mirada.
    pub(super) filas: Option<Vec<crate::sistema::Escucha>>,
    /// El pid al que se le pidió cerrar y espera el segundo clic.
    pub(super) confirmar: Option<i32>,
    /// Vuelve a mirar cada poco; se cancela al cerrar la ventana.
    pub(super) _repaso: Task<()>,
}

/// El puerto que usa un proyecto en lugar del suyo, que estaba ocupado. Vale
/// mientras siga con el mismo comando.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OtroPuerto {
    pub(super) ocupado: u16,
    pub(super) nuevo: u16,
    pub(super) comando: String,
}

/// Cómo acabó la última ejecución.
pub(super) struct Ultima {
    pub(super) cuando: Instant,
    pub(super) duro: Duration,
    pub(super) estado: Estado,
}

/// Cuántas muestras de CPU y memoria se guardan para las minigráficas (una por segundo).
pub(super) const MUESTRAS: usize = 32;

/// Lo que se ve de una ejecución en curso: consumo y puertos.
#[derive(Default)]
pub(super) struct Medidas {
    pub(super) uso: Option<Uso>,
    pub(super) cpu: Option<f32>,
    pub(super) medido: Option<Instant>,
    pub(super) puertos: Vec<u16>,
    /// Las últimas [`MUESTRAS`] de CPU (%) y memoria (bytes), de la más vieja a la más nueva.
    pub(super) historial: VecDeque<(f32, u64)>,
}

impl Medidas {
    pub(super) fn anotar(&mut self, cpu: f32, memoria: u64) {
        if self.historial.len() == MUESTRAS {
            self.historial.pop_front();
        }
        self.historial.push_back((cpu, memoria));
    }

    /// El máximo de memoria del historial, para saber si sube.
    pub(super) fn pico_memoria(&self) -> Option<u64> {
        self.historial.iter().map(|(_, m)| *m).max()
    }

    /// Alturas (de 0 a 1) de la minigráfica de CPU: sobre un mínimo del 20 %
    /// (o su máximo, si lo pasa), para que se vea la actividad sin que el ruido
    /// parezca un pico.
    pub(super) fn curva_cpu(&self) -> Vec<f32> {
        let tope = self.historial.iter().map(|(c, _)| *c).fold(20., f32::max);
        self.historial.iter().map(|(c, _)| c / tope).collect()
    }

    /// Alturas (de 0 a 1) de la minigráfica de memoria: entre su mínimo y su
    /// máximo, para que se note si crece. Si casi no cambia (o todo es 0), queda
    /// plana a media altura.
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
    /// En las entradas que corren otro comando de la misma carpeta, lo que las
    /// distingue (en grupos e historial). La primera de cada carpeta no tiene.
    pub(super) clave: Option<String>,
    pub(super) carpeta: SharedString,
    pub(super) alias: Option<String>,
    pub(super) deteccion: Deteccion,
    pub(super) propios: Vec<ComandoPropio>,
    /// Comando elegido a mano; si es `None` se usa el primero disponible.
    pub(super) comando: Option<String>,
    pub(super) entorno: String,
    /// Archivos `.env` elegidos, que se cargan antes de `entorno`.
    pub(super) archivos_entorno: Vec<String>,
    /// Cuándo está listo, como se escribió en los ajustes (ver [`Senal::leer`]).
    pub(super) listo: String,
    /// Lo que arranca antes, como se escribió en los ajustes: `db, migraciones`.
    pub(super) despues_de: String,
    pub(super) reinicio_automatico: bool,
    pub(super) al_abrir: bool,
    pub(super) al_guardar: bool,
    /// Vigila la carpeta mientras `al_guardar` y el proceso está en marcha (o
    /// se cayó solo): la tarea recibe los cambios y lo reinicia.
    pub(super) _vigia: Option<(crate::vigia::Vigia, Task<()>)>,
    pub(super) estado: Estado,
    pub(super) registro: Registro,
    /// Errores y avisos que llegaron sin que nadie mirara.
    pub(super) sin_leer: (usize, usize),
    pub(super) url: Option<String>,
    /// El proceso avisó de que un puerto está ocupado (con el número si se supo).
    pub(super) puerto_ocupado: Option<Option<u16>>,
    /// El shell no encontró este programa (código 127).
    pub(super) falta_programa: Option<String>,
    /// Quién tiene el puerto ocupado, si es un proceso de este usuario.
    pub(super) dueno_puerto: Option<Dueno>,
    /// Otro puerto elegido en esta sesión porque el suyo estaba ocupado.
    pub(super) otro_puerto: Option<OtroPuerto>,
    /// Su enlace público, si se abrió uno.
    pub(super) tunel: Option<Tunel>,
    pub(super) pgid: Option<i32>,
    /// Entrada estándar del proceso en marcha.
    pub(super) entrada: Option<Entrada>,
    /// Lo que se le escribió al proceso, para recuperarlo con ↑ ↓.
    pub(super) historial_entrada: Vec<String>,
    pub(super) reiniciar: bool,
    pub(super) inicio: Option<Instant>,
    /// Cuánto tardó en estar listo, si se supo.
    pub(super) listo_en: Option<Duration>,
    /// Sondas de salud seguidas que fallaron, desde que estuvo listo, y cuándo
    /// falló la primera de ellas.
    pub(super) fallos_salud: u32,
    pub(super) primer_fallo: Option<Instant>,
    /// Desde cuándo no responde a su sonda de salud, aunque siga en marcha.
    pub(super) no_responde: Option<Instant>,
    /// Cuándo llegó la última línea de salida.
    pub(super) ultima_salida: Option<Instant>,
    /// La salida dijo que empezó a compilar y todavía no que terminó.
    pub(super) compilando: bool,
    pub(super) ultima: Option<Ultima>,
    /// Cuándo y cómo terminó en la sesión anterior de Executor, si se guardó.
    pub(super) anterior: Option<(std::time::SystemTime, String)>,
    /// Rama de git de la carpeta, si está en un repositorio.
    pub(super) rama: Option<String>,
    /// Archivos con cambios sin confirmar (solo se mira en el proyecto a la vista).
    pub(super) cambios: Option<usize>,
    /// Cómo va su rama frente a la del remoto (también solo el de la vista).
    pub(super) sincronia: Option<crate::sistema::git::Sincronia>,
    /// Hay un fetch o un pull en marcha.
    pub(super) git_ocupado: bool,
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

    /// Cuándo está listo: lo de los ajustes o, si está vacío, lo de `executor.toml`.
    /// Si espera el puerto que estaba ocupado, espera el que se usa en su lugar.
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

    /// El puerto en que debería escuchar, si se sabe: el que usa en lugar del
    /// suyo, el de «Listo cuando», `PORT` en sus variables, o lo que dice su
    /// comando (ver [`crate::deteccion::puerto::de_la_linea`]).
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

    /// Los nombres de lo que arranca antes: los de los ajustes o, si no hay,
    /// los de `executor.toml`.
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

    /// Los archivos `.env` que se cargan: los de `executor.toml` y los elegidos.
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

    /// ¿Lleva variables de entorno, escritas a mano o de archivos?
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

    /// Sin proceso pero activo: espera un reinicio automático o a sus dependencias.
    pub(super) fn esperando(&self) -> bool {
        matches!(self.estado, Estado::Reintentando(_) | Estado::EnEspera(_))
    }

    /// Cancela el reinicio automático pendiente y empieza la cuenta de caídas
    /// de cero (el aviso en el registro lo pone `Panel::cancelar_reintento`).
    pub(super) fn cancelar_reintento(&mut self) {
        self._reintento = None;
        self.reintentos = 0;
        self.estado = Estado::Detenido;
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

    /// Vacía el registro y olvida lo que se dedujo de él.
    pub(super) fn limpiar(&mut self) {
        self.registro.limpiar();
        self.sin_leer = (0, 0);
        self.puerto_ocupado = None;
        self.dueno_puerto = None;
        self.falta_programa = None;
    }

    /// ¿Hay algo de esta sesión que guardar en su historial?
    pub(super) fn corrio_en_esta_sesion(&self) -> bool {
        self.ultima.is_some() || self.corriendo()
    }

    /// Las últimas líneas del registro y cómo acabó, para guardarlas en disco.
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

    /// Pone al principio del registro lo que quedó de la sesión anterior, con
    /// una línea que marca dónde acaba.
    pub(super) fn cargar_historial(&mut self) {
        let Some(anterior) =
            historial::leer(&self.ruta, self.clave.as_deref()).filter(|a| !a.lineas.is_empty())
        else {
            return;
        };
        for l in anterior.lineas {
            let tipo = match l.tipo {
                historial::Tipo::Normal => TipoLinea::Normal,
                historial::Tipo::Error => TipoLinea::Error,
                historial::Tipo::Sistema => TipoLinea::Sistema,
            };
            let resaltado = match tipo {
                TipoLinea::Sistema => Default::default(),
                _ => crate::salida::resaltado::analizar(&l.texto),
            };
            self.registro
                .agregar_linea(Linea::analizada(l.texto, tipo, resaltado, l.hora.into()));
        }
        let cuando = crate::formato::fecha_corta(anterior.cuando);
        self.registro.agregar(
            tr!(
                "── Hasta aquí, la sesión anterior · {cuando} · {} ──",
                "── End of the previous session · {cuando} · {} ──",
                anterior.como
            ),
            TipoLinea::Sistema,
        );
        self.anterior = Some((anterior.cuando, anterior.como));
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

/// Proyectos que se arrancan juntos y en orden.
pub(super) struct Grupo {
    pub(super) id: usize,
    pub(super) nombre: String,
    /// Ids de sus proyectos, en el orden de arranque.
    pub(super) miembros: Vec<usize>,
    pub(super) arranque: Option<Arranque>,
}

/// Un grupo que está arrancando: va por `paso`, esperando a que esté listo.
pub(super) struct Arranque {
    pub(super) paso: usize,
    /// Si ya se lanzó el proyecto de `paso`: si deja de correr, falló.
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

/// El grupo que se está editando en su ventana.
pub(super) struct EditorGrupo {
    pub(super) id: usize,
    /// El primer clic en «Eliminar» pide confirmación.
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

/// La paleta de comandos abierta.
pub(super) struct Paleta {
    /// Posición elegida en la lista filtrada.
    pub(super) elegido: usize,
    pub(super) scroll: gpui::UniformListScrollHandle,
    /// Lo que se ve: se calcula al escribir y en cada dibujo, y Enter o un clic
    /// actúan sobre esto, aunque mientras tanto cambie el estado de un proyecto.
    pub(super) resultados: std::rc::Rc<Vec<Resultado>>,
    pub(super) modo: ModoPaleta,
}

/// Qué lista la paleta.
#[derive(Clone, Default)]
pub(super) enum ModoPaleta {
    /// Proyectos y acciones.
    #[default]
    General,
    /// Los comandos de un proyecto, para elegir cuál se ejecuta, y lo que se
    /// hace con ellos (agregar, editar, borrar, otro a la vez, volver a detectar).
    Comandos { proyecto: usize },
    /// Las ramas de git de un proyecto, para cambiar a una.
    Ramas {
        proyecto: usize,
        ramas: std::rc::Rc<Vec<crate::sistema::git::Rama>>,
    },
}

/// Una entrada de la paleta que encaja con la consulta, con las letras que coinciden.
pub(super) struct Resultado {
    pub(super) entrada: EntradaPaleta,
    pub(super) rangos: Vec<std::ops::Range<usize>>,
}

/// Lo que hace una entrada de la paleta.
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
    /// Abre la lista de ramas del proyecto a la vista.
    Ramas,
    /// Abre la lista de comandos del proyecto a la vista.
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
    /// Cambia (o, con `crear`, crea y cambia) a la rama `nombre`.
    CambiarRama {
        proyecto: usize,
        nombre: String,
        crear: bool,
    },
    /// Otra entrada de la misma carpeta, con otro comando, a la vez.
    OtroALaVez(usize),
    ArrancarGrupo(usize),
    DetenerGrupo(usize),
    EditarGrupo(usize),
    /// Cambia el idioma; `None` vuelve al del sistema.
    Idioma(Option<crate::idioma::Idioma>),
    BuscarActualizaciones,
    Actualizar,
    ReiniciarApp,
}

/// Una versión nueva de Executor y en qué punto está su instalación.
pub(super) struct Actualizacion {
    pub(super) release: crate::actualizacion::Release,
    pub(super) estado: EstadoActualizacion,
}

#[derive(Clone, PartialEq)]
pub(super) enum EstadoActualizacion {
    Disponible,
    Descargando,
    /// La terminal está abierta con `sudo pacman -U` para este paquete.
    Instalando(std::path::PathBuf),
    /// Ya está instalada: falta reiniciar.
    Instalada,
    Error(String),
}

/// Una fila de la paleta.
pub(super) struct EntradaPaleta {
    pub(super) titulo: String,
    pub(super) detalle: SharedString,
    /// Proyecto al que se refiere, para dibujar su avatar.
    pub(super) proyecto: Option<(SharedString, Estado)>,
    pub(super) icono: &'static str,
    pub(super) accion: AccionPaleta,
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
    AlGuardar,
}

#[derive(Clone, Copy, Debug, PartialEq)]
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
        // Sin memoria medida, o casi sin cambios: plana, nunca NaN.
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
