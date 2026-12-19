#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod actualizacion;
mod bandeja;
mod config;
mod control;
mod deteccion;
mod difuso;
mod formato;
mod historial;
mod huerfanos;
mod idioma;
mod mcp;
mod panel;
mod proceso;
mod salida;
mod sistema;
mod tunel;
mod ui;
mod ventana;
mod vigia;

use gpui::App;
use gpui_platform::application;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        #[cfg(windows)]
        if args[0] != "mcp" {
            unsafe {
                use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
                AttachConsole(ATTACH_PARENT_PROCESS);
            }
        }
        idioma::poner(config::idioma_guardado().unwrap_or_else(idioma::del_sistema));
        if let Some(codigo) = control::desde_la_terminal(&args) {
            std::process::exit(codigo);
        }
    }
    if control::pedir(control::Orden::Mostrar).is_ok_and(|r| r.ok) {
        return;
    }
    vigilar_senales();
    actualizacion::limpiar_restos();
    let huerfanos = huerfanos::cerrar_los_que_quedaron();
    application()
        .with_assets(ui::Iconos)
        .run(move |cx: &mut App| {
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
            let tamano = config.preferencias.ventana.unwrap_or((1180., 760.));
            ventana::abrir(tamano, cx, move |window, cx| {
                let mut panel = panel::Panel::new(config, window, cx);
                panel.avisar_huerfanos(huerfanos, cx);
                if let Some(ruta) = config_apartada {
                    panel.avisar_config_apartada(&ruta, cx);
                }
                panel
            });
            cx.on_window_closed(|cx, _| {
                let en_bandeja = ventana::panel(cx).is_some_and(|p| p.read(cx).tiene_bandeja());
                if cx.windows().is_empty() && !en_bandeja {
                    cx.quit();
                }
            })
            .detach();
            cx.on_app_quit(|cx| {
                if let Some(panel) = ventana::panel(cx) {
                    panel.read(cx).guardar_historiales();
                }
                detener_procesos();
                async {}
            })
            .detach();
            cx.activate(true);
        });
}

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

#[cfg(windows)]
fn vigilar_senales() {
    proceso::vigilar_consola();
}

fn detener_procesos() {
    proceso::detener_al_salir();
}
