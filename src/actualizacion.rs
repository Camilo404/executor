//! Actualizaciones desde las releases de GitHub: saber si hay una versión
//! nueva, descargar su paquete de Arch y armar la orden que lo instala.
//!
//! La red pasa por `curl` (un programa aparte) en vez de una biblioteca HTTP:
//! son dos peticiones de vez en cuando y así el binario no carga con TLS.
//! Todo esto bloquea: se llama desde el ejecutor de segundo plano.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use serde::Deserialize;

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
/// Dónde instala el binario el paquete.
pub const RUTA_INSTALADA: &str = "/usr/bin/executor";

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

#[derive(Deserialize)]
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
        ruta.trim_end_matches(" (deleted)") == RUTA_INSTALADA
    })
}

/// La última release, si es más nueva que esta versión y trae paquete para
/// esta máquina. `Ok(None)` quiere decir que no hay nada que actualizar.
pub fn buscar() -> Result<Option<Release>, String> {
    let url = url_releases()
        .unwrap_or_else(|| format!("https://api.github.com/repos/{REPOSITORIO}/releases/latest"));
    let salida = Command::new("curl")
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
    elegir(&json, VERSION, std::env::consts::ARCH)
}

/// De la respuesta de GitHub, la release que corresponde instalar.
fn elegir(json: &str, actual: &str, arquitectura: &str) -> Result<Option<Release>, String> {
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
    let sufijo = format!("-{arquitectura}.pkg.tar.zst");
    let Some(asset) = r.assets.into_iter().find(|a| a.name.ends_with(&sufijo)) else {
        return Ok(None);
    };
    Ok(Some(Release {
        version,
        pagina: r.html_url,
        paquete: Paquete {
            nombre: asset.name,
            url: asset.browser_download_url,
            sha256: asset
                .digest
                .and_then(|d| d.strip_prefix("sha256:").map(str::to_lowercase)),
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
    let salida = Command::new("curl")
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
    if let Some(esperado) = &release.paquete.sha256 {
        let calculado = sha256(&parcial)?;
        if &calculado != esperado {
            let _ = fs::remove_file(&parcial);
            return Err(t(
                "El paquete descargado no coincide con el publicado (SHA-256): no se instala",
                "The downloaded package doesn't match the published one (SHA-256): not installing",
            )
            .into());
        }
    }
    fs::rename(&parcial, &destino).map_err(|e| e.to_string())?;
    Ok(destino)
}

fn sha256(ruta: &Path) -> Result<String, String> {
    let salida = Command::new("sha256sum")
        .arg(ruta)
        .output()
        .map_err(|e| e.to_string())?;
    String::from_utf8_lossy(&salida.stdout)
        .split_whitespace()
        .next()
        .filter(|_| salida.status.success())
        .map(str::to_lowercase)
        .ok_or_else(|| {
            t(
                "No se pudo comprobar el paquete",
                "Could not check the package",
            )
            .into()
        })
}

fn error_curl(e: &std::io::Error) -> String {
    crate::tr!(
        "No se pudo ejecutar curl ({e}): hace falta para buscar actualizaciones",
        "Could not run curl ({e}): it's needed to look for updates"
    )
}

/// El archivo que deja la terminal cuando pacman instaló la versión.
pub fn marca_instalada(dir: &Path, version: &str) -> PathBuf {
    dir.join(format!("instalada-{version}"))
}

/// La orden que se abre en una terminal: instala el paquete con `sudo pacman -U`
/// (pacman pide confirmación y sudo la contraseña), deja la marca si salió
/// bien y espera un Enter para que se pueda leer lo que pasó.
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
        let r = elegir(&respuesta("v0.2.0", false), "0.1.0", "x86_64")
            .unwrap()
            .unwrap();
        assert_eq!(r.version, "0.2.0");
        assert_eq!(r.paquete.url, "https://x/x86_64");
        assert_eq!(r.paquete.sha256.as_deref(), Some("abc123"));
        assert!(r.pagina.ends_with("/v0.2.0"));
        let otra = elegir(&respuesta("v0.2.0", false), "0.1.0", "aarch64")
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
        assert_eq!(
            elegir(&respuesta("v0.2.0", false), "0.2.0", "x86_64"),
            Ok(None)
        );
        assert_eq!(
            elegir(&respuesta("v0.2.0", false), "0.3.0", "x86_64"),
            Ok(None)
        );
        assert_eq!(
            elegir(&respuesta("v0.2.0", true), "0.1.0", "x86_64"),
            Ok(None)
        );
        assert_eq!(
            elegir(&respuesta("v0.2.0", false), "0.1.0", "riscv64"),
            Ok(None)
        );
        assert!(elegir("<html>", "0.1.0", "x86_64").is_err());
    }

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
