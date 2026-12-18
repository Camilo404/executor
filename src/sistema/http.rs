//! Una petición GET mínima para las sondas de salud: solo `http://` (lo que
//! sirve un proyecto en desarrollo), sin dependencias. Basta con leer la línea
//! de estado de la respuesta.

use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpStream, ToSocketAddrs},
    time::Duration,
};

/// El código de estado con que contesta `url`, o `None` si no es `http://`, no
/// se puede conectar o no contesta antes de `limite`.
pub fn estado(url: &str, limite: Duration) -> Option<u16> {
    let resto = url.trim().strip_prefix("http://")?;
    let (anfitrion, ruta) = match resto.find(['/', '?']) {
        Some(i) if resto[i..].starts_with('/') => (&resto[..i], &resto[i..]),
        Some(i) => (&resto[..i], &resto[i..]),
        None => (resto, "/"),
    };
    let ruta = if ruta.starts_with('?') {
        format!("/{ruta}")
    } else {
        ruta.to_string()
    };
    let (host, puerto) = separar(anfitrion)?;
    // `localhost` puede ser ::1 y 127.0.0.1: vale el primero que conteste.
    let mut conexion = (host, puerto)
        .to_socket_addrs()
        .ok()?
        .find_map(|direccion| TcpStream::connect_timeout(&direccion, limite).ok())?;
    conexion.set_read_timeout(Some(limite)).ok()?;
    conexion.set_write_timeout(Some(limite)).ok()?;
    // De una vez: un servidor que lee una sola vez tiene así el pedido entero.
    let pedido = format!(
        "GET {ruta} HTTP/1.1\r\nHost: {anfitrion}\r\nUser-Agent: executor\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    conexion.write_all(pedido.as_bytes()).ok()?;
    let mut linea = String::new();
    BufReader::new(conexion).read_line(&mut linea).ok()?;
    // `HTTP/1.1 200 OK`
    let mut partes = linea.split_whitespace();
    partes.next().filter(|v| v.starts_with("HTTP/"))?;
    partes.next()?.parse().ok()
}

/// ¿Cuenta como sano? Como las sondas de Kubernetes: de 200 a 399.
pub fn sano(estado: u16) -> bool {
    (200..400).contains(&estado)
}

/// `localhost:3000` → (`localhost`, 3000); `[::1]:8080` → (`::1`, 8080); sin
/// puerto, el 80.
fn separar(anfitrion: &str) -> Option<(&str, u16)> {
    if let Some(resto) = anfitrion.strip_prefix('[') {
        let (host, tras) = resto.split_once(']')?;
        let puerto = match tras.strip_prefix(':') {
            Some(p) => p.parse().ok()?,
            None => 80,
        };
        return Some((host, puerto));
    }
    match anfitrion.rsplit_once(':') {
        Some((host, p)) => Some((host, p.parse().ok()?)),
        None => Some((anfitrion, 80)),
    }
}

#[cfg(test)]
mod tests {
    use std::{io::Read, net::TcpListener, thread};

    use super::*;

    /// Un servidor de una sola respuesta; devuelve su puerto y lo que le pidieron.
    fn servidor(respuesta: &'static str) -> (u16, thread::JoinHandle<String>) {
        let oyente = TcpListener::bind("127.0.0.1:0").unwrap();
        let puerto = oyente.local_addr().unwrap().port();
        let hilo = thread::spawn(move || {
            let (mut conexion, _) = oyente.accept().unwrap();
            let mut pedido = [0u8; 1024];
            let n = conexion.read(&mut pedido).unwrap();
            conexion.write_all(respuesta.as_bytes()).unwrap();
            String::from_utf8_lossy(&pedido[..n]).into_owned()
        });
        (puerto, hilo)
    }

    #[test]
    fn lee_el_codigo_de_la_respuesta() {
        let (puerto, hilo) = servidor("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
        let url = format!("http://localhost:{puerto}/health?x=1");
        assert_eq!(estado(&url, Duration::from_secs(2)), Some(200));
        let pedido = hilo.join().unwrap();
        assert!(
            pedido.starts_with("GET /health?x=1 HTTP/1.1\r\n"),
            "{pedido}"
        );
        assert!(pedido.contains(&format!("Host: localhost:{puerto}\r\n")));

        let (puerto, _hilo) = servidor("HTTP/1.0 503 Service Unavailable\r\n\r\n");
        let codigo = estado(
            &format!("http://127.0.0.1:{puerto}"),
            Duration::from_secs(2),
        );
        assert_eq!(codigo, Some(503));
        assert!(!sano(503) && sano(204) && sano(302) && !sano(404));
    }

    #[test]
    fn sin_servidor_o_sin_http_no_hay_codigo() {
        let libre = TcpListener::bind("127.0.0.1:0").unwrap();
        let puerto = libre.local_addr().unwrap().port();
        drop(libre);
        let url = format!("http://127.0.0.1:{puerto}/");
        assert_eq!(estado(&url, Duration::from_millis(300)), None);
        assert_eq!(
            estado("https://localhost/", Duration::from_millis(300)),
            None
        );
        assert_eq!(separar("[::1]:8080"), Some(("::1", 8080)));
        assert_eq!(separar("example.test"), Some(("example.test", 80)));
    }
}
