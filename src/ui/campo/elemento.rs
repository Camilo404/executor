//! El elemento que dibuja el texto del campo: mide la línea, coloca el cursor
//! y la selección y desplaza el texto para que el cursor siempre se vea.

use gpui::{
    App, Bounds, ElementId, ElementInputHandler, Entity, GlobalElementId, LayoutId, PaintQuad,
    Pixels, ShapedLine, Style, TextRun, UnderlineStyle, Window, fill, point, prelude::*, px,
    relative, size,
};

use super::Campo;

pub(super) struct ElementoTexto {
    pub(super) campo: Entity<Campo>,
}

pub(super) struct Pintura {
    linea: ShapedLine,
    cursor: Option<PaintQuad>,
    seleccion: Option<PaintQuad>,
    desplazamiento: Pixels,
}

impl Element for ElementoTexto {
    type RequestLayoutState = ();
    type PrepaintState = Pintura;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut estilo = Style::default();
        estilo.size.width = relative(1.).into();
        estilo.size.height = window.line_height().into();
        (window.request_layout(estilo, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        limites: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let campo = self.campo.read(cx);
        let contenido = campo.texto.clone();
        let seleccion = campo.seleccion.clone();
        let cursor = campo.cursor();
        let estilo = window.text_style();

        let (mostrar, color) = if contenido.is_empty() {
            (campo.marcador.clone(), campo.color_marcador)
        } else {
            (contenido, estilo.color)
        };
        let tramo = TextRun {
            len: mostrar.len(),
            font: estilo.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let tramos = match campo.marcado.as_ref() {
            Some(marcado) if !campo.texto.is_empty() => vec![
                TextRun {
                    len: marcado.start,
                    ..tramo.clone()
                },
                TextRun {
                    len: marcado.end - marcado.start,
                    underline: Some(UnderlineStyle {
                        color: Some(tramo.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..tramo.clone()
                },
                TextRun {
                    len: mostrar.len() - marcado.end,
                    ..tramo
                },
            ]
            .into_iter()
            .filter(|t| t.len > 0)
            .collect(),
            _ => vec![tramo],
        };
        let tamano = estilo.font_size.to_pixels(window.rem_size());
        let linea = window
            .text_system()
            .shape_line(mostrar, tamano, &tramos, None);

        // Corre el texto para que el cursor siempre quede a la vista.
        let ancho = limites.size.width;
        let x_cursor = if campo.texto.is_empty() {
            px(0.)
        } else {
            linea.x_for_index(cursor)
        };
        let mut desplazamiento = campo.desplazamiento;
        if x_cursor - desplazamiento > ancho - px(2.) {
            desplazamiento = x_cursor - ancho + px(2.);
        }
        if x_cursor < desplazamiento {
            desplazamiento = x_cursor;
        }
        if linea.width <= ancho {
            desplazamiento = px(0.);
        }
        let x = limites.left() - desplazamiento;

        let (seleccion, cursor) = if seleccion.is_empty() {
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(x + x_cursor, limites.top() + px(1.)),
                        size(px(1.5), limites.size.height - px(2.)),
                    ),
                    campo.color_cursor,
                )),
            )
        } else {
            (
                Some(fill(
                    Bounds::from_corners(
                        point(x + linea.x_for_index(seleccion.start), limites.top()),
                        point(x + linea.x_for_index(seleccion.end), limites.bottom()),
                    ),
                    campo.color_seleccion,
                )),
                None,
            )
        };
        Pintura {
            linea,
            cursor,
            seleccion,
            desplazamiento,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        limites: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        pintura: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let foco = self.campo.read(cx).foco.clone();
        window.handle_input(
            &foco,
            ElementInputHandler::new(limites, self.campo.clone()),
            cx,
        );
        if let Some(seleccion) = pintura.seleccion.take() {
            window.paint_quad(seleccion)
        }
        let origen = point(limites.left() - pintura.desplazamiento, limites.top());
        pintura
            .linea
            .paint(
                origen,
                window.line_height(),
                gpui::TextAlign::Left,
                None,
                window,
                cx,
            )
            .ok();
        if foco.is_focused(window)
            && let Some(cursor) = pintura.cursor.take()
        {
            window.paint_quad(cursor);
        }
        let linea = pintura.linea.clone();
        let desplazamiento = pintura.desplazamiento;
        self.campo.update(cx, |campo, _| {
            campo.ultima_linea = Some(linea);
            campo.ultimos_limites = Some(limites);
            campo.desplazamiento = desplazamiento;
        });
    }
}
