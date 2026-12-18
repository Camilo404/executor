//! Lo que el panel muestra en la bandeja y lo que hace con su menú.

use futures::StreamExt;
use gpui::Context;

use super::{Panel, modelo::*};
use crate::{
    bandeja::{self, Marca, Pedido, Resumen, Textos},
    idioma::t,
    proceso::Fin,
};

impl Panel {
    /// Pone el icono en la bandeja (si hay) y atiende su menú.
    pub(super) fn empezar_bandeja(&mut self, cx: &mut Context<Self>) {
        let Some((icono, mut pedidos)) = bandeja::crear(self.resumen_bandeja()) else {
            return;
        };
        self.bandeja = Some(icono);
        self._bandeja = Some(cx.spawn(async move |this, cx| {
            while let Some(pedido) = pedidos.next().await {
                if this
                    .update(cx, |this, cx| this.pedido_bandeja(pedido, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    /// Lleva a la bandeja el estado de ahora (si cambió).
    pub(super) fn refrescar_bandeja(&mut self) {
        if self.bandeja.is_some() {
            let resumen = self.resumen_bandeja();
            if let Some(b) = &mut self.bandeja {
                b.mostrar(resumen);
            }
        }
    }

    fn resumen_bandeja(&self) -> Resumen {
        let marca = |p: &Proyecto| match &p.estado {
            Estado::Ejecutando => Marca::EnMarcha,
            Estado::Iniciando
            | Estado::Reintentando(_)
            | Estado::Deteniendo
            | Estado::EnEspera(_) => Marca::Arrancando,
            Estado::Error(_) | Estado::Termino(Fin::Senal(_)) => Marca::Fallo,
            Estado::Termino(Fin::Codigo(c)) if *c != 0 => Marca::Fallo,
            _ => Marca::Quieto,
        };
        Resumen {
            proyectos: self
                .proyectos
                .iter()
                .map(|p| (p.id, p.nombre().to_string(), marca(p)))
                .collect(),
            grupos: self
                .grupos
                .iter()
                .map(|g| {
                    let en_marcha = g.arranque.is_some()
                        || g.miembros
                            .iter()
                            .filter_map(|id| self.proyecto(*id))
                            .any(|p| p.corriendo() || p.esperando());
                    (g.id, g.nombre().to_string(), en_marcha)
                })
                .collect(),
            textos: Textos {
                abrir: t("Abrir Executor", "Open Executor").into(),
                detener_todo: t("Detener todo", "Stop everything").into(),
                salir: t("Salir (detiene todo)", "Quit (stops everything)").into(),
                grupos: t("Grupos", "Groups").into(),
            },
        }
    }

    fn pedido_bandeja(&mut self, pedido: Pedido, cx: &mut Context<Self>) {
        match pedido {
            // Fuera de esta actualización: abrir la ventana vuelve a tocar el panel.
            Pedido::Mostrar => cx.defer(crate::ventana::mostrar),
            Pedido::Alternar(id) => {
                if self
                    .proyecto(id)
                    .is_some_and(|p| p.corriendo() || p.esperando())
                {
                    self.detener(id, cx);
                } else {
                    self.ejecutar(id, cx);
                }
            }
            Pedido::ArrancarGrupo(g) => self.arrancar_grupo(g, cx),
            Pedido::DetenerGrupo(g) => self.detener_grupo(g, cx),
            Pedido::DetenerTodo => self.detener_todos(cx),
            Pedido::Salir => cx.quit(),
        }
        self.refrescar_bandeja();
        cx.notify();
    }

    /// Ancho y alto con que se abre otra vez la ventana.
    pub fn tamano_ventana(&self) -> (f32, f32) {
        self.preferencias.ventana.unwrap_or((1180., 760.))
    }
}
