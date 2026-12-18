//! Control desde la terminal: `executor status`, `executor run api`… La
//! ventana abierta escucha en `127.0.0.1` (en un puerto libre) y anota el
//! puerto y un token aleatorio en un archivo que solo puede leer su usuario;
//! la línea de comandos lo lee, se conecta y manda el pedido. Cada conexión
//! lleva un pedido en JSON y recibe una respuesta en JSON.

use std::{
    hash::{BuildHasher, Hasher},
    io::{self, BufRead, BufReader, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::mpsc,
    thread,
    time::Duration,
};

use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use serde::{Deserialize, Serialize};

use crate::{idioma::t, tr};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "orden", rename_all = "snake_case")]
pub enum Orden {
    /// Trae al frente la ventana (o la vuelve a abrir, si está en la bandeja).
    Mostrar,
    Estado,
    /// El estado de cada proyecto y grupo, en JSON ([`Resumen`]); con `nombre`,
    /// solo el de ese proyecto, o el de ese grupo y sus proyectos.
    Resumen {
        #[serde(default)]
        nombre: Option<String>,
    },
    Ejecutar {
        nombre: String,
    },
    Detener {
        nombre: String,
    },
    Reiniciar {
        nombre: String,
    },
    /// Vuelve a arrancar un proyecto en otro puerto, porque el suyo está ocupado.
    OtroPuerto {
        nombre: String,
    },
    /// Las líneas del registro desde la absoluta `desde` o, sin ella, las últimas `lineas`.
    Registro {
        nombre: String,
        desde: Option<usize>,
        lineas: usize,
        #[serde(default, skip_serializing_if = "Solo::es_todo")]
        solo: Solo,
    },
}

/// Qué líneas del registro se piden: todas, avisos y errores, o solo errores.
/// Los mensajes de Executor (el comando, cómo terminó) van siempre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Solo {
    #[default]
    Todo,
    Avisos,
    Errores,
}

impl Solo {
    fn es_todo(&self) -> bool {
        *self == Solo::Todo
    }
}

/// Lo que contesta [`Orden::Resumen`]. Los nombres van en inglés porque es lo
/// mismo que recibe un agente por MCP (ver [`crate::mcp`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Resumen {
    #[serde(rename = "projects")]
    pub proyectos: Vec<ResumenProyecto>,
    #[serde(rename = "groups")]
    pub grupos: Vec<ResumenGrupo>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ResumenProyecto {
    #[serde(rename = "name")]
    pub nombre: String,
    #[serde(rename = "folder")]
    pub ruta: String,
    #[serde(rename = "command")]
    pub comando: Option<String>,
    #[serde(rename = "state")]
    pub estado: EstadoResumen,
    /// El estado como se ve en la ventana: «Falló (código 1)».
    #[serde(rename = "detail")]
    pub detalle: String,
    pub url: Option<String>,
    #[serde(rename = "ports")]
    pub puertos: Vec<u16>,
    /// Su enlace público, si la persona abrió uno desde Executor.
    #[serde(rename = "public_url")]
    pub url_publica: Option<String>,
    #[serde(rename = "uptime_seconds")]
    pub en_marcha: Option<u64>,
    #[serde(rename = "ready_after_ms")]
    pub listo_en: Option<u64>,
    /// Errores y avisos en el registro de la ejecución actual (o la última).
    #[serde(rename = "errors")]
    pub errores: usize,
    #[serde(rename = "warnings")]
    pub avisos: usize,
    /// Lo que Executor sabe que salió mal: un puerto ocupado, un programa que falta…
    #[serde(rename = "problem")]
    pub problema: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoResumen {
    #[default]
    Stopped,
    Starting,
    Ready,
    Stopping,
    /// Se cayó y va a arrancar otra vez (reinicio automático).
    Restarting,
    /// Terminó con código 0, como una migración.
    Finished,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ResumenGrupo {
    #[serde(rename = "name")]
    pub nombre: String,
    /// Sus proyectos, en el orden en que arrancan.
    #[serde(rename = "projects")]
    pub proyectos: Vec<String>,
    /// Si está arrancando sus proyectos uno tras otro.
    #[serde(rename = "starting")]
    pub arrancando: bool,
}

#[derive(Serialize, Deserialize)]
struct Pedido {
    token: String,
    #[serde(flatten)]
    orden: Orden,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Respuesta {
    pub ok: bool,
    pub texto: String,
    /// En `Registro`: desde qué línea pedir la próxima vez (para `logs -f`).
    pub siguiente: Option<usize>,
}

impl Respuesta {
    pub fn bien(texto: impl Into<String>) -> Self {
        Respuesta {
            ok: true,
            texto: texto.into(),
            siguiente: None,
        }
    }

    pub fn mal(texto: impl Into<String>) -> Self {
        Respuesta {
            ok: false,
            texto: texto.into(),
            siguiente: None,
        }
    }
}

/// Un pedido que llegó, con por dónde devolver la respuesta.
pub type Llamada = (Orden, mpsc::Sender<Respuesta>);

/// Dónde se anotan el puerto y el token: junto a la configuración si hay
/// `EXECUTOR_CONFIG` (para no mezclar instancias de prueba), si no en la
/// carpeta de la sesión (`$XDG_RUNTIME_DIR`) o en la de configuración.
fn archivo() -> Option<PathBuf> {
    match std::env::var_os("EXECUTOR_CONFIG") {
        Some(config) => PathBuf::from(config)
            .parent()
            .map(|d| d.join("executor.control")),
        None => dirs::runtime_dir()
            .or_else(dirs::config_dir)
            .map(|d| d.join("executor").join("control")),
    }
}

fn token_nuevo() -> String {
    // `RandomState` se siembra con números aleatorios del sistema en cada proceso.
    let mitad = || {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        h.finish()
    };
    format!("{:016x}{:016x}", mitad(), mitad())
}

fn escribir_privado(ruta: &PathBuf, texto: &str) -> io::Result<()> {
    if let Some(dir) = ruta.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut opciones = std::fs::OpenOptions::new();
    opciones.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opciones, 0o600);
    opciones.open(ruta)?.write_all(texto.as_bytes())
}

/// Empieza a escuchar pedidos. Cada uno llega por el canal devuelto; hay que
/// contestarlo por su `Sender` (si no, la terminal recibe un error a los 10 s).
pub fn escuchar() -> io::Result<UnboundedReceiver<Llamada>> {
    let oyente = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let puerto = oyente.local_addr()?.port();
    let token = token_nuevo();
    let ruta = archivo().ok_or_else(|| io::Error::other("sin carpeta"))?;
    escribir_privado(&ruta, &format!("{puerto} {token}\n"))?;
    let (tx, rx) = unbounded();
    thread::spawn(move || {
        for conexion in oyente.incoming().flatten() {
            let (tx, token) = (tx.clone(), token.clone());
            thread::spawn(move || {
                let _ = atender(conexion, &token, &tx);
            });
        }
    });
    Ok(rx)
}

fn atender(
    conexion: TcpStream,
    token: &str,
    tx: &futures::channel::mpsc::UnboundedSender<Llamada>,
) -> io::Result<()> {
    conexion.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut linea = String::new();
    BufReader::new(&conexion).read_line(&mut linea)?;
    let respuesta = match serde_json::from_str::<Pedido>(&linea) {
        Ok(p) if p.token == token => {
            let (responder, respuesta) = mpsc::channel();
            if tx.unbounded_send((p.orden, responder)).is_err() {
                Respuesta::mal("Executor se está cerrando")
            } else {
                respuesta
                    .recv_timeout(Duration::from_secs(10))
                    .unwrap_or_else(|_| Respuesta::mal("Executor no contestó"))
            }
        }
        Ok(_) => Respuesta::mal("token incorrecto"),
        Err(e) => Respuesta::mal(format!("pedido ilegible: {e}")),
    };
    let mut conexion = conexion;
    writeln!(conexion, "{}", serde_json::to_string(&respuesta)?)
}

/// Manda un pedido a la ventana abierta.
pub fn pedir(orden: Orden) -> Result<Respuesta, String> {
    let no_abierto = || {
        t(
            "Executor no está abierto. Ábrelo y vuelve a intentarlo.",
            "Executor isn't open. Open it and try again.",
        )
        .to_string()
    };
    let texto = archivo()
        .and_then(|r| std::fs::read_to_string(r).ok())
        .ok_or_else(no_abierto)?;
    let (puerto, token) = texto.trim().split_once(' ').ok_or_else(no_abierto)?;
    let puerto: u16 = puerto.parse().map_err(|_| no_abierto())?;
    let direccion = SocketAddr::from((Ipv4Addr::LOCALHOST, puerto));
    let mut conexion =
        TcpStream::connect_timeout(&direccion, Duration::from_secs(2)).map_err(|_| no_abierto())?;
    let pedido = Pedido {
        token: token.to_string(),
        orden,
    };
    let enviar = |c: &mut TcpStream| -> io::Result<String> {
        writeln!(c, "{}", serde_json::to_string(&pedido)?)?;
        c.set_read_timeout(Some(Duration::from_secs(15)))?;
        let mut linea = String::new();
        BufReader::new(c).read_line(&mut linea)?;
        Ok(linea)
    };
    let linea = enviar(&mut conexion).map_err(|e| e.to_string())?;
    serde_json::from_str(&linea).map_err(|_| no_abierto())
}

// ---------------------------------------------------------------- línea de comandos

fn ayuda() -> String {
    tr!(
        "Uso: executor [orden]

Sin orden, abre la ventana. Con una, habla con la ventana abierta:
  status                      qué está en marcha
  run <proyecto|grupo>        lo ejecuta (un grupo, en orden)
  stop <proyecto|grupo>       lo detiene
  restart <proyecto|grupo>    lo reinicia
  logs <proyecto> [-n N] [-f] sus últimas N líneas (50); -f sigue mostrando
  mcp                         servidor MCP por stdio, para agentes de IA

El nombre puede ser una parte, si no hay dudas: «executor run pay».",
        "Usage: executor [command]

Without a command, opens the window. With one, talks to the open window:
  status                      what is running
  run <project|group>         runs it (a group, in order)
  stop <project|group>        stops it
  restart <project|group>     restarts it
  logs <project> [-n N] [-f]  its last N lines (50); -f keeps following
  mcp                         MCP server over stdio, for AI agents

The name can be a part of it, if it's unambiguous: “executor run pay”."
    )
}

/// Si la app se abrió con una orden (`executor status`…), la cumple y devuelve
/// el código de salida; si no, `None` y se abre la ventana.
pub fn desde_la_terminal(args: &[String]) -> Option<i32> {
    let (orden, resto) = args.split_first()?;
    let nombre = || resto.iter().find(|a| !a.starts_with('-')).cloned();
    let pedido = match orden.as_str() {
        "status" | "estado" => Some(Orden::Estado),
        "run" | "start" | "ejecutar" => nombre().map(|nombre| Orden::Ejecutar { nombre }),
        "stop" | "detener" => nombre().map(|nombre| Orden::Detener { nombre }),
        "restart" | "reiniciar" => nombre().map(|nombre| Orden::Reiniciar { nombre }),
        "logs" | "registro" => {
            let lineas = resto
                .iter()
                .position(|a| a == "-n")
                .and_then(|i| resto.get(i + 1)?.parse().ok())
                .unwrap_or(50);
            let seguir = resto.iter().any(|a| a == "-f" || a == "--follow");
            let Some(nombre) = resto
                .iter()
                .enumerate()
                .find(|(i, a)| !a.starts_with('-') && (*i == 0 || resto[i - 1] != "-n"))
                .map(|(_, a)| a.clone())
            else {
                eprintln!("{}", ayuda());
                return Some(2);
            };
            return Some(registro(nombre, lineas, seguir));
        }
        "mcp" => return Some(crate::mcp::servir()),
        "help" | "--help" | "-h" | "ayuda" => {
            println!("{}", ayuda());
            return Some(0);
        }
        // Lo que no es una orden (una ruta que pasa el escritorio, opciones
        // de depuración…) abre la ventana como siempre.
        _ => return None,
    };
    let Some(pedido) = pedido else {
        eprintln!("{}", ayuda());
        return Some(2);
    };
    Some(imprimir(pedir(pedido)))
}

fn imprimir(resultado: Result<Respuesta, String>) -> i32 {
    match resultado {
        Ok(r) if r.ok => {
            if !r.texto.is_empty() {
                println!("{}", r.texto);
            }
            0
        }
        Ok(r) => {
            eprintln!("{}", r.texto);
            1
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// `logs`: las últimas líneas y, con `seguir`, las nuevas cada medio segundo.
fn registro(nombre: String, lineas: usize, seguir: bool) -> i32 {
    let mut desde = None;
    loop {
        let respuesta = pedir(Orden::Registro {
            nombre: nombre.clone(),
            desde,
            lineas,
            solo: Solo::Todo,
        });
        match respuesta {
            Ok(r) if r.ok => {
                if !r.texto.is_empty() {
                    println!("{}", r.texto);
                }
                desde = r.siguiente;
            }
            otro => return imprimir(otro),
        }
        if !seguir {
            return 0;
        }
        thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_las_ordenes() {
        let args = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        assert_eq!(desde_la_terminal(&[]), None);
        // Algo que no es una orden abre la ventana.
        assert_eq!(desde_la_terminal(&args("/home/x/proyecto")), None);
        // Una orden sin el nombre que le hace falta muestra la ayuda.
        assert_eq!(desde_la_terminal(&args("run")), Some(2));
    }

    #[test]
    fn el_pedido_viaja_en_json() {
        let pedido = Pedido {
            token: "t".into(),
            orden: Orden::Registro {
                nombre: "api".into(),
                desde: Some(3),
                lineas: 50,
                solo: Solo::Todo,
            },
        };
        let json = serde_json::to_string(&pedido).unwrap();
        assert_eq!(
            json,
            r#"{"token":"t","orden":"registro","nombre":"api","desde":3,"lineas":50}"#
        );
        let vuelta: Pedido = serde_json::from_str(&json).unwrap();
        assert_eq!(vuelta.orden, pedido.orden);
        // Una ventana de esta versión entiende los pedidos sin los campos nuevos.
        let resumen: Pedido = serde_json::from_str(r#"{"token":"t","orden":"resumen"}"#).unwrap();
        assert_eq!(resumen.orden, Orden::Resumen { nombre: None });
        assert_ne!(token_nuevo(), token_nuevo());
    }
}
