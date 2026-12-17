# Executor

Lanzador de proyectos de desarrollo para el escritorio, hecho en Rust con GPUI.
Agregas carpetas, Executor detecta cómo se ejecutan y las arrancas con un clic
o con F5. Cada proyecto tiene su propio registro de salida, resaltado y con búsqueda.

```sh
cargo run --release
```

## Qué hace

**Proyectos**
- Agrega carpetas con el selector (Ctrl O) o arrastrándolas a la ventana.
- Reordena la lista arrastrando, o con Alt ↑ / Alt ↓. Salta a uno con Ctrl 1…9.
- Insignias con los errores y avisos que llegaron mientras no mirabas.
- Abre la carpeta, una terminal (Ctrl T) o tu editor (Ctrl E) en el proyecto.
- «Quitar» pide confirmación con un segundo clic.

**Detección**: Node (npm, pnpm, yarn, bun; Next, Nuxt, Angular, Remix, SvelteKit,
Astro, NestJS, Expo, Electron, Tauri, React, Vue, Svelte, Vite…), Deno, Rust,
Go, Python (Django, FastAPI, Flask, Streamlit, scripts de `pyproject`, pytest;
usa `uv`, `poetry` o el entorno virtual), .NET, Java (Maven, Gradle, Spring Boot),
PHP / Laravel, Ruby / Rails, Elixir / Phoenix, Dart / Flutter, Zig, Swift, Hugo,
Jekyll, Makefile, justfile, Taskfile, Procfile y Docker Compose. Si falta
`node_modules`, instala antes de arrancar (también en monorepos).

**Comandos y ajustes por proyecto**
- Elige entre los comandos detectados o escribe los tuyos («+ comando»); se pueden editar y borrar.
- Ajustes (Ctrl ,): nombre para mostrar, variables de entorno (`PORT=4000 DEBUG=1`,
  con comillas para valores con espacios) y dos interruptores:
  - **Reiniciar si se cae**: vuelve a arrancarlo con espera creciente (1 s, 2 s, 4 s…),
    y se rinde tras 8 caídas seguidas.
  - **Ejecutar al abrir Executor**.

**Procesos**
- Cada proceso corre en su grupo, con tu shell de inicio de sesión (respeta mise, nvm…).
  Detener manda Ctrl C y escala a SIGTERM y SIGKILL; al cerrar la app no quedan huérfanos.
- Mientras corre: tiempo en marcha, CPU, memoria, número de procesos y puertos en
  escucha (clic para abrirlos en el navegador).
- Avisos útiles: puerto ocupado (`EADDRINUSE`) y programa que no está instalado.
- Notificación del escritorio cuando algo falla fuera de tu vista (con botón «Reiniciar»).
- Ejecutar o detener todos a la vez desde la barra lateral.

**Registro**
- Resalta niveles, horas, URLs, rutas, cadenas, números y peticiones HTTP.
- Filtra por avisos o errores (Alt 1 · 2 · 3).
- Busca con Ctrl F: mayúsculas inteligentes, contador y saltos con Enter / Shift Enter.
- Selección como en una terminal (doble clic: palabra; triple: línea; Shift clic: extender).
- Ctrl clic abre enlaces en el navegador y rutas `archivo:línea:columna` en el editor.
- Sigue la salida; al subir con la rueda deja de seguir y aparece «Ir al final».
- Horas de llegada (Ctrl H), tamaño de letra (Ctrl + / − / 0), copiar, limpiar (Ctrl L)
  y guardar a un archivo (Ctrl S).

Todos los atajos: Ctrl / o F1 dentro de la app.

## Configuración

Se guarda en `~/.config/executor/config.json`; otra ruta con `EXECUTOR_CONFIG`.
El editor se elige con `EXECUTOR_EDITOR` (si no, VS Code, Cursor, Zed o Sublime
si están instalados, o `$VISUAL` / `$EDITOR` en una terminal). La terminal, con
`$TERMINAL` o `xdg-terminal-exec`.

## Código

| Módulo | Qué hace |
| --- | --- |
| `main.rs` | Arranque, ventana y limpieza al salir |
| `panel/` | Estado y lógica (`mod.rs`), vista (`vista.rs`) y registro (`registro.rs`) |
| `deteccion.rs` | Qué hay en una carpeta y cómo se ejecuta |
| `proceso.rs` | Arranca y detiene grupos de procesos; lee su salida |
| `resaltado.rs` | Realce de las líneas del registro |
| `busqueda.rs`, `seleccion.rs` | Búsqueda y selección de texto en el registro |
| `campo.rs` | Campo de texto de una línea (con IME) |
| `sistema.rs` | Abrir carpeta/terminal/editor, CPU, memoria y puertos |
| `config.rs` | Configuración en disco |
| `ui.rs` | Colores y piezas visuales |

```sh
cargo test
cargo clippy --all-targets
```
