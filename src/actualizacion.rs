//! Actualizaciones desde las releases de GitHub: saber si hay una versión
//! nueva, descargar su paquete y dejarlo instalado.
//!
//! En Linux el paquete es el de Arch, y se instala en una terminal con `sudo
//! pacman -U`. En Windows es el `.exe` mismo, y Executor se reemplaza solo: un
//! ejecutable en uso no se puede sobrescribir pero sí renombrar, así que el
//! viejo pasa a `executor.old.exe` y se borra al abrir la versión nueva.
//!
//! La red pasa por `curl` (un programa aparte, que Windows 10 y 11 traen) en
//! vez de una biblioteca HTTP: son dos peticiones de vez en cuando y así el
//! binario no carga con TLS. Todo esto bloquea: se llama desde el ejecutor de
//! segundo plano.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::idioma::t;

/// El repositorio donde se publican las releases.
pub const REPOSITORIO: &str = "Camilo404/executor";
/// La versión de este binario. El paquete la toma de las etiquetas de git (las
/// pone el workflow de releases) y la pasa en `EXECUTOR_VERSION`; sin ella,
/// como en `cargo run`, vale la de `Cargo.toml`.
pub const VERSION: &str = match option_env!("EXECUTOR_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
/// Dónde instala el binario el paquete de Arch.
#[cfg(unix)]
pub fn ruta_instalada() -> PathBuf {
    PathBuf::from("/usr/bin/executor")
}

/// Dónde lo deja `bin/install.ps1`: la carpeta de programas del usuario, que
/// se puede actualizar sin permisos de administrador.
#[cfg(windows)]
pub fn ruta_instalada() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_default()
        .join("Programs")
        .join("Executor")
        .join("executor.exe")
}

/// Cómo termina el nombre del archivo que sirve en este sistema, entre los
/// que trae una release: `executor-0.2.0-1-x86_64.pkg.tar.zst` para Arch,
/// `executor-0.2.0-x86_64-windows.exe` para Windows.
pub fn sufijo_paquete(arquitectura: &str) -> String {
    if cfg!(windows) {
        format!("-{arquitectura}-windows.exe")
    } else {
        format!("-{arquitectura}.pkg.tar.zst")
    }
}

/// Una versión publicada con un paquete para esta arquitectura.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// Sin la `v`: `0.2.0`.
    pub version: String,
    /// La página de la release, con sus novedades.
    pub pagina: String,
    pub paquete: Paquete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paquete {
    pub nombre: String,
    pub url: String,
    /// SHA-256 en hexadecimal, si GitHub lo da.
    pub sha256: Option<String>,
    /// El archivo `<paquete>.sha256` de la release, por si GitHub no da la suma.
    pub url_suma: Option<String>,
}

#[derive(Deserialize)]
struct ReleaseGithub {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<AssetGithub>,
}

#[derive(Clone, Deserialize)]
struct AssetGithub {
    name: String,
    browser_download_url: String,
    /// `sha256:…`; GitHub lo calcula al subir el archivo.
    digest: Option<String>,
}

/// Para probar: `EXECUTOR_RELEASES` cambia de dónde se lee la última release
/// (sirve un `file://` con un JSON como el de GitHub) y hace que se busque
/// aunque no corra el binario del paquete.
fn url_releases() -> Option<String> {
    std::env::var("EXECUTOR_RELEASES")
        .ok()
        .filter(|u| !u.is_empty())
}

/// ¿Se busca sola? Con el binario del paquete o con `EXECUTOR_RELEASES`.
pub fn buscar_sola() -> bool {
    instalada() || url_releases().is_some()
}

/// ¿Corre el binario que instaló el paquete? Si no (por ejemplo, `cargo run`),
/// no se busca solo: no tendría sentido ofrecer el paquete a quien desarrolla.
pub fn instalada() -> bool {
    std::env::current_exe().is_ok_and(|ruta| {
        // Si pacman ya reemplazó el archivo, Linux lo marca como «(deleted)».
        let ruta = ruta.to_string_lossy();
        let ruta = ruta.trim_end_matches(" (deleted)");
        let instalada = ruta_instalada();
        let instalada = instalada.to_string_lossy();
        // En Windows las rutas no distinguen mayúsculas.
        if cfg!(windows) {
            ruta.eq_ignore_ascii_case(&instalada)
        } else {
            ruta == instalada
        }
    })
}

/// La última release, si es más nueva que esta versión y trae paquete para
/// esta máquina. `Ok(None)` quiere decir que no hay nada que actualizar.
pub fn buscar() -> Result<Option<Release>, String> {
    let url = url_releases()
        .unwrap_or_else(|| format!("https://api.github.com/repos/{REPOSITORIO}/releases/latest"));
    let salida = curl()
        .args(["-fsSL", "--max-time", "20"])
        .args(["-H", "Accept: application/vnd.github+json"])
        .arg(&url)
        .output()
        .map_err(|e| error_curl(&e))?;
    if !salida.status.success() {
        // 404: el repositorio todavía no tiene ninguna release.
        let texto = String::from_utf8_lossy(&salida.stderr);
        if texto.contains("404") {
            return Ok(None);
        }
        return Err(crate::tr!(
            "No se pudo consultar GitHub: {}",
            "Could not reach GitHub: {}",
            texto.trim()
        ));
    }
    let json = String::from_utf8_lossy(&salida.stdout);
    elegir(&json, VERSION, &sufijo_paquete(std::env::consts::ARCH))
}

/// De la respuesta de GitHub, la release que corresponde instalar: la que
/// trae un archivo que termina en `sufijo`.
fn elegir(json: &str, actual: &str, sufijo: &str) -> Result<Option<Release>, String> {
    let r: ReleaseGithub = serde_json::from_str(json).map_err(|e| {
        crate::tr!(
            "GitHub respondió algo inesperado: {e}",
            "GitHub sent an unexpected answer: {e}"
        )
    })?;
    let version = r.tag_name.trim_start_matches('v').to_string();
    if r.draft || r.prerelease || !mas_nueva(&version, actual) {
        return Ok(None);
    }
    let Some(asset) = r.assets.iter().find(|a| a.name.ends_with(sufijo)) else {
        return Ok(None);
    };
    let nombre_suma = format!("{}.sha256", asset.name);
    let url_suma = r
        .assets
        .iter()
        .find(|a| a.name == nombre_suma)
        .map(|a| a.browser_download_url.clone());
    let asset = asset.clone();
    Ok(Some(Release {
        version,
        pagina: r.html_url,
        paquete: Paquete {
            nombre: asset.name,
            url: asset.browser_download_url,
            sha256: asset
                .digest
                .and_then(|d| d.strip_prefix("sha256:").map(str::to_lowercase)),
            url_suma,
        },
    }))
}

/// ¿`a` es más nueva que `b`? Compara `mayor.menor.parche` como números; lo
/// que va tras un `-` o un `+` no cuenta.
pub fn mas_nueva(a: &str, b: &str) -> bool {
    fn partes(v: &str) -> Vec<u64> {
        v.trim_start_matches('v')
            .split(['-', '+'])
            .next()
            .unwrap_or("")
            .split('.')
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    }
    let (a, b) = (partes(a), partes(b));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x > y;
        }
    }
    false
}

/// Dónde se guardan los paquetes descargados y las marcas de instalación.
pub fn carpeta() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("executor")
        .join("actualizaciones")
}

/// Descarga el paquete en `dir` y comprueba su SHA-256. Devuelve su ruta.
pub fn descargar(release: &Release, dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let destino = dir.join(&release.paquete.nombre);
    // Se baja aparte y se renombra al final: nunca queda un paquete a medias.
    let parcial = dir.join(format!(".{}.parcial", release.paquete.nombre));
    let salida = curl_https()
        .args(["-fsSL", "--max-time", "600", "-o"])
        .arg(&parcial)
        .arg(&release.paquete.url)
        .output()
        .map_err(|e| error_curl(&e))?;
    if !salida.status.success() {
        let _ = fs::remove_file(&parcial);
        return Err(crate::tr!(
            "No se pudo descargar la versión {}: {}",
            "Could not download version {}: {}",
            release.version,
            String::from_utf8_lossy(&salida.stderr).trim()
        ));
    }
    if let Err(e) = comprobar(&release.paquete, &parcial) {
        let _ = fs::remove_file(&parcial);
        return Err(e);
    }
    fs::rename(&parcial, &destino).map_err(|e| e.to_string())?;
    Ok(destino)
}

/// Comprueba el paquete descargado contra la suma SHA-256 publicada: la que da
/// GitHub o, si no, la del archivo `.sha256` de la release. Sin ninguna de las
/// dos no se instala (salvo al probar con `EXECUTOR_RELEASES`).
fn comprobar(paquete: &Paquete, descargado: &Path) -> Result<(), String> {
    let esperado = match (&paquete.sha256, &paquete.url_suma) {
        (Some(suma), _) => Some(suma.clone()),
        (None, Some(url)) => Some(suma_publicada(url)?),
        (None, None) => None,
    };
    let Some(esperado) = esperado else {
        if url_releases().is_some() {
            return Ok(());
        }
        return Err(t(
            "La versión no publica su suma SHA-256: no se instala",
            "The release doesn't publish its SHA-256 sum: not installing",
        )
        .into());
    };
    if sha256(descargado)? != esperado {
        return Err(t(
            "El paquete descargado no coincide con el publicado (SHA-256): no se instala",
            "The downloaded package doesn't match the published one (SHA-256): not installing",
        )
        .into());
    }
    Ok(())
}

/// La suma de un archivo `.sha256` como el de `sha256sum`: `<hex>  <nombre>`.
fn suma_publicada(url: &str) -> Result<String, String> {
    let salida = curl_https()
        .args(["-fsSL", "--max-time", "20"])
        .arg(url)
        .output()
        .map_err(|e| error_curl(&e))?;
    let texto = String::from_utf8_lossy(&salida.stdout);
    leer_suma(&texto)
        .filter(|_| salida.status.success())
        .ok_or_else(|| {
            t(
                "No se pudo leer la suma SHA-256 publicada",
                "Could not read the published SHA-256 sum",
            )
            .into()
        })
}

fn leer_suma(texto: &str) -> Option<String> {
    let suma = texto.split_whitespace().next()?;
    (suma.len() == 64 && suma.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| suma.to_ascii_lowercase())
}

fn sha256(ruta: &Path) -> Result<String, String> {
    use std::{fmt::Write as _, io::Read};
    let no_se_pudo = || -> String {
        t(
            "No se pudo comprobar el paquete",
            "Could not check the package",
        )
        .into()
    };
    let mut archivo = fs::File::open(ruta).map_err(|_| no_se_pudo())?;
    let mut suma = Sha256::new();
    let mut bufer = vec![0u8; 64 * 1024];
    loop {
        match archivo.read(&mut bufer) {
            Ok(0) => break,
            Ok(n) => suma.update(&bufer[..n]),
            Err(_) => return Err(no_se_pudo()),
        }
    }
    let mut hex = String::with_capacity(64);
    for b in suma.finalize() {
        let _ = write!(hex, "{b:02x}");
    }
    Ok(hex)
}

/// `curl` para lo que se instala: solo HTTPS, también tras las redirecciones de
/// GitHub. Al probar con `EXECUTOR_RELEASES` puede ser un `file://`.
fn curl_https() -> Command {
    let mut comando = curl();
    if url_releases().is_none() {
        comando.args(["--proto", "=https", "--proto-redir", "=https"]);
    }
    comando
}

/// `curl`, sin la ventana de consola que Windows le abriría a un programa de
/// consola lanzado desde una app gráfica.
fn curl() -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut curl = Command::new("curl");
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(
        &mut curl,
        windows_sys::Win32::System::Threading::CREATE_NO_WINDOW,
    );
    curl
}

fn error_curl(e: &std::io::Error) -> String {
    crate::tr!(
        "No se pudo ejecutar curl ({e}): hace falta para buscar actualizaciones",
        "Could not run curl ({e}): it's needed to look for updates"
    )
}

/// El archivo que deja la terminal cuando pacman instaló la versión.
#[cfg(unix)]
pub fn marca_instalada(dir: &Path, version: &str) -> PathBuf {
    dir.join(format!("instalada-{version}"))
}

/// Pone `nuevo` en lugar de `destino`, aunque `destino` sea el ejecutable que
/// está corriendo: el viejo se aparta a `<nombre>.old.exe` (Windows deja
/// renombrar un ejecutable abierto, no sobrescribirlo). Si algo falla, el
/// viejo vuelve a su sitio. Solo lo usa Windows; se prueba en los dos.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn reemplazar_binario(nuevo: &Path, destino: &Path) -> Result<(), String> {
    let error = |e: std::io::Error| {
        crate::tr!(
            "No se pudo instalar en {}: {e}",
            "Could not install to {}: {e}",
            destino.display()
        )
    };
    let viejo = apartado(destino);
    let _ = fs::remove_file(&viejo);
    if let Some(carpeta) = destino.parent() {
        fs::create_dir_all(carpeta).map_err(error)?;
    }
    let habia = destino.exists();
    if habia {
        fs::rename(destino, &viejo).map_err(error)?;
    }
    if let Err(e) = fs::copy(nuevo, destino) {
        if habia {
            let _ = fs::rename(&viejo, destino);
        }
        return Err(error(e));
    }
    Ok(())
}

/// `executor.exe` → `executor.old.exe`: donde queda la versión anterior.
fn apartado(binario: &Path) -> PathBuf {
    let nombre = binario
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = binario
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    binario.with_file_name(format!("{nombre}.old{extension}"))
}

/// Al abrir: borra la versión anterior que dejó una actualización, si la hay.
/// Si todavía se está cerrando, se borrará la próxima vez.
pub fn limpiar_restos() {
    if cfg!(windows)
        && let Ok(actual) = std::env::current_exe()
    {
        let _ = fs::remove_file(apartado(&actual));
    }
}

/// La orden que se abre en una terminal: instala el paquete con `sudo pacman -U`
/// (pacman pide confirmación y sudo la contraseña), deja la marca si salió
/// bien y espera un Enter para que se pueda leer lo que pasó.
#[cfg(unix)]
pub fn orden_instalar(paquete: &Path, marca: &Path, version: &str) -> Vec<String> {
    let guion = r#"printf '%s\n\n' "$3"
if sudo pacman -U "$1"; then
  : > "$2"
  printf '\n%s\n' "$4"
else
  printf '\n%s\n' "$5"
fi
printf '%s' "$6"
read -r _"#;
    vec![
        "sh".into(),
        "-c".into(),
        guion.into(),
        "executor-update".into(),
        paquete.to_string_lossy().into_owned(),
        marca.to_string_lossy().into_owned(),
        crate::tr!(
            "Instalando Executor {version}",
            "Installing Executor {version}"
        ),
        t(
            "Listo: vuelve a Executor y pulsa «Reiniciar».",
            "Done: go back to Executor and press “Restart”.",
        )
        .into(),
        t(
            "No se instaló. Puedes volver a intentarlo desde Executor.",
            "It wasn't installed. You can try again from Executor.",
        )
        .into(),
        t("Pulsa Enter para cerrar…", "Press Enter to close…").into(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn respuesta(tag: &str, prerelease: bool) -> String {
        format!(
            r#"{{
                "tag_name": "{tag}",
                "html_url": "https://github.com/{REPOSITORIO}/releases/tag/{tag}",
                "draft": false,
                "prerelease": {prerelease},
                "assets": [
                    {{"name": "executor-0.2.0-1-aarch64.pkg.tar.zst",
                      "browser_download_url": "https://x/aarch64", "digest": null}},
                    {{"name": "executor-0.2.0-1-x86_64.pkg.tar.zst",
                      "browser_download_url": "https://x/x86_64",
                      "digest": "sha256:ABC123"}},
                    {{"name": "executor-0.2.0-1-x86_64.pkg.tar.zst.sha256",
                      "browser_download_url": "https://x/suma"}}
                ]
            }}"#
        )
    }

    #[test]
    fn lee_la_suma_de_sha256sum() {
        let hex = "AB".repeat(32);
        assert_eq!(
            leer_suma(&format!("{hex}  executor-0.2.0-1-x86_64.pkg.tar.zst\n")),
            Some(hex.to_lowercase())
        );
        assert_eq!(leer_suma("abc  x"), None);
        assert_eq!(leer_suma(""), None);
    }

    #[test]
    fn compara_versiones() {
        assert!(mas_nueva("0.2.0", "0.1.9"));
        assert!(mas_nueva("v1.0.0", "0.9.12"));
        assert!(mas_nueva("0.10.0", "0.9.0"), "no se compara como texto");
        assert!(mas_nueva("1.0.1", "1.0"));
        assert!(!mas_nueva("0.1.0", "0.1.0"));
        assert!(!mas_nueva("0.1.0-beta", "0.1.0"));
        assert!(!mas_nueva("0.1.0", "0.2.0"));
        // Un paquete compilado en local unos commits después de la 0.1.4.
        assert!(mas_nueva("0.1.5", "0.1.4.r3.gabc1234"));
        assert!(!mas_nueva("0.1.4", "0.1.4.r3.gabc1234"));
    }

    #[test]
    fn elige_el_paquete_de_la_arquitectura() {
        let r = elegir(&respuesta("v0.2.0", false), "0.1.0", "-x86_64.pkg.tar.zst")
            .unwrap()
            .unwrap();
        assert_eq!(r.version, "0.2.0");
        assert_eq!(r.paquete.url, "https://x/x86_64");
        assert_eq!(r.paquete.sha256.as_deref(), Some("abc123"));
        assert_eq!(r.paquete.url_suma.as_deref(), Some("https://x/suma"));
        assert!(r.pagina.ends_with("/v0.2.0"));
        let otra = elegir(&respuesta("v0.2.0", false), "0.1.0", "-aarch64.pkg.tar.zst")
            .unwrap()
            .unwrap();
        assert_eq!(
            (otra.paquete.url.as_str(), otra.paquete.sha256),
            ("https://x/aarch64", None)
        );
    }

    #[test]
    fn nada_que_actualizar() {
        // La misma versión, una más vieja, una preliminar o sin paquete para la máquina.
        let arch = "-x86_64.pkg.tar.zst";
        assert_eq!(elegir(&respuesta("v0.2.0", false), "0.2.0", arch), Ok(None));
        assert_eq!(elegir(&respuesta("v0.2.0", false), "0.3.0", arch), Ok(None));
        assert_eq!(elegir(&respuesta("v0.2.0", true), "0.1.0", arch), Ok(None));
        assert_eq!(
            elegir(&respuesta("v0.2.0", false), "0.1.0", "-riscv64.pkg.tar.zst"),
            Ok(None)
        );
        assert!(elegir("<html>", "0.1.0", arch).is_err());
    }

    #[test]
    fn elige_el_exe_en_windows() {
        let json = respuesta("v0.2.0", false).replace(
            r#""assets": ["#,
            r#""assets": [
                {"name": "executor-0.2.0-x86_64-windows.exe",
                 "browser_download_url": "https://x/exe", "digest": "sha256:FF"},"#,
        );
        let r = elegir(&json, "0.1.0", "-x86_64-windows.exe")
            .unwrap()
            .unwrap();
        assert_eq!(r.paquete.nombre, "executor-0.2.0-x86_64-windows.exe");
        assert_eq!(r.paquete.sha256.as_deref(), Some("ff"));
        // Y el paquete de Arch no le sirve a Windows, ni al revés.
        assert_eq!(
            elegir(&respuesta("v0.2.0", false), "0.1.0", "-x86_64-windows.exe"),
            Ok(None)
        );
        assert!(sufijo_paquete("x86_64").starts_with("-x86_64"));
    }

    #[test]
    fn suma_sha256() {
        let dir = tempfile::TempDir::new().unwrap();
        let archivo = dir.path().join("a");
        fs::write(&archivo, "abc").unwrap();
        assert_eq!(
            sha256(&archivo).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn reemplaza_el_binario_y_aparta_el_viejo() {
        let dir = tempfile::TempDir::new().unwrap();
        let destino = dir.path().join("Programs/Executor/executor.exe");
        let nuevo = dir.path().join("descargado.exe");
        fs::write(&nuevo, "v2").unwrap();
        // Sin versión anterior: crea la carpeta y lo copia.
        reemplazar_binario(&nuevo, &destino).unwrap();
        assert_eq!(fs::read_to_string(&destino).unwrap(), "v2");
        // Con una anterior: queda apartada como .old.exe.
        fs::write(&nuevo, "v3").unwrap();
        reemplazar_binario(&nuevo, &destino).unwrap();
        assert_eq!(fs::read_to_string(&destino).unwrap(), "v3");
        let viejo = destino.with_file_name("executor.old.exe");
        assert_eq!(fs::read_to_string(&viejo).unwrap(), "v2");
        // Si no hay nada que copiar, el que estaba sigue en su sitio.
        assert!(reemplazar_binario(&dir.path().join("no-existe"), &destino).is_err());
        assert_eq!(fs::read_to_string(&destino).unwrap(), "v3");
    }

    #[cfg(unix)]
    #[test]
    fn la_orden_deja_la_marca_solo_si_pacman_instala() {
        let dir = tempfile::TempDir::new().unwrap();
        let marca = marca_instalada(dir.path(), "0.2.0");
        let mut orden = orden_instalar(Path::new("/no/existe.pkg.tar.zst"), &marca, "0.2.0");
        // Sin sudo ni pacman de verdad: un `sudo` falso en el PATH que hace de pacman.
        let bin = dir.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let sudo = bin.join("sudo");
        fs::write(
            &sudo,
            "#!/bin/sh\n[ \"$1 $2\" = \"pacman -U\" ] && [ \"$3\" = ok ]\n",
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&sudo, fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let correr = |orden: &[String]| {
            Command::new(&orden[0])
                .args(&orden[1..])
                .env("PATH", &path)
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap()
        };
        correr(&orden);
        assert!(!marca.exists(), "pacman falló: no hay marca");
        orden[4] = "ok".into();
        correr(&orden);
        assert!(marca.exists(), "pacman instaló: queda la marca");
    }
}
