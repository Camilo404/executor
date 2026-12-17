//! Lo que la app le pide al sistema: abrir la carpeta, una terminal o el editor
//! (`abrir`) y medir cuánta CPU y memoria usa un grupo de procesos (`medidas`).

mod abrir;
mod medidas;

pub use abrir::{
    abrir_carpeta, abrir_en_editor, abrir_terminal, en_terminal, resolver_ruta, ruta_con_linea,
};
pub use medidas::{
    Dueno, Uso, cpu, dueno_puerto, grupo_e_inicio, medir_grupos, memoria_total, procesos_de_grupo,
    puerto_en_uso, terminar,
};
