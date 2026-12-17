// En Windows, sin la consola que se abriría junto a la ventana. En las
// compilaciones de desarrollo se deja, para ver lo que imprime.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod actualizacion;
mod config;
mod control;
mod deteccion;
mod difuso;
mod formato;
mod historial;
mod huerfanos;
mod idioma;
mod panel;
mod proceso;
mod salida;
mod sistema;
mod ui;
mod vigia;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;

fn main() {
    // `executor status`, `executor run api`…: se cumple la orden y se sale.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        #[cfg(windows)]
        // SAFETY: solo engancha este proceso a la consola de quien lo lanzó.
        unsafe {
            use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
        idioma::poner(config::idioma_guardado().unwrap_or_else(idioma::del_sistema));
        if let Some(codigo) = control::desde_la_terminal(&args) {
            std::process::exit(codigo);
        }
    }
    vigilar_senales();
    actualizacion::limpiar_restos();
    // Lo que dejó abierto una sesión anterior que terminó sin poder cerrarlo.
    let huerfanos = huerfanos::cerrar_los_que_quedaron();
    application().run(move |cx: &mut App| {
        cx.set_app_identity("executor", "Executor");
        ui::campo::registrar_atajos(cx);
        panel::registrar_atajos(cx);
        let (config, config_apartada) = config::cargar();
        idioma::poner(
            config
                .preferencias
                .idioma
                .unwrap_or_else(idioma::del_sistema),
        );
        let (ancho, alto) = config
            .preferencias
            .ventana
            .filter(|(an, al)| *an >= 720. && *al >= 420.)
            .unwrap_or((1180., 760.));
        let bounds = Bounds::centered(None, size(px(ancho), px(alto)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Executor".into()),
                    ..Default::default()
                }),
                app_id: Some("executor".into()),
                window_min_size: Some(size(px(720.), px(420.))),
                ..Default::default()
            },
            move |window, cx| {
                cx.new(|cx| {
                    let mut panel = panel::Panel::new(config, window, cx);
                    panel.avisar_huerfanos(huerfanos, cx);
                    if let Some(ruta) = config_apartada {
                        panel.avisar_config_apartada(&ruta, cx);
                    }
                    panel
                })
            },
        )
        .detach_and_log_err(cx);
        // La limpieza se registra en la app y no en el panel: al cerrar la
        // ventana el panel se destruye antes de que GPUI avise del cierre.
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                detener_procesos();
                cx.quit();
            }
        })
        .detach();
        cx.on_app_quit(|_| {
            detener_procesos();
            async {}
        })
        .detach();
        cx.activate(true);
    });
}

/// Si la app recibe SIGTERM, SIGINT o SIGHUP (cerrar sesión, `kill`, Ctrl+C en la
/// terminal), detiene los procesos que lanzó antes de salir, para no dejar huérfanos.
#[cfg(unix)]
fn vigilar_senales() {
    use signal_hook::{
        consts::{SIGHUP, SIGINT, SIGTERM},
        iterator::Signals,
    };
    let Ok(mut senales) = Signals::new([SIGTERM, SIGINT, SIGHUP]) else {
        return;
    };
    std::thread::spawn(move || {
        if let Some(senal) = senales.forever().next() {
            detener_procesos();
            std::process::exit(128 + senal);
        }
    });
}

/// En Windows, lo mismo con los eventos de consola: Ctrl+C o cerrar la
/// terminal desde la que se abrió Executor.
#[cfg(windows)]
fn vigilar_senales() {
    proceso::vigilar_consola();
}

fn detener_procesos() {
    proceso::detener_al_salir();
}
