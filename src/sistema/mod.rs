//! Lo que la app le pide al sistema: abrir la carpeta, una terminal o el editor
//! (`abrir`) y medir cuánta CPU y memoria usa un grupo de procesos (`medidas`).

mod abrir;
mod medidas;

pub use abrir::{abrir_carpeta, abrir_en_editor, abrir_terminal, resolver_ruta, ruta_con_linea};
pub use medidas::{
    Dueno, Uso, cpu, dueno_puerto, medir, memoria_total, puerto_en_uso, puertos, terminar,
};
