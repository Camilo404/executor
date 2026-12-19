mod abrir;
pub mod git;
pub mod http;
mod medidas;

#[cfg(unix)]
pub use abrir::en_terminal;
pub use abrir::{abrir_carpeta, abrir_en_editor, abrir_terminal, resolver_ruta, ruta_con_linea};
#[cfg(windows)]
pub use medidas::nombre_de_proceso;
pub use medidas::{
    Dueno, Escucha, Uso, cpu, dueno_puerto, en_escucha, grupo_e_inicio, medir_grupos,
    memoria_total, procesos_de_grupo, puerto_en_uso, puerto_libre, terminar,
};
