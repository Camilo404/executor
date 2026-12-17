//! Detecta qué hay en una carpeta y cómo se ejecuta.
//!
//! Cada detector mira archivos conocidos (package.json, Cargo.toml, go.mod, ...)
//! y agrega comandos candidatos. El primer comando de la lista es el recomendado.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comando {
    /// Nombre corto para el botón (p. ej. `dev`, `cargo run`).
    pub etiqueta: String,
    /// Línea que se ejecuta en el shell.
    pub linea: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Deteccion {
    pub tecnologias: Vec<String>,
    pub comandos: Vec<Comando>,
    /// Comando para instalar las dependencias de Node cuando falta `node_modules`.
    pub instalar: Option<String>,
}

impl Deteccion {
    pub fn resumen(&self) -> String {
        if self.tecnologias.is_empty() {
            "Sin detectar".into()
        } else {
            self.tecnologias.join(" · ")
        }
    }

    /// Devuelve el comando de instalación si el proyecto lo necesita antes de arrancar.
    pub fn necesita_instalar(&self, dir: &Path) -> Option<&str> {
        self.instalar.as_deref().filter(|_| !hay_node_modules(dir))
    }

    fn tecnologia(&mut self, nombre: &str) {
        if !self.tecnologias.iter().any(|t| t == nombre) {
            self.tecnologias.push(nombre.into());
        }
    }

    fn comando(&mut self, etiqueta: impl Into<String>, linea: impl Into<String>) {
        let linea = linea.into();
        if !self.comandos.iter().any(|c| c.linea == linea) {
            self.comandos.push(Comando {
                etiqueta: etiqueta.into(),
                linea,
            });
        }
    }
}

pub fn detectar(dir: &Path) -> Deteccion {
    let mut d = Deteccion::default();
    node(dir, &mut d);
    deno(dir, &mut d);
    rust(dir, &mut d);
    go(dir, &mut d);
    python(dir, &mut d);
    dotnet(dir, &mut d);
    java(dir, &mut d);
    php(dir, &mut d);
    ruby(dir, &mut d);
    elixir(dir, &mut d);
    flutter(dir, &mut d);
    zig(dir, &mut d);
    swift(dir, &mut d);
    hugo(dir, &mut d);
    jekyll(dir, &mut d);
    make(dir, &mut d);
    just(dir, &mut d);
    taskfile(dir, &mut d);
    procfile(dir, &mut d);
    compose(dir, &mut d);
    if d.comandos.is_empty() && dir.join("index.html").is_file() {
        d.tecnologia("HTML estático");
        d.comando("servidor", "python3 -m http.server 8000");
    }
    d
}

// ---------------------------------------------------------------- Node

const FRAMEWORKS_NODE: &[(&str, &str)] = &[
    ("next", "Next.js"),
    ("nuxt", "Nuxt"),
    ("@angular/core", "Angular"),
    ("@remix-run/dev", "Remix"),
    ("@sveltejs/kit", "SvelteKit"),
    ("astro", "Astro"),
    ("@nestjs/core", "NestJS"),
    ("expo", "Expo"),
    ("electron", "Electron"),
    ("react-scripts", "Create React App"),
    ("react-native", "React Native"),
    // Bibliotecas de interfaz: ganan sobre el empaquetador (una app Vite + React es React).
    ("react", "React"),
    ("vue", "Vue"),
    ("svelte", "Svelte"),
    ("vite", "Vite"),
    ("express", "Express"),
    ("fastify", "Fastify"),
    ("hono", "Hono"),
];

/// Scripts que suelen levantar el entorno de desarrollo, en orden de preferencia.
const SCRIPTS_PREFERIDOS: &[&str] = &["dev", "start:dev", "develop", "serve", "start", "watch"];

const SCRIPTS_CICLO_DE_VIDA: &[&str] = &[
    "prepare",
    "prepublishOnly",
    "preinstall",
    "install",
    "postinstall",
];

fn node(dir: &Path, d: &mut Deteccion) {
    let Some(pkg) = leer_json(&dir.join("package.json")) else {
        return;
    };
    let gestor = gestor_node(dir, &pkg);
    let depende = |nombre: &str| {
        ["dependencies", "devDependencies"]
            .iter()
            .any(|k| pkg.get(k).and_then(|v| v.get(nombre)).is_some())
    };
    let framework = FRAMEWORKS_NODE
        .iter()
        .find(|(paquete, _)| depende(paquete))
        .map_or("Node.js", |(_, nombre)| nombre);
    d.tecnologia(framework);
    if depende("@tauri-apps/cli") {
        d.tecnologia("Tauri");
    }
    if dir.join("pnpm-workspace.yaml").exists()
        || dir.join("turbo.json").exists()
        || pkg.get("workspaces").is_some()
    {
        d.tecnologia("monorepo");
    }
    d.tecnologia(gestor);
    d.instalar = Some(format!("{gestor} install"));

    let scripts: Vec<&str> = pkg
        .get("scripts")
        .and_then(Value::as_object)
        .map(|m| m.keys().map(String::as_str).collect())
        .unwrap_or_default();
    let es_gancho = |s: &str| {
        SCRIPTS_CICLO_DE_VIDA.contains(&s)
            || ["pre", "post"].iter().any(|p| {
                s.strip_prefix(p)
                    .is_some_and(|base| scripts.contains(&base))
            })
    };
    let antes = d.comandos.len();
    if scripts.contains(&"tauri") && depende("@tauri-apps/cli") {
        d.comando("tauri dev", format!("{gestor} run tauri dev"));
    }
    let ordenados = SCRIPTS_PREFERIDOS
        .iter()
        .copied()
        .filter(|s| scripts.contains(s))
        .chain(
            scripts
                .iter()
                .copied()
                .filter(|s| !SCRIPTS_PREFERIDOS.contains(s) && !es_gancho(s)),
        );
    for script in ordenados {
        d.comando(script, format!("{gestor} run {}", citar(script)));
    }
    // Sin scripts: intenta ejecutar el archivo principal directamente.
    if d.comandos.len() == antes {
        let principal = pkg
            .get("main")
            .and_then(Value::as_str)
            .filter(|f| !f.is_empty() && dir.join(f).is_file())
            .into_iter()
            .chain(["index.js", "server.js"])
            .find(|f| dir.join(f).is_file());
        if let Some(archivo) = principal {
            d.comando(
                format!("node {archivo}"),
                format!("node {}", citar(archivo)),
            );
        }
    }
}

/// Busca `node_modules` en la carpeta y, dentro de un repositorio, en las superiores
/// (los paquetes de un monorepo suelen tenerlo elevado a la raíz).
fn hay_node_modules(dir: &Path) -> bool {
    if dir.join("node_modules").exists() {
        return true;
    }
    let hasta_git: Vec<&Path> = dir
        .ancestors()
        .scan(false, |fin, c| {
            if *fin {
                return None;
            }
            *fin = c.join(".git").exists();
            Some(c)
        })
        .collect();
    // Sin `.git` no hay raíz conocida: no se mira fuera de la carpeta.
    hasta_git
        .last()
        .is_some_and(|raiz| raiz.join(".git").exists())
        && hasta_git.iter().any(|c| c.join("node_modules").exists())
}

/// Elige el gestor de paquetes por el lockfile, buscando también en las carpetas
/// superiores para cubrir paquetes dentro de un monorepo.
fn gestor_node(dir: &Path, pkg: &Value) -> &'static str {
    const LOCKFILES: &[(&str, &str)] = &[
        ("pnpm-lock.yaml", "pnpm"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
        ("yarn.lock", "yarn"),
        ("package-lock.json", "npm"),
    ];
    for carpeta in dir.ancestors() {
        if let Some((_, gestor)) = LOCKFILES.iter().find(|(f, _)| carpeta.join(f).exists()) {
            return gestor;
        }
        if carpeta.join(".git").exists() {
            break;
        }
    }
    match pkg
        .get("packageManager")
        .and_then(Value::as_str)
        .and_then(|v| v.split('@').next())
    {
        Some("pnpm") => "pnpm",
        Some("yarn") => "yarn",
        Some("bun") => "bun",
        _ => "npm",
    }
}

fn deno(dir: &Path, d: &mut Deteccion) {
    let Some(ruta) = ["deno.json", "deno.jsonc"]
        .iter()
        .map(|f| dir.join(f))
        .find(|r| r.is_file())
    else {
        return;
    };
    // Un `deno.jsonc` con comentarios o un JSON roto igual cuenta como proyecto Deno.
    let config = fs::read_to_string(&ruta)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&quitar_comentarios(&t)).ok())
        .unwrap_or(Value::Null);
    d.tecnologia("Deno");
    let antes = d.comandos.len();
    if let Some(tareas) = config.get("tasks").and_then(Value::as_object) {
        for tarea in tareas.keys() {
            d.comando(tarea.as_str(), format!("deno task {}", citar(tarea)));
        }
    }
    if d.comandos.len() == antes && dir.join("main.ts").is_file() {
        d.comando("main.ts", "deno run -A --watch main.ts");
    }
}

/// Quita comentarios `//` y `/* */` (y comas finales) de un JSONC, respetando las cadenas.
fn quitar_comentarios(texto: &str) -> String {
    let mut salida = String::with_capacity(texto.len());
    let mut chars = texto.chars().peekable();
    let mut en_cadena = false;
    while let Some(c) = chars.next() {
        if en_cadena {
            salida.push(c);
            if c == '\\' {
                salida.extend(chars.next());
            } else if c == '"' {
                en_cadena = false;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                en_cadena = true;
                salida.push(c);
            }
            ('/', Some('/')) => {
                while chars.peek().is_some_and(|&n| n != '\n') {
                    chars.next();
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut previo = ' ';
                for n in chars.by_ref() {
                    if previo == '*' && n == '/' {
                        break;
                    }
                    previo = n;
                }
            }
            _ => salida.push(c),
        }
    }
    // Comas finales antes de `}` o `]`.
    let mut limpio = String::with_capacity(salida.len());
    let bytes: Vec<char> = salida.chars().collect();
    let mut cadena = false;
    for (i, &c) in bytes.iter().enumerate() {
        if c == '"' && (i == 0 || bytes[i - 1] != '\\') {
            cadena = !cadena;
        }
        if c == ',' && !cadena {
            let siguiente = bytes[i + 1..].iter().find(|x| !x.is_whitespace());
            if matches!(siguiente, Some('}' | ']')) {
                continue;
            }
        }
        limpio.push(c);
    }
    limpio
}

// ---------------------------------------------------------------- Rust, Go

fn rust(dir: &Path, d: &mut Deteccion) {
    if !dir.join("Cargo.toml").is_file() {
        return;
    }
    d.tecnologia("Rust");
    // Un workspace virtual no tiene binario propio: `cargo run` fallaría.
    let manifiesto = fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
    if manifiesto.contains("[workspace]") && !manifiesto.contains("[package]") {
        d.comando("cargo test", "cargo test");
        return;
    }
    if dir.join("Trunk.toml").exists() {
        d.comando("trunk serve", "trunk serve");
    }
    d.comando("cargo run", "cargo run");
    d.comando("cargo test", "cargo test");
}

fn go(dir: &Path, d: &mut Deteccion) {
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

// ---------------------------------------------------------------- Python

fn python(dir: &Path, d: &mut Deteccion) {
    let dependencias = ["requirements.txt", "pyproject.toml", "Pipfile"]
        .iter()
        .filter_map(|f| fs::read_to_string(dir.join(f)).ok())
        .collect::<String>()
        .to_lowercase();
    let django = dir.join("manage.py").is_file();
    if dependencias.is_empty() && !django {
        return;
    }
    let py = interprete_python(dir);
    let mut reconocido = false;
    if dependencias.contains("streamlit") {
        d.tecnologia("Streamlit");
        let archivo = ["streamlit_app.py", "app.py", "main.py"]
            .iter()
            .find(|f| dir.join(f).is_file())
            .unwrap_or(&"streamlit_app.py");
        d.comando("streamlit", format!("{py} -m streamlit run {archivo}"));
        reconocido = true;
    }
    if django {
        d.tecnologia("Django");
        d.comando("runserver", format!("{py} manage.py runserver"));
        reconocido = true;
    }
    if dependencias.contains("fastapi") {
        d.tecnologia("FastAPI");
        let modulo = [
            ("main.py", "main:app"),
            ("app/main.py", "app.main:app"),
            ("src/main.py", "src.main:app"),
            ("app.py", "app:app"),
        ]
        .iter()
        .find(|(archivo, _)| dir.join(archivo).is_file())
        .map_or("main:app", |(_, m)| m);
        d.comando("uvicorn", format!("{py} -m uvicorn {modulo} --reload"));
        reconocido = true;
    }
    if dependencias.contains("flask") {
        d.tecnologia("Flask");
        d.comando("flask run", format!("{py} -m flask run --debug"));
        reconocido = true;
    }
    let scripts = fs::read_to_string(dir.join("pyproject.toml"))
        .map(|t| scripts_pyproject(&t))
        .unwrap_or_default();
    if !reconocido {
        d.tecnologia("Python");
        for archivo in ["main.py", "app.py"] {
            if dir.join(archivo).is_file() {
                d.comando(archivo, format!("{py} {archivo}"));
            }
        }
    }
    for script in &scripts {
        d.comando(script.as_str(), comando_script_python(dir, script));
    }
    if dependencias.contains("pytest") {
        d.comando("pytest", format!("{py} -m pytest"));
    }
}

/// Nombres de `[project.scripts]` (o `[tool.poetry.scripts]`) de un pyproject.toml.
fn scripts_pyproject(texto: &str) -> Vec<String> {
    let mut dentro = false;
    let mut nombres = Vec::new();
    for linea in texto.lines().map(str::trim) {
        if linea.starts_with('[') {
            dentro = matches!(linea, "[project.scripts]" | "[tool.poetry.scripts]");
        } else if dentro
            && !linea.starts_with('#')
            && let Some((clave, _)) = linea.split_once('=')
        {
            {
                let clave = clave.trim().trim_matches(['"', '\'']);
                let valido = !clave.is_empty()
                    && clave
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
                if valido && !nombres.iter().any(|n| n == clave) {
                    nombres.push(clave.to_string());
                }
            }
        }
    }
    nombres
}

fn comando_script_python(dir: &Path, nombre: &str) -> String {
    if dir.join("uv.lock").exists() {
        return format!("uv run {nombre}");
    }
    match [".venv", "venv", "env"]
        .iter()
        .find(|v| dir.join(v).join("bin").join(nombre).exists())
    {
        Some(venv) => format!("{venv}/bin/{nombre}"),
        None => nombre.to_string(),
    }
}

fn interprete_python(dir: &Path) -> String {
    if dir.join("uv.lock").exists() {
        return "uv run python".into();
    }
    if let Some(venv) = [".venv", "venv", "env"]
        .iter()
        .find(|v| dir.join(v).join("bin/python").exists())
    {
        return format!("{venv}/bin/python");
    }
    if dir.join("poetry.lock").exists() {
        return "poetry run python".into();
    }
    "python3".into()
}

// ---------------------------------------------------------------- .NET, Java

fn dotnet(dir: &Path, d: &mut Deteccion) {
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
    let es_web =
        |p: &Path| fs::read_to_string(p).is_ok_and(|c| c.contains("Microsoft.NET.Sdk.Web"));
    proyectos.sort_by_key(|p| !es_web(p));
    d.tecnologia(if es_web(&proyectos[0]) {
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
                    citar(&relativo.to_string_lossy())
                ),
            );
        }
    }
}

fn java(dir: &Path, d: &mut Deteccion) {
    if let Ok(pom) = fs::read_to_string(dir.join("pom.xml")) {
        let mvn = if dir.join("mvnw").exists() {
            "./mvnw"
        } else {
            "mvn"
        };
        if pom.contains("spring-boot") {
            d.tecnologia("Spring Boot");
            d.comando("spring-boot:run", format!("{mvn} spring-boot:run"));
        } else {
            d.tecnologia("Maven");
        }
        d.comando("mvn test", format!("{mvn} test"));
        return;
    }
    let gradle = ["build.gradle", "build.gradle.kts"]
        .iter()
        .find_map(|f| fs::read_to_string(dir.join(f)).ok());
    if let Some(gradle) = gradle {
        let cmd = if dir.join("gradlew").exists() {
            "./gradlew"
        } else {
            "gradle"
        };
        if gradle.contains("org.springframework.boot") {
            d.tecnologia("Spring Boot");
            d.comando("bootRun", format!("{cmd} bootRun"));
        } else {
            d.tecnologia("Gradle");
            d.comando("run", format!("{cmd} run"));
        }
    }
}

// ---------------------------------------------------------------- PHP, Ruby

fn php(dir: &Path, d: &mut Deteccion) {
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

fn ruby(dir: &Path, d: &mut Deteccion) {
    if dir.join("bin/rails").is_file() {
        d.tecnologia("Rails");
        if dir.join("bin/dev").is_file() {
            d.comando("bin/dev", "bin/dev");
        }
        d.comando("rails server", "bin/rails server");
    } else if dir.join("config.ru").is_file() {
        d.tecnologia("Ruby (Rack)");
        d.comando("rackup", "bundle exec rackup");
    }
}

// ---------------------------------------------------------------- Make, Docker

fn make(dir: &Path, d: &mut Deteccion) {
    const OBJETIVOS: &[&str] = &["dev", "run", "start", "serve", "up", "watch"];
    let Some(makefile) = ["Makefile", "makefile", "GNUmakefile"]
        .iter()
        .find_map(|f| fs::read_to_string(dir.join(f)).ok())
    else {
        return;
    };
    let definidos = objetivos_make(&makefile);
    let mut alguno = false;
    for objetivo in OBJETIVOS.iter().filter(|o| definidos.contains(o)) {
        d.comando(format!("make {objetivo}"), format!("make {objetivo}"));
        alguno = true;
    }
    if alguno && d.tecnologias.is_empty() {
        d.tecnologia("Make");
    }
}

/// Objetivos definidos en un Makefile, sin contar variables (`X := y`, `X ?= y`),
/// recetas (líneas con sangría) ni objetivos especiales (`.PHONY`).
fn objetivos_make(texto: &str) -> Vec<&str> {
    let mut objetivos = Vec::new();
    for linea in texto.lines() {
        if linea.is_empty() || linea.starts_with(char::is_whitespace) || linea.starts_with('#') {
            continue;
        }
        let Some((cabecera, resto)) = linea.split_once(':') else {
            continue;
        };
        if cabecera.contains('=') || resto.trim_start_matches(':').starts_with('=') {
            continue;
        }
        objetivos.extend(cabecera.split_whitespace().filter(|o| !o.starts_with('.')));
    }
    objetivos
}

fn compose(dir: &Path, d: &mut Deteccion) {
    const ARCHIVOS: &[&str] = &[
        "compose.yaml",
        "compose.yml",
        "docker-compose.yaml",
        "docker-compose.yml",
    ];
    if ARCHIVOS.iter().any(|f| dir.join(f).is_file()) {
        d.tecnologia("Docker Compose");
        d.comando("compose up", "docker compose up");
    }
}

// ---------------------------------------------------------------- otros lenguajes

fn elixir(dir: &Path, d: &mut Deteccion) {
    let Ok(mix) = fs::read_to_string(dir.join("mix.exs")) else {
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

fn flutter(dir: &Path, d: &mut Deteccion) {
    let Ok(pubspec) = fs::read_to_string(dir.join("pubspec.yaml")) else {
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

fn zig(dir: &Path, d: &mut Deteccion) {
    if dir.join("build.zig").is_file() {
        d.tecnologia("Zig");
        d.comando("zig build run", "zig build run");
        d.comando("zig build test", "zig build test");
    }
}

fn swift(dir: &Path, d: &mut Deteccion) {
    if dir.join("Package.swift").is_file() {
        d.tecnologia("Swift");
        d.comando("swift run", "swift run");
        d.comando("swift test", "swift test");
    }
}

// ---------------------------------------------------------------- sitios estáticos

fn hugo(dir: &Path, d: &mut Deteccion) {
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

fn jekyll(dir: &Path, d: &mut Deteccion) {
    let usa_jekyll = fs::read_to_string(dir.join("Gemfile")).is_ok_and(|g| g.contains("jekyll"));
    if dir.join("_config.yml").is_file() && usa_jekyll {
        d.tecnologia("Jekyll");
        d.comando("jekyll serve", "bundle exec jekyll serve --livereload");
    }
}

// ---------------------------------------------------------------- just, Task, Procfile

/// Nombres de tareas ordenados: primero los que suelen levantar el entorno.
fn ordenar_tareas(mut nombres: Vec<String>) -> Vec<String> {
    const PREFERIDAS: &[&str] = &["dev", "run", "start", "serve", "watch"];
    let mut vistos: Vec<String> = Vec::new();
    nombres.retain(|n| {
        let nuevo = !vistos.contains(n);
        vistos.push(n.clone());
        nuevo
    });
    nombres.sort_by_key(|n| {
        PREFERIDAS
            .iter()
            .position(|p| p == n)
            .unwrap_or(PREFERIDAS.len())
    });
    nombres
}

fn just(dir: &Path, d: &mut Deteccion) {
    let Some(texto) = ["justfile", "Justfile", ".justfile"]
        .iter()
        .find_map(|f| fs::read_to_string(dir.join(f)).ok())
    else {
        return;
    };
    let recetas = ordenar_tareas(recetas_just(&texto));
    for receta in &recetas {
        let linea = format!("just {}", citar(receta));
        d.comando(linea.clone(), linea);
    }
    if !recetas.is_empty() && d.tecnologias.is_empty() {
        d.tecnologia("just");
    }
}

/// Recetas públicas de un justfile.
fn recetas_just(texto: &str) -> Vec<String> {
    const IGNORADAS: &[&str] = &["set ", "alias ", "export ", "import ", "mod "];
    let mut recetas = Vec::new();
    let mut privada = false;
    for linea in texto.lines() {
        if linea.is_empty() || linea.starts_with(char::is_whitespace) || linea.starts_with('#') {
            continue;
        }
        if linea.starts_with('[') {
            privada |= linea.contains("private");
            continue;
        }
        let era_privada = std::mem::take(&mut privada);
        if IGNORADAS.iter().any(|p| linea.starts_with(p)) {
            continue;
        }
        let linea = linea.strip_prefix('@').unwrap_or(linea);
        let nombre: String = linea
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || "_-".contains(*c))
            .collect();
        let resto = linea[nombre.len()..].trim_start();
        let es_receta = !nombre.is_empty()
            && !nombre.starts_with('_')
            && !resto.starts_with(":=")
            && !resto.starts_with('=')
            && resto.contains(':');
        if es_receta && !era_privada {
            recetas.push(nombre);
        }
    }
    recetas
}

fn taskfile(dir: &Path, d: &mut Deteccion) {
    let Some(texto) = ["Taskfile.yml", "Taskfile.yaml"]
        .iter()
        .find_map(|f| fs::read_to_string(dir.join(f)).ok())
    else {
        return;
    };
    let tareas = ordenar_tareas(tareas_taskfile(&texto));
    for tarea in &tareas {
        let linea = format!("task {}", citar(tarea));
        d.comando(linea.clone(), linea);
    }
    if !tareas.is_empty() && d.tecnologias.is_empty() {
        d.tecnologia("Task");
    }
}

/// Claves directamente bajo `tasks:`, sin necesitar un parser de YAML.
fn tareas_taskfile(texto: &str) -> Vec<String> {
    let mut en_tareas = false;
    let mut sangria = None;
    let mut tareas = Vec::new();
    for linea in texto.lines().map(str::trim_end) {
        let t = linea.trim_start();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let nivel = linea.len() - t.len();
        if nivel == 0 {
            en_tareas = t.strip_prefix("tasks:").is_some_and(|r| {
                let r = r.trim();
                r.is_empty() || r.starts_with('#')
            });
            sangria = None;
            continue;
        }
        if !en_tareas || *sangria.get_or_insert(nivel) != nivel || t.starts_with('-') {
            continue;
        }
        let clave = match t.strip_suffix(':') {
            Some(c) => c,
            None => match t.split_once(": ") {
                Some((c, _)) => c,
                None => continue,
            },
        };
        let clave = clave.trim().trim_matches(['"', '\'']);
        if !clave.is_empty() && !clave.contains(char::is_whitespace) {
            tareas.push(clave.to_string());
        }
    }
    tareas
}

fn procfile(dir: &Path, d: &mut Deteccion) {
    let mut alguno = false;
    for archivo in ["Procfile.dev", "Procfile"] {
        let Ok(texto) = fs::read_to_string(dir.join(archivo)) else {
            continue;
        };
        for linea in texto.lines().map(str::trim) {
            let Some((nombre, orden)) = linea.split_once(':') else {
                continue;
            };
            let orden = orden.trim();
            let valido = !nombre.is_empty()
                && nombre
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c));
            if valido && !orden.is_empty() {
                d.comando(nombre, orden);
                alguno = true;
            }
        }
    }
    if alguno && d.tecnologias.is_empty() {
        d.tecnologia("Procfile");
    }
}

// ---------------------------------------------------------------- utilidades

fn leer_json(ruta: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(ruta).ok()?).ok()
}

fn subcarpetas(dir: &Path) -> Vec<PathBuf> {
    let mut carpetas: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && !nombre_de(p).starts_with('.')
                && !matches!(
                    nombre_de(p).as_str(),
                    "node_modules" | "bin" | "obj" | "target"
                )
        })
        .collect();
    carpetas.sort();
    carpetas
}

fn archivos_con_extension(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let mut archivos: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == extension))
        .collect();
    archivos.sort();
    archivos
}

fn nombre_de(ruta: &Path) -> String {
    ruta.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Cita un argumento para el shell solo si hace falta.
pub fn citar(arg: &str) -> String {
    let seguro = !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.:/@+=,".contains(c));
    if seguro {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn carpeta(archivos: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new().unwrap();
        for (ruta, contenido) in archivos {
            let ruta = dir.path().join(ruta);
            fs::create_dir_all(ruta.parent().unwrap()).unwrap();
            fs::write(ruta, contenido).unwrap();
        }
        dir
    }

    fn lineas(d: &Deteccion) -> Vec<&str> {
        d.comandos.iter().map(|c| c.linea.as_str()).collect()
    }

    #[test]
    fn vite_con_pnpm_recomienda_dev_primero() {
        let dir = carpeta(&[
            (
                "package.json",
                r#"{"scripts":{"build":"vite build","dev":"vite","preview":"vite preview","postinstall":"x"},
                   "devDependencies":{"vite":"^7"}}"#,
            ),
            ("pnpm-lock.yaml", ""),
        ]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Vite", "pnpm"]);
        assert_eq!(
            lineas(&d),
            ["pnpm run dev", "pnpm run build", "pnpm run preview"]
        );
        assert_eq!(d.necesita_instalar(dir.path()), Some("pnpm install"));
        fs::create_dir(dir.path().join("node_modules")).unwrap();
        assert_eq!(d.necesita_instalar(dir.path()), None);
    }

    #[test]
    fn paquete_de_monorepo_usa_el_lockfile_de_arriba() {
        let dir = carpeta(&[
            ("pnpm-lock.yaml", ""),
            ("pnpm-workspace.yaml", ""),
            (
                "apps/web/package.json",
                r#"{"scripts":{"dev":"next dev"},"dependencies":{"next":"16"}}"#,
            ),
        ]);
        fs::create_dir(dir.path().join(".git")).unwrap();
        let d = detectar(&dir.path().join("apps/web"));
        assert_eq!(d.tecnologias, ["Next.js", "pnpm"]);
        assert_eq!(lineas(&d), ["pnpm run dev"]);
    }

    #[test]
    fn sin_lockfile_usa_package_manager_o_npm() {
        let yarn = carpeta(&[(
            "package.json",
            r#"{"packageManager":"yarn@4.1.0","scripts":{"start":"node ."}}"#,
        )]);
        assert_eq!(lineas(&detectar(yarn.path())), ["yarn run start"]);
        let npm = carpeta(&[("package.json", r#"{"scripts":{"start":"node ."}}"#)]);
        assert_eq!(lineas(&detectar(npm.path())), ["npm run start"]);
    }

    #[test]
    fn django_usa_el_entorno_virtual() {
        let dir = carpeta(&[
            ("manage.py", ""),
            ("requirements.txt", "Django==5.2\n"),
            (".venv/bin/python", ""),
        ]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Django"]);
        assert_eq!(lineas(&d), [".venv/bin/python manage.py runserver"]);
    }

    #[test]
    fn fastapi_encuentra_el_modulo() {
        let dir = carpeta(&[
            ("pyproject.toml", "dependencies = [\"fastapi\"]"),
            ("app/main.py", ""),
            ("uv.lock", ""),
        ]);
        assert_eq!(
            lineas(&detectar(dir.path())),
            ["uv run python -m uvicorn app.main:app --reload"]
        );
    }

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
    fn compose_y_make_se_suman_como_alternativas() {
        let dir = carpeta(&[
            ("Cargo.toml", "[package]"),
            ("compose.yaml", ""),
            ("Makefile", ".PHONY: dev\ndev:\n\tcargo watch\nlint:\n"),
        ]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Rust", "Docker Compose"]);
        assert_eq!(
            lineas(&d),
            ["cargo run", "cargo test", "make dev", "docker compose up"]
        );
    }

    #[test]
    fn carpeta_vacia_no_tiene_comandos() {
        let dir = carpeta(&[]);
        let d = detectar(dir.path());
        assert!(d.comandos.is_empty());
        assert_eq!(d.resumen(), "Sin detectar");
    }

    #[test]
    fn citar_solo_cuando_hace_falta() {
        assert_eq!(citar("start:dev"), "start:dev");
        assert_eq!(citar("mi script"), "'mi script'");
        assert_eq!(citar("it's"), r"'it'\''s'");
    }

    #[test]
    fn makefile_ignora_variables_y_objetivos_especiales() {
        let dir = carpeta(&[(
            "Makefile",
            "run := 1\nSTART ?= x\nURL = a:b\nSERVE ::= y\n.PHONY: dev\ndev: build\n\techo hi\n",
        )]);
        let d = detectar(dir.path());
        assert_eq!(lineas(&d), ["make dev"]);
        let solo_variables = carpeta(&[("Makefile", "run := 1\nstart ?= 2\n")]);
        assert!(detectar(solo_variables.path()).comandos.is_empty());
    }

    #[test]
    fn justfile_lista_recetas_publicas_con_preferidas_primero() {
        let dir = carpeta(&[(
            "justfile",
            "set shell := [\"bash\", \"-c\"]\nalias b := build\nexport X := 1\nversion := \"1\"\n\n# comentario\nbuild:\n    cargo build\n[private]\nhelper:\n    echo\n_oculta:\n    echo\n[no-cd]\n@dev port=\"80\":\n    echo\ntest arg *rest: build\n    echo\n",
        )]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["just"]);
        assert_eq!(lineas(&d), ["just dev", "just build", "just test"]);
    }

    #[test]
    fn just_no_es_tecnologia_si_ya_hay_otra() {
        let dir = carpeta(&[("Cargo.toml", "[package]"), ("Justfile", "run:\n  x\n")]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Rust"]);
        assert_eq!(lineas(&d), ["cargo run", "cargo test", "just run"]);
    }

    #[test]
    fn taskfile_lee_las_tareas_del_primer_nivel() {
        let dir = carpeta(&[(
            "Taskfile.yml",
            "version: '3'\n\nvars:\n  NOMBRE: x\n\ntasks:\n  build:\n    cmds:\n      - go build\n  # nota\n  serve:\n    desc: sirve\n    cmds:\n      - go run .\n  \"lint\": echo hola\nenv:\n  otra:\n",
        )]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Task"]);
        assert_eq!(lineas(&d), ["task serve", "task build", "task lint"]);
    }

    #[test]
    fn procfile_genera_un_comando_por_proceso() {
        let dir = carpeta(&[(
            "Procfile",
            "# procesos\nweb: bundle exec puma -p 3000\nworker: bin/jobs --verbose\n",
        )]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Procfile"]);
        assert_eq!(
            d.comandos,
            [
                Comando {
                    etiqueta: "web".into(),
                    linea: "bundle exec puma -p 3000".into()
                },
                Comando {
                    etiqueta: "worker".into(),
                    linea: "bin/jobs --verbose".into()
                }
            ]
        );
    }

    #[test]
    fn procfile_dev_va_primero() {
        let dir = carpeta(&[
            ("Procfile.dev", "css: tailwind -w\n"),
            ("Procfile", "web: x\n"),
        ]);
        assert_eq!(lineas(&detectar(dir.path())), ["tailwind -w", "x"]);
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
    fn streamlit_elige_el_primer_archivo_existente() {
        let dir = carpeta(&[("requirements.txt", "streamlit\npandas\n"), ("app.py", "")]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Streamlit"]);
        assert_eq!(lineas(&d), ["python3 -m streamlit run app.py"]);
    }

    #[test]
    fn scripts_de_pyproject_usan_uv_venv_o_el_nombre() {
        let pyproject = "[project]\nname = \"x\"\n\n[project.scripts]\nmi-cli = \"x:main\"\n# c\notro = \"x:otro\"\n\n[tool.ruff]\nline = 1\n";
        let uv = carpeta(&[("pyproject.toml", pyproject), ("uv.lock", "")]);
        assert_eq!(
            lineas(&detectar(uv.path())),
            ["uv run mi-cli", "uv run otro"]
        );
        let venv = carpeta(&[("pyproject.toml", pyproject), (".venv/bin/mi-cli", "")]);
        let d = detectar(venv.path());
        assert_eq!(d.tecnologias, ["Python"]);
        assert_eq!(lineas(&d), [".venv/bin/mi-cli", "otro"]);
    }

    #[test]
    fn pytest_es_la_ultima_alternativa_de_python() {
        let dir = carpeta(&[
            ("pyproject.toml", "dependencies = [\"flask\", \"pytest\"]"),
            ("main.py", ""),
        ]);
        let d = detectar(dir.path());
        assert_eq!(
            lineas(&d),
            ["python3 -m flask run --debug", "python3 -m pytest"]
        );
    }

    #[test]
    fn react_gana_sobre_vite_y_tauri_se_suma() {
        let dir = carpeta(&[(
            "package.json",
            r#"{"scripts":{"dev":"vite","tauri":"tauri"},
               "dependencies":{"react":"19"},
               "devDependencies":{"vite":"7","@tauri-apps/cli":"2"}}"#,
        )]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["React", "Tauri", "npm"]);
        assert_eq!(
            lineas(&d),
            ["npm run tauri dev", "npm run dev", "npm run tauri"]
        );
    }

    #[test]
    fn vue_y_svelte_se_reconocen_pero_sveltekit_gana() {
        let vue = carpeta(&[("package.json", r#"{"dependencies":{"vue":"3","vite":"7"}}"#)]);
        assert_eq!(detectar(vue.path()).tecnologias, ["Vue", "npm"]);
        let svelte = carpeta(&[("package.json", r#"{"devDependencies":{"svelte":"5"}}"#)]);
        assert_eq!(detectar(svelte.path()).tecnologias, ["Svelte", "npm"]);
        let kit = carpeta(&[(
            "package.json",
            r#"{"devDependencies":{"svelte":"5","@sveltejs/kit":"2"}}"#,
        )]);
        assert_eq!(detectar(kit.path()).tecnologias, ["SvelteKit", "npm"]);
    }

    #[test]
    fn node_sin_scripts_ejecuta_el_archivo_principal() {
        let con_main = carpeta(&[
            ("package.json", r#"{"main":"src/app.js"}"#),
            ("src/app.js", ""),
            ("index.js", ""),
        ]);
        assert_eq!(lineas(&detectar(con_main.path())), ["node src/app.js"]);
        let con_server = carpeta(&[("package.json", "{}"), ("server.js", "")]);
        assert_eq!(lineas(&detectar(con_server.path())), ["node server.js"]);
        let nada = carpeta(&[("package.json", r#"{"main":"no-existe.js"}"#)]);
        assert!(detectar(nada.path()).comandos.is_empty());
    }

    #[test]
    fn deno_sin_tareas_usa_main_ts() {
        let dir = carpeta(&[("deno.json", "{}"), ("main.ts", "")]);
        let d = detectar(dir.path());
        assert_eq!(d.tecnologias, ["Deno"]);
        assert_eq!(lineas(&d), ["deno run -A --watch main.ts"]);
    }

    #[test]
    fn deno_jsonc_con_comentarios_lee_las_tareas() {
        let dir = carpeta(&[(
            "deno.jsonc",
            "{\n  // tareas\n  \"tasks\": {\n    \"dev\": \"deno run -A main.ts\", /* x */\n  },\n}\n",
        )]);
        assert_eq!(lineas(&detectar(dir.path())), ["deno task dev"]);
    }

    #[test]
    fn workspace_de_cargo_solo_ofrece_test() {
        let dir = carpeta(&[("Cargo.toml", "[workspace]\nmembers = [\"a\"]\n")]);
        assert_eq!(lineas(&detectar(dir.path())), ["cargo test"]);
    }

    #[test]
    fn node_modules_hoisted_en_la_raiz_del_repositorio() {
        let dir = carpeta(&[
            ("node_modules/.keep", ""),
            ("apps/web/package.json", r#"{"scripts":{"dev":"x"}}"#),
        ]);
        let web = dir.path().join("apps/web");
        let d = detectar(&web);
        // Sin `.git` no se mira fuera de la carpeta.
        assert_eq!(d.necesita_instalar(&web), Some("npm install"));
        fs::create_dir(dir.path().join(".git")).unwrap();
        assert_eq!(d.necesita_instalar(&web), None);
        // Sin `node_modules` en ningún ancestro, sí hay que instalar.
        fs::remove_dir_all(dir.path().join("node_modules")).unwrap();
        assert_eq!(d.necesita_instalar(&web), Some("npm install"));
    }
}
