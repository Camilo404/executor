use std::path::{Component, Path, PathBuf};

use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use notify::{
    EventKind, RecommendedWatcher, RecursiveMode, Watcher,
    event::{AccessKind, ModifyKind},
};

const CARPETAS_IGNORADAS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    ".pnpm-store",
    "target",
    "dist",
    "build",
    "out",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".astro",
    ".angular",
    ".turbo",
    ".vercel",
    ".expo",
    ".cache",
    ".parcel-cache",
    "coverage",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".venv",
    "venv",
    ".tox",
    "vendor",
    "obj",
    ".gradle",
    ".dart_tool",
    "_build",
    "zig-cache",
    ".zig-cache",
    "zig-out",
    "public/build",
    "tmp",
    "log",
    "logs",
    ".idea",
    ".vscode",
];

const FINALES_IGNORADOS: &[&str] = &[
    ".log",
    ".pid",
    ".lock",
    ".sqlite",
    ".sqlite3",
    ".db",
    "-journal",
    "-wal",
    "-shm",
    ".swp",
    ".swx",
    ".tmp",
    "~",
    ".pyc",
    ".DS_Store",
];

pub fn ignorado(relativa: &Path) -> bool {
    let partes: Vec<&str> = relativa
        .components()
        .filter_map(|c| match c {
            Component::Normal(p) => p.to_str(),
            _ => None,
        })
        .collect();
    let Some(nombre) = partes.last() else {
        return true;
    };
    let carpetas = &partes[..partes.len() - 1];
    partes.iter().any(|c| CARPETAS_IGNORADAS.contains(c))
        || carpetas
            .windows(2)
            .any(|w| CARPETAS_IGNORADAS.contains(&format!("{}/{}", w[0], w[1]).as_str()))
        || FINALES_IGNORADOS.iter().any(|f| nombre.ends_with(f))
        || nombre.starts_with(".#")
        || *nombre == "4913"
}

pub struct Vigia {
    _vigilante: RecommendedWatcher,
}

pub fn vigilar(dir: &Path) -> notify::Result<(Vigia, UnboundedReceiver<PathBuf>)> {
    let (tx, rx) = unbounded();
    let raiz = dir.to_path_buf();
    let mut vigilante =
        notify::recommended_watcher(move |evento: notify::Result<notify::Event>| {
            let Ok(evento) = evento else {
                return;
            };
            let cuenta = match evento.kind {
                EventKind::Create(_) | EventKind::Remove(_) => true,
                EventKind::Modify(ModifyKind::Metadata(_)) => false,
                EventKind::Modify(_) => true,
                EventKind::Access(AccessKind::Close(notify::event::AccessMode::Write)) => true,
                _ => false,
            };
            if !cuenta {
                return;
            }
            for ruta in evento.paths {
                let relativa = ruta.strip_prefix(&raiz).unwrap_or(&ruta);
                if !ignorado(relativa) {
                    let _ = tx.unbounded_send(relativa.to_path_buf());
                }
            }
        })?;
    vigilante.watch(dir, RecursiveMode::NonRecursive)?;
    for entrada in std::fs::read_dir(dir)?.flatten() {
        let ruta = entrada.path();
        let nombre = entrada.file_name();
        if ruta.is_dir() && !ignorado(&Path::new(&nombre).join("x")) {
            let _ = vigilante.watch(&ruta, RecursiveMode::Recursive);
        }
    }
    Ok((
        Vigia {
            _vigilante: vigilante,
        },
        rx,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignora_lo_que_generan_las_herramientas() {
        for no in [
            "node_modules",
            "target",
            "node_modules/react/index.js",
            "target/debug/app",
            "apps/web/.next/server.js",
            "src/__pycache__/main.cpython-312.pyc",
            "db.sqlite3",
            "db.sqlite3-journal",
            "logs/hoy.txt",
            "server.log",
            "src/.main.rs.swp",
            "src/main.rs~",
            "src/.#main.rs",
            "public/build/app.js",
        ] {
            assert!(ignorado(Path::new(no)), "{no}");
        }
        for si in [
            "src/main.rs",
            "package.json",
            ".env",
            "app/routes/index.tsx",
            "public/logo.svg",
            "templates/base.html",
        ] {
            assert!(!ignorado(Path::new(si)), "{si}");
        }
    }

    #[test]
    fn avisa_de_un_archivo_que_cambia() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("src/bin")).unwrap();
        std::fs::create_dir_all(dir.path().join("node_modules/x")).unwrap();
        let (_vigia, mut rx) = vigilar(dir.path()).unwrap();
        std::fs::write(dir.path().join("node_modules/x/a.js"), "1").unwrap();
        std::fs::write(dir.path().join("src/bin/otra.rs"), "fn main() {}").unwrap();
        let mut rutas = Vec::new();
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            while let Ok(ruta) = rx.try_recv() {
                rutas.push(ruta);
            }
        }
        let otra = PathBuf::from("src").join("bin").join("otra.rs");
        assert!(rutas.contains(&otra), "{rutas:?}");
        assert!(
            !rutas.iter().any(|r| r.starts_with("node_modules")),
            "{rutas:?}"
        );
    }
}
