use gpui::Context;

use super::{Panel, modelo::*};
use crate::{
    idioma::t,
    sistema::git::{self, Estado},
    tr,
};

impl Panel {
    pub(super) fn poner_estado_git(&mut self, id: usize, estado: Option<Estado>) -> bool {
        let Some(p) = self.proyecto_mut(id) else {
            return false;
        };
        let (cambios, sincronia) = match estado {
            Some(e) => (Some(e.cambios), e.sincronia),
            None => (None, None),
        };
        let cambio = p.cambios != cambios || p.sincronia != sincronia;
        p.cambios = cambios;
        p.sincronia = sincronia;
        cambio
    }

    pub(super) fn rutas_git(&self, id: usize) -> RutasGit {
        RutasGit {
            todas: self
                .proyectos
                .iter()
                .map(|p| (p.id, p.ruta.clone()))
                .collect(),
            id,
        }
    }

    pub(super) fn refrescar_git_actual(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.actual().filter(|p| p.rama.is_some()).map(|p| p.id) else {
            return;
        };
        let rutas = self.rutas_git(id);
        cx.spawn(async move |this, cx| {
            let lectura = cx
                .background_executor()
                .spawn(async move { rutas.leer() })
                .await;
            this.update(cx, |this, cx| this.aplicar_git(lectura, cx))
                .ok();
        })
        .detach();
    }

    pub(super) fn aplicar_git(&mut self, lectura: LecturaGit, cx: &mut Context<Self>) {
        for (pid, rama) in lectura.ramas {
            if let Some(p) = self.proyecto_mut(pid) {
                p.rama = rama;
            }
        }
        if let Some(estado) = lectura.estado {
            self.poner_estado_git(lectura.id, estado);
        }
        cx.notify();
    }

    pub(super) fn buscar_cambios(&mut self, id: usize, avisar: bool, cx: &mut Context<Self>) {
        let Some(p) = self
            .proyecto_mut(id)
            .filter(|p| p.rama.is_some() && !p.git_ocupado)
        else {
            return;
        };
        p.git_ocupado = true;
        let ruta = p.ruta.clone();
        if avisar {
            self.avisar(
                t(
                    "Buscando cambios en el remoto…",
                    "Looking for changes on the remote…",
                ),
                TipoAviso::Info,
                cx,
            );
        }
        cx.notify();
        let rutas = self.rutas_git(id);
        cx.spawn(async move |this, cx| {
            let (resultado, lectura) = cx
                .background_executor()
                .spawn(async move {
                    let resultado = git::buscar(&ruta);
                    (resultado, rutas.leer())
                })
                .await;
            this.update(cx, |this, cx| {
                if let Some(p) = this.proyecto_mut(id) {
                    p.git_ocupado = false;
                }
                this.aplicar_git(lectura, cx);
                this.refrescar_ramas_abiertas(id, cx);
                match resultado {
                    Ok(()) if avisar => {
                        let texto = match this.proyecto(id).and_then(|p| p.sincronia.clone()) {
                            Some(s) if s.por_traer > 0 => tr!(
                                "Hay {} por traer de {}",
                                "{} to pull from {}",
                                plural_commits(s.por_traer),
                                s.remota
                            ),
                            Some(s) => tr!("Al día con {}", "Up to date with {}", s.remota),
                            None => t("Sin cambios", "No changes").into(),
                        };
                        this.avisar(texto, TipoAviso::Exito, cx);
                    }
                    Ok(()) => {}
                    Err(e) if avisar => this.avisar(
                        tr!(
                            "No se pudo buscar cambios: {e}",
                            "Couldn't look for changes: {e}"
                        ),
                        TipoAviso::Alerta,
                        cx,
                    ),
                    Err(_) => {}
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn traer_cambios(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(p) = self
            .proyecto_mut(id)
            .filter(|p| p.rama.is_some() && !p.git_ocupado)
        else {
            return;
        };
        p.git_ocupado = true;
        let ruta = p.ruta.clone();
        let corriendo = p.corriendo();
        let remota = p.sincronia.as_ref().map(|s| s.remota.clone());
        let desde = remota
            .clone()
            .unwrap_or_else(|| t("el remoto", "the remote").into());
        self.avisar(
            tr!("Trayendo cambios de {desde}…", "Pulling from {desde}…"),
            TipoAviso::Info,
            cx,
        );
        cx.notify();
        let rutas = self.rutas_git(id);
        cx.spawn(async move |this, cx| {
            let (resultado, lectura) = cx
                .background_executor()
                .spawn(async move {
                    let resultado = git::traer(&ruta);
                    (resultado, rutas.leer())
                })
                .await;
            this.update(cx, |this, cx| {
                if let Some(p) = this.proyecto_mut(id) {
                    p.git_ocupado = false;
                }
                this.aplicar_git(lectura, cx);
                let traido = match resultado {
                    Ok(t) => t,
                    Err(e) => {
                        this.avisar(
                            tr!("No se pudo traer: {e}", "Couldn't pull: {e}"),
                            TipoAviso::Alerta,
                            cx,
                        );
                        return;
                    }
                };
                if traido.commits == 0 {
                    this.avisar(
                        tr!("Ya estaba al día con {desde}", "Already up to date with {desde}"),
                        TipoAviso::Exito,
                        cx,
                    );
                    return;
                }
                let resumen = tr!(
                    "Llegaron {} de {desde} ({} archivos)",
                    "Pulled {} from {desde} ({} files)",
                    plural_commits(traido.commits),
                    traido.archivos.len()
                );
                this.linea_de_sistema(id, format!("⇣ {resumen}"));
                let dependencias = traido.dependencias();
                if !dependencias.is_empty() {
                    let cuales = dependencias.join(", ");
                    this.linea_de_sistema(
                        id,
                        tr!(
                            "Cambiaron las dependencias ({cuales}): instálalas antes de reiniciar",
                            "The dependencies changed ({cuales}): install them before restarting"
                        ),
                    );
                    this.avisar(
                        tr!(
                            "{resumen}. Cambiaron las dependencias ({cuales}): instálalas antes de reiniciar",
                            "{resumen}. The dependencies changed ({cuales}): install them before restarting"
                        ),
                        TipoAviso::Alerta,
                        cx,
                    );
                } else if corriendo {
                    this.avisar(
                        tr!(
                            "{resumen}. Sigue en marcha con lo nuevo: reinícialo si no recarga solo",
                            "{resumen}. It keeps running with the new code: restart it if it doesn't reload"
                        ),
                        TipoAviso::Exito,
                        cx,
                    );
                } else {
                    this.avisar(resumen, TipoAviso::Exito, cx);
                }
            })
            .ok();
        })
        .detach();
    }
}

fn plural_commits(n: usize) -> String {
    crate::formato::plural(n, "commit", "commits")
}

pub(super) struct RutasGit {
    todas: Vec<(usize, std::path::PathBuf)>,
    id: usize,
}

pub(super) struct LecturaGit {
    ramas: Vec<(usize, Option<String>)>,
    estado: Option<Option<Estado>>,
    id: usize,
}

impl RutasGit {
    pub(super) fn leer(self) -> LecturaGit {
        let estado = self
            .todas
            .iter()
            .find(|(pid, _)| *pid == self.id)
            .map(|(_, ruta)| git::estado(ruta));
        let ramas = self
            .todas
            .into_iter()
            .map(|(pid, ruta)| (pid, git::rama(&ruta)))
            .collect();
        LecturaGit {
            ramas,
            estado,
            id: self.id,
        }
    }
}
