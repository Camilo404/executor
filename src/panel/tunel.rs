//! El enlace público de un proyecto (ver [`crate::tunel`]): abrirlo, leer su
//! salida hasta que da la URL, copiarla y cerrarlo. Sigue abierto mientras el
//! proyecto se reinicia (la URL no cambia) y se cierra cuando se detiene.

use std::collections::VecDeque;

use futures::StreamExt;
use gpui::{ClipboardItem, Context};

use super::{Panel, modelo::*};
use crate::{
    idioma::t,
    proceso::{self, Evento},
    tr, tunel,
};

/// Líneas de la salida del túnel que se guardan para contar por qué falló.
const ULTIMAS: usize = 8;

impl Panel {
    /// El puerto local del proyecto, si ya se sabe: el de su URL o el primero
    /// en que escucha.
    fn puerto_para_compartir(p: &Proyecto) -> Option<u16> {
        let de_la_url = p.url.as_deref().and_then(|url| {
            let host = url.split("://").nth(1)?.split('/').next()?;
            host.rsplit_once(':')?.1.parse().ok()
        });
        de_la_url.or_else(|| p.medidas.puertos.first().copied())
    }

    /// ¿Se puede abrir un enlace público ahora? Hace falta que esté en marcha y
    /// saber en qué puerto escucha.
    pub(super) fn se_puede_compartir(p: &Proyecto) -> bool {
        p.corriendo() && p.tunel.is_none() && Self::puerto_para_compartir(p).is_some()
    }

    pub(super) fn compartir(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(p) = self.proyecto_mut(id) else {
            return;
        };
        if p.tunel.is_some() {
            return;
        }
        let Some(puerto) = Self::puerto_para_compartir(p).filter(|_| p.corriendo()) else {
            self.avisar(
                t(
                    "Para compartirlo tiene que estar en marcha y escuchando en un puerto",
                    "To share it, it has to be running and listening on a port",
                ),
                TipoAviso::Alerta,
                cx,
            );
            return;
        };
        let ejecucion = match proceso::iniciar(&p.ruta, &tunel::linea(puerto), &[], false) {
            Ok(e) => e,
            Err(e) => {
                self.avisar(
                    tr!(
                        "No se pudo abrir el enlace público: {e}",
                        "Could not open the public link: {e}"
                    ),
                    TipoAviso::Alerta,
                    cx,
                );
                return;
            }
        };
        let pgid = ejecucion.pgid;
        let mut eventos = ejecucion.eventos;
        let lector = cx.spawn(async move |this, cx| {
            while let Some(evento) = eventos.next().await {
                let mut lote = vec![evento];
                while let Ok(evento) = eventos.try_recv() {
                    lote.push(evento);
                }
                if this
                    .update(cx, |this, cx| this.recibir_tunel(id, pgid, lote, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        p.tunel = Some(Tunel {
            pgid,
            puerto,
            url: None,
            herramienta: None,
            ultimas: VecDeque::new(),
            _lector: lector,
        });
        cx.notify();
    }

    fn recibir_tunel(&mut self, id: usize, pgid: i32, lote: Vec<Evento>, cx: &mut Context<Self>) {
        let Some(p) = self.proyecto_mut(id) else {
            return;
        };
        // Un túnel que ya se cerró (o al que reemplazó otro) no cuenta.
        let Some(tunel) = p.tunel.as_mut().filter(|t| t.pgid == pgid) else {
            return;
        };
        let mut nueva_url = None;
        let mut fin = false;
        for evento in lote {
            match evento {
                Evento::Salida { texto, .. } => {
                    if tunel.herramienta.is_none() {
                        tunel.herramienta = tunel::herramienta(&texto);
                    }
                    if tunel.url.is_none()
                        && let Some(url) = tunel::url(&texto)
                    {
                        tunel.url = Some(url.clone());
                        nueva_url = Some(url);
                    }
                    if tunel.ultimas.len() == ULTIMAS {
                        tunel.ultimas.pop_front();
                    }
                    tunel.ultimas.push_back(texto);
                }
                Evento::Termino(_) => fin = true,
            }
        }
        if let Some(url) = nueva_url {
            let puerto = tunel.puerto;
            self.linea_de_sistema(
                id,
                tr!(
                    "Enlace público: {url} → localhost:{puerto} (cualquiera con el enlace puede abrirlo)",
                    "Public link: {url} → localhost:{puerto} (anyone with the link can open it)"
                ),
            );
        }
        if fin {
            self.tunel_terminado(id, cx);
        }
        cx.notify();
    }

    /// El túnel terminó sin que se cerrara desde Executor: se cuenta por qué.
    fn tunel_terminado(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(tunel) = self.proyecto_mut(id).and_then(|p| p.tunel.take()) else {
            return;
        };
        if tunel
            .ultimas
            .iter()
            .any(|l| l.trim() == tunel::SIN_HERRAMIENTA)
        {
            self.avisar(
                t(
                    "Para compartir hace falta cloudflared (sin cuenta) o ngrok. En Arch: sudo pacman -S cloudflared",
                    "Sharing needs cloudflared (no account) or ngrok. On Arch: sudo pacman -S cloudflared",
                ),
                TipoAviso::Alerta,
                cx,
            );
            return;
        }
        let herramienta = tunel
            .herramienta
            .unwrap_or_else(|| t("el túnel", "the tunnel"));
        if tunel.url.is_some() {
            self.linea_de_sistema(
                id,
                tr!(
                    "Se cerró el enlace público ({herramienta} terminó)",
                    "The public link closed ({herramienta} exited)"
                ),
            );
        } else {
            self.linea_de_sistema(
                id,
                tr!(
                    "No se pudo abrir el enlace público. Lo último que dijo {herramienta}:",
                    "Could not open the public link. The last thing {herramienta} said:"
                ),
            );
            for linea in tunel.ultimas {
                self.linea_de_sistema(id, format!("  {linea}"));
            }
            self.avisar(
                t(
                    "No se pudo abrir el enlace público: mira el registro",
                    "Could not open the public link: see the output",
                ),
                TipoAviso::Alerta,
                cx,
            );
        }
    }

    /// Cierra el enlace público del proyecto, si tiene uno.
    pub(super) fn cerrar_tunel(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(tunel) = self.proyecto_mut(id).and_then(|p| p.tunel.take()) else {
            return;
        };
        proceso::detener(tunel.pgid);
        if tunel.url.is_some() {
            self.linea_de_sistema(
                id,
                t("Se cerró el enlace público", "The public link was closed").into(),
            );
        }
        cx.notify();
    }

    pub(super) fn copiar_enlace(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(url) = self
            .proyecto(id)
            .and_then(|p| p.tunel.as_ref())
            .and_then(|t| t.url.clone())
        else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(url));
        self.avisar(t("Enlace copiado", "Link copied"), TipoAviso::Exito, cx);
    }
}
