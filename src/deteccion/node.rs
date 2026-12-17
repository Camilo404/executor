//! Node (npm, pnpm, yarn, bun) y Deno.

use std::path::Path;

use serde_json::Value;

use super::{Deteccion, citar, hasta_la_raiz, leer_json, leer_texto};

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

pub(super) fn node(dir: &Path, d: &mut Deteccion) {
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
pub(super) fn hay_node_modules(dir: &Path) -> bool {
    hasta_la_raiz(dir)
        .iter()
        .any(|c| c.join("node_modules").exists())
}

/// Elige el gestor de paquetes por el lockfile, buscando también en las carpetas
/// superiores hasta la raíz del repositorio para cubrir paquetes de un monorepo.
fn gestor_node(dir: &Path, pkg: &Value) -> &'static str {
    const LOCKFILES: &[(&str, &str)] = &[
        ("pnpm-lock.yaml", "pnpm"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
        ("yarn.lock", "yarn"),
        ("package-lock.json", "npm"),
    ];
    for carpeta in hasta_la_raiz(dir) {
        if let Some((_, gestor)) = LOCKFILES.iter().find(|(f, _)| carpeta.join(f).exists()) {
            return gestor;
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

pub(super) fn deno(dir: &Path, d: &mut Deteccion) {
    let Some(ruta) = ["deno.json", "deno.jsonc"]
        .iter()
        .map(|f| dir.join(f))
        .find(|r| r.is_file())
    else {
        return;
    };
    // Un `deno.jsonc` con comentarios o un JSON roto igual cuenta como proyecto Deno.
    let config = leer_texto(&ruta)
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
    quitar_comas_finales(&salida)
}

/// Quita las comas que van justo antes de `}` o `]` (sin contar los blancos),
/// fuera de las cadenas.
fn quitar_comas_finales(texto: &str) -> String {
    let mut salida = String::with_capacity(texto.len());
    let mut chars = texto.char_indices();
    let mut en_cadena = false;
    while let Some((i, c)) = chars.next() {
        if en_cadena {
            salida.push(c);
            if c == '\\' {
                salida.extend(chars.next().map(|(_, n)| n));
            } else if c == '"' {
                en_cadena = false;
            }
            continue;
        }
        en_cadena = c == '"';
        let final_ =
            c == ',' && matches!(texto[i + 1..].trim_start().chars().next(), Some('}' | ']'));
        if !final_ {
            salida.push(c);
        }
    }
    salida
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::{
        detectar,
        prueba::{carpeta, lineas},
    };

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

    #[test]
    fn coma_final_tras_una_cadena_que_acaba_en_barra() {
        let dir = carpeta(&[(
            "deno.jsonc",
            "{\"tasks\": {\"dev\": \"x C:\\\\\", /* \"// */ \"url\": \"http://a\",},}",
        )]);
        assert_eq!(
            lineas(&detectar(dir.path())),
            ["deno task dev", "deno task url"]
        );
    }

    #[test]
    fn package_json_con_bom() {
        let dir = carpeta(&[("package.json", "\u{feff}{\"scripts\":{\"dev\":\"vite\"}}")]);
        assert_eq!(lineas(&detectar(dir.path())), ["npm run dev"]);
    }

    #[test]
    fn sin_git_no_usa_el_lockfile_de_una_carpeta_superior() {
        let dir = carpeta(&[
            ("yarn.lock", ""),
            ("app/package.json", r#"{"scripts":{"dev":"vite"}}"#),
        ]);
        assert_eq!(lineas(&detectar(&dir.path().join("app"))), ["npm run dev"]);
    }
}
