//! Lo que se hace con el registro de salida: filtrar, buscar, seleccionar,
//! copiar, limpiar y exportar.

use std::time::{Duration, SystemTime};

use gpui::{ClipboardItem, Context, Entity, ScrollStrategy, Window};

use super::{Panel, modelo::*};
use crate::{
    config::{self, Preferencias},
    formato,
    salida::{
        busqueda::Busqueda,
        resaltado::Clase,
        seleccion::{self, Punto, Seleccion},
    },
    sistema,
    ui::campo::{Campo, EventoCampo},
};

impl Panel {
    /// Líneas que pasan el filtro del proyecto a la vista.
    fn cantidad_visible(&self, p: &Proyecto) -> usize {
        match self.filtro {
            Filtro::Todo => p.lineas.len(),
            f => p.lineas.iter().filter(|l| f.deja(l)).count(),
        }
    }

    pub(super) fn bajar_al_final(&self) {
        if !self.seguir || self.seleccion.as_ref().is_some_and(|s| s.arrastrando) {
            return;
        }
        if let Some(p) = self.actual() {
            let total = self.cantidad_visible(p);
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
        self.recalcular_busqueda();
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
            "Avisaremos en el escritorio cuando un proceso falle"
        } else {
            "Notificaciones del escritorio desactivadas"
        };
        self.avisar(texto, TipoAviso::Info, cx);
        self.guardar();
    }

    /// Guarda el registro en un archivo que elige la persona.
    pub(super) fn exportar(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.actual() else {
            return;
        };
        if p.lineas.is_empty() {
            self.avisar("El registro está vacío", TipoAviso::Info, cx);
            return;
        }
        let horas = self.preferencias.horas;
        let mut texto = p
            .lineas
            .iter()
            .map(|l| {
                if horas {
                    format!("{}  {}", l.hora, l.texto)
                } else {
                    l.texto.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        texto.push('\n');
        let nombre = format!(
            "{}-{}.log",
            p.nombre().replace(['/', ' '], "-"),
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
            let resultado = std::fs::write(&ruta, texto);
            this.update(cx, |this, cx| match resultado {
                Ok(()) => this.avisar(
                    format!("Registro guardado en {}", crate::formato::ruta_corta(&ruta)),
                    TipoAviso::Exito,
                    cx,
                ),
                Err(e) => this.avisar(
                    format!("No se pudo guardar el registro: {e}"),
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
            .recalcular(p.base, p.lineas.iter().map(|l| l.texto.as_ref()));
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
        let Some(p) = self
            .seleccionado
            .and_then(|id| self.proyectos.iter().find(|p| p.id == id))
        else {
            return;
        };
        let indice = linea.saturating_sub(p.base);
        // Si el filtro esconde la línea, se quita el filtro.
        if p.lineas.get(indice).is_some_and(|l| !self.filtro.deja(l)) {
            self.filtro = Filtro::Todo;
        }
        let visible = match self.filtro {
            Filtro::Todo => indice,
            f => p.lineas[..indice].iter().filter(|l| f.deja(l)).count(),
        };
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
            .and_then(|p| p.lineas.get(linea.checked_sub(p.base)?))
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
                format!("No se encontró «{ruta}» en la carpeta del proyecto"),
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
        let Some(ultima) = p.lineas.last() else {
            return;
        };
        self.seleccion = Some(Seleccion {
            arrastrando: false,
            ..Seleccion::nueva(
                p.id,
                Punto {
                    linea: p.base,
                    byte: 0,
                },
                Punto {
                    linea: p.base + p.lineas.len() - 1,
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
        Some(s.texto(p.base, p.lineas.iter().map(|l| l.texto.as_ref())))
    }

    /// Copia la selección; si no hay y `todo_si_no_hay`, el registro entero.
    pub(super) fn copiar(&mut self, todo_si_no_hay: bool, cx: &mut Context<Self>) {
        let Some(p) = self.actual() else {
            return;
        };
        let texto = match self.texto_seleccionado() {
            Some(t) => t,
            None if todo_si_no_hay && !p.lineas.is_empty() => p
                .lineas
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
