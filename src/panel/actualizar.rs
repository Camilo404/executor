//! Buscar versiones nuevas, descargarlas, instalarlas (en una terminal con
//! pacman en Linux; sola en Windows) y reiniciar Executor para usarlas.

use std::{
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};

use gpui::{Context, Task};

use super::{Panel, modelo::*};
use crate::{
    actualizacion::{self, Release},
    idioma::t,
    proceso, tr,
};

/// La primera búsqueda espera un poco, para no competir con el arranque.
const PRIMERA_BUSQUEDA: Duration = Duration::from_secs(10);
const ENTRE_BUSQUEDAS: Duration = Duration::from_secs(6 * 60 * 60);
/// Cuánto se espera a que la terminal termine de instalar.
#[cfg(unix)]
const ESPERA_TERMINAL: Duration = Duration::from_secs(15 * 60);

impl Panel {
    /// Busca sola cada pocas horas, solo si corre el binario del paquete: a
    /// quien la ejecuta con `cargo run` no le sirve el paquete publicado.
    pub(super) fn buscar_actualizaciones_de_vez_en_cuando(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            if !actualizacion::buscar_sola() {
                return;
            }
            cx.background_executor().timer(PRIMERA_BUSQUEDA).await;
            loop {
                let resultado = cx
                    .background_executor()
                    .spawn(async { actualizacion::buscar() })
                    .await;
                if this
                    .update(cx, |this, cx| this.al_buscar(resultado, false, cx))
                    .is_err()
                {
                    break;
                }
                cx.background_executor().timer(ENTRE_BUSQUEDAS).await;
            }
        })
    }

    /// Desde la paleta: busca ya y cuenta el resultado, sea cual sea.
    pub(super) fn buscar_actualizaciones(&mut self, cx: &mut Context<Self>) {
        self.avisar(
            t("Buscando actualizaciones…", "Looking for updates…"),
            TipoAviso::Info,
            cx,
        );
        cx.spawn(async move |this, cx| {
            let resultado = cx
                .background_executor()
                .spawn(async { actualizacion::buscar() })
                .await;
            this.update(cx, |this, cx| this.al_buscar(resultado, true, cx))
                .ok();
        })
        .detach();
    }

    /// Lo que encontró una búsqueda. Si la hizo el usuario, se le dice siempre;
    /// si fue automática, solo se muestra una versión nueva (los errores de red
    /// de fondo no interesan).
    fn al_buscar(
        &mut self,
        resultado: Result<Option<Release>, String>,
        pedida: bool,
        cx: &mut Context<Self>,
    ) {
        match resultado {
            Ok(Some(release)) => {
                let version = release.version.clone();
                // Si ya se está instalando esa misma versión, no se empieza de nuevo.
                let misma = self
                    .actualizacion
                    .as_ref()
                    .is_some_and(|a| a.release.version == version);
                if !misma {
                    self.actualizacion = Some(Actualizacion {
                        release,
                        estado: EstadoActualizacion::Disponible,
                    });
                    // Lo que estaba bajando o instalando era de otra versión.
                    self._actualizacion = None;
                }
                if pedida {
                    self.actualizacion_oculta = None;
                    self.avisar(
                        tr!(
                            "Hay una versión nueva: {version}",
                            "A new version is out: {version}"
                        ),
                        TipoAviso::Exito,
                        cx,
                    );
                }
            }
            Ok(None) if pedida => self.avisar(
                tr!(
                    "Tienes la última versión ({})",
                    "You have the latest version ({})",
                    actualizacion::VERSION
                ),
                TipoAviso::Exito,
                cx,
            ),
            Err(e) if pedida => self.avisar(e, TipoAviso::Alerta, cx),
            _ => {}
        }
        cx.notify();
    }

    /// Esconde el aviso de esta versión hasta que salga otra.
    pub(super) fn ocultar_actualizacion(&mut self, cx: &mut Context<Self>) {
        if let Some(a) = &self.actualizacion {
            self.actualizacion_oculta = Some(a.release.version.clone());
            cx.notify();
        }
    }

    /// Descarga el paquete y abre la terminal que lo instala.
    pub(super) fn actualizar(&mut self, cx: &mut Context<Self>) {
        let Some(a) = &mut self.actualizacion else {
            return;
        };
        match &a.estado {
            EstadoActualizacion::Descargando | EstadoActualizacion::Instalada => return,
            // Ya descargado: solo hace falta otra terminal.
            EstadoActualizacion::Instalando(paquete) => {
                let paquete = paquete.clone();
                self.instalar(paquete, cx);
                return;
            }
            EstadoActualizacion::Disponible | EstadoActualizacion::Error(_) => {}
        }
        a.estado = EstadoActualizacion::Descargando;
        let release = a.release.clone();
        self._actualizacion = Some(cx.spawn(async move |this, cx| {
            let resultado = cx
                .background_executor()
                .spawn(async move { actualizacion::descargar(&release, &actualizacion::carpeta()) })
                .await;
            this.update(cx, |this, cx| match resultado {
                Ok(paquete) => this.instalar(paquete, cx),
                Err(e) => this.fallo_actualizacion(e, cx),
            })
            .ok();
        }));
        cx.notify();
    }

    fn fallo_actualizacion(&mut self, error: String, cx: &mut Context<Self>) {
        if let Some(a) = &mut self.actualizacion {
            a.estado = EstadoActualizacion::Error(error);
        }
        cx.notify();
    }

    /// Abre la terminal con `sudo pacman -U` y espera a que deje la marca de
    /// que instaló.
    #[cfg(unix)]
    fn instalar(&mut self, paquete: PathBuf, cx: &mut Context<Self>) {
        use crate::sistema;
        use std::{fs, time::Instant};
        let Some(a) = &mut self.actualizacion else {
            return;
        };
        let dir = actualizacion::carpeta();
        let version = a.release.version.clone();
        let marca = actualizacion::marca_instalada(&dir, &version);
        let _ = fs::remove_file(&marca);
        let orden = actualizacion::orden_instalar(&paquete, &marca, &version);
        if let Err(e) = sistema::en_terminal(&dir, &orden) {
            a.estado = EstadoActualizacion::Error(e);
            cx.notify();
            return;
        }
        a.estado = EstadoActualizacion::Instalando(paquete);
        self._actualizacion = Some(cx.spawn(async move |this, cx| {
            let hasta = Instant::now() + ESPERA_TERMINAL;
            let instalada = loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if marca.exists() {
                    break true;
                }
                if Instant::now() >= hasta {
                    break false;
                }
            };
            this.update(cx, |this, cx| this.fin_instalacion(instalada, cx))
                .ok();
        }));
        cx.notify();
    }

    /// Pone el `.exe` descargado en lugar del instalado. No hace falta
    /// terminal ni permisos: está en la carpeta de programas del usuario.
    #[cfg(windows)]
    fn instalar(&mut self, paquete: PathBuf, cx: &mut Context<Self>) {
        let Some(a) = &mut self.actualizacion else {
            return;
        };
        a.estado = EstadoActualizacion::Instalando(paquete.clone());
        self._actualizacion = Some(cx.spawn(async move |this, cx| {
            let resultado = cx
                .background_executor()
                .spawn(async move {
                    actualizacion::reemplazar_binario(&paquete, &actualizacion::ruta_instalada())
                })
                .await;
            this.update(cx, |this, cx| match resultado {
                Ok(()) => this.fin_instalacion(true, cx),
                Err(e) => this.fallo_actualizacion(e, cx),
            })
            .ok();
        }));
        cx.notify();
    }

    fn fin_instalacion(&mut self, instalada: bool, cx: &mut Context<Self>) {
        let Some(a) = &mut self.actualizacion else {
            return;
        };
        if instalada {
            a.estado = EstadoActualizacion::Instalada;
            let version = a.release.version.clone();
            self.avisar(
                tr!(
                    "Executor {version} instalado: reinicia para usarlo",
                    "Executor {version} installed: restart to use it"
                ),
                TipoAviso::Exito,
                cx,
            );
        } else {
            // Se cerró la terminal sin instalar, o pasó demasiado tiempo.
            a.estado = EstadoActualizacion::Disponible;
        }
        cx.notify();
    }

    /// Deja de esperar a la terminal: la versión vuelve a estar disponible.
    pub(super) fn cancelar_actualizacion(&mut self, cx: &mut Context<Self>) {
        if let Some(a) = &mut self.actualizacion {
            a.estado = EstadoActualizacion::Disponible;
        }
        self._actualizacion = None;
        cx.notify();
    }

    /// Cuántos proyectos detiene un reinicio.
    pub(super) fn en_marcha(&self) -> usize {
        self.proyectos
            .iter()
            .filter(|p| p.corriendo() || p.esperando())
            .count()
    }

    /// Cierra Executor y abre la versión instalada. Si hay proyectos en
    /// marcha, el primer clic pide confirmación: reiniciar los detiene.
    pub(super) fn reiniciar_app(&mut self, cx: &mut Context<Self>) {
        if self.en_marcha() > 0 && !self.confirmar_reinicio {
            self.confirmar_reinicio = true;
            self._confirmar_reinicio = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(4)).await;
                this.update(cx, |this, cx| {
                    this.confirmar_reinicio = false;
                    cx.notify();
                })
                .ok();
            }));
            cx.notify();
            return;
        }
        self.confirmar_reinicio = false;
        self.guardar(cx);
        // Antes de abrir la nueva: que no encuentre los puertos ocupados.
        proceso::detener_al_salir();
        let instalada = actualizacion::ruta_instalada();
        let binario = if instalada.exists() {
            instalada
        } else {
            std::env::current_exe().unwrap_or_default()
        };
        let mut nueva = Command::new(&binario);
        nueva
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // Que no dependa de esta: ni su grupo de procesos ni su consola.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut nueva, 0);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(
            &mut nueva,
            windows_sys::Win32::System::Threading::DETACHED_PROCESS,
        );
        let nueva = nueva.spawn();
        match nueva {
            Ok(_) => cx.quit(),
            Err(e) => self.avisar(
                tr!(
                    "No se pudo abrir {}: {e}",
                    "Could not open {}: {e}",
                    binario.display()
                ),
                TipoAviso::Alerta,
                cx,
            ),
        }
    }
}
