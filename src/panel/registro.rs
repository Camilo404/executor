//! Lo que se hace con el registro de salida: filtrar, buscar, seleccionar,
//! copiar, limpiar y exportar.

use std::time::{Duration, SystemTime};

use gpui::{ClipboardItem, Context, Entity, ScrollStrategy, Window};

use super::{Panel, modelo::*};
use crate::{
    config::{self, Preferencias},
    formato,
    idioma::t,
    salida::{
        busqueda::Busqueda,
        resaltado::Clase,
        seleccion::{self, Punto, Seleccion},
    },
    sistema, tr,
    ui::campo::{Campo, EventoCampo},
};

/// Alto de una línea del registro para un tamaño de letra.
pub(super) fn alto_linea(tamano: f32) -> f32 {
    (tamano * 1.42).round()
}

impl Panel {
    pub(super) fn bajar_al_final(&self) {
        if !self.seguir || self.seleccion.as_ref().is_some_and(|s| s.arrastrando) {
            return;
        }
        if let Some(p) = self.actual() {
            let total = p.registro.cantidad(self.filtro);
            if total > 0 {
                self.scroll
                    .scroll_to_item(total - 1, ScrollStrategy::Bottom);
            }
        }
    }

    pub(super) fn ir_al_final(&mut self, cx: &mut Context<Self>) {
        self.seguir = true;
        self.bajar_al_final();
        cx.notify();
    }

    pub(super) fn poner_filtro(&mut self, filtro: Filtro, cx: &mut Context<Self>) {
        self.filtro = if self.filtro == filtro && filtro != Filtro::Todo {
            Filtro::Todo
        } else {
            filtro
        };
        self.seguir = true;
        self.bajar_al_final();
        cx.notify();
    }

    pub(super) fn limpiar(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.seleccionado
            && let Some(p) = self.proyecto_mut(id)
        {
            p.limpiar();
        }
        self.seleccion = None;
        self.salto_error = None;
        self.recalcular_busqueda();
        cx.notify();
    }

    /// F8 / ⇧F8: lleva al error siguiente (`paso` 1) o anterior (−1) y lo selecciona.
    pub(super) fn saltar_error(&mut self, paso: isize, cx: &mut Context<Self>) {
        let Some(p) = self.actual() else {
            return;
        };
        let r = &p.registro;
        let base = r.base();
        // Desde el último salto; si no hubo, desde lo que se ve arriba del todo
        // (o desde el final, si se está siguiendo la salida).
        let desde = self
            .salto_error
            .and_then(|l| l.checked_sub(base))
            .filter(|&i| i < r.len())
            .or_else(|| {
                if self.seguir {
                    return None;
                }
                let alto = alto_linea(self.preferencias.tamano_letra);
                let desplazado = -f32::from(self.scroll.0.borrow().base_handle.offset().y);
                let arriba = (desplazado.max(0.) / alto) as usize;
                r.indice_visible(self.filtro, arriba)
                    .or(r.len().checked_sub(1))
            });
        let Some(indice) = r.salto_error(desde, paso) else {
            self.avisar(
                t("No hay errores en la salida", "No errors in the output"),
                TipoAviso::Info,
                cx,
            );
            return;
        };
        let linea = base + indice;
        let largo = r.lineas()[indice].texto.len();
        let visible = r.posicion_visible(indice, self.filtro);
        let id = p.id;
        self.salto_error = Some(linea);
        self.seleccion = Some(Seleccion {
            arrastrando: false,
            ..Seleccion::nueva(id, Punto { linea, byte: 0 }, Punto { linea, byte: largo })
        });
        self.seguir = false;
        self.scroll.scroll_to_item(visible, ScrollStrategy::Center);
        cx.notify();
    }

    /// Abre o cierra una traza plegada del proyecto a la vista.
    pub(super) fn alternar_pliegue(&mut self, inicio: usize, cx: &mut Context<Self>) {
        if let Some(id) = self.seleccionado
            && let Some(p) = self.proyecto_mut(id)
        {
            p.registro.alternar_pliegue(inicio);
        }
        self.seguir = false;
        cx.notify();
    }

    pub(super) fn cambiar_letra(&mut self, paso: f32, cx: &mut Context<Self>) {
        let nuevo = if paso == 0. {
            Preferencias::default().tamano_letra
        } else {
            (self.preferencias.tamano_letra + paso)
                .clamp(config::TAMANO_MINIMO, config::TAMANO_MAXIMO)
        };
        if nuevo != self.preferencias.tamano_letra {
            self.preferencias.tamano_letra = nuevo;
            self.guardar_luego(cx);
            self.bajar_al_final();
            cx.notify();
        }
    }

    pub(super) fn alternar_horas(&mut self, cx: &mut Context<Self>) {
        self.preferencias.horas = !self.preferencias.horas;
        self.guardar_luego(cx);
        cx.notify();
    }

    pub(super) fn alternar_notificaciones(&mut self, cx: &mut Context<Self>) {
        self.preferencias.notificaciones = !self.preferencias.notificaciones;
        let texto = if self.preferencias.notificaciones {
            t(
                "Avisaremos en el escritorio cuando un proceso falle",
                "We'll alert you on the desktop when a process fails",
            )
        } else {
            t(
                "Notificaciones del escritorio desactivadas",
                "Desktop notifications turned off",
            )
        };
        self.avisar(texto, TipoAviso::Info, cx);
        self.guardar(cx);
    }

    /// Usa los colores de cada programa o solo el resaltado de Executor. Vale
    /// desde la próxima vez que se ejecute cada proyecto.
    pub(super) fn alternar_colores(&mut self, cx: &mut Context<Self>) {
        self.preferencias.colores = !self.preferencias.colores;
        let texto = if self.preferencias.colores {
            t(
                "Cada programa usará sus colores desde que lo reinicies",
                "Each program will use its own colors once you restart it",
            )
        } else {
            t(
                "Solo el resaltado de Executor desde que reinicies cada proyecto",
                "Only Executor's highlighting once you restart each project",
            )
        };
        self.avisar(texto, TipoAviso::Info, cx);
        self.guardar(cx);
    }

    /// Guarda el registro en un archivo que elige la persona.
    pub(super) fn exportar(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.actual() else {
            return;
        };
        if p.registro.is_empty() {
            self.avisar(
                t("El registro está vacío", "The output is empty"),
                TipoAviso::Info,
                cx,
            );
            return;
        }
        // Todo el registro, sin el filtro de la vista (a diferencia de copiar).
        let horas = self.preferencias.horas;
        let mut texto = String::new();
        for l in p.registro.lineas() {
            if horas {
                texto.push_str(&l.hora);
                texto.push_str("  ");
            }
            texto.push_str(&l.texto);
            texto.push('\n');
        }
        let nombre = format!(
            "{}-{}.log",
            // Sin los caracteres que Windows no admite en un nombre de archivo.
            p.nombre()
                .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|', ' '], "-"),
            formato::marca_archivo(SystemTime::now())
        );
        let carpeta = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| p.ruta.clone());
        let respuesta = cx.prompt_for_new_path(&carpeta, Some(&nombre));
        cx.spawn(async move |this, cx| {
            let ruta = match respuesta.await {
                Ok(Ok(Some(ruta))) => ruta,
                // Sin selector de archivos: se guarda directo en Descargas.
                Ok(Err(_)) => carpeta.join(&nombre),
                _ => return,
            };
            let (ruta, resultado) = cx
                .background_executor()
                .spawn(async move {
                    let resultado = std::fs::write(&ruta, texto);
                    (ruta, resultado)
                })
                .await;
            this.update(cx, |this, cx| match resultado {
                Ok(()) => this.avisar(
                    tr!(
                        "Registro guardado en {}",
                        "Output saved to {}",
                        crate::formato::ruta_corta(&ruta)
                    ),
                    TipoAviso::Exito,
                    cx,
                ),
                Err(e) => this.avisar(
                    tr!(
                        "No se pudo guardar el registro: {e}",
                        "Could not save the output: {e}"
                    ),
                    TipoAviso::Alerta,
                    cx,
                ),
            })
            .ok();
        })
        .detach();
    }

    // ------------------------------------------------------------ búsqueda

    pub(super) fn abrir_busqueda(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.actual().is_none() {
            return;
        }
        self.buscando = true;
        // Si hay una palabra seleccionada en una línea, se busca esa.
        if let Some(texto) = self.texto_seleccionado().filter(|t| !t.contains('\n')) {
            self.campo_busqueda
                .update(cx, |c, cx| c.poner_texto(texto.clone(), cx));
            self.busqueda.consulta = texto;
            self.busqueda.actual = None;
            self.recalcular_busqueda();
            self.ir_a_coincidencia(0, cx);
        }
        self.campo_busqueda
            .update(cx, |c, cx| c.enfocar_y_seleccionar(window, cx));
        cx.notify();
    }

    pub(super) fn cerrar_busqueda(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.buscando = false;
        self.busqueda = Busqueda::default();
        self.campo_busqueda
            .update(cx, |c, cx| c.poner_texto("", cx));
        window.focus(&self.foco, cx);
        cx.notify();
    }

    pub(super) fn recalcular_busqueda(&mut self) {
        let Some(p) = self
            .seleccionado
            .and_then(|id| self.proyectos.iter().find(|p| p.id == id))
        else {
            self.busqueda.resultados.clear();
            self.busqueda.actual = None;
            return;
        };
        self.busqueda
            .recalcular(p.registro.base(), p.registro.textos());
    }

    /// Salta a otra coincidencia (`paso` −1 = más arriba) y la centra en pantalla.
    pub(super) fn ir_a_coincidencia(&mut self, paso: isize, cx: &mut Context<Self>) {
        let linea = if paso == 0 {
            self.busqueda.elegida().map(|r| r.linea)
        } else {
            self.busqueda.siguiente(paso).map(|r| r.linea)
        };
        let Some(linea) = linea else {
            cx.notify();
            return;
        };
        // Si la coincidencia está en una traza plegada, se despliega.
        if let Some(id) = self.seleccionado
            && let Some(p) = self.proyecto_mut(id)
        {
            p.registro.mostrar(linea);
        }
        let Some(p) = self
            .seleccionado
            .and_then(|id| self.proyectos.iter().find(|p| p.id == id))
        else {
            return;
        };
        // Si el filtro esconde la línea, se quita el filtro.
        if p.registro
            .linea(linea)
            .is_some_and(|l| !self.filtro.deja(l))
        {
            self.filtro = Filtro::Todo;
        }
        let indice = linea.saturating_sub(p.registro.base());
        let visible = p.registro.posicion_visible(indice, self.filtro);
        self.seguir = false;
        self.scroll.scroll_to_item(visible, ScrollStrategy::Center);
        cx.notify();
    }

    pub(super) fn evento_busqueda(
        &mut self,
        campo: &Entity<Campo>,
        evento: &EventoCampo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoCampo::Cambio => {
                self.busqueda.consulta = campo.read(cx).texto().to_string();
                self.busqueda.actual = None;
                self.recalcular_busqueda();
                self.ir_a_coincidencia(0, cx);
            }
            EventoCampo::Enviar | EventoCampo::Arriba => self.ir_a_coincidencia(-1, cx),
            EventoCampo::EnviarAtras | EventoCampo::Abajo => self.ir_a_coincidencia(1, cx),
            EventoCampo::Cancelar => self.cerrar_busqueda(window, cx),
        }
    }

    // ------------------------------------------------------------ selección

    pub(super) fn pulsar_registro(
        &mut self,
        id: usize,
        linea: usize,
        byte: usize,
        evento: &gpui::MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((texto, tramos)) = self
            .proyecto(id)
            .and_then(|p| p.registro.linea(linea))
            .map(|l| (l.texto.clone(), l.resaltado.tramos.clone()))
        else {
            return;
        };
        window.focus(&self.foco, cx);
        // Ctrl + clic abre enlaces y archivos.
        if evento.modifiers.control || evento.modifiers.platform {
            let enlace = tramos
                .iter()
                .find(|(r, c)| r.contains(&byte) && matches!(c, Clase::Url | Clase::Ruta));
            if let Some((rango, clase)) = enlace {
                self.abrir_enlace(id, &texto[rango.clone()], *clase, cx);
                return;
            }
        }
        let punto = |byte| Punto { linea, byte };
        self.seleccion = Some(match evento.click_count {
            2 => {
                let r = seleccion::palabra(&texto, byte);
                Seleccion::nueva(id, punto(r.start), punto(r.end))
            }
            n if n >= 3 => Seleccion::nueva(id, punto(0), punto(texto.len())),
            _ => match self.seleccion.take() {
                Some(s) if evento.modifiers.shift && s.proyecto == id => Seleccion {
                    cursor: punto(byte),
                    arrastrando: true,
                    ..s
                },
                _ => Seleccion::nueva(id, punto(byte), punto(byte)),
            },
        });
        cx.notify();
    }

    fn abrir_enlace(&mut self, id: usize, texto: &str, clase: Clase, cx: &mut Context<Self>) {
        if clase == Clase::Url {
            cx.open_url(texto);
            return;
        }
        let Some(dir) = self.proyecto(id).map(|p| p.ruta.clone()) else {
            return;
        };
        let (ruta, linea, columna) = sistema::ruta_con_linea(texto);
        match sistema::resolver_ruta(&dir, ruta) {
            Some(archivo) => {
                if let Err(e) = sistema::abrir_en_editor(&dir, &archivo, linea, columna) {
                    self.avisar(e, TipoAviso::Alerta, cx);
                }
            }
            None => self.avisar(
                tr!(
                    "No se encontró «{ruta}» en la carpeta del proyecto",
                    "“{ruta}” was not found in the project folder"
                ),
                TipoAviso::Info,
                cx,
            ),
        }
    }

    pub(super) fn arrastrar_registro(
        &mut self,
        id: usize,
        linea: usize,
        byte: usize,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = &mut self.seleccion
            && s.proyecto == id
            && s.arrastrando
        {
            let cursor = Punto { linea, byte };
            if s.cursor != cursor {
                s.cursor = cursor;
                cx.notify();
            }
        }
    }

    pub(super) fn soltar_registro(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = &mut self.seleccion
            && s.arrastrando
        {
            s.arrastrando = false;
            if s.vacia() {
                self.seleccion = None;
            }
            cx.notify();
        }
    }

    pub(super) fn seleccionar_todo(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.actual() else {
            return;
        };
        let Some(ultima) = p.registro.lineas().last() else {
            return;
        };
        self.seleccion = Some(Seleccion {
            arrastrando: false,
            ..Seleccion::nueva(
                p.id,
                Punto {
                    linea: p.registro.base(),
                    byte: 0,
                },
                Punto {
                    linea: p.registro.fin() - 1,
                    byte: ultima.texto.len(),
                },
            )
        });
        cx.notify();
    }

    /// Selección del proyecto a la vista, si hay texto elegido.
    pub(super) fn seleccion_visible(&self) -> Option<&Seleccion> {
        self.seleccion
            .as_ref()
            .filter(|s| Some(s.proyecto) == self.seleccionado && !s.vacia())
    }

    fn texto_seleccionado(&self) -> Option<String> {
        let p = self.actual()?;
        let s = self.seleccion_visible()?;
        Some(s.texto(p.registro.base(), p.registro.textos()))
    }

    /// Copia la selección; si no hay y `todo_si_no_hay`, el registro entero.
    pub(super) fn copiar(&mut self, todo_si_no_hay: bool, cx: &mut Context<Self>) {
        let Some(p) = self.actual() else {
            return;
        };
        let texto = match self.texto_seleccionado() {
            Some(t) => t,
            None if todo_si_no_hay && !p.registro.is_empty() => p
                .registro
                .lineas()
                .iter()
                .filter(|l| self.filtro.deja(l))
                .map(|l| l.texto.as_ref())
                .collect::<Vec<_>>()
                .join("\n"),
            None => return,
        };
        cx.write_to_clipboard(ClipboardItem::new_string(texto));
        self.copiado = true;
        self._copiado = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            this.update(cx, |this, cx| {
                this.copiado = false;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}
