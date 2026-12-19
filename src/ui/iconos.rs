use std::borrow::Cow;

use gpui::{AssetSource, Rgba, SharedString, Svg, prelude::*, px, svg};

macro_rules! trazo {
    ($($c:expr),* $(,)?) => {
        concat!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' ",
            "stroke='#000' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'>",
            $($c,)*
            "</svg>"
        )
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icono {
    Abrir,
    Ajustes,
    Alerta,
    Ayuda,
    Buscar,
    Campana,
    Capas,
    Carpeta,
    ChevronAbajo,
    ChevronArriba,
    ChevronDerecha,
    Compartir,
    Contraste,
    Copiar,
    Derecha,
    Destello,
    Detener,
    Directorio,
    Editar,
    Editor,
    Ejecutar,
    Guardar,
    Hecho,
    Idioma,
    Info,
    Izquierda,
    Limpiar,
    Mas,
    Prohibido,
    Puertos,
    Punto,
    Quitar,
    Rama,
    Rayo,
    Reiniciar,
    Reloj,
    Subir,
    Terminal,
    Traer,
}

const TODOS: [Icono; 39] = [
    Icono::Abrir,
    Icono::Ajustes,
    Icono::Alerta,
    Icono::Ayuda,
    Icono::Buscar,
    Icono::Campana,
    Icono::Capas,
    Icono::Carpeta,
    Icono::ChevronAbajo,
    Icono::ChevronArriba,
    Icono::ChevronDerecha,
    Icono::Compartir,
    Icono::Contraste,
    Icono::Copiar,
    Icono::Derecha,
    Icono::Destello,
    Icono::Detener,
    Icono::Directorio,
    Icono::Editar,
    Icono::Editor,
    Icono::Ejecutar,
    Icono::Guardar,
    Icono::Hecho,
    Icono::Idioma,
    Icono::Info,
    Icono::Izquierda,
    Icono::Limpiar,
    Icono::Mas,
    Icono::Prohibido,
    Icono::Puertos,
    Icono::Punto,
    Icono::Quitar,
    Icono::Rama,
    Icono::Rayo,
    Icono::Reiniciar,
    Icono::Reloj,
    Icono::Subir,
    Icono::Terminal,
    Icono::Traer,
];

impl Icono {
    fn nombre(self) -> &'static str {
        match self {
            Icono::Ayuda => "ayuda",
            Icono::Campana => "campana",
            Icono::Capas => "capas",
            Icono::Contraste => "contraste",
            Icono::Derecha => "derecha",
            Icono::Destello => "destello",
            Icono::Directorio => "directorio",
            Icono::Editar => "editar",
            Icono::Idioma => "idioma",
            Icono::Izquierda => "izquierda",
            Icono::Prohibido => "prohibido",
            Icono::Puertos => "puertos",
            Icono::Rama => "rama",
            Icono::Rayo => "rayo",
            Icono::Subir => "subir",
            Icono::ChevronAbajo => "chevron-abajo",
            Icono::ChevronArriba => "chevron-arriba",
            Icono::ChevronDerecha => "chevron-derecha",
            Icono::Info => "info",
            Icono::Abrir => "abrir",
            Icono::Ajustes => "ajustes",
            Icono::Alerta => "alerta",
            Icono::Buscar => "buscar",
            Icono::Carpeta => "carpeta",
            Icono::Compartir => "compartir",
            Icono::Copiar => "copiar",
            Icono::Detener => "detener",
            Icono::Editor => "editor",
            Icono::Ejecutar => "ejecutar",
            Icono::Guardar => "guardar",
            Icono::Hecho => "hecho",
            Icono::Limpiar => "limpiar",
            Icono::Mas => "mas",
            Icono::Punto => "punto",
            Icono::Quitar => "quitar",
            Icono::Reiniciar => "reiniciar",
            Icono::Reloj => "reloj",
            Icono::Terminal => "terminal",
            Icono::Traer => "traer",
        }
    }

    fn ruta(self) -> String {
        format!("iconos/{}.svg", self.nombre())
    }

    fn svg(self) -> &'static str {
        match self {
            Icono::Ayuda => trazo!(
                "<circle cx='12' cy='12' r='8.5'/><path d='M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.6.3-1 .9-1 1.6v.6M12 17h.01'/>"
            ),
            Icono::Campana => trazo!(
                "<path d='M6 16v-5a6 6 0 0 1 12 0v5l1.5 2h-15z'/><path d='M10 20.5a2 2 0 0 0 4 0'/>"
            ),
            Icono::Capas => trazo!(
                "<path d='m12 3.5 8.5 4.5-8.5 4.5L3.5 8z'/><path d='m3.5 12.5 8.5 4.5 8.5-4.5'/>"
            ),
            Icono::Contraste => trazo!(
                "<circle cx='12' cy='12' r='8.5'/><path d='M12 3.5a8.5 8.5 0 0 1 0 17z' fill='#000' stroke='none'/>"
            ),
            Icono::Derecha => trazo!("<path d='M4 12h15M14 7l5 5-5 5'/>"),
            Icono::Destello => {
                trazo!("<path d='M12 3.5 13.8 10l6.7 2-6.7 2-1.8 6.5-1.8-6.5-6.7-2 6.7-2z'/>")
            }
            Icono::Directorio => trazo!(
                "<path d='M3 7.5A2.5 2.5 0 0 1 5.5 5H9l2 2.5h7.5A2.5 2.5 0 0 1 21 10v7.5a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5z'/>"
            ),
            Icono::Editar => trazo!("<path d='M4 20h4L19 9l-4-4L4 16z'/><path d='m13 7 4 4'/>"),
            Icono::Idioma => trazo!(
                "<circle cx='12' cy='12' r='8.5'/><path d='M3.5 12h17M12 3.5c2.3 2.5 3.4 5.3 3.4 8.5s-1.1 6-3.4 8.5c-2.3-2.5-3.4-5.3-3.4-8.5s1.1-6 3.4-8.5z'/>"
            ),
            Icono::Izquierda => trazo!("<path d='M20 12H5M10 7l-5 5 5 5'/>"),
            Icono::Prohibido => trazo!("<circle cx='12' cy='12' r='8.5'/><path d='m6 6 12 12'/>"),
            Icono::Puertos => {
                trazo!("<path d='M4 8h14M14.5 4.5 18 8l-3.5 3.5M20 16H6M9.5 12.5 6 16l3.5 3.5'/>")
            }
            Icono::Rama => trazo!(
                "<circle cx='6' cy='5.5' r='2'/><circle cx='6' cy='18.5' r='2'/><circle cx='18' cy='7.5' r='2'/><path d='M6 7.5v9M18 9.5a5 5 0 0 1-5 5H9a3 3 0 0 0-3 2'/>"
            ),
            Icono::Rayo => trazo!("<path d='M13 3 5 13.5h6L10 21l8-10.5h-6z'/>"),
            Icono::Subir => trazo!("<path d='M12 20V5M6.5 10.5 12 5l5.5 5.5'/>"),
            Icono::ChevronAbajo => trazo!("<path d='m6 9 6 6 6-6'/>"),
            Icono::ChevronArriba => trazo!("<path d='m6 15 6-6 6 6'/>"),
            Icono::ChevronDerecha => trazo!("<path d='m9 6 6 6-6 6'/>"),
            Icono::Info => {
                trazo!("<circle cx='12' cy='12' r='8.5'/><path d='M12 11v5.5M12 7.5h.01'/>")
            }
            Icono::Abrir => trazo!(
                "<path d='M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5'/>"
            ),
            Icono::Ajustes => trazo!(
                "<path d='M4 7h9M17 7h3M4 17h3M11 17h9'/>",
                "<circle cx='15' cy='7' r='2'/><circle cx='9' cy='17' r='2'/>"
            ),
            Icono::Alerta => trazo!(
                "<path d='M10.3 4.2 2.6 17.5a2 2 0 0 0 1.7 3h15.4a2 2 0 0 0 1.7-3L13.7 4.2a2 2 0 0 0-3.4 0z'/>",
                "<path d='M12 10v3.5M12 17h.01'/>"
            ),
            Icono::Buscar => trazo!("<circle cx='11' cy='11' r='6.5'/><path d='m20 20-4.4-4.4'/>"),
            Icono::Carpeta => trazo!(
                "<path d='M3 7.5A2.5 2.5 0 0 1 5.5 5H9l2 2.5h7.5A2.5 2.5 0 0 1 21 10v7.5a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5z'/>",
                "<path d='M12 11v5M9.5 13.5h5'/>"
            ),
            Icono::Compartir => trazo!(
                "<path d='M12 14V3M7.5 7.5 12 3l4.5 4.5M5 12v7a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-7'/>"
            ),
            Icono::Copiar => trazo!(
                "<rect x='9' y='9' width='12' height='12' rx='2'/>",
                "<path d='M15 9V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h4'/>"
            ),
            Icono::Detener => trazo!(
                "<rect x='5' y='5' width='14' height='14' rx='2.5' fill='#000' stroke='none'/>"
            ),
            Icono::Editor => trazo!("<path d='m8.5 7-5 5 5 5M15.5 7l5 5-5 5'/>"),
            Icono::Ejecutar => trazo!(
                "<path d='M7 5.2v13.6a1 1 0 0 0 1.5.86l11-6.8a1 1 0 0 0 0-1.72l-11-6.8A1 1 0 0 0 7 5.2z' fill='#000'/>"
            ),
            Icono::Guardar => trazo!("<path d='M12 4v11M7 10l5 5 5-5M4 20h16'/>"),
            Icono::Hecho => trazo!("<path d='m5 12.5 4.5 4.5L19 7'/>"),
            Icono::Limpiar => trazo!("<path d='M4 6h16M4 12h8M4 18h7M15 13l5 5M20 13l-5 5'/>"),
            Icono::Mas => trazo!("<path d='M12 5v14M5 12h14'/>"),
            Icono::Punto => trazo!("<circle cx='12' cy='12' r='12' fill='#000' stroke='none'/>"),
            Icono::Quitar => trazo!(
                "<path d='M4 7h16M10 7V4.5h4V7M6.5 7l.8 12.1a1 1 0 0 0 1 .9h7.4a1 1 0 0 0 1-.9L17.5 7M10 11v5M14 11v5'/>"
            ),
            Icono::Reiniciar => {
                trazo!("<path d='M20 12a8 8 0 1 1-2.34-5.66'/><path d='M18 2.5v4h-4'/>")
            }
            Icono::Reloj => trazo!("<circle cx='12' cy='12' r='8.5'/><path d='M12 7.5V12l3 2'/>"),
            Icono::Terminal => trazo!("<path d='m5 7 5 5-5 5M12.5 18H19'/>"),
            Icono::Traer => trazo!("<path d='M12 4v15M6.5 13.5 12 19l5.5-5.5'/>"),
        }
    }
}

pub fn icono(icono: Icono, tamano: f32, color: impl Into<Rgba>) -> Svg {
    svg()
        .path(icono.ruta())
        .flex_none()
        .size(px(tamano))
        .text_color(color.into())
}

pub struct Iconos;

impl AssetSource for Iconos {
    fn load(&self, ruta: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(TODOS
            .iter()
            .find(|i| i.ruta() == ruta)
            .map(|i| Cow::Borrowed(i.svg().as_bytes())))
    }

    fn list(&self, ruta: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(TODOS
            .iter()
            .map(|i| i.ruta())
            .filter(|r| r.starts_with(ruta))
            .map(SharedString::from)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_icono_es_un_svg_que_se_puede_cargar() {
        for i in TODOS {
            let datos = Iconos.load(&i.ruta()).unwrap().unwrap();
            let texto = std::str::from_utf8(&datos).unwrap();
            assert!(
                texto.starts_with("<svg") && texto.ends_with("</svg>"),
                "{i:?}"
            );
            assert_eq!(
                texto.matches('<').count(),
                texto.matches('>').count(),
                "{i:?}"
            );
        }
        assert!(Iconos.load("iconos/no-existe.svg").unwrap().is_none());
        assert_eq!(Iconos.list("iconos/").unwrap().len(), TODOS.len());
    }
}
