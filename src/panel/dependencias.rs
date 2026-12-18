//! Lo que arranca antes de un proyecto: «Arranca después de» en sus ajustes o
//! `depends_on` en su `executor.toml`. Al ejecutarlo, sus dependencias que no
//! están listas arrancan antes, en orden (las de cada una primero) y cada una
//! cuando la anterior está lista, como en un grupo; mientras tanto el proyecto
//! queda en [`Estado::EnEspera`].

use std::time::Instant;

use gpui::{Context, SharedString};

use super::{
    Panel,
    control::elegir,
    grupos::{Paso, paso_de},
    modelo::*,
};
use crate::{formato, tr};

/// Las dependencias que faltan de un proyecto que se pidió ejecutar.
pub(super) struct Cadena {
    pub(super) objetivo: usize,
    /// En el orden en que arrancan.
    antes: Vec<usize>,
    paso: usize,
    /// Si ya se lanzó la dependencia de `paso`.
    lanzado: bool,
    inicio: Instant,
}

impl Panel {
    /// Ejecuta el proyecto como lo pide una persona o un agente: si tiene
    /// dependencias que no están listas, las arranca antes.
    pub(super) fn ejecutar(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(p) = self.proyecto(id) else {
            return;
        };
        if p.corriendo() || matches!(p.estado, Estado::EnEspera(_)) {
            return;
        }
        if p.dependencias().is_empty() {
            return self.lanzar(id, cx);
        }
        let antes: Vec<usize> = self
            .orden_de_dependencias(id)
            .into_iter()
            .filter(|d| {
                self.proyecto(*d)
                    .is_some_and(|q| q.estado != Estado::Ejecutando)
            })
            .collect();
        if antes.is_empty() {
            return self.lanzar(id, cx);
        }
        let nombres: Vec<SharedString> = antes
            .iter()
            .filter_map(|d| self.proyecto(*d).map(Proyecto::nombre))
            .collect();
        self.linea_de_sistema(
            id,
            tr!(
                "Antes arranca lo que necesita: {}",
                "First starting what it needs: {}",
                nombres.join(" → ")
            ),
        );
        self.cadenas.push(Cadena {
            objetivo: id,
            antes,
            paso: 0,
            lanzado: false,
            inicio: Instant::now(),
        });
        self.avanzar_cadenas(cx);
        cx.notify();
    }

    /// Las dependencias de `id` en el orden en que arrancan, las de cada una
    /// antes que ella. Los nombres que no encuentra y los ciclos se cuentan en
    /// su registro y se saltan.
    fn orden_de_dependencias(&mut self, id: usize) -> Vec<usize> {
        let (mut orden, mut avisos) = (Vec::new(), Vec::new());
        self.visitar(id, &mut Vec::new(), &mut orden, &mut avisos);
        orden.retain(|d| *d != id);
        for aviso in avisos {
            self.linea_de_sistema(id, aviso);
        }
        orden
    }

    fn visitar(
        &self,
        id: usize,
        camino: &mut Vec<usize>,
        orden: &mut Vec<usize>,
        avisos: &mut Vec<String>,
    ) {
        if orden.contains(&id) {
            return;
        }
        let nombre = |id: usize| {
            self.proyecto(id)
                .map(|p| p.nombre().to_string())
                .unwrap_or_default()
        };
        if camino.contains(&id) {
            let ciclo: Vec<String> = camino
                .iter()
                .skip_while(|c| **c != id)
                .chain([&id])
                .map(|c| nombre(*c))
                .collect();
            avisos.push(tr!(
                "Las dependencias dan la vuelta ({}): no se sigue ese camino",
                "The dependencies go round in a circle ({}): that path is skipped",
                ciclo.join(" → ")
            ));
            return;
        }
        let Some(p) = self.proyecto(id) else {
            return;
        };
        camino.push(id);
        for buscado in p.dependencias() {
            let candidatos: Vec<(usize, Vec<String>)> = self
                .proyectos
                .iter()
                .filter(|q| q.id != id)
                .map(|q| (q.id, vec![q.nombre().to_string(), q.carpeta.to_string()]))
                .collect();
            match elegir(&buscado, &candidatos) {
                Ok(dependencia) => self.visitar(dependencia, camino, orden, avisos),
                Err(varios) if varios.is_empty() => avisos.push(tr!(
                    "«{}» depende de «{buscado}», que no está en la lista: se salta",
                    "“{}” depends on “{buscado}”, which isn't in the list: skipped",
                    p.nombre()
                )),
                Err(varios) => avisos.push(tr!(
                    "«{buscado}» puede ser {}: escribe el nombre entero",
                    "“{buscado}” could be {}: write the whole name",
                    varios.join(", ")
                )),
            }
        }
        camino.pop();
        orden.push(id);
    }

    /// Lleva adelante las cadenas: lanza la dependencia que toca, pasa a la
    /// siguiente cuando está lista y, al final, lanza el proyecto. Se llama
    /// con cada cambio de estado (desde [`Panel::avanzar_grupos`]).
    pub(super) fn avanzar_cadenas(&mut self, cx: &mut Context<Self>) {
        let mut i = 0;
        while i < self.cadenas.len() {
            let c = &self.cadenas[i];
            let (objetivo, paso, lanzado) = (c.objetivo, c.paso, c.lanzado);
            let Some(&dependencia) = c.antes.get(paso) else {
                let c = self.cadenas.remove(i);
                self.cadena_lista(c, cx);
                continue;
            };
            let Some(p) = self.proyecto(dependencia) else {
                self.siguiente_eslabon(i);
                continue;
            };
            let espera = Estado::EnEspera(p.nombre().to_string());
            if let Some(o) = self.proyecto_mut(objetivo) {
                o.estado = espera;
            }
            let p = self.proyecto(dependencia).expect("se acaba de mirar");
            match paso_de(&p.estado, lanzado) {
                Paso::Siguiente => self.siguiente_eslabon(i),
                Paso::Esperar => i += 1,
                Paso::Lanzar => {
                    self.cadenas[i].lanzado = true;
                    self.lanzar(dependencia, cx);
                }
                que @ (Paso::Cancelado | Paso::Fallo) => {
                    let c = self.cadenas.remove(i);
                    self.cadena_fallo(c, dependencia, que == Paso::Cancelado, cx);
                }
            }
        }
    }

    fn siguiente_eslabon(&mut self, i: usize) {
        let c = &mut self.cadenas[i];
        c.paso += 1;
        c.lanzado = false;
    }

    fn cadena_lista(&mut self, c: Cadena, cx: &mut Context<Self>) {
        let Some(p) = self.proyecto_mut(c.objetivo) else {
            return;
        };
        p.estado = Estado::Detenido;
        self.linea_de_sistema(
            c.objetivo,
            tr!(
                "Lo que necesita está listo · {}",
                "What it needs is ready · {}",
                formato::duracion_precisa(c.inicio.elapsed())
            ),
        );
        self.lanzar(c.objetivo, cx);
    }

    fn cadena_fallo(
        &mut self,
        c: Cadena,
        dependencia: usize,
        cancelado: bool,
        cx: &mut Context<Self>,
    ) {
        let quien = self
            .proyecto(dependencia)
            .map(Proyecto::nombre)
            .unwrap_or_default();
        let Some(p) = self.proyecto_mut(c.objetivo) else {
            return;
        };
        p.estado = Estado::Detenido;
        let nombre = p.nombre();
        let texto = if cancelado {
            tr!(
                "No arrancó: se detuvo «{quien}», que necesita",
                "It didn't start: “{quien}”, which it needs, was stopped"
            )
        } else {
            tr!(
                "No arrancó: falló «{quien}», que necesita",
                "It didn't start: “{quien}”, which it needs, failed"
            )
        };
        self.linea_de_sistema(c.objetivo, texto);
        self.avisar(
            tr!(
                "«{nombre}» no arrancó: «{quien}» no está listo",
                "“{nombre}” didn't start: “{quien}” isn't ready"
            ),
            if cancelado {
                TipoAviso::Info
            } else {
                TipoAviso::Alerta
            },
            cx,
        );
    }

    /// Si `id` espera a sus dependencias, deja de esperar (las que ya
    /// arrancaron siguen en marcha). Devuelve si esperaba.
    pub(super) fn cancelar_cadena(&mut self, id: usize) -> bool {
        let antes = self.cadenas.len();
        self.cadenas.retain(|c| c.objetivo != id);
        if self.cadenas.len() == antes {
            return false;
        }
        if let Some(p) = self.proyecto_mut(id) {
            p.estado = Estado::Detenido;
        }
        self.linea_de_sistema(
            id,
            tr!(
                "Se canceló: ya no espera a lo que necesita",
                "Cancelled: it no longer waits for what it needs"
            ),
        );
        true
    }
}
