//! `executor mcp`: un servidor MCP (Model Context Protocol) por stdio para que
//! un agente de IA (Claude Code, Cursor, Codex…) vea y maneje los proyectos de
//! la ventana abierta: el estado de cada uno, arrancar, detener, reiniciar,
//! leer su registro y esperar a que esté listo.
//!
//! Cada mensaje es una línea de JSON-RPC 2.0. Este proceso no lanza nada: cada
//! herramienta es un pedido a la ventana por el canal de [`crate::control`], así
//! que lo que hace el agente se ve en la ventana como si lo hubiera hecho uno.

use std::{
    io::{self, BufRead, Write},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::{
    control::{self, EstadoResumen, Orden, Respuesta, Resumen, Solo},
    idioma::t,
    tr,
};

/// Versiones del protocolo que entiende, de la más nueva a la más vieja.
const VERSIONES: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Cada cuánto se mira el estado mientras se espera a que algo esté listo.
const PAUSA: Duration = Duration::from_millis(500);
const ESPERA_POR_DEFECTO: u64 = 60;
const ESPERA_MAXIMA: u64 = 600;
const LINEAS_POR_DEFECTO: usize = 100;
const LINEAS_MAXIMAS: usize = 2_000;
/// Líneas del registro que acompañan a un fallo en `wait_until_ready`.
const LINEAS_DEL_FALLO: usize = 30;

const INSTRUCCIONES: &str = "Executor is the desktop launcher where the user runs their development \
projects (dev servers, APIs, workers, databases). These tools control the Executor window open on \
this machine. Prefer them to starting a project's dev server yourself in a shell: the user sees it \
in Executor, and its log stays there. A project is named by its name in Executor or its folder, and \
an unambiguous part is enough. After start or restart, call wait_until_ready before using the \
project's URL.";

/// Lo que se le pide a la ventana: [`control::pedir`], salvo en las pruebas.
type Pedir<'a> = &'a dyn Fn(Orden) -> Result<Respuesta, String>;

/// Atiende mensajes por stdin hasta que se cierra y devuelve el código de salida.
pub fn servir() -> i32 {
    let mut salida = io::stdout().lock();
    for linea in io::stdin().lock().lines() {
        let Ok(linea) = linea else { break };
        if linea.trim().is_empty() {
            continue;
        }
        let respuesta = match serde_json::from_str::<Value>(&linea) {
            Ok(mensaje) => responder(&mensaje, &control::pedir, PAUSA),
            Err(e) => Some(error(Value::Null, -32700, &format!("Parse error: {e}"))),
        };
        if let Some(respuesta) = respuesta
            && writeln!(salida, "{respuesta}")
                .and_then(|_| salida.flush())
                .is_err()
        {
            break;
        }
    }
    0
}

/// La respuesta a un mensaje, o `None` si es una notificación (no lleva `id`).
fn responder(mensaje: &Value, pedir: Pedir, pausa: Duration) -> Option<Value> {
    let id = mensaje.get("id").cloned()?;
    let Some(metodo) = mensaje.get("method").and_then(Value::as_str) else {
        return Some(error(id, -32600, "Invalid request"));
    };
    let params = mensaje.get("params").cloned().unwrap_or(Value::Null);
    let resultado = match metodo {
        "initialize" => {
            let pedida = params.get("protocolVersion").and_then(Value::as_str);
            let version = pedida
                .filter(|v| VERSIONES.contains(v))
                .unwrap_or(VERSIONES[0]);
            json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "executor",
                    "title": "Executor",
                    "version": env!("CARGO_PKG_VERSION"),
                },
                "instructions": INSTRUCCIONES,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": herramientas() }),
        "tools/call" => {
            let nombre = params.get("name").and_then(Value::as_str).unwrap_or("");
            let argumentos = params.get("arguments").cloned().unwrap_or(json!({}));
            let Some(salida) = llamar(nombre, &argumentos, pedir, pausa) else {
                return Some(error(id, -32602, &format!("Unknown tool: {nombre}")));
            };
            let (texto, fallo) = match salida {
                Ok(texto) => (texto, false),
                Err(texto) => (texto, true),
            };
            json!({
                "content": [{ "type": "text", "text": texto }],
                "isError": fallo,
            })
        }
        _ => return Some(error(id, -32601, &format!("Method not found: {metodo}"))),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": resultado }))
}

fn error(id: Value, codigo: i32, mensaje: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": codigo, "message": mensaje },
    })
}

fn herramientas() -> Value {
    let nombre = json!({
        "type": "string",
        "description": "Project or group name in Executor, or its folder name. An unambiguous part is enough.",
    });
    let solo_nombre = json!({
        "type": "object",
        "properties": { "name": nombre },
        "required": ["name"],
    });
    let accion = |titulo: &str, descripcion: &str| {
        json!({
            "name": titulo.to_lowercase(),
            "title": titulo,
            "description": descripcion,
            "inputSchema": solo_nombre,
        })
    };
    json!([
        {
            "name": "list_projects",
            "title": "List projects",
            "description": "List the projects and groups in Executor with their state (stopped, \
    starting, ready, stopping, restarting, finished, failed), local URL, listening ports, uptime, time \
    to ready, error and warning counts in the current log, and any known problem (port in use, program \
    not installed). Pass name to get one project, or one group and its projects.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": nombre },
            },
            "annotations": { "readOnlyHint": true },
        },
        accion(
            "Start",
            "Start a project, or a group (each project when the previous one is ready). Returns \
    right away: call wait_until_ready to know when it is serving. Does nothing if it is already running.",
        ),
        accion("Stop", "Stop a project or every project of a group."),
        accion(
            "Restart",
            "Restart a project, or stop a group and start it again in order.",
        ),
        {
            "name": "use_another_port",
            "title": "Use another port",
            "description": "When a project can't start because its port is in use (list_projects \
    shows it as its problem), start it again on the next free port, until Executor closes. Executor sets \
    PORT and, for tools that don't read it (Vite, Angular, uvicorn, Django…), passes their port option. \
    Then call wait_until_ready.",
            "inputSchema": solo_nombre,
        },
        {
            "name": "logs",
            "title": "Read log",
            "description": "Read a project's output in Executor (Executor keeps the last 10,000 \
    lines). Returns the last lines, or with since the lines after that position. The result ends with \
    the position to pass as since next time, to read only what is new.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": nombre,
                    "lines": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": LINEAS_MAXIMAS,
                        "description": format!("How many lines, counting from the end (default {LINEAS_POR_DEFECTO})."),
                    },
                    "level": {
                        "type": "string",
                        "enum": ["all", "warnings", "errors"],
                        "description": "all (default), warnings (warnings and errors) or errors. \
    Executor's own lines (the command, how it ended) are always included.",
                    },
                    "since": {
                        "type": "integer",
                        "minimum": 0,
                        "description": "Position returned by a previous call: only lines after it.",
                    },
                },
                "required": ["name"],
            },
            "annotations": { "readOnlyHint": true },
        },
        {
            "name": "wait_until_ready",
            "title": "Wait until ready",
            "description": "Wait until a project is ready (it printed its URL, said it is \
    listening, or its port opened) or finished with code 0, or until every project of a group is. \
    Fails, with the end of its log, if it crashes, stops or is not running, or when the time runs out.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": nombre,
                    "timeout_seconds": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": ESPERA_MAXIMA,
                        "description": format!("How long to wait (default {ESPERA_POR_DEFECTO})."),
                    },
                },
                "required": ["name"],
            },
            "annotations": { "readOnlyHint": true },
        },
    ])
}

/// Cumple la herramienta `nombre`: `Ok` con su texto, `Err` si salió mal, o
/// `None` si no existe.
fn llamar(
    nombre: &str,
    argumentos: &Value,
    pedir: Pedir,
    pausa: Duration,
) -> Option<Result<String, String>> {
    let objetivo = || -> Result<String, String> {
        argumentos
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .ok_or_else(|| t("Falta «name».", "“name” is required.").to_string())
    };
    let numero = |clave: &str| argumentos.get(clave).and_then(Value::as_u64);
    let resultado = match nombre {
        "list_projects" => {
            let nombre = argumentos
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_string);
            resumen(nombre, pedir)
                .and_then(|r| serde_json::to_string_pretty(&r).map_err(|e| e.to_string()))
        }
        "start" => objetivo().and_then(|nombre| texto(pedir(Orden::Ejecutar { nombre }))),
        "stop" => objetivo().and_then(|nombre| texto(pedir(Orden::Detener { nombre }))),
        "restart" => objetivo().and_then(|nombre| texto(pedir(Orden::Reiniciar { nombre }))),
        "use_another_port" => {
            objetivo().and_then(|nombre| texto(pedir(Orden::OtroPuerto { nombre })))
        }
        "logs" => objetivo().and_then(|nombre| {
            let solo = match argumentos.get("level").and_then(Value::as_str) {
                None | Some("all") => Solo::Todo,
                Some("warnings") => Solo::Avisos,
                Some("errors") => Solo::Errores,
                Some(otro) => {
                    return Err(tr!(
                        "«level» no puede ser «{otro}»: all, warnings o errors.",
                        "“level” can't be “{otro}”: all, warnings or errors."
                    ));
                }
            };
            let lineas = numero("lines")
                .map_or(LINEAS_POR_DEFECTO, |n| n as usize)
                .clamp(1, LINEAS_MAXIMAS);
            registro(
                &nombre,
                numero("since").map(|n| n as usize),
                lineas,
                solo,
                pedir,
            )
        }),
        "wait_until_ready" => objetivo().and_then(|nombre| {
            let segundos = numero("timeout_seconds")
                .unwrap_or(ESPERA_POR_DEFECTO)
                .clamp(1, ESPERA_MAXIMA);
            esperar(&nombre, Duration::from_secs(segundos), pedir, pausa)
        }),
        _ => return None,
    };
    Some(resultado)
}

/// El texto de una respuesta de la ventana, como error si no salió bien.
fn texto(respuesta: Result<Respuesta, String>) -> Result<String, String> {
    match respuesta {
        Ok(r) if r.ok => Ok(r.texto),
        Ok(r) => Err(r.texto),
        Err(e) => Err(e),
    }
}

fn resumen(nombre: Option<String>, pedir: Pedir) -> Result<Resumen, String> {
    let json = texto(pedir(Orden::Resumen { nombre }))?;
    serde_json::from_str(&json).map_err(|e| e.to_string())
}

/// Las líneas pedidas y, al final, desde dónde pedir las nuevas. Si desde
/// `since` llegaron más de `lineas`, solo van las últimas.
fn registro(
    nombre: &str,
    desde: Option<usize>,
    lineas: usize,
    solo: Solo,
    pedir: Pedir,
) -> Result<String, String> {
    let respuesta = pedir(Orden::Registro {
        nombre: nombre.to_string(),
        desde,
        lineas,
        solo,
    })?;
    if !respuesta.ok {
        return Err(respuesta.texto);
    }
    let todas: Vec<&str> = respuesta.texto.lines().collect();
    let sobran = todas.len().saturating_sub(lineas);
    let mut texto = String::new();
    if sobran > 0 {
        texto.push_str(&tr!(
            "[… {sobran} líneas antes de estas]\n",
            "[… {sobran} earlier lines omitted]\n"
        ));
    }
    if todas.is_empty() {
        texto.push_str(t("[sin líneas nuevas]", "[no new lines]"));
    } else {
        texto.push_str(&todas[sobran..].join("\n"));
    }
    if let Some(siguiente) = respuesta.siguiente {
        texto.push_str(&format!("\n\n[since: {siguiente}]"));
    }
    Ok(texto)
}

/// Qué dice un resumen de si ya se puede usar lo que se espera.
#[derive(Debug, PartialEq)]
enum Veredicto {
    Listo,
    /// Falló, con los nombres de los proyectos que fallaron.
    Fallo(Vec<String>),
    /// Hay proyectos detenidos. Puede ser el instante entre que un reinicio
    /// detiene el proceso y lo vuelve a lanzar: falla si sigue así a la vuelta.
    Detenido(Vec<String>),
    Sigue,
}

fn veredicto(r: &Resumen) -> Veredicto {
    if r.proyectos.is_empty() {
        return Veredicto::Fallo(Vec::new());
    }
    // Mientras un grupo arranca, sus proyectos siguientes esperan detenidos.
    let arrancando = r.grupos.iter().any(|g| g.arrancando);
    let nombres = |estados: &[EstadoResumen]| -> Vec<String> {
        r.proyectos
            .iter()
            .filter(|p| estados.contains(&p.estado))
            .map(|p| p.nombre.clone())
            .collect()
    };
    let fallidos = nombres(&[EstadoResumen::Failed, EstadoResumen::Restarting]);
    if !fallidos.is_empty() {
        return Veredicto::Fallo(fallidos);
    }
    // «Stopping» no cuenta: es también el primer paso de un reinicio.
    let detenidos = nombres(&[EstadoResumen::Stopped]);
    if !detenidos.is_empty() && !arrancando {
        return Veredicto::Detenido(detenidos);
    }
    let listos = r
        .proyectos
        .iter()
        .all(|p| matches!(p.estado, EstadoResumen::Ready | EstadoResumen::Finished));
    if listos && !arrancando {
        Veredicto::Listo
    } else {
        Veredicto::Sigue
    }
}

/// Una línea por proyecto: «api: Ejecutando · http://localhost:3000 · listo en 1.2 s».
fn describir(r: &Resumen) -> String {
    r.proyectos
        .iter()
        .map(|p| {
            let mut linea = format!("{}: {}", p.nombre, p.detalle);
            if let Some(url) = &p.url {
                linea.push_str(&format!(" · {url}"));
            }
            if let Some(ms) = p.listo_en {
                linea.push_str(&tr!(
                    " · listo en {:.1} s",
                    " · ready in {:.1} s",
                    ms as f64 / 1000.
                ));
            }
            if let Some(problema) = &p.problema {
                linea.push_str(&format!(" · {problema}"));
            }
            linea
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn esperar(
    nombre: &str,
    limite: Duration,
    pedir: Pedir,
    pausa: Duration,
) -> Result<String, String> {
    let hasta = Instant::now() + limite;
    let mut detenido_antes = false;
    loop {
        let r = resumen(Some(nombre.to_string()), pedir)?;
        let veredicto = match veredicto(&r) {
            Veredicto::Detenido(nombres) if detenido_antes => Veredicto::Fallo(nombres),
            Veredicto::Detenido(_) => {
                detenido_antes = true;
                Veredicto::Sigue
            }
            otro => {
                detenido_antes = false;
                otro
            }
        };
        match veredicto {
            Veredicto::Listo => return Ok(describir(&r)),
            Veredicto::Fallo(fallidos) if fallidos.is_empty() => {
                return Err(t("El grupo no tiene proyectos.", "The group has no projects.").into());
            }
            Veredicto::Fallo(fallidos) => {
                let mut texto = describir(&r);
                for proyecto in fallidos {
                    if let Ok(final_) =
                        registro(&proyecto, None, LINEAS_DEL_FALLO, Solo::Todo, pedir)
                    {
                        // Aquí no hace falta desde dónde seguir leyendo.
                        let final_ = final_.split("\n\n[since:").next().unwrap_or_default();
                        texto.push_str(&tr!(
                            "\n\nFinal del registro de {proyecto}:\n{final_}",
                            "\n\nEnd of {proyecto}'s log:\n{final_}"
                        ));
                    }
                }
                return Err(texto);
            }
            Veredicto::Sigue | Veredicto::Detenido(_) => {}
        }
        if Instant::now() >= hasta {
            return Err(tr!(
                "Pasaron {} s y todavía no está listo:\n{}",
                "{} s went by and it isn't ready yet:\n{}",
                limite.as_secs(),
                describir(&r)
            ));
        }
        thread::sleep(pausa);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;
    use crate::control::{ResumenGrupo, ResumenProyecto};

    fn proyecto(nombre: &str, estado: EstadoResumen) -> ResumenProyecto {
        ResumenProyecto {
            nombre: nombre.into(),
            estado,
            detalle: format!("{estado:?}"),
            ..Default::default()
        }
    }

    fn bien(texto: impl Into<String>) -> Result<Respuesta, String> {
        Ok(Respuesta::bien(texto))
    }

    fn llamada(herramienta: &str, argumentos: Value) -> Value {
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": { "name": herramienta, "arguments": argumentos },
        })
    }

    fn sin_ventana(_: Orden) -> Result<Respuesta, String> {
        Err("Executor isn't open".into())
    }

    #[test]
    fn se_presenta_con_la_version_que_pide_el_cliente() {
        let pedido = json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-06-18", "capabilities": {} },
        });
        let r = responder(&pedido, &sin_ventana, Duration::ZERO).unwrap();
        assert_eq!(r["id"], 1);
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert!(r["result"]["capabilities"]["tools"].is_object());
        // Una versión que no conoce: contesta con la más nueva que entiende.
        let pedido = json!({
            "jsonrpc": "2.0", "id": 2, "method": "initialize",
            "params": { "protocolVersion": "1999-01-01" },
        });
        let r = responder(&pedido, &sin_ventana, Duration::ZERO).unwrap();
        assert_eq!(r["result"]["protocolVersion"], VERSIONES[0]);
    }

    #[test]
    fn las_notificaciones_no_llevan_respuesta() {
        let aviso = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert_eq!(responder(&aviso, &sin_ventana, Duration::ZERO), None);
        let raro = json!({ "jsonrpc": "2.0", "id": 3, "method": "resources/list" });
        let r = responder(&raro, &sin_ventana, Duration::ZERO).unwrap();
        assert_eq!(r["error"]["code"], -32601);
    }

    #[test]
    fn lista_sus_herramientas() {
        let pedido = json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/list" });
        let r = responder(&pedido, &sin_ventana, Duration::ZERO).unwrap();
        let nombres: Vec<&str> = r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            nombres,
            [
                "list_projects",
                "start",
                "stop",
                "restart",
                "use_another_port",
                "logs",
                "wait_until_ready"
            ]
        );
    }

    #[test]
    fn sin_ventana_la_herramienta_falla_con_el_motivo() {
        let r = responder(
            &llamada("start", json!({"name": "api"})),
            &sin_ventana,
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(r["result"]["isError"], true);
        assert_eq!(r["result"]["content"][0]["text"], "Executor isn't open");
        // Una herramienta que no existe es un error del protocolo.
        let r = responder(&llamada("borrar", json!({})), &sin_ventana, Duration::ZERO).unwrap();
        assert_eq!(r["error"]["code"], -32602);
    }

    #[test]
    fn pasa_los_argumentos_a_la_ventana() {
        let pedidos = RefCell::new(Vec::new());
        let pedir = |orden: Orden| {
            pedidos.borrow_mut().push(orden.clone());
            match orden {
                Orden::Registro { .. } => Ok(Respuesta {
                    ok: true,
                    texto: "uno\ndos\ntres".into(),
                    siguiente: Some(42),
                }),
                _ => bien("▶ starting api"),
            }
        };
        let r = responder(
            &llamada("start", json!({"name": " api "})),
            &pedir,
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(r["result"]["isError"], false);
        let argumentos = json!({"name": "api", "lines": 2, "level": "errors", "since": 10});
        let r = responder(&llamada("logs", argumentos), &pedir, Duration::ZERO).unwrap();
        let texto = r["result"]["content"][0]["text"].as_str().unwrap();
        // Llegaron tres líneas y se pidieron dos: van las últimas.
        assert!(texto.contains("dos\ntres"), "{texto}");
        assert!(!texto.contains("uno"), "{texto}");
        assert!(texto.ends_with("[since: 42]"), "{texto}");
        assert_eq!(
            pedidos.borrow().as_slice(),
            [
                Orden::Ejecutar {
                    nombre: "api".into()
                },
                Orden::Registro {
                    nombre: "api".into(),
                    desde: Some(10),
                    lineas: 2,
                    solo: Solo::Errores,
                },
            ]
        );
        let r = responder(
            &llamada("logs", json!({"name": "api", "level": "debug"})),
            &pedir,
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(r["result"]["isError"], true);
        let r = responder(&llamada("stop", json!({})), &pedir, Duration::ZERO).unwrap();
        assert_eq!(r["result"]["isError"], true);
    }

    #[test]
    fn decide_si_ya_esta_listo() {
        use EstadoResumen::*;
        let resumen = |proyectos: Vec<ResumenProyecto>, arrancando: bool| Resumen {
            proyectos,
            grupos: vec![ResumenGrupo {
                arrancando,
                ..Default::default()
            }],
        };
        let r = resumen(vec![proyecto("api", Ready)], false);
        assert_eq!(veredicto(&r), Veredicto::Listo);
        let r = resumen(
            vec![proyecto("migraciones", Finished), proyecto("api", Ready)],
            false,
        );
        assert_eq!(veredicto(&r), Veredicto::Listo);
        let r = resumen(vec![proyecto("api", Starting)], false);
        assert_eq!(veredicto(&r), Veredicto::Sigue);
        // Un grupo a medio arrancar: el siguiente espera detenido.
        let r = resumen(vec![proyecto("db", Ready), proyecto("api", Stopped)], true);
        assert_eq!(veredicto(&r), Veredicto::Sigue);
        let r = resumen(vec![proyecto("api", Stopped)], false);
        assert_eq!(veredicto(&r), Veredicto::Detenido(vec!["api".into()]));
        // Deteniéndose puede ser un reinicio: se sigue esperando.
        let r = resumen(vec![proyecto("api", Stopping)], false);
        assert_eq!(veredicto(&r), Veredicto::Sigue);
        let r = resumen(
            vec![proyecto("db", Ready), proyecto("api", Restarting)],
            false,
        );
        assert_eq!(veredicto(&r), Veredicto::Fallo(vec!["api".into()]));
        let r = resumen(vec![proyecto("api", Failed)], true);
        assert_eq!(veredicto(&r), Veredicto::Fallo(vec!["api".into()]));
    }

    #[test]
    fn espera_hasta_que_esta_listo_o_falla() {
        let vueltas = Cell::new(0);
        let estado = Cell::new(EstadoResumen::Ready);
        let pedir = |orden: Orden| match orden {
            Orden::Resumen { .. } => {
                vueltas.set(vueltas.get() + 1);
                let ahora = if vueltas.get() < 3 {
                    EstadoResumen::Starting
                } else {
                    estado.get()
                };
                let r = Resumen {
                    proyectos: vec![proyecto("api", ahora)],
                    grupos: Vec::new(),
                };
                bien(serde_json::to_string(&r).unwrap())
            }
            Orden::Registro { .. } => bien("Error: EADDRINUSE"),
            _ => bien(""),
        };
        let listo = esperar("api", Duration::from_secs(5), &pedir, Duration::ZERO);
        assert!(listo.is_ok(), "{listo:?}");
        assert_eq!(vueltas.get(), 3);

        vueltas.set(0);
        estado.set(EstadoResumen::Failed);
        let fallo = esperar("api", Duration::from_secs(5), &pedir, Duration::ZERO).unwrap_err();
        assert!(fallo.contains("EADDRINUSE"), "{fallo}");

        // Detenido un instante (un reinicio) no es un fallo; detenido dos veces seguidas, sí.
        let secuencia = RefCell::new(vec![
            EstadoResumen::Ready,
            EstadoResumen::Starting,
            EstadoResumen::Stopped,
            EstadoResumen::Stopping,
        ]);
        let reinicio = |orden: Orden| match orden {
            Orden::Resumen { .. } => {
                let mut s = secuencia.borrow_mut();
                let ahora = if s.len() > 1 { s.pop().unwrap() } else { s[0] };
                let r = Resumen {
                    proyectos: vec![proyecto("api", ahora)],
                    grupos: Vec::new(),
                };
                bien(serde_json::to_string(&r).unwrap())
            }
            _ => bien(""),
        };
        assert!(esperar("api", Duration::from_secs(5), &reinicio, Duration::ZERO).is_ok());
        let quieto = |orden: Orden| match orden {
            Orden::Resumen { .. } => bien(
                serde_json::to_string(&Resumen {
                    proyectos: vec![proyecto("api", EstadoResumen::Stopped)],
                    grupos: Vec::new(),
                })
                .unwrap(),
            ),
            _ => bien(""),
        };
        assert!(esperar("api", Duration::from_secs(5), &quieto, Duration::ZERO).is_err());

        // Si nunca llega, se rinde al pasar el tiempo.
        vueltas.set(-100);
        let tarde = esperar("api", Duration::ZERO, &pedir, Duration::ZERO).unwrap_err();
        assert!(tarde.contains("Starting"), "{tarde}");
    }
}
