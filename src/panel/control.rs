//! Lo que la ventana contesta a `executor status`, `run`, `stop`, `restart` y
//! `logs` desde la terminal (ver [`crate::control`]).

use futures::StreamExt;
use gpui::{Context, Task};

use super::{Panel, modelo::*};
use crate::{
    control::{self, Orden, Respuesta},
    formato,
    idioma::t,
    tr,
};

/// A qué se refiere un nombre escrito en la terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Objetivo {
    Proyecto(usize),
    Grupo(usize),
}

/// Elige entre los candidatos `(objetivo, nombres)`: primero el que se llame
/// exactamente así (sin mayúsculas), y si no, el único que lo contenga.
fn elegir(buscado: &str, candidatos: &[(Objetivo, Vec<String>)]) -> Result<Objetivo, Vec<String>> {
    let buscado = buscado.trim().to_lowercase();
    let exactos: Vec<_> = candidatos
        .iter()
        .filter(|(_, nombres)| nombres.iter().any(|n| n.to_lowercase() == buscado))
        .collect();
    if let [(objetivo, _)] = exactos.as_slice() {
        return Ok(*objetivo);
    }
    let parecidos: Vec<_> = candidatos
        .iter()
        .filter(|(_, nombres)| nombres.iter().any(|n| n.to_lowercase().contains(&buscado)))
        .collect();
    match parecidos.as_slice() {
        [(objetivo, _)] => Ok(*objetivo),
        varios => Err(varios.iter().map(|(_, n)| n[0].clone()).collect()),
    }
}

impl Panel {
    /// Escucha las órdenes de la terminal mientras la ventana está abierta.
    pub(super) fn escuchar_terminal(cx: &mut Context<Self>) -> Option<Task<()>> {
        let mut llamadas = control::escuchar().ok()?;
        Some(cx.spawn(async move |this, cx| {
            while let Some((orden, responder)) = llamadas.next().await {
                let respuesta = this
                    .update(cx, |this, cx| this.atender(orden, cx))
                    .unwrap_or_else(|_| Respuesta::mal("Executor se está cerrando"));
                let _ = responder.send(respuesta);
            }
        }))
    }

    fn atender(&mut self, orden: Orden, cx: &mut Context<Self>) -> Respuesta {
        match orden {
            Orden::Mostrar => {
                cx.defer(crate::ventana::mostrar);
                Respuesta::bien("")
            }
            Orden::Estado => Respuesta::bien(self.estado_para_terminal()),
            Orden::Ejecutar { nombre } => self.con_objetivo(
                &nombre,
                |this, objetivo, cx| {
                    match objetivo {
                        Objetivo::Proyecto(id) => this.ejecutar(id, cx),
                        Objetivo::Grupo(g) => this.arrancar_grupo(g, cx),
                    }
                    t("▶ arrancando", "▶ starting")
                },
                cx,
            ),
            Orden::Detener { nombre } => self.con_objetivo(
                &nombre,
                |this, objetivo, cx| {
                    match objetivo {
                        Objetivo::Proyecto(id) => this.detener(id, cx),
                        Objetivo::Grupo(g) => this.detener_grupo(g, cx),
                    }
                    t("■ deteniendo", "■ stopping")
                },
                cx,
            ),
            Orden::Reiniciar { nombre } => self.con_objetivo(
                &nombre,
                |this, objetivo, cx| {
                    match objetivo {
                        Objetivo::Proyecto(id) => this.reiniciar(id, cx),
                        Objetivo::Grupo(g) => {
                            this.detener_grupo(g, cx);
                            this.arrancar_grupo(g, cx);
                        }
                    }
                    t("↻ reiniciando", "↻ restarting")
                },
                cx,
            ),
            Orden::Registro {
                nombre,
                desde,
                lineas,
            } => match self.buscar(&nombre) {
                Ok(Objetivo::Proyecto(id)) => self.registro_para_terminal(id, desde, lineas),
                Ok(Objetivo::Grupo(_)) => Respuesta::mal(t(
                    "logs es para un proyecto, no para un grupo",
                    "logs is for a project, not a group",
                )),
                Err(e) => Respuesta::mal(e),
            },
        }
    }

    /// Hace `accion` con lo que se llame `nombre` y contesta «▶ arrancando api».
    fn con_objetivo(
        &mut self,
        nombre: &str,
        accion: impl FnOnce(&mut Self, Objetivo, &mut Context<Self>) -> &'static str,
        cx: &mut Context<Self>,
    ) -> Respuesta {
        let objetivo = match self.buscar(nombre) {
            Ok(o) => o,
            Err(e) => return Respuesta::mal(e),
        };
        let quien = match objetivo {
            Objetivo::Proyecto(id) => self.proyecto(id).map(|p| p.nombre().to_string()),
            Objetivo::Grupo(g) => self
                .grupo(g)
                .map(|g| tr!("grupo {}", "group {}", g.nombre())),
        }
        .unwrap_or_default();
        let hecho = accion(self, objetivo, cx);
        cx.notify();
        Respuesta::bien(format!("{hecho} {quien}"))
    }

    fn buscar(&self, nombre: &str) -> Result<Objetivo, String> {
        let candidatos: Vec<(Objetivo, Vec<String>)> = self
            .proyectos
            .iter()
            .map(|p| {
                (
                    Objetivo::Proyecto(p.id),
                    vec![p.nombre().to_string(), p.carpeta.to_string()],
                )
            })
            .chain(
                self.grupos
                    .iter()
                    .map(|g| (Objetivo::Grupo(g.id), vec![g.nombre().to_string()])),
            )
            .collect();
        elegir(nombre, &candidatos).map_err(|varios| match varios.as_slice() {
            [] => tr!(
                "No hay ningún proyecto ni grupo «{nombre}». Mira «executor status».",
                "There's no project or group “{nombre}”. See “executor status”."
            ),
            _ => tr!(
                "«{nombre}» puede ser: {}",
                "“{nombre}” could be: {}",
                varios.join(", ")
            ),
        })
    }

    /// Una línea por grupo y por proyecto: estado, dirección y tiempo en marcha.
    fn estado_para_terminal(&self) -> String {
        let ancho = self
            .proyectos
            .iter()
            .map(|p| p.nombre().chars().count())
            .chain(self.grupos.iter().map(|g| g.nombre().chars().count()))
            .max()
            .unwrap_or(0);
        let mut lineas = Vec::new();
        for g in &self.grupos {
            let en_marcha = g
                .miembros
                .iter()
                .filter_map(|id| self.proyecto(*id))
                .filter(|p| p.corriendo())
                .count();
            let como = if g.arranque.is_some() {
                t("arrancando", "starting").to_string()
            } else {
                tr!(
                    "{en_marcha} de {} en marcha",
                    "{en_marcha} of {} running",
                    g.miembros.len()
                )
            };
            lineas.push(format!(
                "▸ {:ancho$}  {}  {como}",
                g.nombre().to_string(),
                t("grupo", "group")
            ));
        }
        for p in &self.proyectos {
            let marca = match p.estado {
                Estado::Ejecutando => "●",
                Estado::Iniciando | Estado::Reintentando(_) | Estado::Deteniendo => "◐",
                Estado::Termino(crate::proceso::Fin::Codigo(0)) | Estado::Detenido => "○",
                _ => "✗",
            };
            let nombre = p.nombre().to_string();
            let mut linea = format!("{marca} {nombre:ancho$}  {}", p.estado.texto());
            if p.corriendo() {
                if let Some(url) = p.direccion() {
                    linea.push_str(&format!("  {url}"));
                }
                if let Some(inicio) = p.inicio {
                    linea.push_str(&format!("  {}", formato::duracion(inicio.elapsed())));
                }
            }
            lineas.push(linea);
        }
        if lineas.is_empty() {
            return t("No hay proyectos.", "No projects.").into();
        }
        lineas.join("\n")
    }

    fn registro_para_terminal(&self, id: usize, desde: Option<usize>, lineas: usize) -> Respuesta {
        let Some(p) = self.proyecto(id) else {
            return Respuesta::mal("?");
        };
        let fin = p.registro.fin();
        let desde = desde
            .unwrap_or_else(|| fin.saturating_sub(lineas))
            .max(p.registro.base());
        let texto = p
            .registro
            .desde(desde)
            .iter()
            .map(|l| l.texto.as_ref())
            .collect::<Vec<_>>()
            .join("\n");
        Respuesta {
            ok: true,
            texto,
            siguiente: Some(fin),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elige_por_nombre_exacto_o_parte_unica() {
        let c = |o, n: &[&str]| (o, n.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let candidatos = [
            c(Objetivo::Proyecto(0), &["payments-api", "payments-api"]),
            c(Objetivo::Proyecto(1), &["web", "frontend"]),
            c(Objetivo::Proyecto(2), &["web-admin", "web-admin"]),
            c(Objetivo::Grupo(0), &["Pagos"]),
        ];
        assert_eq!(elegir("pay", &candidatos), Ok(Objetivo::Proyecto(0)));
        // «web» es exacto aunque «web-admin» también lo contenga.
        assert_eq!(elegir("WEB", &candidatos), Ok(Objetivo::Proyecto(1)));
        assert_eq!(elegir("frontend", &candidatos), Ok(Objetivo::Proyecto(1)));
        assert_eq!(elegir("pagos", &candidatos), Ok(Objetivo::Grupo(0)));
        assert_eq!(
            elegir("a", &candidatos),
            Err(vec![
                "payments-api".into(),
                "web-admin".into(),
                "Pagos".into()
            ])
        );
        assert_eq!(elegir("zzz", &candidatos), Err(vec![]));
    }
}
