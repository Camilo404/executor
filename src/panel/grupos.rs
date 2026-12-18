//! Grupos de proyectos: se arrancan en orden, cada uno cuando el anterior está
//! listo, y se detienen juntos. También su ventana de edición.

use std::time::Instant;

use gpui::{Context, Entity, Window};

use super::{Panel, modelo::*};
use crate::{
    config::{GrupoGuardado, MiembroGuardado},
    formato,
    proceso::Fin,
    tr,
    ui::campo::{Campo, EventoCampo},
};

/// Qué hacer con el proyecto por el que va el arranque de un grupo.
#[derive(Debug, PartialEq)]
pub(super) enum Paso {
    /// Está listo (o era una tarea que terminó bien): al siguiente.
    Siguiente,
    /// Arranca, se detiene o espera un reinicio: hay que esperar.
    Esperar,
    Lanzar,
    /// Lo detuvieron a mano mientras arrancaba.
    Cancelado,
    Fallo,
}

pub(super) fn paso_de(estado: &Estado, lanzado: bool) -> Paso {
    match estado {
        Estado::Ejecutando => Paso::Siguiente,
        Estado::Iniciando | Estado::Deteniendo | Estado::Reintentando(_) | Estado::EnEspera(_) => {
            Paso::Esperar
        }
        Estado::Termino(Fin::Codigo(0)) if lanzado => Paso::Siguiente,
        _ if !lanzado => Paso::Lanzar,
        Estado::Detenido => Paso::Cancelado,
        _ => Paso::Fallo,
    }
}

impl Panel {
    /// Rehace los grupos guardados con los proyectos ya creados; los que ya no
    /// están en la lista se dejan fuera.
    pub(super) fn cargar_grupos(&mut self, guardados: Vec<GrupoGuardado>) {
        for g in guardados {
            let miembros = g
                .proyectos
                .iter()
                .filter_map(|m| {
                    let (ruta, clave) = match m {
                        MiembroGuardado::Ruta(ruta) => (ruta, None),
                        MiembroGuardado::Entrada { ruta, clave } => (ruta, Some(clave)),
                    };
                    self.proyectos
                        .iter()
                        .find(|p| &p.ruta == ruta && p.clave.as_ref() == clave)
                })
                .map(|p| p.id)
                .collect();
            self.crear_grupo(g.nombre, miembros);
        }
    }

    fn crear_grupo(&mut self, nombre: String, miembros: Vec<usize>) -> usize {
        let id = self.siguiente_grupo;
        self.siguiente_grupo += 1;
        self.grupos.push(Grupo {
            id,
            nombre,
            miembros,
            arranque: None,
        });
        id
    }

    pub(super) fn grupo(&self, id: usize) -> Option<&Grupo> {
        self.grupos.iter().find(|g| g.id == id)
    }

    fn grupo_mut(&mut self, id: usize) -> Option<&mut Grupo> {
        self.grupos.iter_mut().find(|g| g.id == id)
    }

    /// Al quitar un proyecto de la lista, sale de sus grupos; si alguno lo
    /// estaba arrancando, ese arranque se cancela.
    pub(super) fn olvidar_en_grupos(&mut self, id: usize) {
        for g in &mut self.grupos {
            if g.miembros.contains(&id) {
                g.miembros.retain(|m| *m != id);
                g.arranque = None;
            }
        }
    }

    // ------------------------------------------------------------ arranque

    pub(super) fn arrancar_grupo(&mut self, gid: usize, cx: &mut Context<Self>) {
        let Some(g) = self.grupo_mut(gid) else {
            return;
        };
        if g.miembros.is_empty() || g.arranque.is_some() {
            return;
        }
        g.arranque = Some(Arranque {
            paso: 0,
            lanzado: false,
            inicio: Instant::now(),
        });
        self.avanzar_grupos(cx);
        cx.notify();
    }

    pub(super) fn detener_grupo(&mut self, gid: usize, cx: &mut Context<Self>) {
        let Some(g) = self.grupo_mut(gid) else {
            return;
        };
        g.arranque = None;
        let miembros = g.miembros.clone();
        for id in miembros {
            if self
                .proyecto(id)
                .is_some_and(|p| (p.corriendo() && p.estado != Estado::Deteniendo) || p.esperando())
            {
                self.detener(id, cx);
            }
        }
        cx.notify();
    }

    /// Lleva adelante los grupos que están arrancando: lanza el proyecto que
    /// toca y pasa al siguiente cuando está listo. Se llama cada vez que un
    /// proyecto cambia de estado.
    pub(super) fn avanzar_grupos(&mut self, cx: &mut Context<Self>) {
        for i in 0..self.grupos.len() {
            loop {
                let g = &self.grupos[i];
                let Some(a) = &g.arranque else {
                    break;
                };
                let (paso, lanzado) = (a.paso, a.lanzado);
                let Some(&id) = g.miembros.get(paso) else {
                    self.grupo_listo(i, cx);
                    break;
                };
                let Some(p) = self.proyecto(id) else {
                    self.siguiente_paso(i);
                    continue;
                };
                match paso_de(&p.estado, lanzado) {
                    Paso::Siguiente => self.siguiente_paso(i),
                    Paso::Esperar => break,
                    Paso::Lanzar => {
                        if let Some(a) = &mut self.grupos[i].arranque {
                            a.lanzado = true;
                        }
                        self.lanzar(id, cx);
                    }
                    que @ (Paso::Cancelado | Paso::Fallo) => {
                        self.grupo_fallo(i, id, que == Paso::Cancelado, cx);
                        break;
                    }
                }
            }
        }
        self.avanzar_cadenas(cx);
    }

    fn siguiente_paso(&mut self, i: usize) {
        if let Some(a) = &mut self.grupos[i].arranque {
            a.paso += 1;
            a.lanzado = false;
        }
    }

    fn grupo_listo(&mut self, i: usize, cx: &mut Context<Self>) {
        let g = &mut self.grupos[i];
        let Some(a) = g.arranque.take() else {
            return;
        };
        let nombre = g.nombre();
        self.avisar(
            tr!(
                "«{nombre}» está listo · {}",
                "“{nombre}” is ready · {}",
                formato::duracion_precisa(a.inicio.elapsed())
            ),
            TipoAviso::Exito,
            cx,
        );
    }

    fn grupo_fallo(&mut self, i: usize, id: usize, cancelado: bool, cx: &mut Context<Self>) {
        self.grupos[i].arranque = None;
        let grupo = self.grupos[i].nombre();
        let proyecto = self.proyecto(id).map(|p| p.nombre()).unwrap_or_default();
        let (texto, tipo) = if cancelado {
            (
                tr!(
                    "Se canceló el arranque de «{grupo}»: se detuvo «{proyecto}»",
                    "Stopped starting “{grupo}”: “{proyecto}” was stopped"
                ),
                TipoAviso::Info,
            )
        } else {
            (
                tr!(
                    "«{grupo}» no arrancó: «{proyecto}» falló",
                    "“{grupo}” didn't start: “{proyecto}” failed"
                ),
                TipoAviso::Alerta,
            )
        };
        self.avisar(texto, tipo, cx);
    }

    // ------------------------------------------------------------ edición

    /// Crea un grupo vacío y abre su ventana, con el nombre listo para escribir encima.
    pub(super) fn nuevo_grupo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let nombre = tr!("Grupo {}", "Group {}", self.grupos.len() + 1);
        let id = self.crear_grupo(nombre, Vec::new());
        self.editar_grupo(id, window, cx);
        self.campo_grupo
            .update(cx, |c, cx| c.enfocar_y_seleccionar(window, cx));
    }

    pub(super) fn editar_grupo(&mut self, gid: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(nombre) = self.grupo(gid).map(|g| g.nombre.clone()) else {
            return;
        };
        self.paleta = None;
        self.atajos = false;
        self.editor_grupo = Some(EditorGrupo {
            id: gid,
            confirmar_borrar: false,
        });
        self.campo_grupo.update(cx, |c, cx| {
            c.poner_texto(nombre, cx);
            c.enfocar(window, cx);
        });
        cx.notify();
    }

    /// Cierra la ventana del grupo. Si se quedó sin proyectos, se borra: un
    /// grupo vacío no sirve para nada.
    pub(super) fn cerrar_editor_grupo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor_grupo.take() else {
            return;
        };
        if self.grupo(editor.id).is_some_and(|g| g.miembros.is_empty()) {
            self.grupos.retain(|g| g.id != editor.id);
        }
        self.guardar(cx);
        window.focus(&self.foco, cx);
        cx.notify();
    }

    /// El primer clic pide confirmación; el segundo borra el grupo (sus
    /// proyectos siguen en la lista).
    pub(super) fn borrar_grupo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor_grupo else {
            return;
        };
        if !editor.confirmar_borrar {
            editor.confirmar_borrar = true;
            cx.notify();
            return;
        }
        let id = editor.id;
        let nombre = self.grupo(id).map(Grupo::nombre).unwrap_or_default();
        self.grupos.retain(|g| g.id != id);
        self.cerrar_editor_grupo(window, cx);
        self.avisar(
            tr!(
                "Se borró el grupo «{nombre}»",
                "Deleted the “{nombre}” group"
            ),
            TipoAviso::Info,
            cx,
        );
    }

    pub(super) fn agregar_a_grupo(&mut self, gid: usize, id: usize, cx: &mut Context<Self>) {
        if let Some(g) = self.grupo_mut(gid)
            && !g.miembros.contains(&id)
        {
            g.miembros.push(id);
            self.guardar(cx);
        }
        cx.notify();
    }

    pub(super) fn quitar_de_grupo(&mut self, gid: usize, id: usize, cx: &mut Context<Self>) {
        if let Some(g) = self.grupo_mut(gid) {
            g.miembros.retain(|m| *m != id);
            g.arranque = None;
            self.guardar(cx);
        }
        cx.notify();
    }

    /// Mueve el proyecto `desde` al lugar de `hasta` en el orden del grupo.
    pub(super) fn mover_en_grupo(
        &mut self,
        gid: usize,
        desde: usize,
        hasta: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(g) = self.grupo_mut(gid) else {
            return;
        };
        let (Some(i), Some(j)) = (
            g.miembros.iter().position(|m| *m == desde),
            g.miembros.iter().position(|m| *m == hasta),
        ) else {
            return;
        };
        if i != j && g.arranque.is_none() {
            let m = g.miembros.remove(i);
            g.miembros.insert(j, m);
            self.guardar(cx);
            cx.notify();
        }
    }

    pub(super) fn evento_grupo(
        &mut self,
        campo: &Entity<Campo>,
        evento: &EventoCampo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoCampo::Cambio => {
                let nombre = campo.read(cx).texto().to_string();
                if let Some(id) = self.editor_grupo.as_ref().map(|e| e.id)
                    && let Some(g) = self.grupo_mut(id)
                {
                    g.nombre = nombre;
                    self.guardar_luego(cx);
                }
                cx.notify();
            }
            EventoCampo::Enviar | EventoCampo::Cancelar => self.cerrar_editor_grupo(window, cx),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasos_del_arranque() {
        use Paso::*;
        let casos = [
            (Estado::Detenido, false, Lanzar),
            (Estado::Termino(Fin::Codigo(1)), false, Lanzar),
            (Estado::Iniciando, true, Esperar),
            (Estado::Deteniendo, false, Esperar),
            (Estado::Reintentando(Instant::now()), true, Esperar),
            (Estado::Ejecutando, false, Siguiente),
            (Estado::Ejecutando, true, Siguiente),
            // Una tarea previa, como las migraciones, cuenta si termina bien.
            (Estado::Termino(Fin::Codigo(0)), true, Siguiente),
            (Estado::Termino(Fin::Codigo(1)), true, Fallo),
            (Estado::Termino(Fin::Senal(9)), true, Fallo),
            (Estado::Error("x".into()), true, Fallo),
            (Estado::Detenido, true, Cancelado),
        ];
        for (estado, lanzado, esperado) in casos {
            assert_eq!(paso_de(&estado, lanzado), esperado, "{estado:?} {lanzado}");
        }
    }
}
