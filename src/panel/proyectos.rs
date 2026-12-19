use std::{path::PathBuf, time::Duration};

use gpui::{Context, PathPromptOptions};

use super::{Panel, modelo::*};
use crate::{config::ProyectoGuardado, deteccion, idioma::t, proceso, sistema, tr};

pub(super) struct Preparado {
    deteccion: deteccion::Deteccion,
    rama: Option<String>,
    historial: Option<HistorialPrevio>,
}

impl Preparado {
    pub(super) fn de(guardado: &ProyectoGuardado) -> Self {
        Preparado {
            deteccion: deteccion::detectar(&guardado.ruta),
            rama: sistema::git::rama(&guardado.ruta),
            historial: HistorialPrevio::leer(&guardado.ruta, guardado.clave.as_deref()),
        }
    }

    pub(super) fn todos(guardados: &[ProyectoGuardado]) -> Vec<Self> {
        std::thread::scope(|hilos| {
            let hilos: Vec<_> = guardados
                .iter()
                .map(|g| hilos.spawn(|| Preparado::de(g)))
                .collect();
            hilos
                .into_iter()
                .map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .collect()
        })
    }
}

impl Panel {
    pub(super) fn crear_proyecto(&mut self, guardado: ProyectoGuardado) -> usize {
        let preparado = Preparado::de(&guardado);
        self.crear_preparado(guardado, preparado)
    }

    pub(super) fn crear_preparado(
        &mut self,
        guardado: ProyectoGuardado,
        preparado: Preparado,
    ) -> usize {
        let Preparado {
            deteccion,
            rama,
            historial,
        } = preparado;
        let id = self.siguiente_id;
        self.siguiente_id += 1;
        let ruta = guardado.ruta;
        let carpeta = ruta
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| ruta.display().to_string());
        let mut p = Proyecto {
            id,
            clave: guardado.clave,
            ruta,
            carpeta: carpeta.into(),
            alias: guardado.alias,
            deteccion,
            revision_instalar: Default::default(),
            propios: guardado.propios,
            comando: None,
            entorno: guardado.entorno,
            archivos_entorno: guardado.archivos_entorno,
            listo: guardado.listo,
            despues_de: guardado.despues_de,
            reinicio_automatico: guardado.reinicio_automatico,
            al_abrir: guardado.al_abrir,
            al_guardar: guardado.al_guardar,
            _vigia: None,
            estado: Estado::Detenido,
            registro: Registro::default(),
            sin_leer: (0, 0),
            url: None,
            puerto_ocupado: None,
            falta_programa: None,
            dueno_puerto: None,
            otro_puerto: None,
            tunel: None,
            pgid: None,
            entrada: None,
            historial_entrada: Vec::new(),
            reiniciar: false,
            inicio: None,
            listo_en: None,
            fallos_salud: 0,
            primer_fallo: None,
            no_responde: None,
            ultima_salida: None,
            compilando: false,
            ultima: None,
            anterior: None,
            rama,
            cambios: None,
            sincronia: None,
            git_ocupado: false,
            reintentos: 0,
            medidas: Medidas::default(),
            _reintento: None,
            _lector: None,
        };
        p.comando = guardado.comando.filter(|c| p.existe_comando(c));
        p.poner_historial(historial);
        self.proyectos.push(p);
        id
    }

    pub(super) fn otro_comando(&self, id: usize) -> Option<(String, String)> {
        let p = self.proyecto(id)?;
        let usados: Vec<&str> = self
            .proyectos
            .iter()
            .filter(|q| q.ruta == p.ruta)
            .filter_map(|q| q.comando_activo())
            .collect();
        p.comandos()
            .find(|(_, linea, _)| !usados.contains(linea))
            .map(|(etiqueta, linea, _)| (etiqueta.to_string(), linea.to_string()))
    }

    pub(super) fn ejecutar_otro_a_la_vez(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some((etiqueta, linea)) = self.otro_comando(id) else {
            self.avisar(
                t(
                    "Todos los comandos de esta carpeta ya tienen su entrada",
                    "Every command in this folder already has its entry",
                ),
                TipoAviso::Info,
                cx,
            );
            return;
        };
        let Some(p) = self.proyecto(id) else {
            return;
        };
        let ruta = p.ruta.clone();
        let claves: Vec<String> = self
            .proyectos
            .iter()
            .filter(|q| q.ruta == ruta)
            .filter_map(|q| q.clave.clone())
            .collect();
        let clave = (1..)
            .map(|n| match n {
                1 => etiqueta.clone(),
                n => format!("{etiqueta}-{n}"),
            })
            .find(|c| !claves.contains(c))
            .unwrap_or_default();
        let guardado = ProyectoGuardado {
            ruta: ruta.clone(),
            clave: Some(clave),
            comando: Some(linea),
            alias: Some(format!("{} · {etiqueta}", p.carpeta)),
            propios: p.propios.clone(),
            entorno: p.entorno.clone(),
            archivos_entorno: p.archivos_entorno.clone(),
            ..Default::default()
        };
        let nuevo = self.crear_proyecto(guardado);
        if let Some(i) = self
            .proyectos
            .iter()
            .rposition(|q| q.ruta == ruta && q.id != nuevo)
            && let Some(p) = self.proyectos.pop()
        {
            self.proyectos.insert(i + 1, p);
        }
        self.seleccionar(nuevo, cx);
        self.ejecutar(nuevo, cx);
        self.guardar(cx);
    }

    pub(super) fn agregar_carpetas(&mut self, rutas: Vec<PathBuf>, cx: &mut Context<Self>) {
        let mut repetidas = Vec::new();
        let mut nuevas = 0;
        let mut ultima = None;
        for ruta in rutas {
            let ruta = ruta.canonicalize().unwrap_or(ruta);
            if !ruta.is_dir() {
                continue;
            }
            if let Some(p) = self.proyectos.iter().find(|p| p.ruta == ruta) {
                repetidas.push(p.nombre().to_string());
                ultima = Some(p.id);
                continue;
            }
            ultima = Some(self.crear_proyecto(ProyectoGuardado {
                ruta,
                ..Default::default()
            }));
            nuevas += 1;
        }
        if !repetidas.is_empty() {
            self.avisar(
                tr!(
                    "Ya estaba en la lista: {}",
                    "Already in the list: {}",
                    repetidas.join(", ")
                ),
                TipoAviso::Info,
                cx,
            );
        } else if nuevas > 1 {
            self.avisar(
                tr!("Se agregaron {nuevas} proyectos", "Added {nuevas} projects"),
                TipoAviso::Exito,
                cx,
            );
        }
        if let Some(id) = ultima {
            self.seleccionar(id, cx);
        }
        self.guardar(cx);
        cx.notify();
    }

    pub(super) fn elegir_carpetas(&mut self, cx: &mut Context<Self>) {
        let respuesta = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some(t("Agregar", "Add").into()),
        });
        cx.spawn(async move |this, cx| {
            let resultado = respuesta.await;
            this.update(cx, |this, cx| match resultado {
                Ok(Ok(Some(rutas))) => this.agregar_carpetas(rutas, cx),
                Ok(Err(e)) => this.avisar(
                    tr!(
                        "No se pudo abrir el selector de carpetas: {e}. Arrastra la carpeta a la ventana.",
                        "Could not open the folder picker: {e}. Drag the folder onto the window."
                    ),
                    TipoAviso::Alerta,
                    cx,
                ),
                _ => {}
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn pedir_quitar(&mut self, id: usize, cx: &mut Context<Self>) {
        if self.confirmar_quitar == Some(id) {
            self.confirmar_quitar = None;
            self.quitar(id, cx);
            return;
        }
        self.confirmar_quitar = Some(id);
        self._confirmar = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            this.update(cx, |this, cx| {
                this.confirmar_quitar = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub(super) fn quitar(&mut self, id: usize, cx: &mut Context<Self>) {
        if let Some(p) = self.proyecto(id) {
            if let Some(pgid) = p.pgid {
                proceso::detener(pgid);
            }
            crate::historial::borrar(&p.ruta, p.clave.as_deref());
        }
        let posicion = self.proyectos.iter().position(|p| p.id == id);
        let nombre = self.proyecto(id).map(|p| p.nombre());
        self.proyectos.retain(|p| p.id != id);
        self.olvidar_en_grupos(id);
        if self.seleccionado == Some(id) {
            self.seleccionado = posicion
                .and_then(|i| self.proyectos.get(i).or(self.proyectos.last()))
                .map(|p| p.id);
            self.al_cambiar_de_proyecto(cx);
        }
        if self.formulario.as_ref().is_some_and(|f| f.proyecto == id) {
            self.formulario = None;
        }
        self.guardar(cx);
        if let Some(nombre) = nombre {
            self.avisar(
                tr!(
                    "Se quitó «{nombre}» de la lista",
                    "Removed “{nombre}” from the list"
                ),
                TipoAviso::Info,
                cx,
            );
        }
        cx.notify();
    }

    pub(super) fn seleccionar(&mut self, id: usize, cx: &mut Context<Self>) {
        if self.seleccionado != Some(id) {
            self.seleccion = None;
            self.seleccionado = Some(id);
            self.seguir = true;
            self.formulario = None;
            self.al_cambiar_de_proyecto(cx);
        }
        self.marcar_leido();
        self.bajar_al_final();
        cx.notify();
    }

    fn al_cambiar_de_proyecto(&mut self, cx: &mut Context<Self>) {
        self.recalcular_busqueda();
        self.salto_error = None;
        self.posicion_historial = None;
        self.campo_entrada.update(cx, |c, cx| c.poner_texto("", cx));
        if self.ajustes {
            self.cargar_ajustes(cx);
        }
    }

    pub(super) fn marcar_leido(&mut self) {
        let activa = self.ventana_activa;
        if let Some(id) = self.seleccionado
            && activa
            && let Some(p) = self.proyecto_mut(id)
        {
            p.sin_leer = (0, 0);
        }
    }

    pub(super) fn elegir_comando(&mut self, id: usize, linea: String, cx: &mut Context<Self>) {
        let mut corriendo = false;
        if let Some(p) = self.proyecto_mut(id) {
            corriendo = p.corriendo() && p.comando_activo() != Some(linea.as_str());
            p.comando = Some(linea);
        }
        if corriendo {
            self.avisar(
                t(
                    "El comando nuevo se usa al reiniciar (Ctrl R)",
                    "The new command is used on restart (Ctrl R)",
                ),
                TipoAviso::Info,
                cx,
            );
        }
        self.guardar(cx);
        cx.notify();
    }

    pub(super) fn volver_a_detectar(&mut self, id: usize, cx: &mut Context<Self>) {
        if let Some(p) = self.proyecto_mut(id) {
            p.deteccion = deteccion::detectar(&p.ruta);
            if let Some(c) = p.comando.clone()
                && !p.existe_comando(&c)
            {
                p.comando = None;
            }
            let total = p.deteccion.comandos.len();
            let texto = match total {
                0 => t(
                    "No se encontró cómo ejecutarlo",
                    "Couldn't find how to run it",
                )
                .to_string(),
                n => crate::formato::plural(
                    n,
                    t("comando detectado", "command detected"),
                    t("comandos detectados", "commands detected"),
                ),
            };
            self.avisar(texto, TipoAviso::Info, cx);
        }
        self.guardar(cx);
        cx.notify();
    }

    pub(super) fn mover_proyecto(&mut self, desde: usize, hasta: usize, cx: &mut Context<Self>) {
        let (Some(i), Some(j)) = (
            self.proyectos.iter().position(|p| p.id == desde),
            self.proyectos.iter().position(|p| p.id == hasta),
        ) else {
            return;
        };
        if i == j {
            return;
        }
        let p = self.proyectos.remove(i);
        self.proyectos.insert(j, p);
        self.guardar(cx);
        cx.notify();
    }

    pub(super) fn desplazar_seleccionado(&mut self, paso: isize, cx: &mut Context<Self>) {
        let Some(i) = self
            .seleccionado
            .and_then(|id| self.proyectos.iter().position(|p| p.id == id))
        else {
            return;
        };
        let j = i.saturating_add_signed(paso).min(self.proyectos.len() - 1);
        if i != j {
            self.proyectos.swap(i, j);
            self.guardar(cx);
            cx.notify();
        }
    }

    pub(super) fn mover_seleccion(&mut self, paso: isize, cx: &mut Context<Self>) {
        let actual = self
            .seleccionado
            .and_then(|id| self.proyectos.iter().position(|p| p.id == id));
        let destino = match actual {
            Some(i) => i
                .saturating_add_signed(paso)
                .min(self.proyectos.len().saturating_sub(1)),
            None => 0,
        };
        if let Some(id) = self.proyectos.get(destino).map(|p| p.id) {
            self.seleccionar(id, cx);
        }
    }

    pub(super) fn ir_a(&mut self, n: usize, cx: &mut Context<Self>) {
        if let Some(id) = self.proyectos.get(n).map(|p| p.id) {
            self.seleccionar(id, cx);
        }
    }

    pub(super) fn abrir(&mut self, que: Abrir, cx: &mut Context<Self>) {
        let Some(dir) = self.actual().map(|p| p.ruta.clone()) else {
            return;
        };
        let resultado = match que {
            Abrir::Carpeta => sistema::abrir_carpeta(&dir),
            Abrir::Terminal => sistema::abrir_terminal(&dir),
            Abrir::Editor => sistema::abrir_en_editor(&dir, &dir, None, None),
        };
        if let Err(e) = resultado {
            self.avisar(e, TipoAviso::Alerta, cx);
        }
    }
}
