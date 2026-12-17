//! La ventana principal: abrirla, traerla al frente y volver a abrirla desde la
//! bandeja con el mismo [`Panel`], que vive mientras viva la app (así cerrar
//! la ventana no deja los procesos sin dueño).

use gpui::{
    App, Bounds, Entity, Global, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};

use crate::panel::Panel;

/// El panel de la app, para volver a ponerlo en una ventana nueva.
struct PanelDeLaApp(Entity<Panel>);

impl Global for PanelDeLaApp {}

fn opciones(tamano: (f32, f32), cx: &mut App) -> WindowOptions {
    let (ancho, alto) = Some(tamano)
        .filter(|(an, al)| *an >= 720. && *al >= 420.)
        .unwrap_or((1180., 760.));
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(ancho), px(alto)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Executor".into()),
            ..Default::default()
        }),
        app_id: Some("executor".into()),
        window_min_size: Some(size(px(720.), px(420.))),
        ..Default::default()
    }
}

/// Abre la primera ventana con un panel nuevo, hecho por `crear`.
pub fn abrir(
    tamano: (f32, f32),
    cx: &mut App,
    crear: impl FnOnce(&mut gpui::Window, &mut gpui::Context<Panel>) -> Panel + 'static,
) {
    let opciones = opciones(tamano, cx);
    cx.open_window(opciones, |window, cx| {
        let panel = cx.new(|cx| crear(window, cx));
        cx.set_global(PanelDeLaApp(panel.clone()));
        panel
    })
    .detach_and_log_err(cx);
}

/// El panel de la app, si ya se creó.
pub fn panel(cx: &App) -> Option<Entity<Panel>> {
    cx.try_global::<PanelDeLaApp>().map(|p| p.0.clone())
}

/// Trae la ventana al frente o, si se cerró (y la app sigue en la bandeja),
/// abre otra con el mismo panel.
pub fn mostrar(cx: &mut App) {
    if let Some(ventana) = cx.windows().into_iter().next() {
        ventana
            .update(cx, |_, window, _| window.activate_window())
            .ok();
        cx.activate(true);
        return;
    }
    let Some(panel) = panel(cx) else {
        return;
    };
    let tamano = panel.read(cx).tamano_ventana();
    let opciones = opciones(tamano, cx);
    cx.open_window(opciones, move |window, cx| {
        panel.update(cx, |p, cx| p.conectar_ventana(window, cx));
        panel
    })
    .detach_and_log_err(cx);
    cx.activate(true);
}
