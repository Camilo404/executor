//! Lo que la app le pide al sistema: abrir la carpeta, una terminal o el editor
//! (`abrir`) y medir cuánta CPU y memoria usa un grupo de procesos (`medidas`).

mod abrir;
pub mod git;
pub mod http;
mod medidas;

/// Para instalar actualizaciones con pacman; en Windows se instalan sin terminal.
#[cfg(unix)]
pub use abrir::en_terminal;
pub use abrir::{abrir_carpeta, abrir_en_editor, abrir_terminal, resolver_ruta, ruta_con_linea};
#[cfg(windows)]
pub use medidas::nombre_de_proceso;
pub use medidas::{
    Dueno, Escucha, Uso, cpu, dueno_puerto, en_escucha, grupo_e_inicio, medir_grupos,
    memoria_total, procesos_de_grupo, puerto_en_uso, puerto_libre, terminar,
};
