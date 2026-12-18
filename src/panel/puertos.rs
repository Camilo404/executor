//! La ventana «Puertos en uso»: todo lo que escucha en la máquina, quién lo
//! tiene, a qué proyecto de Executor pertenece o a cuál bloquea, y cómo
//! cerrarlo. Se repasa cada 2 s mientras está abierta.

use std::time::Duration;

use gpui::{Context, Task};

use super::{Panel, modelo::*};
use crate::{sistema, tr};

/// Cada cuánto se vuelve a mirar mientras la ventana está abierta.
const REPASO: Duration = Duration::from_secs(2);

impl Panel {
    pub(super) fn abrir_puertos(&mut self, cx: &mut Context<Self>) {
        if self.puertos.is_some() {
            return;
        }
        self.puertos = Some(MapaPuertos {
            filas: None,
            confirmar: None,
            _repaso: Self::repasar_puertos(cx),
        });
        cx.notify();
    }

    pub(super) fn cerrar_puertos(&mut self, cx: &mut Context<Self>) {
        // Al soltar el mapa se suelta su tarea, y con ella el repaso.
        self.puertos = None;
        cx.notify();
    }

    fn repasar_puertos(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                let filas = cx
                    .background_executor()
                    .spawn(async { sistema::en_escucha() })
                    .await;
                let sigue = this.update(cx, |this, cx| {
                    let Some(mapa) = &mut this.puertos else {
                        return false;
                    };
                    mapa.filas = Some(filas);
                    cx.notify();
                    true
                });
                if !matches!(sigue, Ok(true)) {
                    break;
                }
                cx.background_executor().timer(REPASO).await;
            }
        })
    }

    /// Vuelve a mirar ya, sin esperar al repaso (tras cerrar algo).
    fn repasar_puertos_ya(&mut self, cx: &mut Context<Self>) {
        if let Some(mapa) = &mut self.puertos {
            mapa._repaso = Self::repasar_puertos(cx);
        }
    }

    /// Cierra el proceso que escucha en `puerto`. Si es de un proyecto de
    /// Executor, lo detiene; si no, el primer clic pide confirmación.
    pub(super) fn cerrar_puerto(&mut self, escucha: &sistema::Escucha, cx: &mut Context<Self>) {
        let Some(dueno) = &escucha.dueno else {
            return;
        };
        if let Some(id) = self.proyecto_del_grupo(dueno.grupo).map(|p| p.id) {
            self.detener(id, cx);
            self.repasar_puertos_ya(cx);
            return;
        }
        let Some(mapa) = &mut self.puertos else {
            return;
        };
        if mapa.confirmar != Some(dueno.pid) {
            mapa.confirmar = Some(dueno.pid);
            cx.notify();
            return;
        }
        mapa.confirmar = None;
        match sistema::terminar(dueno.pid) {
            Ok(()) => self.avisar(
                tr!(
                    "Se cerró {} (pid {}), que escuchaba en el puerto {}",
                    "Closed {} (pid {}), which was listening on port {}",
                    dueno.nombre,
                    dueno.pid,
                    escucha.puerto
                ),
                TipoAviso::Exito,
                cx,
            ),
            Err(e) => self.avisar(e, TipoAviso::Alerta, cx),
        }
        self.repasar_puertos_ya(cx);
    }

    /// Lo que se sabe de un puerto desde Executor: el proyecto que escucha en
    /// él y los que no pudieron arrancar porque está ocupado.
    pub(super) fn puerto_en_executor(
        &self,
        escucha: &sistema::Escucha,
    ) -> (Option<&Proyecto>, Vec<&Proyecto>) {
        let dueno = escucha
            .dueno
            .as_ref()
            .and_then(|d| self.proyecto_del_grupo(d.grupo));
        let bloqueados = self
            .proyectos
            .iter()
            .filter(|p| p.puerto_ocupado == Some(Some(escucha.puerto)))
            .filter(|p| dueno.is_none_or(|d| d.id != p.id))
            .collect();
        (dueno, bloqueados)
    }
}
