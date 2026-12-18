//! Comandos escritos a mano y ajustes de cada proyecto (nombre, entorno, cuándo
//! está listo y opciones).

use gpui::{Context, Entity, Window};

use super::{Panel, modelo::*};
use crate::{
    config::{ComandoPropio, dotenv},
    idioma::t,
    ui::campo::{Campo, EventoCampo},
};

impl Panel {
    pub(super) fn abrir_formulario(
        &mut self,
        id: usize,
        original: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (etiqueta, linea) = original
            .as_ref()
            .and_then(|o| self.proyecto(id)?.propios.iter().find(|c| &c.linea == o))
            .map(|c| (c.etiqueta.clone(), c.linea.clone()))
            .unwrap_or_default();
        self.campo_etiqueta
            .update(cx, |c, cx| c.poner_texto(etiqueta, cx));
        self.campo_linea
            .update(cx, |c, cx| c.poner_texto(linea, cx));
        self.formulario = Some(Formulario {
            proyecto: id,
            original,
            error: None,
        });
        self.campo_linea.update(cx, |c, cx| c.enfocar(window, cx));
        cx.notify();
    }

    pub(super) fn cerrar_formulario(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.formulario = None;
        window.focus(&self.foco, cx);
        cx.notify();
    }

    pub(super) fn guardar_formulario(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = &self.formulario else {
            return;
        };
        let (id, original) = (f.proyecto, f.original.clone());
        let linea = self.campo_linea.read(cx).texto().trim().to_string();
        let etiqueta = self.campo_etiqueta.read(cx).texto().trim().to_string();
        let error = if linea.is_empty() {
            Some(t(
                "Escribe el comando que hay que ejecutar",
                "Type the command to run",
            ))
        } else if self.proyecto(id).is_some_and(|p| {
            original.as_deref() != Some(linea.as_str()) && p.existe_comando(&linea)
        }) {
            Some(t(
                "Ese comando ya está en la lista",
                "That command is already in the list",
            ))
        } else {
            None
        };
        if let Some(error) = error {
            if let Some(f) = &mut self.formulario {
                f.error = Some(error.into());
            }
            cx.notify();
            return;
        }
        let etiqueta = if etiqueta.is_empty() {
            etiqueta_de(&linea)
        } else {
            etiqueta
        };
        if let Some(p) = self.proyecto_mut(id) {
            let nuevo = ComandoPropio {
                etiqueta,
                linea: linea.clone(),
            };
            match original
                .as_ref()
                .and_then(|o| p.propios.iter().position(|c| &c.linea == o))
            {
                Some(i) => p.propios[i] = nuevo,
                None => p.propios.push(nuevo),
            }
            p.comando = Some(linea);
        }
        self.guardar(cx);
        self.cerrar_formulario(window, cx);
    }

    pub(super) fn borrar_propio(&mut self, id: usize, linea: &str, cx: &mut Context<Self>) {
        if let Some(p) = self.proyecto_mut(id) {
            p.propios.retain(|c| c.linea != linea);
            if p.comando.as_deref() == Some(linea) {
                p.comando = None;
            }
        }
        self.guardar(cx);
        cx.notify();
    }

    pub(super) fn evento_formulario(
        &mut self,
        _: &Entity<Campo>,
        evento: &EventoCampo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoCampo::Enviar => self.guardar_formulario(window, cx),
            EventoCampo::Cancelar => self.cerrar_formulario(window, cx),
            EventoCampo::Cambio => {
                if let Some(f) = &mut self.formulario
                    && f.error.take().is_some()
                {
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ ajustes

    pub(super) fn alternar_ajustes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.actual().is_none() {
            return;
        }
        self.ajustes = !self.ajustes;
        if self.ajustes {
            self.cargar_ajustes(cx);
        } else {
            window.focus(&self.foco, cx);
        }
        cx.notify();
    }

    pub(super) fn cargar_ajustes(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.actual() else {
            self.ajustes = false;
            return;
        };
        let alias = p.alias.clone().unwrap_or_default();
        let entorno = p.entorno.clone();
        let listo = p.listo.clone();
        let despues = p.despues_de.clone();
        self.archivos_vistos = dotenv::archivos_en(&p.ruta)
            .into_iter()
            .map(|nombre| {
                let variables = std::fs::read_to_string(p.ruta.join(&nombre))
                    .ok()
                    .map(|texto| dotenv::leer(&texto).len());
                (nombre, variables)
            })
            .collect();
        self.campo_alias
            .update(cx, |c, cx| c.poner_texto(alias, cx));
        self.campo_entorno
            .update(cx, |c, cx| c.poner_texto(entorno, cx));
        self.campo_listo
            .update(cx, |c, cx| c.poner_texto(listo, cx));
        self.campo_despues
            .update(cx, |c, cx| c.poner_texto(despues, cx));
    }

    /// Carga o deja de cargar un archivo `.env` del proyecto.
    pub(super) fn alternar_archivo_entorno(
        &mut self,
        id: usize,
        nombre: &str,
        cx: &mut Context<Self>,
    ) {
        if let Some(p) = self.proyecto_mut(id) {
            if let Some(i) = p.archivos_entorno.iter().position(|a| a == nombre) {
                p.archivos_entorno.remove(i);
            } else {
                p.archivos_entorno.push(nombre.to_string());
                dotenv::ordenar(&mut p.archivos_entorno);
            }
        }
        self.guardar(cx);
        cx.notify();
    }

    pub(super) fn evento_ajustes(
        &mut self,
        campo: &Entity<Campo>,
        evento: &EventoCampo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoCampo::Cambio => {
                let texto = campo.read(cx).texto().to_string();
                let (es_alias, es_listo) = (campo == &self.campo_alias, campo == &self.campo_listo);
                let es_despues = campo == &self.campo_despues;
                if let Some(id) = self.seleccionado
                    && let Some(p) = self.proyecto_mut(id)
                {
                    if es_alias {
                        p.alias = Some(texto).filter(|t| !t.trim().is_empty());
                    } else if es_listo {
                        p.listo = texto;
                    } else if es_despues {
                        p.despues_de = texto;
                    } else {
                        p.entorno = texto;
                    }
                }
                self.guardar_luego(cx);
                cx.notify();
            }
            EventoCampo::Enviar | EventoCampo::Cancelar => {
                window.focus(&self.foco, cx);
                cx.notify();
            }
            _ => {}
        }
    }

    pub(super) fn alternar_opcion(
        &mut self,
        id: usize,
        cual: OpcionProyecto,
        cx: &mut Context<Self>,
    ) {
        if let Some(p) = self.proyecto_mut(id) {
            match cual {
                OpcionProyecto::Reinicio => {
                    p.reinicio_automatico = !p.reinicio_automatico;
                    if !p.reinicio_automatico && matches!(p.estado, Estado::Reintentando(_)) {
                        self.cancelar_reintento(id);
                    }
                }
                OpcionProyecto::AlAbrir => p.al_abrir = !p.al_abrir,
                OpcionProyecto::AlGuardar => {
                    p.al_guardar = !p.al_guardar;
                    if !p.al_guardar {
                        p._vigia = None;
                    } else if p.corriendo() {
                        self.vigilar_carpeta(id, cx);
                    }
                }
            }
        }
        self.guardar(cx);
        cx.notify();
    }
}
