//! Las acciones del panel, sus atajos de teclado y a qué método llama cada una.

use gpui::{App, Context, Div, KeyBinding, Stateful, actions, prelude::*};

use super::{
    Panel,
    modelo::{Abrir, Filtro},
};
use crate::idioma::t;

actions!(
    panel,
    [
        Ejecutar,
        Detener,
        Reiniciar,
        EjecutarTodos,
        DetenerTodos,
        Anterior,
        Siguiente,
        SubirProyecto,
        BajarProyecto,
        Agregar,
        CopiarSeleccion,
        SeleccionarTodo,
        Escapar,
        Buscar,
        BuscarSiguiente,
        BuscarAnterior,
        Limpiar,
        Exportar,
        AgrandarLetra,
        AchicarLetra,
        LetraNormal,
        IrAlFinal,
        MostrarAtajos,
        AbrirAjustes,
        AbrirEditor,
        AbrirTerminal,
        AlternarHoras,
        FiltroTodo,
        FiltroAvisos,
        FiltroErrores,
        AbrirPaleta,
        SiguienteError,
        ErrorAnterior,
        EnfocarEntrada,
        CambiarRama,
        ElegirComando,
        MostrarPuertos,
    ]
);

/// Ctrl 1…9: va al proyecto en esa posición de la lista (desde 0).
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = panel, no_json)]
pub(super) struct IrA(usize);

/// Las teclas de [`IrA`], para mostrarlas junto a cada proyecto.
pub(super) const TECLAS_IR_A: [&str; 9] = [
    "Ctrl 1", "Ctrl 2", "Ctrl 3", "Ctrl 4", "Ctrl 5", "Ctrl 6", "Ctrl 7", "Ctrl 8", "Ctrl 9",
];

/// Atajos que se muestran en la ayuda, por grupo: (título, [(teclas, qué hacen)]).
pub(super) fn atajos() -> [(&'static str, Vec<(&'static str, &'static str)>); 4] {
    [
        (
            t("PROCESOS", "PROCESSES"),
            vec![
                ("F5", t("Ejecutar el proyecto", "Run the project")),
                ("⇧ F5", t("Detener", "Stop")),
                ("Ctrl R", t("Reiniciar", "Restart")),
                ("Ctrl F5", t("Ejecutar todos", "Run all")),
                ("Ctrl Alt F5", t("Detener todos", "Stop all")),
                ("Ctrl I", t("Escribirle al proceso", "Type to the process")),
            ],
        ),
        (
            t("PROYECTOS", "PROJECTS"),
            vec![
                ("↑ ↓", t("Moverse por la lista", "Move through the list")),
                ("Ctrl 1…9", t("Ir al proyecto n", "Go to project n")),
                ("Alt ↑ ↓", t("Cambiar el orden", "Reorder")),
                ("Ctrl O", t("Agregar carpeta", "Add folder")),
                ("Ctrl ,", t("Ajustes del proyecto", "Project settings")),
                ("Ctrl M", t("Elegir comando", "Choose command")),
                ("Ctrl B", t("Cambiar de rama", "Switch branch")),
                ("Ctrl E", t("Abrir en el editor", "Open in the editor")),
                ("Ctrl T", t("Abrir una terminal", "Open a terminal")),
            ],
        ),
        (
            t("REGISTRO", "OUTPUT"),
            vec![
                ("Ctrl F", t("Buscar", "Search")),
                ("Enter · F3", t("Coincidencia anterior", "Previous match")),
                ("⇧ Enter · ⇧ F3", t("Coincidencia siguiente", "Next match")),
                (
                    "Alt 1 · 2 · 3",
                    t(
                        "Ver todo · avisos · errores",
                        "Show all · warnings · errors",
                    ),
                ),
                (
                    "F8 · ⇧ F8",
                    t("Error siguiente · anterior", "Next · previous error"),
                ),
                ("Ctrl C", t("Copiar la selección", "Copy the selection")),
                ("Ctrl A", t("Seleccionar todo", "Select all")),
                ("Ctrl S", t("Guardar el registro", "Save the output")),
                ("Ctrl L", t("Limpiar", "Clear")),
                ("Ctrl H", t("Mostrar horas", "Show times")),
                ("Ctrl + · − · 0", t("Tamaño de letra", "Font size")),
                (
                    "Ctrl End",
                    t("Ir al final y seguir", "Jump to end and follow"),
                ),
                (
                    t("Ctrl clic", "Ctrl click"),
                    t("Abrir enlace o archivo", "Open link or file"),
                ),
            ],
        ),
        (
            "GENERAL",
            vec![
                (
                    "Ctrl K · Ctrl P",
                    t("Paleta de comandos", "Command palette"),
                ),
                ("Ctrl Alt P", t("Puertos en uso", "Ports in use")),
                ("Ctrl / · F1", t("Esta ayuda", "This help")),
                ("Esc", t("Cerrar", "Close")),
            ],
        ),
    ]
}

pub(super) const CONTEXTO: &str = "Panel";

pub fn registrar_atajos(cx: &mut App) {
    let c = Some(CONTEXTO);
    cx.bind_keys([
        KeyBinding::new("f5", Ejecutar, c),
        KeyBinding::new("shift-f5", Detener, c),
        KeyBinding::new("ctrl-shift-f5", Reiniciar, c),
        KeyBinding::new("ctrl-r", Reiniciar, c),
        KeyBinding::new("ctrl-f5", EjecutarTodos, c),
        KeyBinding::new("ctrl-alt-f5", DetenerTodos, c),
        KeyBinding::new("up", Anterior, c),
        KeyBinding::new("down", Siguiente, c),
        KeyBinding::new("alt-up", SubirProyecto, c),
        KeyBinding::new("alt-down", BajarProyecto, c),
        KeyBinding::new("ctrl-o", Agregar, c),
        KeyBinding::new("ctrl-c", CopiarSeleccion, c),
        KeyBinding::new("ctrl-shift-c", CopiarSeleccion, c),
        KeyBinding::new("ctrl-a", SeleccionarTodo, c),
        KeyBinding::new("escape", Escapar, c),
        KeyBinding::new("ctrl-f", Buscar, c),
        KeyBinding::new("f3", BuscarAnterior, c),
        KeyBinding::new("shift-f3", BuscarSiguiente, c),
        KeyBinding::new("ctrl-l", Limpiar, c),
        KeyBinding::new("ctrl-s", Exportar, c),
        KeyBinding::new("ctrl-=", AgrandarLetra, c),
        KeyBinding::new("ctrl-+", AgrandarLetra, c),
        KeyBinding::new("ctrl-shift-=", AgrandarLetra, c),
        KeyBinding::new("ctrl--", AchicarLetra, c),
        KeyBinding::new("ctrl-0", LetraNormal, c),
        KeyBinding::new("ctrl-end", IrAlFinal, c),
        KeyBinding::new("ctrl-/", MostrarAtajos, c),
        KeyBinding::new("f1", MostrarAtajos, c),
        KeyBinding::new("ctrl-,", AbrirAjustes, c),
        KeyBinding::new("ctrl-e", AbrirEditor, c),
        KeyBinding::new("ctrl-t", AbrirTerminal, c),
        KeyBinding::new("ctrl-h", AlternarHoras, c),
        KeyBinding::new("alt-1", FiltroTodo, c),
        KeyBinding::new("alt-2", FiltroAvisos, c),
        KeyBinding::new("alt-3", FiltroErrores, c),
        KeyBinding::new("ctrl-k", AbrirPaleta, c),
        KeyBinding::new("ctrl-p", AbrirPaleta, c),
        KeyBinding::new("f8", SiguienteError, c),
        KeyBinding::new("shift-f8", ErrorAnterior, c),
        KeyBinding::new("ctrl-i", EnfocarEntrada, c),
        KeyBinding::new("ctrl-b", CambiarRama, c),
        KeyBinding::new("ctrl-m", ElegirComando, c),
        KeyBinding::new("ctrl-alt-p", MostrarPuertos, c),
    ]);
    cx.bind_keys(
        [
            "ctrl-1", "ctrl-2", "ctrl-3", "ctrl-4", "ctrl-5", "ctrl-6", "ctrl-7", "ctrl-8",
            "ctrl-9",
        ]
        .into_iter()
        .enumerate()
        .map(|(posicion, tecla)| KeyBinding::new(tecla, IrA(posicion), c)),
    );
}

impl Panel {
    /// Conecta cada acción con lo que hace en el panel.
    pub(super) fn con_acciones(raiz: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        raiz.on_action(cx.listener(|this, _: &Ejecutar, _, cx| {
            if let Some(id) = this.seleccionado {
                this.ejecutar(id, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &Detener, _, cx| {
            if let Some(id) = this.seleccionado {
                this.detener(id, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &Reiniciar, _, cx| {
            if let Some(id) = this.seleccionado {
                this.reiniciar(id, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &EjecutarTodos, _, cx| this.ejecutar_todos(cx)))
        .on_action(cx.listener(|this, _: &MostrarPuertos, _, cx| this.abrir_puertos(cx)))
        .on_action(cx.listener(|this, _: &DetenerTodos, _, cx| this.detener_todos(cx)))
        .on_action(cx.listener(|this, _: &Anterior, _, cx| this.mover_seleccion(-1, cx)))
        .on_action(cx.listener(|this, _: &Siguiente, _, cx| this.mover_seleccion(1, cx)))
        .on_action(
            cx.listener(|this, _: &SubirProyecto, _, cx| this.desplazar_seleccionado(-1, cx)),
        )
        .on_action(cx.listener(|this, _: &BajarProyecto, _, cx| this.desplazar_seleccionado(1, cx)))
        .on_action(cx.listener(|this, _: &Agregar, _, cx| this.elegir_carpetas(cx)))
        .on_action(cx.listener(|this, _: &CopiarSeleccion, _, cx| this.copiar(false, cx)))
        .on_action(cx.listener(|this, _: &SeleccionarTodo, _, cx| this.seleccionar_todo(cx)))
        .on_action(cx.listener(|this, _: &Escapar, window, cx| this.escapar(window, cx)))
        .on_action(cx.listener(|this, _: &Buscar, window, cx| this.abrir_busqueda(window, cx)))
        .on_action(cx.listener(|this, _: &BuscarAnterior, window, cx| {
            if !this.buscando {
                this.abrir_busqueda(window, cx);
            } else {
                this.ir_a_coincidencia(-1, cx)
            }
        }))
        .on_action(cx.listener(|this, _: &BuscarSiguiente, window, cx| {
            if !this.buscando {
                this.abrir_busqueda(window, cx);
            } else {
                this.ir_a_coincidencia(1, cx)
            }
        }))
        .on_action(cx.listener(|this, _: &Limpiar, _, cx| this.limpiar(cx)))
        .on_action(cx.listener(|this, _: &Exportar, _, cx| this.exportar(cx)))
        .on_action(cx.listener(|this, _: &AgrandarLetra, _, cx| this.cambiar_letra(1., cx)))
        .on_action(cx.listener(|this, _: &AchicarLetra, _, cx| this.cambiar_letra(-1., cx)))
        .on_action(cx.listener(|this, _: &LetraNormal, _, cx| this.cambiar_letra(0., cx)))
        .on_action(cx.listener(|this, _: &IrAlFinal, _, cx| this.ir_al_final(cx)))
        .on_action(cx.listener(|this, _: &MostrarAtajos, _, cx| {
            this.atajos = !this.atajos;
            cx.notify();
        }))
        .on_action(
            cx.listener(|this, _: &AbrirAjustes, window, cx| this.alternar_ajustes(window, cx)),
        )
        .on_action(cx.listener(|this, _: &AbrirEditor, _, cx| this.abrir(Abrir::Editor, cx)))
        .on_action(cx.listener(|this, _: &AbrirTerminal, _, cx| this.abrir(Abrir::Terminal, cx)))
        .on_action(cx.listener(|this, _: &AlternarHoras, _, cx| this.alternar_horas(cx)))
        .on_action(cx.listener(|this, _: &FiltroTodo, _, cx| this.poner_filtro(Filtro::Todo, cx)))
        .on_action(
            cx.listener(|this, _: &FiltroAvisos, _, cx| this.poner_filtro(Filtro::Avisos, cx)),
        )
        .on_action(
            cx.listener(|this, _: &FiltroErrores, _, cx| this.poner_filtro(Filtro::Errores, cx)),
        )
        .on_action(cx.listener(|this, _: &AbrirPaleta, window, cx| this.abrir_paleta(window, cx)))
        .on_action(cx.listener(|this, _: &SiguienteError, _, cx| this.saltar_error(1, cx)))
        .on_action(cx.listener(|this, _: &ErrorAnterior, _, cx| this.saltar_error(-1, cx)))
        .on_action(
            cx.listener(|this, _: &EnfocarEntrada, window, cx| this.enfocar_entrada(window, cx)),
        )
        .on_action(cx.listener(|this, IrA(posicion): &IrA, _, cx| this.ir_a(*posicion, cx)))
        .on_action(cx.listener(|this, _: &ElegirComando, window, cx| {
            if let Some(id) = this.seleccionado {
                this.abrir_comandos(id, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &CambiarRama, window, cx| {
            if let Some(id) = this.seleccionado {
                this.abrir_ramas(id, window, cx);
            }
        }))
    }
}
