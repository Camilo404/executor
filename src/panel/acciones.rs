//! Las acciones del panel, sus atajos de teclado y a qué método llama cada una.

use gpui::{App, Context, Div, KeyBinding, Stateful, actions, prelude::*};

use super::{
    Panel,
    modelo::{Abrir, Filtro},
};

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
        Ir1,
        Ir2,
        Ir3,
        Ir4,
        Ir5,
        Ir6,
        Ir7,
        Ir8,
        Ir9,
    ]
);

/// Atajos que se muestran en la ayuda: (teclas, qué hacen).
pub(super) const ATAJOS: &[(&str, &[(&str, &str)])] = &[
    (
        "Procesos",
        &[
            ("F5", "Ejecutar el proyecto"),
            ("⇧ F5", "Detener"),
            ("Ctrl R", "Reiniciar"),
            ("Ctrl F5", "Ejecutar todos"),
            ("Ctrl Alt F5", "Detener todos"),
            ("Ctrl I", "Escribirle al proceso"),
        ],
    ),
    (
        "Proyectos",
        &[
            ("↑ ↓", "Moverse por la lista"),
            ("Ctrl 1…9", "Ir al proyecto n"),
            ("Alt ↑ ↓", "Cambiar el orden"),
            ("Ctrl O", "Agregar carpeta"),
            ("Ctrl ,", "Ajustes del proyecto"),
            ("Ctrl E", "Abrir en el editor"),
            ("Ctrl T", "Abrir una terminal"),
        ],
    ),
    (
        "Registro",
        &[
            ("Ctrl F", "Buscar"),
            ("Enter · F3", "Coincidencia anterior"),
            ("⇧ Enter · ⇧ F3", "Coincidencia siguiente"),
            ("Alt 1 · 2 · 3", "Ver todo · avisos · errores"),
            ("F8 · ⇧ F8", "Error siguiente · anterior"),
            ("Ctrl C", "Copiar la selección"),
            ("Ctrl A", "Seleccionar todo"),
            ("Ctrl S", "Guardar el registro"),
            ("Ctrl L", "Limpiar"),
            ("Ctrl H", "Mostrar horas"),
            ("Ctrl + · − · 0", "Tamaño de letra"),
            ("Ctrl End", "Ir al final y seguir"),
            ("Ctrl clic", "Abrir enlace o archivo"),
        ],
    ),
    (
        "General",
        &[
            ("Ctrl K · Ctrl P", "Paleta de comandos"),
            ("Ctrl / · F1", "Esta ayuda"),
            ("Esc", "Cerrar"),
        ],
    ),
];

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
        KeyBinding::new("ctrl-1", Ir1, c),
        KeyBinding::new("ctrl-2", Ir2, c),
        KeyBinding::new("ctrl-3", Ir3, c),
        KeyBinding::new("ctrl-4", Ir4, c),
        KeyBinding::new("ctrl-5", Ir5, c),
        KeyBinding::new("ctrl-6", Ir6, c),
        KeyBinding::new("ctrl-7", Ir7, c),
        KeyBinding::new("ctrl-8", Ir8, c),
        KeyBinding::new("ctrl-9", Ir9, c),
    ]);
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
        .on_action(cx.listener(|this, _: &Ir1, _, cx| this.ir_a(0, cx)))
        .on_action(cx.listener(|this, _: &Ir2, _, cx| this.ir_a(1, cx)))
        .on_action(cx.listener(|this, _: &Ir3, _, cx| this.ir_a(2, cx)))
        .on_action(cx.listener(|this, _: &Ir4, _, cx| this.ir_a(3, cx)))
        .on_action(cx.listener(|this, _: &Ir5, _, cx| this.ir_a(4, cx)))
        .on_action(cx.listener(|this, _: &Ir6, _, cx| this.ir_a(5, cx)))
        .on_action(cx.listener(|this, _: &Ir7, _, cx| this.ir_a(6, cx)))
        .on_action(cx.listener(|this, _: &Ir8, _, cx| this.ir_a(7, cx)))
        .on_action(cx.listener(|this, _: &Ir9, _, cx| this.ir_a(8, cx)))
    }
}
