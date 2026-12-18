//! El panel de ajustes del proyecto: nombre, cuándo está listo, variables de
//! entorno (a mano y de archivos `.env`) y opciones.

use gpui::{
    AnyElement, Context, Div, IntoElement, ParentElement, Stateful, Styled, Window, div,
    prelude::*, px, rgb,
};

use crate::panel::{Panel, modelo::*};
use crate::{
    config,
    idioma::t,
    salida::listo::Senal,
    tr,
    ui::{alfa, chip_de, color, etiqueta_seccion, opcion},
};

impl Panel {
    pub(super) fn panel_ajustes(
        &self,
        p: &Proyecto,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = p.id;
        let (variables, invalidas) = config::leer_entorno(&p.entorno);
        let nombre = div()
            .flex_1()
            .min_w(px(160.))
            .flex()
            .flex_col()
            .gap_1p5()
            .child(fila_etiqueta(t("NOMBRE", "NAME"), div()))
            .child(self.caja(&self.campo_alias, window, cx));
        let listo = div()
            .flex_1()
            .min_w(px(220.))
            .flex()
            .flex_col()
            .gap_1p5()
            .child(fila_etiqueta(
                t("LISTO CUANDO", "READY WHEN"),
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.))
                    .text_color(rgb(color::TENUE))
                    .child(match &p.deteccion.repo {
                        Some(r) if p.listo.trim().is_empty() && r.listo.is_some() => {
                            format!("executor.toml · {}", explicar_senal(&p.senal()))
                        }
                        _ => explicar_senal(&p.senal()),
                    }),
            ))
            .child(
                self.caja(&self.campo_listo, window, cx)
                    .font_family(self.fuente_mono.clone()),
            );
        let del_repo = p
            .deteccion
            .repo
            .as_ref()
            .filter(|r| p.despues_de.trim().is_empty() && !r.despues_de.is_empty());
        let despues = div()
            .flex_1()
            .min_w(px(220.))
            .flex()
            .flex_col()
            .gap_1p5()
            .child(fila_etiqueta(
                t("ARRANCA DESPUÉS DE", "STARTS AFTER"),
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.))
                    .text_color(rgb(color::TENUE))
                    .child(match del_repo {
                        Some(r) => format!("executor.toml · {}", r.despues_de.join(", ")),
                        None => t(
                            "al ejecutarlo, arrancan antes y en orden",
                            "when you run it, these start first, in order",
                        )
                        .to_string(),
                    }),
            ))
            .child(self.caja(&self.campo_despues, window, cx));
        let entorno = div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(fila_etiqueta(
                t("VARIABLES DE ENTORNO", "ENVIRONMENT VARIABLES"),
                self.archivos_entorno(p, cx),
            ))
            .child(
                self.caja(&self.campo_entorno, window, cx)
                    .font_family(self.fuente_mono.clone()),
            );
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .rounded_lg()
            .bg(alfa(color::NEGRO, 0.25))
            .border_1()
            .border_color(rgb(color::BORDE_SUAVE))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_3()
                    .child(nombre)
                    .child(listo)
                    .child(despues),
            )
            .child(entorno)
            .when(!variables.is_empty() || !invalidas.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .children(variables.iter().map(|(k, v)| {
                            chip_de(format!("{k} = {v}"), color::VERDE, color::VERDE)
                                .font_family(self.fuente_mono.clone())
                        }))
                        .children(invalidas.iter().map(|x| {
                            chip_de(format!("✗ {x}"), color::ROJO, color::ROJO)
                                .font_family(self.fuente_mono.clone())
                        }))
                        .when(p.corriendo(), |d| {
                            d.child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(color::TENUE))
                                    .child(t("Se aplican al reiniciar.", "They apply on restart.")),
                            )
                        }),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        opcion(
                            ("op-reinicio", id),
                            p.reinicio_automatico,
                            t("Reiniciar si se cae", "Restart if it crashes"),
                            t(
                                "Vuelve a arrancarlo si termina con error",
                                "Starts it again if it exits with an error",
                            ),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.alternar_opcion(id, OpcionProyecto::Reinicio, cx)
                        })),
                    )
                    .child(
                        opcion(
                            ("op-al-abrir", id),
                            p.al_abrir,
                            t("Ejecutar al abrir Executor", "Run when Executor opens"),
                            t(
                                "Arranca solo cuando abres la app",
                                "Starts on its own when you open the app",
                            ),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.alternar_opcion(id, OpcionProyecto::AlAbrir, cx)
                        })),
                    )
                    .child(
                        opcion(
                            ("op-al-guardar", id),
                            p.al_guardar,
                            t("Reiniciar al guardar", "Restart on save"),
                            t(
                                "Cuando cambia un archivo (sin node_modules, target…)",
                                "When a file changes (not node_modules, target…)",
                            ),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.alternar_opcion(id, OpcionProyecto::AlGuardar, cx)
                        })),
                    ),
            )
            .into_any_element()
    }

    /// Los archivos `.env` de la carpeta: un clic los carga o deja de cargar.
    /// Los elegidos que ya no existen se ven en rojo, para poder quitarlos.
    fn archivos_entorno(&self, p: &Proyecto, cx: &mut Context<Self>) -> Div {
        let mut archivos: Vec<(String, Option<usize>, bool)> = self
            .archivos_vistos
            .iter()
            .map(|(nombre, variables)| (nombre.clone(), *variables, true))
            .collect();
        let efectivos = p.archivos_entorno_efectivos();
        for nombre in &efectivos {
            if !archivos.iter().any(|(n, ..)| n == nombre) {
                archivos.push((nombre.clone(), None, false));
            }
        }
        let del_repo: Vec<String> = p
            .deteccion
            .repo
            .iter()
            .flat_map(|r| r.archivos_entorno.iter().cloned())
            .collect();
        let fila = div()
            .flex()
            .flex_wrap()
            .justify_end()
            .items_center()
            .gap_1();
        if archivos.is_empty() {
            return fila.child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(color::TENUE))
                    .child(t("sin archivos .env", "no .env files")),
            );
        }
        let id = p.id;
        fila.children(
            archivos
                .into_iter()
                .enumerate()
                .map(|(i, (nombre, variables, existe))| {
                    let chip =
                        chip_archivo(i, &nombre, variables, efectivos.contains(&nombre), existe)
                            .font_family(self.fuente_mono.clone());
                    // Los que pide executor.toml no se pueden quitar desde aquí.
                    if del_repo.contains(&nombre) && existe {
                        chip.text_color(rgb(color::ACENTO_2))
                            .border_color(alfa(color::ACENTO_2, 0.3))
                            .bg(alfa(color::ACENTO_2, 0.1))
                            .cursor_default()
                    } else {
                        chip.on_click(cx.listener(move |this, _, _, cx| {
                            this.alternar_archivo_entorno(id, &nombre, cx)
                        }))
                    }
                }),
        )
    }
}

/// La etiqueta de una sección con algo más a su derecha, a la misma altura
/// en las columnas vecinas.
fn fila_etiqueta(etiqueta: &'static str, derecha: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .h(px(20.))
        .child(etiqueta_seccion(etiqueta).flex_none())
        .child(div().flex_1().min_w_0().flex().justify_end().child(derecha))
}

/// Un archivo `.env`: verde si se carga (con cuántas variables trae), apagado
/// si no, y rojo si se eligió pero ya no está.
fn chip_archivo(
    i: usize,
    nombre: &str,
    variables: Option<usize>,
    elegido: bool,
    existe: bool,
) -> Stateful<Div> {
    let texto = match (elegido, existe, variables) {
        (_, false, _) => format!("✗ {nombre}"),
        (true, _, Some(n)) => format!("✓ {nombre} · {n}"),
        (true, _, None) => format!("✓ {nombre}"),
        (false, _, Some(n)) => format!("{nombre} · {n}"),
        (false, _, None) => nombre.to_string(),
    };
    let (fondo, letra) = match (elegido, existe) {
        (_, false) => (color::ROJO, color::ROJO),
        (true, true) => (color::VERDE, color::VERDE),
        (false, true) => (color::BORDE_FUERTE, color::TENUE),
    };
    chip_de(texto, fondo, letra)
        .id(("archivo-env", i))
        .cursor_pointer()
        .hover(move |s| {
            s.border_color(alfa(fondo, 0.6))
                .text_color(rgb(color::TEXTO))
        })
}

/// Qué espera el proyecto para estar listo, en palabras.
fn explicar_senal(senal: &Senal) -> String {
    match senal {
        Senal::Auto => t(
            "automático: URL, puerto o «ready»",
            "automatic: URL, port or “ready”",
        )
        .into(),
        Senal::Puerto(n) => tr!("cuando escuche en :{n}", "when :{n} is listening"),
        Senal::Texto(texto) => tr!("cuando aparezca «{texto}»", "when “{texto}” shows up"),
        Senal::Http(url) => tr!(
            "cuando {url} conteste 2xx o 3xx; después se sigue preguntando cada 5 s",
            "when {url} answers 2xx or 3xx; then it keeps asking every 5 s"
        ),
    }
}
