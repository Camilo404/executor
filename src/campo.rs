//! Campo de texto de una línea: cursor, selección con teclado y ratón, saltos
//! por palabra, portapapeles y entrada de métodos de escritura (IME). Avisa con
//! [`EventoCampo`] cuando cambia el texto o se pulsa Enter / Escape.

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, Hsla, KeyBinding,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    ShapedLine, SharedString, Style, TextRun, UTF16Selection, UnderlineStyle, Window, actions, div,
    fill, point, prelude::*, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

actions!(
    campo,
    [
        Borrar,
        Suprimir,
        BorrarPalabra,
        Izquierda,
        Derecha,
        PalabraIzquierda,
        PalabraDerecha,
        SeleccionarIzquierda,
        SeleccionarDerecha,
        SeleccionarPalabraIzquierda,
        SeleccionarPalabraDerecha,
        SeleccionarTodo,
        Inicio,
        Fin,
        SeleccionarInicio,
        SeleccionarFin,
        Pegar,
        Cortar,
        Copiar,
        Enviar,
        EnviarAtras,
        Cancelar,
        Arriba,
        Abajo,
    ]
);

const CONTEXTO: &str = "CampoTexto";

pub fn registrar_atajos(cx: &mut App) {
    let c = Some(CONTEXTO);
    cx.bind_keys([
        KeyBinding::new("backspace", Borrar, c),
        KeyBinding::new("shift-backspace", Borrar, c),
        KeyBinding::new("delete", Suprimir, c),
        KeyBinding::new("ctrl-backspace", BorrarPalabra, c),
        KeyBinding::new("ctrl-w", BorrarPalabra, c),
        KeyBinding::new("left", Izquierda, c),
        KeyBinding::new("right", Derecha, c),
        KeyBinding::new("ctrl-left", PalabraIzquierda, c),
        KeyBinding::new("ctrl-right", PalabraDerecha, c),
        KeyBinding::new("shift-left", SeleccionarIzquierda, c),
        KeyBinding::new("shift-right", SeleccionarDerecha, c),
        KeyBinding::new("ctrl-shift-left", SeleccionarPalabraIzquierda, c),
        KeyBinding::new("ctrl-shift-right", SeleccionarPalabraDerecha, c),
        KeyBinding::new("ctrl-a", SeleccionarTodo, c),
        KeyBinding::new("home", Inicio, c),
        KeyBinding::new("end", Fin, c),
        KeyBinding::new("shift-home", SeleccionarInicio, c),
        KeyBinding::new("shift-end", SeleccionarFin, c),
        KeyBinding::new("ctrl-v", Pegar, c),
        KeyBinding::new("ctrl-shift-v", Pegar, c),
        KeyBinding::new("shift-insert", Pegar, c),
        KeyBinding::new("ctrl-x", Cortar, c),
        KeyBinding::new("ctrl-c", Copiar, c),
        KeyBinding::new("ctrl-insert", Copiar, c),
        KeyBinding::new("enter", Enviar, c),
        KeyBinding::new("shift-enter", EnviarAtras, c),
        KeyBinding::new("escape", Cancelar, c),
        KeyBinding::new("up", Arriba, c),
        KeyBinding::new("down", Abajo, c),
    ]);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventoCampo {
    Cambio,
    Enviar,
    EnviarAtras,
    Cancelar,
    Arriba,
    Abajo,
}

pub struct Campo {
    foco: FocusHandle,
    texto: SharedString,
    marcador: SharedString,
    seleccion: Range<usize>,
    invertida: bool,
    marcado: Option<Range<usize>>,
    ultima_linea: Option<ShapedLine>,
    ultimos_limites: Option<Bounds<Pixels>>,
    /// Cuánto se corrió el texto a la izquierda para que el cursor quepa.
    desplazamiento: Pixels,
    seleccionando: bool,
    color_cursor: Hsla,
    color_seleccion: Hsla,
    color_marcador: Hsla,
}

impl EventEmitter<EventoCampo> for Campo {}

impl Focusable for Campo {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.foco.clone()
    }
}

impl Campo {
    pub fn new(
        marcador: impl Into<SharedString>,
        colores: (Hsla, Hsla, Hsla),
        cx: &mut Context<Self>,
    ) -> Self {
        let (color_cursor, color_seleccion, color_marcador) = colores;
        Self {
            foco: cx.focus_handle(),
            texto: SharedString::default(),
            marcador: marcador.into(),
            seleccion: 0..0,
            invertida: false,
            marcado: None,
            ultima_linea: None,
            ultimos_limites: None,
            desplazamiento: px(0.),
            seleccionando: false,
            color_cursor,
            color_seleccion,
            color_marcador,
        }
    }

    pub fn texto(&self) -> &str {
        &self.texto
    }

    /// Reemplaza todo el texto y deja el cursor al final. No emite `Cambio`.
    pub fn poner_texto(&mut self, texto: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.texto = texto.into();
        let fin = self.texto.len();
        self.seleccion = fin..fin;
        self.invertida = false;
        self.marcado = None;
        cx.notify();
    }

    pub fn enfocar(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.foco, cx);
    }

    /// Enfoca y selecciona todo, para escribir encima.
    pub fn enfocar_y_seleccionar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.foco, cx);
        self.seleccion = 0..self.texto.len();
        self.invertida = false;
        cx.notify();
    }

    pub fn enfocado(&self, window: &Window) -> bool {
        self.foco.is_focused(window)
    }

    // ------------------------------------------------------------ acciones

    fn izquierda(&mut self, _: &Izquierda, w: &mut Window, cx: &mut Context<Self>) {
        if self.seleccion.is_empty() {
            self.mover_a(self.limite_anterior(self.cursor()), w, cx);
        } else {
            self.mover_a(self.seleccion.start, w, cx)
        }
    }

    fn derecha(&mut self, _: &Derecha, w: &mut Window, cx: &mut Context<Self>) {
        if self.seleccion.is_empty() {
            self.mover_a(self.limite_siguiente(self.seleccion.end), w, cx);
        } else {
            self.mover_a(self.seleccion.end, w, cx)
        }
    }

    fn palabra_izquierda(&mut self, _: &PalabraIzquierda, w: &mut Window, cx: &mut Context<Self>) {
        self.mover_a(palabra_anterior(&self.texto, self.cursor()), w, cx);
    }

    fn palabra_derecha(&mut self, _: &PalabraDerecha, w: &mut Window, cx: &mut Context<Self>) {
        self.mover_a(palabra_siguiente(&self.texto, self.cursor()), w, cx);
    }

    fn seleccionar_izquierda(
        &mut self,
        _: &SeleccionarIzquierda,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.seleccionar_hasta(self.limite_anterior(self.cursor()), w, cx);
    }

    fn seleccionar_derecha(
        &mut self,
        _: &SeleccionarDerecha,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.seleccionar_hasta(self.limite_siguiente(self.cursor()), w, cx);
    }

    fn seleccionar_palabra_izquierda(
        &mut self,
        _: &SeleccionarPalabraIzquierda,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.seleccionar_hasta(palabra_anterior(&self.texto, self.cursor()), w, cx);
    }

    fn seleccionar_palabra_derecha(
        &mut self,
        _: &SeleccionarPalabraDerecha,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.seleccionar_hasta(palabra_siguiente(&self.texto, self.cursor()), w, cx);
    }

    fn seleccionar_todo(&mut self, _: &SeleccionarTodo, w: &mut Window, cx: &mut Context<Self>) {
        self.mover_a(0, w, cx);
        self.seleccionar_hasta(self.texto.len(), w, cx)
    }

    fn inicio(&mut self, _: &Inicio, w: &mut Window, cx: &mut Context<Self>) {
        self.mover_a(0, w, cx);
    }

    fn fin(&mut self, _: &Fin, w: &mut Window, cx: &mut Context<Self>) {
        self.mover_a(self.texto.len(), w, cx);
    }

    fn seleccionar_inicio(
        &mut self,
        _: &SeleccionarInicio,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.seleccionar_hasta(0, w, cx);
    }

    fn seleccionar_fin(&mut self, _: &SeleccionarFin, w: &mut Window, cx: &mut Context<Self>) {
        self.seleccionar_hasta(self.texto.len(), w, cx);
    }

    fn borrar(&mut self, _: &Borrar, w: &mut Window, cx: &mut Context<Self>) {
        if self.seleccion.is_empty() {
            let anterior = self.limite_anterior(self.cursor());
            if self.cursor() == anterior {
                return;
            }
            self.seleccionar_hasta(anterior, w, cx)
        }
        self.replace_text_in_range(None, "", w, cx)
    }

    fn suprimir(&mut self, _: &Suprimir, w: &mut Window, cx: &mut Context<Self>) {
        if self.seleccion.is_empty() {
            let siguiente = self.limite_siguiente(self.cursor());
            if self.cursor() == siguiente {
                return;
            }
            self.seleccionar_hasta(siguiente, w, cx)
        }
        self.replace_text_in_range(None, "", w, cx)
    }

    fn borrar_palabra(&mut self, _: &BorrarPalabra, w: &mut Window, cx: &mut Context<Self>) {
        if self.seleccion.is_empty() {
            let anterior = palabra_anterior(&self.texto, self.cursor());
            if anterior == self.cursor() {
                return;
            }
            self.seleccionar_hasta(anterior, w, cx);
        }
        self.replace_text_in_range(None, "", w, cx)
    }

    fn pegar(&mut self, _: &Pegar, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(texto) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let una_linea = texto
                .trim_end_matches(['\n', '\r'])
                .replace(['\n', '\r'], " ");
            self.replace_text_in_range(None, &una_linea, w, cx);
        }
    }

    fn copiar(&mut self, _: &Copiar, _: &mut Window, cx: &mut Context<Self>) {
        if !self.seleccion.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.texto[self.seleccion.clone()].to_string(),
            ));
        }
    }

    fn cortar(&mut self, _: &Cortar, w: &mut Window, cx: &mut Context<Self>) {
        if !self.seleccion.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.texto[self.seleccion.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", w, cx)
        }
    }

    fn al_pulsar(&mut self, ev: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        self.seleccionando = true;
        let indice = self.indice_en(ev.position);
        match ev.click_count {
            2 => {
                let inicio = palabra_anterior(&self.texto, self.limite_siguiente(indice));
                let fin = palabra_siguiente(&self.texto, indice);
                self.seleccion = inicio..fin;
                self.invertida = false;
                cx.notify();
            }
            n if n >= 3 => {
                self.seleccion = 0..self.texto.len();
                self.invertida = false;
                cx.notify();
            }
            _ if ev.modifiers.shift => self.seleccionar_hasta(indice, w, cx),
            _ => self.mover_a(indice, w, cx),
        }
    }

    fn al_soltar(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.seleccionando = false;
    }

    fn al_mover(&mut self, ev: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.seleccionando && ev.pressed_button == Some(MouseButton::Left) {
            self.seleccionar_hasta(self.indice_en(ev.position), w, cx);
        }
    }

    // ------------------------------------------------------------ ayudas

    fn mover_a(&mut self, posicion: usize, w: &Window, cx: &mut Context<Self>) {
        self.seleccion = posicion..posicion;
        self.invertida = false;
        w.notify_text_selection_changed(&self.foco);
        cx.notify()
    }

    fn cursor(&self) -> usize {
        if self.invertida {
            self.seleccion.start
        } else {
            self.seleccion.end
        }
    }

    fn indice_en(&self, posicion: Point<Pixels>) -> usize {
        if self.texto.is_empty() {
            return 0;
        }
        let (Some(limites), Some(linea)) =
            (self.ultimos_limites.as_ref(), self.ultima_linea.as_ref())
        else {
            return 0;
        };
        if posicion.y < limites.top() {
            return 0;
        }
        if posicion.y > limites.bottom() {
            return self.texto.len();
        }
        linea.closest_index_for_x(posicion.x - limites.left() + self.desplazamiento)
    }

    fn seleccionar_hasta(&mut self, posicion: usize, w: &Window, cx: &mut Context<Self>) {
        if self.invertida {
            self.seleccion.start = posicion
        } else {
            self.seleccion.end = posicion
        };
        if self.seleccion.end < self.seleccion.start {
            self.invertida = !self.invertida;
            self.seleccion = self.seleccion.end..self.seleccion.start;
        }
        w.notify_text_selection_changed(&self.foco);
        cx.notify()
    }

    fn desde_utf16(&self, desplazamiento: usize) -> usize {
        let mut utf8 = 0;
        let mut utf16 = 0;
        for c in self.texto.chars() {
            if utf16 >= desplazamiento {
                break;
            }
            utf16 += c.len_utf16();
            utf8 += c.len_utf8();
        }
        utf8
    }

    fn a_utf16(&self, desplazamiento: usize) -> usize {
        let mut utf16 = 0;
        let mut utf8 = 0;
        for c in self.texto.chars() {
            if utf8 >= desplazamiento {
                break;
            }
            utf8 += c.len_utf8();
            utf16 += c.len_utf16();
        }
        utf16
    }

    fn rango_a_utf16(&self, rango: &Range<usize>) -> Range<usize> {
        self.a_utf16(rango.start)..self.a_utf16(rango.end)
    }

    fn rango_desde_utf16(&self, rango: &Range<usize>) -> Range<usize> {
        self.desde_utf16(rango.start)..self.desde_utf16(rango.end)
    }

    fn limite_anterior(&self, posicion: usize) -> usize {
        self.texto
            .grapheme_indices(true)
            .rev()
            .find_map(|(i, _)| (i < posicion).then_some(i))
            .unwrap_or(0)
    }

    fn limite_siguiente(&self, posicion: usize) -> usize {
        self.texto
            .grapheme_indices(true)
            .find_map(|(i, _)| (i > posicion).then_some(i))
            .unwrap_or(self.texto.len())
    }

    fn cambio(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        w.notify_text_input_changed(&self.foco);
        cx.emit(EventoCampo::Cambio);
        cx.notify();
    }
}

/// Inicio de la palabra a la izquierda de `desde` (saltando espacios y signos).
fn palabra_anterior(texto: &str, desde: usize) -> usize {
    let antes = &texto[..desde.min(texto.len())];
    let mut fin_espacios = antes.len();
    for (i, c) in antes.char_indices().rev() {
        if es_de_palabra(c) {
            break;
        }
        fin_espacios = i;
    }
    antes[..fin_espacios]
        .char_indices()
        .rev()
        .find(|(_, c)| !es_de_palabra(*c))
        .map_or(0, |(i, c)| i + c.len_utf8())
}

/// Fin de la palabra a la derecha de `desde`.
fn palabra_siguiente(texto: &str, desde: usize) -> usize {
    let desde = desde.min(texto.len());
    let resto = &texto[desde..];
    let inicio = resto
        .char_indices()
        .find(|(_, c)| es_de_palabra(*c))
        .map_or(resto.len(), |(i, _)| i);
    resto[inicio..]
        .char_indices()
        .find(|(_, c)| !es_de_palabra(*c))
        .map_or(texto.len(), |(i, _)| desde + inicio + i)
}

fn es_de_palabra(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl EntityInputHandler for Campo {
    fn text_for_range(
        &mut self,
        rango: Range<usize>,
        real: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let rango = self.rango_desde_utf16(&rango);
        real.replace(self.rango_a_utf16(&rango));
        Some(self.texto[rango].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.rango_a_utf16(&self.seleccion),
            reversed: self.invertida,
        })
    }

    fn set_selected_text_range(
        &mut self,
        rango: Range<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.seleccion = self.rango_desde_utf16(&rango);
        self.invertida = false;
        w.notify_text_selection_changed(&self.foco);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.texto.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marcado.as_ref().map(|r| self.rango_a_utf16(r))
    }

    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.marcado = None;
        w.notify_text_input_changed(&self.foco);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        rango: Option<Range<usize>>,
        nuevo: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rango = rango
            .as_ref()
            .map(|r| self.rango_desde_utf16(r))
            .or(self.marcado.clone())
            .unwrap_or(self.seleccion.clone());
        self.texto =
            (self.texto[0..rango.start].to_owned() + nuevo + &self.texto[rango.end..]).into();
        let fin = rango.start + nuevo.len();
        self.seleccion = fin..fin;
        self.invertida = false;
        self.marcado.take();
        self.cambio(w, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        rango: Option<Range<usize>>,
        nuevo: &str,
        nueva_seleccion: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rango = rango
            .as_ref()
            .map(|r| self.rango_desde_utf16(r))
            .or(self.marcado.clone())
            .unwrap_or(self.seleccion.clone());
        self.texto =
            (self.texto[0..rango.start].to_owned() + nuevo + &self.texto[rango.end..]).into();
        self.marcado = (!nuevo.is_empty()).then(|| rango.start..rango.start + nuevo.len());
        let inicio_utf16 = self.a_utf16(rango.start);
        let largo_utf16 = nuevo.encode_utf16().count();
        self.seleccion = nueva_seleccion
            .map(|s| {
                self.rango_desde_utf16(
                    &(inicio_utf16 + s.start.min(largo_utf16)
                        ..inicio_utf16 + s.end.min(largo_utf16)),
                )
            })
            .unwrap_or_else(|| rango.start + nuevo.len()..rango.start + nuevo.len());
        self.invertida = false;
        self.cambio(w, cx);
    }

    fn bounds_for_range(
        &mut self,
        rango: Range<usize>,
        limites: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let linea = self.ultima_linea.as_ref()?;
        if linea.text != self.texto {
            return None;
        }
        let rango = self.rango_desde_utf16(&rango);
        let x = limites.left() - self.desplazamiento;
        Some(Bounds::from_corners(
            point(x + linea.x_for_index(rango.start), limites.top()),
            point(x + linea.x_for_index(rango.end), limites.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        punto: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let local = self.ultimos_limites?.localize(&punto)?;
        let linea = self.ultima_linea.as_ref()?;
        if linea.text != self.texto {
            return None;
        }
        Some(self.a_utf16(linea.closest_index_for_x(local.x + self.desplazamiento)))
    }
}

// ---------------------------------------------------------------- elemento

struct ElementoTexto {
    campo: Entity<Campo>,
}

struct Pintura {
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

impl Render for Campo {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .key_context(CONTEXTO)
            .track_focus(&self.foco)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::borrar))
            .on_action(cx.listener(Self::suprimir))
            .on_action(cx.listener(Self::borrar_palabra))
            .on_action(cx.listener(Self::izquierda))
            .on_action(cx.listener(Self::derecha))
            .on_action(cx.listener(Self::palabra_izquierda))
            .on_action(cx.listener(Self::palabra_derecha))
            .on_action(cx.listener(Self::seleccionar_izquierda))
            .on_action(cx.listener(Self::seleccionar_derecha))
            .on_action(cx.listener(Self::seleccionar_palabra_izquierda))
            .on_action(cx.listener(Self::seleccionar_palabra_derecha))
            .on_action(cx.listener(Self::seleccionar_todo))
            .on_action(cx.listener(Self::inicio))
            .on_action(cx.listener(Self::fin))
            .on_action(cx.listener(Self::seleccionar_inicio))
            .on_action(cx.listener(Self::seleccionar_fin))
            .on_action(cx.listener(Self::pegar))
            .on_action(cx.listener(Self::cortar))
            .on_action(cx.listener(Self::copiar))
            .on_action(cx.listener(|_, _: &Enviar, _, cx| cx.emit(EventoCampo::Enviar)))
            .on_action(cx.listener(|_, _: &EnviarAtras, _, cx| cx.emit(EventoCampo::EnviarAtras)))
            .on_action(cx.listener(|_, _: &Cancelar, _, cx| cx.emit(EventoCampo::Cancelar)))
            .on_action(cx.listener(|_, _: &Arriba, _, cx| cx.emit(EventoCampo::Arriba)))
            .on_action(cx.listener(|_, _: &Abajo, _, cx| cx.emit(EventoCampo::Abajo)))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::al_pulsar))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::al_soltar))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::al_soltar))
            .on_mouse_move(cx.listener(Self::al_mover))
            .child(ElementoTexto { campo: cx.entity() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saltos_por_palabra() {
        let t = "pnpm run dev:web --port 3000";
        assert_eq!(palabra_siguiente(t, 0), 4);
        assert_eq!(palabra_siguiente(t, 4), 8);
        assert_eq!(palabra_anterior(t, 8), 5);
        assert_eq!(palabra_anterior(t, 5), 0);
        assert_eq!(palabra_anterior(t, t.len()), t.len() - 4);
        assert_eq!(palabra_siguiente(t, t.len()), t.len());
        assert_eq!(palabra_anterior(t, 0), 0);
    }

    #[test]
    fn saltos_con_acentos() {
        let t = "año señal";
        assert_eq!(palabra_siguiente(t, 0), "año".len());
        assert_eq!(palabra_anterior(t, t.len()), "año ".len());
    }
}
