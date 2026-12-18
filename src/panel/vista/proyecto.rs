//! El encabezado del proyecto elegido: estado, avisos, métricas y herramientas.

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window,
    div, linear_color_stop, linear_gradient, prelude::*, px, rgb,
};

use super::indicador_estado;
use crate::panel::{Panel, modelo::*};
use crate::{
    formato::{self, ruta_corta, sin_esquema},
    idioma::t,
    proceso::Fin,
    salida::listo::Senal,
    tr,
    ui::{
        Icono, Tono, alfa, avatar, boton, boton_con, boton_con_si, boton_icono, chip, color, icono,
        minigrafica, pista, sombra_tarjeta, tarjeta_metrica,
    },
};

fn pastilla_estado(estado: &Estado, id: impl Into<gpui::ElementId>) -> gpui::Div {
    let hex = estado.color();
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap_1p5()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(alfa(hex, 0.12))
        .border_1()
        .border_color(alfa(hex, 0.28))
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(hex))
        .child(indicador_estado(estado, id))
        .child(estado.texto())
}

/// Dato pequeño con su etiqueta, para la fila de métricas.
fn metrica(etiqueta: &'static str, valor: impl Into<SharedString>, hex: u32) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .text_size(px(10.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(color::TENUE))
                .child(etiqueta),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(hex))
                .child(valor.into()),
        )
}

impl Panel {
    pub(super) fn encabezado(
        &self,
        id: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(p) = self.proyecto(id) else {
            return div().into_any_element();
        };
        let nombre = p.nombre();
        // Si no cabe todo, los botones bajan a otra línea: el nombre no se esconde.
        let identidad = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .child(avatar(&nombre, 36.))
            .child(self.datos_proyecto(p, cx))
            .child(self.botones_proyecto(id, cx));

        let error = match &p.estado {
            Estado::Error(e) => Some(banda(color::ROJO, e.clone()).into_any_element()),
            _ => None,
        };
        let falta = p.falta_programa.as_ref().map(|programa| {
            banda(
                color::AMARILLO,
                tr!(
                    "No se encontró «{programa}». ¿Está instalado y en el PATH de tu shell de inicio de sesión?",
                    "“{programa}” was not found. Is it installed and in your login shell's PATH?"
                ),
            )
            .into_any_element()
        });
        let repo_roto = p
            .deteccion
            .repo
            .as_ref()
            .and_then(|r| r.error.as_ref())
            .map(|e| {
                banda(
                    color::AMARILLO,
                    tr!(
                        "executor.toml no se pudo leer y se ignora: {e}",
                        "executor.toml couldn't be read and is ignored: {e}"
                    ),
                )
                .into_any_element()
            });
        let ocupado = p
            .puerto_ocupado
            .map(|puerto| self.banda_puerto_ocupado(p, puerto, cx));
        let enlace = p.tunel.as_ref().map(|t| banda_enlace(id, t, cx));
        let sin_respuesta = p.no_responde.filter(|_| p.corriendo()).map(|desde| {
            let url = match p.senal() {
                Senal::Http(url) => sin_esquema(&url).to_string(),
                _ => String::new(),
            };
            banda(
                color::ROJO,
                tr!(
                    "No responde: GET {url} no contesta bien desde hace {}. El proceso sigue en marcha.",
                    "Not responding: GET {url} hasn't answered well for {}. The process is still running.",
                    formato::duracion(desde.elapsed())
                ),
            )
            .child(
                boton_con(
                    ("reiniciar-sin-respuesta", id),
                    Icono::Reiniciar,
                    t("Reiniciar", "Restart"),
                    Tono::Neutro,
                )
                .h(px(24.))
                    .on_click(cx.listener(move |this, _, _, cx| this.reiniciar(id, cx))),
            )
            .into_any_element()
        });

        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded_xl()
            .border_1()
            .border_color(rgb(color::BORDE_SUAVE))
            .bg(linear_gradient(
                135.,
                linear_color_stop(rgb(color::TARJETA_TINTE), 0.),
                linear_color_stop(rgb(color::SUPERFICIE), 0.7),
            ))
            .shadow(sombra_tarjeta())
            .child(identidad)
            .child(self.metricas(p))
            .children(error)
            .children(sin_respuesta)
            .children(enlace)
            .children(ocupado)
            .children(falta)
            .children(repo_roto)
            .when(self.ajustes, |d| d.child(self.panel_ajustes(p, window, cx)))
            .child(div().h(px(1.)).bg(rgb(color::BORDE_SUAVE)))
            .child(self.herramientas(p, cx))
            .children(self.comandos(p, window, cx))
            .into_any_element()
    }

    /// Nombre, carpeta, estado, tecnologías y ruta (un clic la abre).
    fn datos_proyecto(&self, p: &Proyecto, cx: &mut Context<Self>) -> Div {
        let (id, nombre) = (p.id, p.nombre());
        div()
            .flex_1()
            .min_w(px(220.))
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(nombre.clone()),
                    )
                    .when(p.alias.is_some(), |d| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(rgb(color::TENUE))
                                .child(p.carpeta.clone()),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(pastilla_estado(&p.estado, ("punto-encabezado", id)))
                    .children(p.deteccion.tecnologias.iter().map(|t| chip(t.clone())))
                    .children(p.rama.as_ref().map(|rama| self.chip_rama(p, rama, cx)))
                    .children(boton_traer(p, cx))
                    .child(
                        div()
                            .id(("ruta", id))
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .font_family(self.fuente_mono.clone())
                            .text_color(rgb(color::TENUE))
                            .cursor_pointer()
                            .hover(|s| s.text_color(rgb(color::ACENTO_SUAVE)))
                            .child(ruta_corta(&p.ruta))
                            .on_click(cx.listener(|this, _, _, cx| this.abrir(Abrir::Carpeta, cx))),
                    ),
            )
    }

    /// La rama de git y, si hay, cuántos archivos tienen cambios sin confirmar.
    /// Un clic abre la lista de ramas para cambiar a otra (también Ctrl B).
    fn chip_rama(&self, p: &Proyecto, rama: &str, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let (id, cambios) = (p.id, p.cambios);
        let (por_traer, por_subir) = p
            .sincronia
            .as_ref()
            .map_or((0, 0), |s| (s.por_traer, s.por_subir));
        let remota = p.sincronia.as_ref().map(|s| s.remota.clone());
        let explicacion = match (&remota, por_traer, por_subir) {
            (None, _, _) => tr!(
                "Rama «{rama}» · sin rama del remoto · clic para cambiar",
                "Branch “{rama}” · no remote branch · click to switch"
            ),
            (Some(r), 0, 0) => tr!(
                "Al día con {r} · clic para cambiar de rama",
                "Up to date with {r} · click to switch branch"
            ),
            (Some(r), traer, subir) => tr!(
                "{traer} por traer y {subir} por subir respecto a {r} · clic para cambiar de rama",
                "{traer} to pull and {subir} to push against {r} · click to switch branch"
            ),
        };
        div()
            .id(("rama", id))
            .flex_none()
            .flex()
            .items_center()
            .gap_1p5()
            .px_2()
            .py_0p5()
            .rounded_md()
            .bg(alfa(color::ACENTO_2, 0.10))
            .border_1()
            .border_color(alfa(color::ACENTO_2, 0.22))
            .font_family(self.fuente_mono.clone())
            .text_size(px(10.5))
            .text_color(rgb(color::ACENTO_2))
            .cursor_pointer()
            .hover(|s| {
                s.bg(alfa(color::ACENTO_2, 0.2))
                    .border_color(alfa(color::ACENTO_2, 0.45))
            })
            .child(recortar(rama, 28))
            .when_some(cambios.filter(|&n| n > 0), |d, n| {
                d.child(
                    div()
                        .text_color(rgb(color::AMARILLO))
                        .child(format!("±{n}")),
                )
            })
            .when(por_traer > 0, |d| {
                d.child(
                    div()
                        .text_color(rgb(color::LOG_INFO))
                        .child(format!("↓{por_traer}")),
                )
            })
            .when(por_subir > 0, |d| {
                d.child(
                    div()
                        .text_color(rgb(color::VERDE))
                        .child(format!("↑{por_subir}")),
                )
            })
            .child(div().text_color(alfa(color::ACENTO_2, 0.6)).child("▾"))
            .tooltip(pista(explicacion, Some("Ctrl B")))
            .on_click(cx.listener(move |this, _, window, cx| this.abrir_ramas(id, window, cx)))
    }

    /// Editor, terminal, ajustes y quitar (con confirmación).
    fn botones_proyecto(&self, id: usize, cx: &mut Context<Self>) -> Div {
        let confirmar = self.confirmar_quitar == Some(id);
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .child(
                boton_con("abrir-editor", Icono::Editor, "Editor", Tono::Fantasma)
                    .tooltip(pista(
                        t("Abrir en el editor", "Open in the editor"),
                        Some("Ctrl E"),
                    ))
                    .on_click(cx.listener(|this, _, _, cx| this.abrir(Abrir::Editor, cx))),
            )
            .child(
                boton_con(
                    "abrir-terminal",
                    Icono::Terminal,
                    "Terminal",
                    Tono::Fantasma,
                )
                .tooltip(pista(
                    t(
                        "Abrir una terminal en la carpeta",
                        "Open a terminal in the folder",
                    ),
                    None,
                ))
                .on_click(cx.listener(|this, _, _, cx| this.abrir(Abrir::Terminal, cx))),
            )
            .child(
                boton_con(
                    "ajustes",
                    Icono::Ajustes,
                    t("Ajustes", "Settings"),
                    if self.ajustes {
                        Tono::Neutro
                    } else {
                        Tono::Fantasma
                    },
                )
                .on_click(cx.listener(|this, _, window, cx| this.alternar_ajustes(window, cx))),
            )
            .child(div().w(px(1.)).h(px(16.)).mx_1().bg(rgb(color::BORDE)))
            .child(if confirmar {
                boton_con(
                    ("quitar", id),
                    Icono::Quitar,
                    t("¿Quitar? Clic otra vez", "Remove? Click again"),
                    Tono::Peligro,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.pedir_quitar(id, cx)))
            } else {
                boton_icono(("quitar", id), Icono::Quitar, 28., Tono::Fantasma)
                    .tooltip(pista(
                        t(
                            "Quitar de Executor (la carpeta no se toca)",
                            "Remove from Executor (the folder stays)",
                        ),
                        None,
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| this.pedir_quitar(id, cx)))
            })
    }

    /// El aviso de puerto ocupado: quién lo tiene, el botón para usar otro
    /// puerto y, si se sabe quién lo tiene, el de cerrarlo y reintentar.
    fn banda_puerto_ocupado(
        &self,
        p: &Proyecto,
        puerto: Option<u16>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = p.id;
        // Si el dueño es otro proyecto de la lista, se dice cuál.
        let otro = p
            .dueno_puerto
            .as_ref()
            .and_then(|d| self.proyecto_del_grupo(d.grupo))
            .map(|q| q.nombre());
        let quien = match (&p.dueno_puerto, &otro) {
            (_, Some(nombre)) => tr!(
                "lo tiene «{nombre}», en Executor",
                "“{nombre}” has it, in Executor"
            ),
            (Some(d), None) => tr!(
                "lo tiene {} (pid {})",
                "{} has it (pid {})",
                d.nombre,
                d.pid
            ),
            (None, None) => t(
                "otro proceso lo tiene abierto",
                "another process has it open",
            )
            .to_string(),
        };
        let texto = match puerto {
            Some(n) => tr!(
                "El puerto {n} ya está en uso: {quien}.",
                "Port {n} is already in use: {quien}."
            ),
            None => t(
                "Un puerto que necesita el proceso ya está en uso.",
                "A port the process needs is already in use.",
            )
            .to_string(),
        };
        let boton_liberar = p.dueno_puerto.as_ref().map(|d| {
            let etiqueta = match &otro {
                Some(nombre) => {
                    tr!(
                        "Detener «{nombre}» y reintentar",
                        "Stop “{nombre}” and retry"
                    )
                }
                None => tr!("Cerrar {} y reintentar", "Close {} and retry", d.nombre),
            };
            boton(("liberar", id), etiqueta, Tono::Peligro)
                .h(px(24.))
                .on_click(cx.listener(move |this, _, _, cx| this.liberar_puerto(id, cx)))
        });
        let boton_otro = puerto.map(|_| {
            boton(
                ("otro-puerto", id),
                t("Usar otro puerto", "Use another port"),
                Tono::Neutro,
            )
            .h(px(24.))
            .on_click(cx.listener(move |this, _, _, cx| this.usar_otro_puerto(id, cx)))
        });
        banda(color::AMARILLO, texto)
            .flex()
            .items_center()
            .gap_3()
            .children(boton_otro)
            .children(boton_liberar)
            .into_any_element()
    }

    /// Tiempo en marcha, CPU, memoria y puertos; o cómo acabó la última vez.
    fn metricas(&self, p: &Proyecto) -> AnyElement {
        if p.corriendo() {
            self.metricas_en_marcha(p)
        } else {
            ultima_vez(p)
        }
    }

    /// Las tarjetas de un proceso en marcha, con sus minigráficas.
    fn metricas_en_marcha(&self, p: &Proyecto) -> AnyElement {
        let m = &p.medidas;
        let cpu = m.cpu.map_or("—".to_string(), |c| format!("{c:.0} %"));
        let cpu_color = match m.cpu {
            Some(c) if c >= 90. => color::ROJO,
            Some(c) if c >= 40. => color::AMARILLO,
            _ => color::TEXTO,
        };
        let memoria = m.uso.map(|u| u.memoria);
        let memoria_color = match (memoria, self.memoria_total) {
            (Some(m), Some(t)) if m * 4 >= t => color::ROJO,
            (Some(m), Some(t)) if m * 10 >= t => color::AMARILLO,
            _ => color::TEXTO,
        };
        let (cpus, memorias) = (m.curva_cpu(), m.curva_memoria());
        let grafica_cpu = (cpu_color != color::TEXTO).then_some(cpu_color);
        let grafica_memoria = (memoria_color != color::TEXTO).then_some(memoria_color);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(celda(tarjeta_metrica(
                if p.iniciando() {
                    t("INICIANDO", "STARTING")
                } else {
                    t("EN MARCHA", "UPTIME")
                },
                p.inicio
                    .map_or("—".into(), |i| formato::duracion(i.elapsed())),
                color::TEXTO,
                None,
            )))
            .when_some(p.listo_en, |d, tardo| {
                d.child(celda(tarjeta_metrica(
                    t("LISTO EN", "READY IN"),
                    formato::duracion_precisa(tardo),
                    color::TEXTO,
                    None,
                )))
            })
            .child(celda(tarjeta_metrica(
                "CPU",
                cpu,
                cpu_color,
                Some(minigrafica(
                    &cpus,
                    MUESTRAS,
                    grafica_cpu.unwrap_or(color::ACENTO),
                )),
            )))
            .child(celda(tarjeta_metrica(
                t("MEMORIA", "MEMORY"),
                memoria.map_or("—".into(), formato::bytes),
                memoria_color,
                Some(minigrafica(
                    &memorias,
                    MUESTRAS,
                    grafica_memoria.unwrap_or(color::ACENTO_2),
                )),
            )))
            .when_some(m.uso.filter(|u| u.procesos > 1), |d, u| {
                d.child(celda(tarjeta_metrica(
                    t("PROCESOS", "PROCESSES"),
                    u.procesos.to_string(),
                    color::TEXTO,
                    None,
                )))
            })
            .when(!m.puertos.is_empty(), |d| {
                let puertos = div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .children(m.puertos.iter().map(|&puerto| {
                        let url = format!("http://localhost:{puerto}");
                        div()
                            .id(("puerto", puerto as usize))
                            .px_1p5()
                            .rounded_md()
                            .bg(alfa(color::VERDE, 0.10))
                            .border_1()
                            .border_color(alfa(color::VERDE, 0.2))
                            .text_xs()
                            .font_family(self.fuente_mono.clone())
                            .text_color(rgb(color::VERDE))
                            .cursor_pointer()
                            .hover(|s| s.bg(alfa(color::VERDE, 0.2)))
                            .child(format!(":{puerto}"))
                            .tooltip(pista(sin_esquema(&url).to_string(), None))
                            .on_click(move |_, _, cx| cx.open_url(&url))
                    }));
                d.child(
                    // Del ancho de sus puertos: sola en una fila no se estira vacía.
                    tarjeta_metrica(t("PUERTOS", "PORTS"), puertos, color::TEXTO, None)
                        .min_w(px(118.)),
                )
            })
            .into_any_element()
    }

    /// El comando elegido como un botón (`start:dev ▾`) al principio de la
    /// línea: abre la lista para elegir otro, agregar o editar (Ctrl M).
    fn selector_comando(&self, p: &Proyecto, cx: &mut Context<Self>) -> Option<AnyElement> {
        let activo = p.comando_activo()?;
        let (etiqueta, _, propio) = p.comandos().find(|(_, l, _)| *l == activo)?;
        // Con un solo comando no hay entre qué elegir, pero la lista sigue
        // sirviendo para agregar otro: se abre igual, sin la flecha.
        let cuantos = p.comandos().count();
        let id = p.id;
        Some(
            div()
                .id(("selector-comando", id))
                .flex_none()
                .flex()
                .items_center()
                .gap_1p5()
                .h(px(20.))
                .px_2()
                .ml(px(-6.))
                .rounded_md()
                .bg(rgb(color::ELEVADO))
                .border_1()
                .border_color(rgb(color::BORDE))
                .text_color(rgb(color::TEXTO))
                .cursor_pointer()
                .hover(|s| {
                    s.bg(rgb(color::HOVER))
                        .border_color(alfa(color::ACENTO, 0.5))
                })
                .when(propio, |d| {
                    d.child(div().text_color(rgb(color::ACENTO_2)).child("✦"))
                })
                .child(recortar(etiqueta, 22))
                .when(cuantos > 1, |d| {
                    d.child(div().text_color(rgb(color::TENUE)).child("▾"))
                })
                .on_click(
                    cx.listener(move |this, _, window, cx| this.abrir_comandos(id, window, cx)),
                )
                .into_any_element(),
        )
    }

    pub(super) fn herramientas(
        &self,
        p: &Proyecto,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = p.id;
        let corriendo = p.corriendo();
        let esperando = p.esperando();
        let tiene_comando = p.comando_activo().is_some();
        let linea = div()
            .id(("linea-comando", id))
            .flex_1()
            .min_w(px(200.))
            .h(px(28.))
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .rounded_lg()
            .bg(rgb(color::LOGS))
            .border_1()
            .border_color(rgb(color::BORDE_SUAVE))
            .font_family(self.fuente_mono.clone())
            .text_xs()
            .when_some(self.selector_comando(p, cx), |d, selector| {
                d.child(selector)
            })
            .child(div().text_color(rgb(color::ACENTO)).child("$"))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(color::TEXTO))
                    .flex_1()
                    .child(p.comando_activo().unwrap_or("—").to_string()),
            )
            .when(p.con_entorno(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(10.))
                        .text_color(rgb(color::TENUE))
                        .child(t("+ entorno", "+ env")),
                )
            })
            .when(p.al_guardar, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(10.))
                        .text_color(rgb(if p._vigia.is_some() {
                            color::ACENTO_SUAVE
                        } else {
                            color::TENUE
                        }))
                        .child(t("◎ al guardar", "◎ on save")),
                )
            })
            .when(p.reinicio_automatico, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(10.))
                        .text_color(rgb(color::TENUE))
                        .child("↻ auto"),
                )
            })
            .when_some(p.direccion().filter(|_| corriendo), |d, url| {
                d.child(
                    div()
                        .id(("abrir", id))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .px_2()
                        .py_0p5()
                        .rounded_md()
                        .bg(alfa(color::VERDE, 0.10))
                        .text_color(rgb(color::VERDE))
                        .cursor_pointer()
                        .hover(|s| s.bg(alfa(color::VERDE, 0.18)))
                        .child(sin_esquema(&url).trim_end_matches('/').to_string())
                        .child(icono(Icono::Abrir, 11., rgb(color::VERDE)))
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                )
            });
        let compartir = Panel::se_puede_compartir(p).then(|| {
            boton_con(
                ("compartir", id),
                Icono::Compartir,
                t("Compartir", "Share"),
                Tono::Fantasma,
            )
            .tooltip(pista(
                t(
                    "Abrir un enlace público (cloudflared o ngrok)",
                    "Open a public link (cloudflared or ngrok)",
                ),
                None,
            ))
            .on_click(cx.listener(move |this, _, _, cx| this.compartir(id, cx)))
        });
        let acciones = div()
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .children(compartir)
            .child(
                boton_con_si(
                    tiene_comando,
                    ("reiniciar", id),
                    Icono::Reiniciar,
                    t("Reiniciar", "Restart"),
                    Tono::Neutro,
                )
                .when(tiene_comando, |b| {
                    b.on_click(cx.listener(move |this, _, _, cx| this.reiniciar(id, cx)))
                }),
            )
            .child(if corriendo || esperando {
                boton_con(
                    ("detener", id),
                    Icono::Detener,
                    if esperando {
                        t("Cancelar", "Cancel")
                    } else {
                        t("Detener", "Stop")
                    },
                    Tono::Peligro,
                )
                .tooltip(pista(t("Detener", "Stop"), Some("⇧ F5")))
                .on_click(cx.listener(move |this, _, _, cx| this.detener(id, cx)))
            } else {
                boton_con_si(
                    tiene_comando,
                    ("ejecutar", id),
                    Icono::Ejecutar,
                    t("Ejecutar", "Run"),
                    Tono::Primario,
                )
                .tooltip(pista(t("Ejecutar", "Run"), Some("F5")))
                .when(tiene_comando, |b| {
                    b.on_click(cx.listener(move |this, _, _, cx| this.ejecutar(id, cx)))
                })
            });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(linea)
            .child(acciones)
    }
}

/// Una tarjeta de métrica que se estira con las demás: todas del mismo ancho
/// en cada fila, se vea la ventana ancha o estrecha.
fn celda(tarjeta: Div) -> Div {
    tarjeta.flex_1().min_w(px(118.))
}

/// «Traer 3» junto a la rama, cuando el remoto tiene commits que aquí no.
fn boton_traer(p: &Proyecto, cx: &mut Context<Panel>) -> Option<AnyElement> {
    let s = p.sincronia.as_ref().filter(|s| s.por_traer > 0)?;
    let id = p.id;
    let texto = if p.git_ocupado {
        t("Trayendo…", "Pulling…").to_string()
    } else {
        tr!("Traer {}", "Pull {}", s.por_traer)
    };
    Some(
        boton_con_si(
            !p.git_ocupado,
            ("traer", id),
            Icono::Traer,
            texto,
            Tono::Neutro,
        )
        .h(px(22.))
        .px_2()
        .tooltip(pista(
            tr!(
                "Traer {} commits de {} (git pull --ff-only)",
                "Pull {} commits from {} (git pull --ff-only)",
                s.por_traer,
                s.remota
            ),
            None,
        ))
        .when(!p.git_ocupado, |b| {
            b.on_click(cx.listener(move |this, _, _, cx| this.traer_cambios(id, cx)))
        })
        .into_any_element(),
    )
}

/// El enlace público: abriéndose, o la URL con copiar y cerrar.
fn banda_enlace(id: usize, tunel: &Tunel, cx: &mut Context<Panel>) -> AnyElement {
    let Some(url) = tunel.url.clone() else {
        let con = tunel.herramienta.unwrap_or("cloudflared / ngrok");
        return banda(
            color::ACENTO,
            tr!(
                "Abriendo un enlace público con {con}…",
                "Opening a public link with {con}…"
            ),
        )
        .child(div().flex_1())
        .child(
            boton(
                ("cancelar-enlace", id),
                t("Cancelar", "Cancel"),
                Tono::Fantasma,
            )
            .h(px(24.))
            .on_click(cx.listener(move |this, _, _, cx| this.cerrar_tunel(id, cx))),
        )
        .into_any_element();
    };
    let abrir = url.clone();
    // En dos filas, para que la URL y los botones quepan en una ventana estrecha.
    div()
        .flex()
        .flex_col()
        .gap_1()
        .px_3()
        .py_2()
        .rounded_lg()
        .bg(alfa(color::ACENTO, 0.08))
        .border_1()
        .border_color(alfa(color::ACENTO, 0.25))
        .text_xs()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(chip(t("Público", "Public")))
                .child(
                    div()
                        .id(("enlace-publico", id))
                        .flex_1()
                        .min_w(px(80.))
                        .truncate()
                        .text_color(rgb(color::ACENTO_SUAVE))
                        .cursor_pointer()
                        .hover(|s| s.underline())
                        .child(sin_esquema(&url).to_string())
                        .on_click(move |_, _, cx| cx.open_url(&abrir)),
                )
                .child(
                    boton_con(
                        ("copiar-enlace", id),
                        Icono::Copiar,
                        t("Copiar", "Copy"),
                        Tono::Neutro,
                    )
                    .h(px(24.))
                    .on_click(cx.listener(move |this, _, _, cx| this.copiar_enlace(id, cx))),
                )
                .child(
                    boton(
                        ("cerrar-enlace", id),
                        t("Cerrar enlace", "Close link"),
                        Tono::Fantasma,
                    )
                    .h(px(24.))
                    .on_click(cx.listener(move |this, _, _, cx| this.cerrar_tunel(id, cx))),
                ),
        )
        .child(div().text_color(rgb(color::TENUE)).child(tr!(
            "→ localhost:{} · cualquiera con el enlace puede abrirlo",
            "→ localhost:{} · anyone with the link can open it",
            tunel.puerto
        )))
        .into_any_element()
}

fn banda(hex: u32, texto: impl Into<SharedString>) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_2p5()
        .px_3()
        .py_1p5()
        .rounded_lg()
        .bg(alfa(hex, 0.08))
        .border_1()
        .border_color(alfa(hex, 0.25))
        .text_xs()
        .text_color(rgb(hex))
        .child(
            div()
                .size(px(16.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(alfa(hex, 0.18))
                .text_size(px(10.))
                .font_weight(FontWeight::BOLD)
                .child("!"),
        )
        .child(div().flex_1().min_w_0().child(texto.into()))
}

/// Cómo acabó la última ejecución, o que todavía no se ejecutó.
fn ultima_vez(p: &Proyecto) -> AnyElement {
    let fila = div().flex().flex_wrap().items_center().gap_x_5().gap_y_1();
    match &p.ultima {
        Some(u) => {
            let como = match &u.estado {
                Estado::Detenido => t("se detuvo", "stopped").to_string(),
                Estado::Termino(Fin::Codigo(0)) => t("terminó bien", "finished fine").to_string(),
                otro => otro.texto().to_lowercase(),
            };
            fila.child(metrica(
                t("ÚLTIMA VEZ", "LAST RUN"),
                tr!(
                    "{} · {} · duró {}",
                    "{} · {} · took {}",
                    formato::hace(u.cuando.elapsed()),
                    como,
                    formato::duracion(u.duro)
                ),
                if matches!(u.estado, Estado::Termino(Fin::Codigo(c)) if c != 0)
                    || matches!(u.estado, Estado::Termino(Fin::Senal(_)))
                {
                    color::ROJO
                } else {
                    color::SECUNDARIO
                },
            ))
            .into_any_element()
        }
        None => match &p.anterior {
            Some((cuando, como)) => fila
                .child(metrica(
                    t("SESIÓN ANTERIOR", "PREVIOUS SESSION"),
                    format!("{} · {como}", formato::fecha_corta(*cuando)),
                    color::SECUNDARIO,
                ))
                .into_any_element(),
            None => fila
                .child(div().text_xs().text_color(rgb(color::TENUE)).child(t(
                    "Todavía no se ha ejecutado en esta sesión.",
                    "Not run yet in this session.",
                )))
                .into_any_element(),
        },
    }
}
