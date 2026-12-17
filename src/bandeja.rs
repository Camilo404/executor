//! El icono de Executor en la bandeja del sistema: cuando la ventana se
//! cierra, la app sigue ahí con sus procesos, y desde el menú se arrancan o se
//! detienen, se vuelve a abrir la ventana o se sale del todo.
//!
//! En Linux es un StatusNotifierItem (Waybar, quickshell, KDE…). En los demás
//! sistemas todavía no hay bandeja y cerrar la ventana sale como siempre.

// Fuera de Linux todavía no hay icono: el dibujo y el menú esperan su turno.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use futures::channel::mpsc::UnboundedReceiver;

/// Lo que se pide desde el menú de la bandeja.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pedido {
    Mostrar,
    Alternar(usize),
    ArrancarGrupo(usize),
    DetenerGrupo(usize),
    DetenerTodo,
    Salir,
}

/// Cómo está un proyecto, para el menú y el color del icono.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marca {
    Quieto,
    Arrancando,
    EnMarcha,
    Fallo,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resumen {
    /// `(id, nombre, marca)`.
    pub proyectos: Vec<(usize, String, Marca)>,
    /// `(id, nombre, si hay algo de él en marcha)`.
    pub grupos: Vec<(usize, String, bool)>,
    /// Textos del menú en el idioma de la interfaz.
    pub textos: Textos,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Textos {
    pub abrir: String,
    pub detener_todo: String,
    pub salir: String,
    pub grupos: String,
}

impl Resumen {
    fn marca(&self) -> Option<Marca> {
        let marcas = || self.proyectos.iter().map(|(_, _, m)| *m);
        if marcas().any(|m| m == Marca::Fallo) {
            Some(Marca::Fallo)
        } else if marcas().any(|m| m == Marca::Arrancando) {
            Some(Marca::Arrancando)
        } else if marcas().any(|m| m == Marca::EnMarcha) {
            Some(Marca::EnMarcha)
        } else {
            None
        }
    }
}

/// Mezcla dos colores `0xRRGGBB`: `t` = 0 da `a`, 1 da `b`.
fn mezclar(a: u32, b: u32, t: f32) -> [u8; 3] {
    let canal = |c: u32, desplazamiento: u32| ((c >> desplazamiento) & 0xff) as f32;
    let m = |d| (canal(a, d) + (canal(b, d) - canal(a, d)) * t).round() as u8;
    [m(16), m(8), m(0)]
}

/// Distancia de `(x, y)` al segmento `a`–`b`.
fn distancia(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
    ((x - a.0 - t * dx).powi(2) + (y - a.1 - t * dy).powi(2)).sqrt()
}

/// El logo (`>_` sobre el degradado de la app) en ARGB, de `lado` × `lado`,
/// con un punto del color del estado abajo a la derecha.
pub fn pixeles(lado: usize, marca: Option<Marca>) -> Vec<u8> {
    use crate::ui::color;
    let s = lado as f32 / 32.;
    let radio = 7. * s;
    let punto = marca.map(|m| match m {
        Marca::Fallo => color::ROJO,
        Marca::Arrancando => color::AMARILLO,
        Marca::EnMarcha | Marca::Quieto => color::VERDE,
    });
    let mut datos = Vec::with_capacity(lado * lado * 4);
    for fila in 0..lado {
        for col in 0..lado {
            let (x, y) = (col as f32 + 0.5, fila as f32 + 0.5);
            // Cuadrado redondeado: cuánto de este píxel queda dentro (bordes suaves).
            let dx = (radio - x).max(x - (lado as f32 - radio)).max(0.);
            let dy = (radio - y).max(y - (lado as f32 - radio)).max(0.);
            let fuera = (dx * dx + dy * dy).sqrt() - radio;
            let mut alfa = (0.5 - fuera).clamp(0., 1.);
            let mut rgb = mezclar(color::ACENTO, color::ACENTO_2, (x + y) / (2. * lado as f32));
            // `>` y `_` en blanco.
            let trazo = distancia(x, y, (8. * s, 10. * s), (14. * s, 16. * s))
                .min(distancia(x, y, (14. * s, 16. * s), (8. * s, 22. * s)))
                .min(distancia(x, y, (15. * s, 22. * s), (19. * s, 22. * s)));
            let blanco = (1.6 * s + 0.5 - trazo).clamp(0., 1.);
            rgb = [0, 1, 2].map(|i| (rgb[i] as f32 + (255. - rgb[i] as f32) * blanco) as u8);
            if let Some(hex) = punto {
                let d = ((x - 26. * s).powi(2) + (y - 26. * s).powi(2)).sqrt();
                let borde = (6. * s + 0.5 - d).clamp(0., 1.);
                let dentro = (4.5 * s + 0.5 - d).clamp(0., 1.);
                if borde > 0. {
                    rgb = [0, 1, 2].map(|i| (rgb[i] as f32 * (1. - borde)) as u8);
                    alfa = alfa.max(borde);
                }
                let c = mezclar(hex, hex, 0.);
                rgb = [0, 1, 2]
                    .map(|i| (rgb[i] as f32 + (c[i] as f32 - rgb[i] as f32) * dentro) as u8);
            }
            datos.extend([(alfa * 255.) as u8, rgb[0], rgb[1], rgb[2]]);
        }
    }
    datos
}

#[cfg(target_os = "linux")]
mod linux {
    use futures::channel::mpsc::UnboundedSender;
    use ksni::{
        MenuItem,
        menu::{StandardItem, SubMenu},
    };

    use super::*;

    pub struct Icono {
        pub resumen: Resumen,
        pub tx: UnboundedSender<Pedido>,
    }

    fn item(etiqueta: String, pedido: Pedido) -> MenuItem<Icono> {
        StandardItem {
            label: etiqueta,
            activate: Box::new(move |icono: &mut Icono| {
                let _ = icono.tx.unbounded_send(pedido.clone());
            }),
            ..Default::default()
        }
        .into()
    }

    impl ksni::Tray for Icono {
        const MENU_ON_ACTIVATE: bool = false;

        fn id(&self) -> String {
            "executor".into()
        }

        fn title(&self) -> String {
            "Executor".into()
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            [22, 32, 48]
                .into_iter()
                .map(|lado| ksni::Icon {
                    width: lado as i32,
                    height: lado as i32,
                    data: pixeles(lado, self.resumen.marca()),
                })
                .collect()
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            let _ = self.tx.unbounded_send(Pedido::Mostrar);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let r = &self.resumen;
            let mut menu = vec![
                item(r.textos.abrir.clone(), Pedido::Mostrar),
                MenuItem::Separator,
            ];
            for (id, nombre, marca) in &r.proyectos {
                let (simbolo, accion) = match marca {
                    Marca::EnMarcha => ("●", "■"),
                    Marca::Arrancando => ("◐", "■"),
                    Marca::Fallo => ("✗", "▶"),
                    Marca::Quieto => ("○", "▶"),
                };
                menu.push(item(
                    format!("{simbolo}  {nombre}    {accion}"),
                    Pedido::Alternar(*id),
                ));
            }
            if !r.grupos.is_empty() {
                menu.push(
                    SubMenu {
                        label: r.textos.grupos.clone(),
                        submenu: r
                            .grupos
                            .iter()
                            .map(|(id, nombre, en_marcha)| {
                                if *en_marcha {
                                    item(format!("■  {nombre}"), Pedido::DetenerGrupo(*id))
                                } else {
                                    item(format!("▶  {nombre}"), Pedido::ArrancarGrupo(*id))
                                }
                            })
                            .collect(),
                        ..Default::default()
                    }
                    .into(),
                );
            }
            menu.push(MenuItem::Separator);
            if r.proyectos
                .iter()
                .any(|(_, _, m)| matches!(m, Marca::EnMarcha | Marca::Arrancando))
            {
                menu.push(item(r.textos.detener_todo.clone(), Pedido::DetenerTodo));
            }
            menu.push(item(r.textos.salir.clone(), Pedido::Salir));
            menu
        }
    }
}

/// El icono en la bandeja mientras exista.
pub struct Bandeja {
    #[cfg(target_os = "linux")]
    icono: ksni::blocking::Handle<linux::Icono>,
    ultimo: Resumen,
}

impl Bandeja {
    /// Cambia lo que muestra, solo si cambió algo: cada cambio viaja por D-Bus.
    pub fn mostrar(&mut self, resumen: Resumen) {
        if resumen == self.ultimo {
            return;
        }
        self.ultimo = resumen.clone();
        #[cfg(target_os = "linux")]
        self.icono.update(|icono| icono.resumen = resumen);
    }
}

/// Pone el icono en la bandeja, si el escritorio tiene una.
pub fn crear(resumen: Resumen) -> Option<(Bandeja, UnboundedReceiver<Pedido>)> {
    #[cfg(target_os = "linux")]
    {
        use ksni::blocking::TrayMethods;
        let (tx, rx) = futures::channel::mpsc::unbounded();
        let icono = linux::Icono {
            resumen: resumen.clone(),
            tx,
        }
        .spawn()
        .ok()?;
        Some((
            Bandeja {
                icono,
                ultimo: resumen,
            },
            rx,
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = resumen;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_icono_es_argb_del_tamano_pedido() {
        let datos = pixeles(32, Some(Marca::EnMarcha));
        assert_eq!(datos.len(), 32 * 32 * 4);
        // La esquina queda transparente y el centro, opaco.
        assert_eq!(datos[0], 0);
        let centro = (16 * 32 + 16) * 4;
        assert_eq!(datos[centro], 255);
    }

    #[test]
    fn la_marca_del_icono_es_la_mas_grave() {
        let mut r = Resumen::default();
        assert_eq!(r.marca(), None);
        r.proyectos = vec![
            (0, "a".into(), Marca::EnMarcha),
            (1, "b".into(), Marca::Fallo),
        ];
        assert_eq!(r.marca(), Some(Marca::Fallo));
    }
}
