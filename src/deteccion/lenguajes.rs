//! Rust, Go, .NET, Java, PHP, Ruby, Elixir, Dart / Flutter, Zig, Swift y los
//! generadores de sitios Hugo y Jekyll.

use std::path::{Path, PathBuf};

use super::{
    Deteccion, archivos_con_extension, citar, leer_primero, leer_texto, nombre_de, ruta_shell,
    subcarpetas,
};

// ---------------------------------------------------------------- Rust, Go

pub(super) fn rust(dir: &Path, d: &mut Deteccion) {
    let Some(manifiesto) = leer_texto(&dir.join("Cargo.toml")) else {
        return;
    };
    d.tecnologia("Rust");
    // Un workspace virtual o una biblioteca no tienen binario propio: `cargo
    // run` fallaría.
    let binario = manifiesto.contains("[[bin]]")
        || dir.join("src").join("main.rs").is_file()
        || dir.join("src").join("bin").is_dir();
    if binario {
        if dir.join("Trunk.toml").exists() {
            d.comando("trunk serve", "trunk serve");
        }
        d.comando("cargo run", "cargo run");
    }
    d.comando("cargo test", "cargo test");
}

pub(super) fn go(dir: &Path, d: &mut Deteccion) {
    if !dir.join("go.mod").is_file() {
        return;
    }
    d.tecnologia("Go");
    if dir.join(".air.toml").exists() {
        d.comando("air", "air");
    }
    if dir.join("main.go").is_file() {
        d.comando("go run", "go run .");
    }
    for sub in subcarpetas(&dir.join("cmd")) {
        if sub.join("main.go").is_file() {
            let nombre = nombre_de(&sub);
            d.comando(nombre.clone(), format!("go run ./cmd/{}", citar(&nombre)));
        }
    }
    d.comando("go test", "go test ./...");
}

// ---------------------------------------------------------------- .NET, Java

pub(super) fn dotnet(dir: &Path, d: &mut Deteccion) {
    // Proyectos en la raíz, o hasta dos niveles abajo (p. ej. src/Api/Api.csproj).
    let mut proyectos = archivos_con_extension(dir, "csproj");
    if proyectos.is_empty() {
        for sub in subcarpetas(dir) {
            proyectos.extend(archivos_con_extension(&sub, "csproj"));
            for subsub in subcarpetas(&sub) {
                proyectos.extend(archivos_con_extension(&subsub, "csproj"));
            }
        }
    }
    if proyectos.is_empty() {
        return;
    }
    // Primero los web; los de pruebas, al final (`dotnet run` no los arranca).
    let tipo = |p: &PathBuf| {
        let csproj = leer_texto(p).unwrap_or_default();
        if csproj.contains("Microsoft.NET.Sdk.Web") {
            0
        } else if csproj.contains("Microsoft.NET.Test.Sdk")
            || csproj.contains("<IsTestProject>true")
        {
            2
        } else {
            1
        }
    };
    proyectos.sort_by_cached_key(tipo);
    d.tecnologia(if tipo(&proyectos[0]) == 0 {
        "ASP.NET Core"
    } else {
        ".NET"
    });
    for proyecto in &proyectos {
        let nombre = proyecto
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        if proyecto.parent() == Some(dir) {
            d.comando("dotnet watch", "dotnet watch run");
            d.comando("dotnet run", "dotnet run");
        } else {
            let relativo = proyecto.strip_prefix(dir).unwrap_or(proyecto);
            d.comando(
                format!("{nombre} (watch)"),
                format!(
                    "dotnet watch run --project {}",
                    // dotnet entiende `/` también en Windows.
                    citar(&relativo.to_string_lossy().replace('\\', "/"))
                ),
            );
        }
    }
}

pub(super) fn java(dir: &Path, d: &mut Deteccion) {
    if let Some(pom) = leer_texto(&dir.join("pom.xml")) {
        let mvn = envoltorio(dir, "mvnw", "mvnw.cmd", "mvn");
        if pom.contains("spring-boot") {
            d.tecnologia("Spring Boot");
            d.comando("spring-boot:run", format!("{mvn} spring-boot:run"));
        } else {
            d.tecnologia("Maven");
        }
        d.comando("mvn test", format!("{mvn} test"));
        return;
    }
    if let Some(gradle) = leer_primero(dir, &["build.gradle", "build.gradle.kts"]) {
        let cmd = envoltorio(dir, "gradlew", "gradlew.bat", "gradle");
        if gradle.contains("org.springframework.boot") {
            d.tecnologia("Spring Boot");
            d.comando("bootRun", format!("{cmd} bootRun"));
        } else {
            d.tecnologia("Gradle");
            d.comando("run", format!("{cmd} run"));
        }
    }
}

/// El envoltorio del proyecto (`./mvnw`, `./gradlew`) si lo trae, o el
/// programa instalado. En Windows el envoltorio es `mvnw.cmd` o `gradlew.bat`, y
/// cmd lo encuentra como `.\mvnw`.
fn envoltorio(dir: &Path, unix: &str, windows: &str, global: &str) -> String {
    if dir
        .join(if cfg!(windows) { windows } else { unix })
        .exists()
    {
        ruta_shell(&[".", unix])
    } else {
        global.into()
    }
}

// ---------------------------------------------------------------- PHP, Ruby

pub(super) fn php(dir: &Path, d: &mut Deteccion) {
    if dir.join("artisan").is_file() {
        d.tecnologia("Laravel");
        d.comando("artisan serve", "php artisan serve");
    } else if dir.join("composer.json").is_file() {
        d.tecnologia("PHP");
        let raiz = if dir.join("public").is_dir() {
            " -t public"
        } else {
            ""
        };
        d.comando("php -S", format!("php -S localhost:8000{raiz}"));
    }
}

pub(super) fn ruby(dir: &Path, d: &mut Deteccion) {
    if dir.join("bin/rails").is_file() {
        d.tecnologia("Rails");
        if cfg!(windows) {
            // Los binstubs son guiones de Ruby (y `bin/dev`, de sh): cmd no los
            // ejecuta solos.
            d.comando("rails server", r"ruby bin\rails server");
            return;
        }
        if dir.join("bin/dev").is_file() {
            d.comando("bin/dev", "bin/dev");
        }
        d.comando("rails server", "bin/rails server");
    } else if dir.join("config.ru").is_file() {
        d.tecnologia("Ruby (Rack)");
        d.comando("rackup", "bundle exec rackup");
    }
}

// ---------------------------------------------------------------- otros lenguajes

pub(super) fn elixir(dir: &Path, d: &mut Deteccion) {
    let Some(mix) = leer_texto(&dir.join("mix.exs")) else {
        return;
    };
    if mix.contains(":phoenix") {
        d.tecnologia("Phoenix");
        d.comando("phx.server", "mix phx.server");
    } else {
        d.tecnologia("Elixir");
        d.comando("mix run", "mix run --no-halt");
    }
    d.comando("mix test", "mix test");
}

pub(super) fn flutter(dir: &Path, d: &mut Deteccion) {
    let Some(pubspec) = leer_texto(&dir.join("pubspec.yaml")) else {
        return;
    };
    if pubspec.contains("flutter:") {
        d.tecnologia("Flutter");
        d.comando("flutter run", "flutter run");
    } else {
        d.tecnologia("Dart");
        d.comando("dart run", "dart run");
    }
}

pub(super) fn zig(dir: &Path, d: &mut Deteccion) {
    if dir.join("build.zig").is_file() {
        d.tecnologia("Zig");
        d.comando("zig build run", "zig build run");
        d.comando("zig build test", "zig build test");
    }
}

pub(super) fn swift(dir: &Path, d: &mut Deteccion) {
    if dir.join("Package.swift").is_file() {
        d.tecnologia("Swift");
        d.comando("swift run", "swift run");
        d.comando("swift test", "swift test");
    }
}

// ---------------------------------------------------------------- sitios estáticos

pub(super) fn hugo(dir: &Path, d: &mut Deteccion) {
    let configuracion = ["hugo.toml", "hugo.yaml", "hugo.json"]
        .iter()
        .any(|f| dir.join(f).is_file());
    let clasico = dir.join("config.toml").is_file()
        && dir.join("content").is_dir()
        && (dir.join("layouts").is_dir() || dir.join("themes").is_dir());
    if configuracion || clasico {
        d.tecnologia("Hugo");
        d.comando("hugo server", "hugo server -D");
    }
}

pub(super) fn jekyll(dir: &Path, d: &mut Deteccion) {
    let usa_jekyll = leer_texto(&dir.join("Gemfile")).is_some_and(|g| g.contains("jekyll"));
    if dir.join("_config.yml").is_file() && usa_jekyll {
        d.tecnologia("Jekyll");
        d.comando("jekyll serve", "bundle exec jekyll serve --livereload");
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        detectar,
        prueba::{carpeta, lineas},
    };

    #[test]
    fn dotnet_en_subcarpeta_prefiere_el_proyecto_web() {
        let dir = carpeta(&[
            ("Sistema.sln", ""),
            (
                "src/Dominio/Dominio.csproj",
                r#"<Project Sdk="Microsoft.NET.Sdk">"#,
            ),
            (
                "src/Api/Api.csproj",
                r#"<Project Sdk="Microsoft.NET.Sdk.Web">"#,
            ),
        ]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["ASP.NET Core"]);
        assert_eq!(
            lineas(&d),
            [
                "dotnet watch run --project src/Api/Api.csproj",
                "dotnet watch run --project src/Dominio/Dominio.csproj"
            ]
        );
    }

    #[test]
    fn go_con_varios_binarios() {
        let dir = carpeta(&[
            ("go.mod", "module x"),
            ("cmd/api/main.go", ""),
            ("cmd/worker/main.go", ""),
        ]);
        assert_eq!(
            lineas(&detectar(dir.path())),
            ["go run ./cmd/api", "go run ./cmd/worker", "go test ./..."]
        );
    }

    #[test]
    fn elixir_y_phoenix() {
        let phoenix = carpeta(&[("mix.exs", "{:phoenix, \"~> 1.7\"}")]);
        let d = detectar(phoenix.path());
        assert_eq!(d.tecnologias, ["Phoenix"]);
        assert_eq!(lineas(&d), ["mix phx.server", "mix test"]);
        let simple = carpeta(&[("mix.exs", "defmodule X do end")]);
        let d = detectar(simple.path());
        assert_eq!(d.tecnologias, ["Elixir"]);
        assert_eq!(lineas(&d), ["mix run --no-halt", "mix test"]);
    }

    #[test]
    fn hugo_por_configuracion_moderna_o_clasica() {
        let moderna = carpeta(&[("hugo.toml", "")]);
        let d = detectar(moderna.path());
        assert_eq!(d.tecnologias, ["Hugo"]);
        assert_eq!(lineas(&d), ["hugo server -D"]);
        let clasica = carpeta(&[
            ("config.toml", ""),
            ("content/a.md", ""),
            ("themes/t/x", ""),
        ]);
        assert_eq!(detectar(clasica.path()).tecnologias, ["Hugo"]);
        let ninguna = carpeta(&[("config.toml", "")]);
        assert!(detectar(ninguna.path()).tecnologias.is_empty());
    }

    #[test]
    fn jekyll_requiere_gemfile_con_jekyll() {
        let dir = carpeta(&[("_config.yml", ""), ("Gemfile", "gem \"jekyll\"")]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Jekyll"]);
        assert_eq!(lineas(&d), ["bundle exec jekyll serve --livereload"]);
        let sin = carpeta(&[("_config.yml", ""), ("Gemfile", "gem \"rails\"")]);
        assert!(detectar(sin.path()).tecnologias.is_empty());
    }

    #[test]
    fn flutter_o_dart_segun_el_pubspec() {
        let flutter = carpeta(&[(
            "pubspec.yaml",
            "dependencies:\n  flutter:\n    sdk: flutter\n",
        )]);
        let d = detectar(flutter.path());
        assert_eq!(d.tecnologias, ["Flutter"]);
        assert_eq!(lineas(&d), ["flutter run"]);
        let dart = carpeta(&[("pubspec.yaml", "name: x\n")]);
        let d = detectar(dart.path());
        assert_eq!(d.tecnologias, ["Dart"]);
        assert_eq!(lineas(&d), ["dart run"]);
    }

    #[test]
    fn zig_y_swift() {
        let zig = carpeta(&[("build.zig", "")]);
        let d = detectar(zig.path());
        assert_eq!(d.tecnologias, ["Zig"]);
        assert_eq!(lineas(&d), ["zig build run", "zig build test"]);
        let swift = carpeta(&[("Package.swift", "")]);
        let d = detectar(swift.path());
        assert_eq!(d.tecnologias, ["Swift"]);
        assert_eq!(lineas(&d), ["swift run", "swift test"]);
    }

    #[test]
    fn workspace_de_cargo_solo_ofrece_test() {
        let dir = carpeta(&[("Cargo.toml", "[workspace]\nmembers = [\"a\"]\n")]);
        assert_eq!(lineas(&detectar(dir.path())), ["cargo test"]);
    }

    #[test]
    fn biblioteca_de_rust_no_ofrece_cargo_run() {
        let lib = carpeta(&[("Cargo.toml", "[package]"), ("src/lib.rs", "")]);
        assert_eq!(lineas(&detectar(lib.path())), ["cargo test"]);
        let bins = carpeta(&[("Cargo.toml", "[package]\n[[bin]]\nname = \"x\"\n")]);
        assert_eq!(lineas(&detectar(bins.path())), ["cargo run", "cargo test"]);
    }

    #[test]
    fn dotnet_deja_el_proyecto_de_pruebas_al_final() {
        let dir = carpeta(&[
            (
                "src/Alfa.Tests/Alfa.Tests.csproj",
                "<PackageReference Include=\"Microsoft.NET.Test.Sdk\" />",
            ),
            (
                "src/Zeta/Zeta.csproj",
                "<Project Sdk=\"Microsoft.NET.Sdk\">",
            ),
        ]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, [".NET"]);
        assert_eq!(
            lineas(&d),
            [
                "dotnet watch run --project src/Zeta/Zeta.csproj",
                "dotnet watch run --project src/Alfa.Tests/Alfa.Tests.csproj"
            ]
        );
    }
}
