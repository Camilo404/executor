# Executor

**A desktop launcher for your development projects, written in Rust with [GPUI](https://www.gpui.rs/).**

Add a folder, and Executor works out how to run it (`pnpm run dev`, `cargo run`,
`uv run python -m uvicorn …`, `docker compose up`, and many more). Start it with
one click or <kbd>F5</kbd>, and follow each project in its own highlighted,
searchable log. You don't need a terminal tab for every dev server, and closing
Executor doesn't leave stray processes behind.

![Executor running a Vite + React project, with a FastAPI service and a crashed Rust worker in the sidebar](assets/screenshot.png)

## Contents

- [Features](#features)
- [Supported stacks](#supported-stacks)
- [Installation](#installation)
- [Usage](#usage)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Configuration](#configuration)
- [How it works](#how-it-works)
- [Project structure](#project-structure)
- [Development](#development)
- [License](#license)

## Features

### Command palette
- Press <kbd>Ctrl</kbd> <kbd>K</kbd> (or <kbd>Ctrl</kbd> <kbd>P</kbd>, or click **Search or run…** in the sidebar) to jump to a project or run any action by typing a few letters: `stpay` finds *Stop payments-api*.
- Matching ignores case and accents, and prefers letters that start words. Matched letters are highlighted.
- Besides projects, it lists run, stop and restart for every project, open in the browser, editor, terminal or folder, settings, clear or save the log, jump to the next error, run or stop all, toggle timestamps and notifications, and switch the language.

![The command palette, listing the projects with their state and the actions for the one in view](assets/palette.png)

### Updates
- Installed from the package (or, on Windows, with `bin\install.ps1`), Executor checks the [GitHub releases](https://github.com/Camilo404/executor/releases) a few seconds after it opens and every six hours. When there's a new version, a card at the bottom of the sidebar says so, with a link to what's new.
- **Update** downloads the package, checks its SHA-256 against the one the release publishes (it won't install a package without one) and opens a terminal with `sudo pacman -U`, where you type your password and confirm. On Windows there's no terminal: it swaps the `.exe` in place (the old one is set aside and deleted on the next start). Then **Restart Executor** opens the new version. It stops your running projects first, so it asks for a second click if any are running.
- Check by hand from the command palette (*Check for updates*), or hide the card with **×** until the next version.

### Language
- The interface is in English and Spanish. On first launch Executor follows the system locale (`LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, then `LANG`; on Windows, your regional format when none of those is set): Spanish for any `es_*` locale, English otherwise.
- Switch it with the **EN**/**ES** button at the bottom of the sidebar, or from the command palette (*Switch to Spanish · Cambiar a español*). The change applies at once and is saved; the palette also offers going back to the system language.

### Projects
- Add folders with the folder picker (<kbd>Ctrl</kbd> <kbd>O</kbd>) or by dragging them onto the window. You can add several at once.
- Reorder the list by dragging, or with <kbd>Alt</kbd> <kbd>↑</kbd> / <kbd>Alt</kbd> <kbd>↓</kbd>. Jump to a project with <kbd>Ctrl</kbd> <kbd>1</kbd>…<kbd>9</kbd>.
- Badges count the errors and warnings that arrived while you were looking at something else.
- Open the project folder, a terminal (<kbd>Ctrl</kbd> <kbd>T</kbd>) or your editor (<kbd>Ctrl</kbd> <kbd>E</kbd>) in it.
- Run or stop every project at once from the sidebar.
- Removing a project takes a second click to confirm.

### Commands and per-project settings
- Pick one of the detected commands, or write your own (**+ comando**). You can edit and delete the ones you write.
- Project settings (<kbd>Ctrl</kbd> <kbd>,</kbd>):
  - a display name;
  - environment variables, written as in a shell: `PORT=4000 DEBUG=1 MSG="hello world"`;
  - **restart on crash**, which restarts it with a growing delay (1 s, 2 s, 4 s … up to 16 s) and gives up after 8 crashes in a row. A run that stays up for 30 s resets the count;
  - **run when Executor opens**.

### Processes
- Each command runs in its own process group through your **login shell**, so it picks up your `PATH` and version managers (mise, nvm, asdf…). On Windows it runs through `cmd.exe`, inside a [job object](https://learn.microsoft.com/windows/win32/procthread/job-objects) that holds everything it starts.
- **Stop** sends <kbd>Ctrl</kbd> <kbd>C</kbd> (`SIGINT`) and escalates to `SIGTERM` and then `SIGKILL` if the process doesn't exit. On Windows: <kbd>Ctrl</kbd> <kbd>C</kbd>, then <kbd>Ctrl</kbd> <kbd>Break</kbd>, then closing the whole job. When Executor quits, or receives `SIGTERM`, `SIGINT` or `SIGHUP`, it stops everything it started.
- If Executor ends without that chance (it crashed, or was killed with `kill -9`), it closes what was left running the next time it opens, and tells you how many processes it closed. Each instance notes its running process groups in `$XDG_RUNTIME_DIR/executor/`, so it never touches another Executor that is still open, nor a process that later got a recycled id. On Windows nothing is left behind in the first place: when Executor ends, however it ends, Windows closes its jobs and everything in them.
- While a project runs, Executor shows its uptime, CPU, memory, number of processes and listening ports, with a small chart of the last 30 seconds of CPU and memory. Click the address to open it in the browser. The sidebar adds up the memory of everything running.
- **Write to the process**: the field under the log sends a line to the process's standard input (<kbd>Ctrl</kbd> <kbd>I</kbd> to focus it), so you can press `r` to reload Vite or answer a prompt. <kbd>↑</kbd> / <kbd>↓</kbd> bring back what you sent before.
- Common problems are flagged in the project header: a port already in use (`EADDRINUSE`) or a program that isn't installed (`command not found`).
- When a port is taken, Executor tells you which process has it (`node (pid 1234)`, or another project in the list) and offers to **close it and retry**: it stops that process, waits for the port to free up and starts your project again.
- When something fails out of sight, a desktop notification tells you, with a **Restart** button.

![A Rust worker that panicked: its exit code, the time of the last run and the error lines highlighted](assets/crashed-project.png)

### Logs
- Highlights log levels, timestamps, URLs, file paths, strings, numbers, HTTP methods and status codes.
- Filter to warnings or errors only (<kbd>Alt</kbd> <kbd>1</kbd> · <kbd>2</kbd> · <kbd>3</kbd>).
- Jump from error to error with <kbd>F8</kbd> / <kbd>Shift</kbd> <kbd>F8</kbd> (or **Ir al error**). The error line is selected, ready to copy.
- Search with <kbd>Ctrl</kbd> <kbd>F</kbd>, with smart case and a match counter. Move between matches with <kbd>Enter</kbd> / <kbd>Shift</kbd> <kbd>Enter</kbd>.
- Select text as in a terminal: double-click selects a word, triple-click a line, and <kbd>Shift</kbd>-click extends the selection.
- <kbd>Ctrl</kbd>-click opens URLs in the browser and `file:line:column` paths in your editor.
- Follows the output as it arrives. Scroll up and it stops following, and **Ir al final** (go to end) appears.
- Arrival timestamps (<kbd>Ctrl</kbd> <kbd>H</kbd>), font size (<kbd>Ctrl</kbd> <kbd>+</kbd> / <kbd>−</kbd> / <kbd>0</kbd>), copy, clear (<kbd>Ctrl</kbd> <kbd>L</kbd>) and save to a file (<kbd>Ctrl</kbd> <kbd>S</kbd>).
- Each project keeps the last 10,000 lines.

## Supported stacks

Executor reads the files in a folder and suggests the commands to run it.
The first suggestion is the one you're most likely to want.

| Ecosystem | What it detects |
| --- | --- |
| **Node.js** | npm, pnpm, yarn and bun (from the lockfile or `packageManager`, including in monorepos). Next.js, Nuxt, Angular, Remix, SvelteKit, Astro, NestJS, Expo, Electron, Tauri, React, Vue, Svelte, Vite, Express, Fastify and Hono. If `node_modules` is missing, it installs dependencies before starting. |
| **Deno** | Tasks from `deno.json` / `deno.jsonc`, or `main.ts` |
| **Python** | Django, FastAPI, Flask, Streamlit, `pyproject` scripts and pytest. Uses `uv`, `poetry` or the virtual environment (`.venv`, `venv`, `env`) |
| **Rust** | `cargo run` and `cargo test`, `trunk serve` for Trunk apps (only `cargo test` for workspaces) |
| **Go** | `air`, `go run`, one command per binary under `cmd/`, and `go test` |
| **.NET** | `dotnet watch run` / `dotnet run`, preferring the web project |
| **Java** | Maven and Gradle, including Spring Boot |
| **PHP** | Laravel (`artisan serve`) and the built-in server |
| **Ruby** | Rails (`bin/dev`, `rails server`) and Rack |
| **Elixir** | Mix and Phoenix |
| **Dart** | Flutter and plain Dart |
| **Zig, Swift** | `zig build run`, `swift run` and their tests |
| **Static sites** | Hugo and Jekyll, or a plain `index.html` (served with Python) |
| **Task runners** | Makefile, justfile, Taskfile, Procfile and Docker Compose |

## Installation

Executor runs on **Linux** (Wayland or X11) and **Windows 10 and 11**. It
doesn't support macOS yet.

### Requirements (Linux)

- A recent stable Rust toolchain (the crate uses edition 2024). Install it with [rustup](https://rustup.rs/).
- The system libraries GPUI needs: a Vulkan driver, `fontconfig` and `freetype`, `libxkbcommon`, `wayland`, and `libxcb` for X11. Package names vary by distribution. For example:

  ```sh
  # Arch
  sudo pacman -S vulkan-icd-loader fontconfig freetype2 libxkbcommon-x11 wayland libxcb
  # Debian / Ubuntu
  sudo apt install libvulkan1 libfontconfig-dev libfreetype-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev
  # Fedora
  sudo dnf install vulkan-loader fontconfig-devel freetype-devel libxkbcommon-x11-devel wayland-devel libxcb-devel
  ```

- Optional: `xdg-open` (to open folders and URLs), a notification daemon (for desktop notifications), and any editor or terminal from the [Configuration](#configuration) section.

### Build and run

```sh
git clone https://github.com/Camilo404/executor.git
cd executor
cargo run --release
```

### Install on Arch Linux (and Omarchy)

`bin/install` builds an Arch package from your checkout and installs it with
`pacman`, so Executor shows up in your app launcher with its icon, like any
other app:

```sh
bin/install
```

It asks for your `sudo` password. Run it again after pulling changes to update.
The package (`pkgbuild/`) installs the binary in `/usr/bin`, the launcher entry
and the icon; remove it with `sudo pacman -R executor`. It builds with your own
Rust toolchain, so install Rust with rustup first.

Once installed, Executor offers new releases itself (see [Updates](#updates)),
so you don't need to build it again.

### Windows

From PowerShell, in a clone of the repository:

```powershell
bin\install.ps1 -Release   # downloads the latest release
bin\install.ps1            # or builds this checkout
```

It installs Executor for your user in `%LOCALAPPDATA%\Programs\Executor`, without
administrator rights, and adds it to the Start menu. From then on Executor
offers new releases itself. If Windows refuses to run scripts, start it with
`powershell -ExecutionPolicy Bypass -File bin\install.ps1 -Release`. Remove it
with `bin\install.ps1 -Desinstalar`.

To build it yourself you need Rust (from [rustup](https://rustup.rs/)) and the
Visual Studio Build Tools with the *Desktop development with C++* workload,
which bring the Windows SDK: GPUI compiles its DirectX shaders with its
`fxc.exe`, and the icon is embedded with its `rc.exe`. Windows 10 and 11
already include `curl`, which Executor uses to check for updates.

### Other distributions

To install the binary in `~/.cargo/bin`:

```sh
cargo install --path .
```

To show Executor in your app launcher, copy the launcher entry and the icon:

```sh
install -Dm644 pkgbuild/executor.desktop ~/.local/share/applications/executor.desktop
install -Dm644 pkgbuild/executor.svg ~/.local/share/icons/hicolor/scalable/apps/executor.svg
```

## Usage

1. **Add a project**: press <kbd>Ctrl</kbd> <kbd>O</kbd>, or drop a folder onto the window.
2. **Check the command**: Executor shows the commands it found under **COMANDO**. Pick another one, or add your own with **+ comando**.
3. **Run it**: press <kbd>F5</kbd> or click **Ejecutar**. Stop it with <kbd>Shift</kbd> <kbd>F5</kbd> and restart it with <kbd>Ctrl</kbd> <kbd>R</kbd>.
4. **Read the output**: search it, filter it, <kbd>Ctrl</kbd>-click a `src/app.ts:12:5` path to jump to it in your editor, or save the log.

Press <kbd>Ctrl</kbd> <kbd>/</kbd> or <kbd>F1</kbd> at any time to see every shortcut.

![The keyboard shortcuts overlay](assets/shortcuts.png)

## Keyboard shortcuts

| Processes | |
| --- | --- |
| <kbd>F5</kbd> | Run the project |
| <kbd>Shift</kbd> <kbd>F5</kbd> | Stop |
| <kbd>Ctrl</kbd> <kbd>R</kbd> | Restart |
| <kbd>Ctrl</kbd> <kbd>F5</kbd> | Run all |
| <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>F5</kbd> | Stop all |
| <kbd>Ctrl</kbd> <kbd>I</kbd> | Write to the process |

| Projects | |
| --- | --- |
| <kbd>↑</kbd> <kbd>↓</kbd> | Move through the list |
| <kbd>Ctrl</kbd> <kbd>1</kbd>…<kbd>9</kbd> | Go to project *n* |
| <kbd>Alt</kbd> <kbd>↑</kbd> <kbd>↓</kbd> | Reorder |
| <kbd>Ctrl</kbd> <kbd>O</kbd> | Add a folder |
| <kbd>Ctrl</kbd> <kbd>,</kbd> | Project settings |
| <kbd>Ctrl</kbd> <kbd>E</kbd> | Open in the editor |
| <kbd>Ctrl</kbd> <kbd>T</kbd> | Open a terminal |

| Logs | |
| --- | --- |
| <kbd>Ctrl</kbd> <kbd>F</kbd> | Search |
| <kbd>Enter</kbd> · <kbd>F3</kbd> | Previous match |
| <kbd>Shift</kbd> <kbd>Enter</kbd> · <kbd>Shift</kbd> <kbd>F3</kbd> | Next match |
| <kbd>Alt</kbd> <kbd>1</kbd> · <kbd>2</kbd> · <kbd>3</kbd> | Show all · warnings · errors |
| <kbd>F8</kbd> · <kbd>Shift</kbd> <kbd>F8</kbd> | Next · previous error |
| <kbd>Ctrl</kbd> <kbd>C</kbd> | Copy the selection |
| <kbd>Ctrl</kbd> <kbd>A</kbd> | Select all |
| <kbd>Ctrl</kbd> <kbd>S</kbd> | Save the log to a file |
| <kbd>Ctrl</kbd> <kbd>L</kbd> | Clear |
| <kbd>Ctrl</kbd> <kbd>H</kbd> | Show timestamps |
| <kbd>Ctrl</kbd> <kbd>+</kbd> · <kbd>−</kbd> · <kbd>0</kbd> | Font size |
| <kbd>Ctrl</kbd> <kbd>End</kbd> | Go to the end and follow |
| <kbd>Ctrl</kbd>-click | Open a link or file |

| General | |
| --- | --- |
| <kbd>Ctrl</kbd> <kbd>K</kbd> · <kbd>Ctrl</kbd> <kbd>P</kbd> | Command palette |
| <kbd>Ctrl</kbd> <kbd>/</kbd> · <kbd>F1</kbd> | Shortcuts help |
| <kbd>Esc</kbd> | Close whatever is open |

## Configuration

### Environment variables

| Variable | Purpose |
| --- | --- |
| `EXECUTOR_CONFIG` | Path of the configuration file. Default: `~/.config/executor/config.json` (`%APPDATA%\executor\config.json` on Windows) |
| `EXECUTOR_EDITOR` | Editor to open files with, e.g. `code`, `zed` or `nvim` (terminal editors open in a terminal). If it isn't set, Executor uses the first one installed among VS Code, Cursor, VSCodium, Zed and Sublime Text, then `$VISUAL` / `$EDITOR` |
| `TERMINAL` | Terminal to open. If it isn't set, Executor uses the first one installed among `xdg-terminal-exec`, Ghostty, Alacritty, kitty, foot, WezTerm, GNOME Terminal, Konsole, Xfce Terminal and xterm. On Windows: Windows Terminal, PowerShell 7, Windows PowerShell, then `cmd` |
| `SHELL` | The login shell that runs commands (`$SHELL -lc "<command>"`). Default: `/bin/sh` |
| `COMSPEC` | On Windows, the shell that runs commands (`%COMSPEC% /D /S /C "<command>"`). Windows sets it to `cmd.exe` |

Executor also sets `NO_COLOR=1`, `FORCE_COLOR=0`, `BROWSER=none` and
`PYTHONUNBUFFERED=1` for the commands it runs, so the output arrives as plain
text right away and dev servers don't open browser tabs on their own.

### Configuration file

Executor saves its configuration whenever something changes. You can also edit
the file by hand while Executor is closed:

```json
{
  "proyectos": [
    {
      "ruta": "/home/me/code/shop-web",
      "comando": "pnpm run dev",
      "al_abrir": true
    },
    {
      "ruta": "/home/me/code/payments-api",
      "alias": "Payments API",
      "entorno": "PORT=8000 LOG_LEVEL=debug",
      "reinicio_automatico": true,
      "propios": [
        { "etiqueta": "worker", "linea": "uv run python -m app.worker" }
      ]
    }
  ],
  "preferencias": {
    "tamano_letra": 12.0,
    "horas": false,
    "notificaciones": true,
    "idioma": "en"
  }
}
```

| Project field | Meaning |
| --- | --- |
| `ruta` | Folder of the project |
| `comando` | The command you picked. If it's missing, Executor uses the first detected one |
| `alias` | Display name |
| `propios` | Your own commands: `etiqueta` (label) and `linea` (the shell command) |
| `entorno` | Environment variables, `KEY=value` separated by spaces; quote values that contain spaces |
| `reinicio_automatico` | Restart on crash |
| `al_abrir` | Run when Executor opens |

| Preference | Meaning |
| --- | --- |
| `tamano_letra` | Log font size, 9–20 px (default 12) |
| `horas` | Show arrival timestamps |
| `notificaciones` | Desktop notification when a process fails out of sight |
| `idioma` | Interface language, `"en"` or `"es"`. Without it, the system locale decides |
| `ventana` | Window size from the last session |

## How it works

- **Detection**: each detector (`src/deteccion/`) looks for files it recognizes, such as
  `package.json` and its lockfile, `Cargo.toml`, `pyproject.toml` with `uv.lock`, or
  `go.mod`. It then adds candidate commands. The detectors run in a fixed order, so the
  main stack wins over generic task runners like `make`.
- **Processes**: `src/proceso/` starts `$SHELL -lc "<command>"` in a new process
  group and reads stdout and stderr on background threads. Standard input stays open
  (written from its own thread), so you can type into the process and watch modes that
  quit on end of input, like esbuild's, keep running. It strips ANSI codes and
  keeps the last state of lines redrawn with `\r` (progress bars). Signals go to the
  whole group, so child processes such as a dev server started by `npm` stop too.
  On Windows (`proceso/windows.rs`) the command runs as `cmd.exe /D /S /C "<command>"`
  in its own console with no window, inside a job object created with
  `KILL_ON_JOB_CLOSE`. To stop it, Executor attaches to that console for a moment
  and sends <kbd>Ctrl</kbd> <kbd>C</kbd>, which every process in it gets, as in a
  terminal. When only `cmd` is left (asking *Terminate batch job (Y/N)?* after
  an `npm.cmd`), it closes the job.
- **Metrics**: every second, Executor reads `/proc` to add up CPU time and memory for
  the group and to find its listening TCP ports. To tell you who holds a busy port, it
  matches the port's socket in `/proc/net/tcp*` against the open file descriptors of
  your processes. On Windows the CPU time and the process list come from the job,
  the memory from each process's working set, and the ports from the system's
  TCP table (`GetExtendedTcpTable`), which says which process holds each one.
- **Rendering**: the log is a virtualized list (`uniform_list`), so 10,000
  highlighted lines scroll smoothly.

## Project structure

```
bin/install            Builds the Arch package and installs it
bin/install.ps1        Installs on Windows: builds or downloads the .exe, adds a Start menu entry
.github/workflows/     Tests on Linux and Windows; on every push to main, a release with both
pkgbuild/              PKGBUILD, launcher entry and icon
windows/               Icon and resource file embedded in the .exe (by build.rs)
src/
├── main.rs            Startup, window and cleanup on exit
├── panel/             The main window (GPUI)
│   ├── mod.rs         State (`Panel`) and its setup
│   ├── modelo/        Project, its state, and the output log (`registro.rs`)
│   ├── acciones.rs    Actions, key bindings and what each one calls
│   ├── proyectos.rs   Add, remove, select and reorder projects
│   ├── ejecucion.rs   Start, stop and measure processes; restart on crash
│   ├── ajustes.rs     Custom commands and per-project settings
│   ├── registro.rs    Filter, search, select, copy and export the log; jump between errors
│   ├── paleta.rs      Command palette: its entries and what each one does
│   ├── actualizar.rs  Updates: check, download, install in a terminal and restart
│   └── vista/         Drawing: sidebar, project header, commands, settings, log, help, palette
├── deteccion/         What a folder contains and how to run it
│   ├── mod.rs         Types, detector order and helpers
│   ├── node.rs        Node and Deno
│   ├── python.rs      Python
│   ├── lenguajes.rs   Rust, Go, .NET, Java, PHP, Ruby, Elixir, Flutter, Zig, Swift, Hugo, Jekyll
│   └── tareas.rs      Makefile, justfile, Taskfile, Procfile and Docker Compose
├── proceso/           Process groups: start, stop, read output and write input
│   ├── unix.rs        Login shell, process groups and signals
│   └── windows.rs     cmd.exe, job objects and Ctrl+C through the console
├── huerfanos.rs       Notes the running groups on disk and closes leftovers on startup (Linux)
├── actualizacion.rs   GitHub releases: newer version, package download and install command
├── difuso.rs          Fuzzy matching for the command palette
├── salida/            Output as text (no UI)
│   ├── resaltado.rs   Syntax highlighting for log lines
│   ├── diagnostico.rs Server URL, port in use, missing program
│   ├── busqueda.rs    Log search
│   └── seleccion.rs   Text selection in the log
├── sistema/           Open folder, terminal and editor (`abrir`); CPU, memory, ports and who holds them (`medidas/`, from `/proc` or the Win32 API)
├── config/            Configuration file and environment variables (`entorno`)
├── formato.rs         Times, durations, sizes, paths and plurals
├── idioma.rs          Interface language: system detection and the Spanish/English texts
└── ui/                Theme, components, and a single-line text field with IME support
```

The lower layers (`deteccion`, `proceso`, `salida`, `sistema`, `config`,
`formato`) don't depend on GPUI, so you can test them without a window. Only
`ui` and `panel` draw. Identifiers and comments in the code are in Spanish.

## Development

```sh
cargo test                   # unit tests (detection, highlighting, search, processes…)
cargo clippy --all-targets   # lints
cargo fmt                    # formatting
```

From Linux you can check that the Windows code compiles (it doesn't link or
run it; the [Tests workflow](.github/workflows/pruebas.yml) runs the tests on
Windows):

```sh
rustup target add x86_64-pc-windows-msvc
cargo clippy --target x86_64-pc-windows-msvc --all-targets
```

To try Executor without touching your own project list, point it at another
configuration file:

```sh
EXECUTOR_CONFIG=/tmp/executor-test.json cargo run
```

To try the update card, point Executor at a release of your own, written like
GitHub's API answer (`tag_name`, `html_url`, `assets`):

```sh
EXECUTOR_RELEASES=file:///tmp/release.json cargo run
```

### Releases

Every push to `main` that changes code publishes a new version on its own: the
[Release workflow](.github/workflows/release.yml) takes the last `v…` tag, adds
one to the patch number (`0.2.3` → `0.2.4`), builds the Arch package in an Arch
Linux container and the Windows `.exe` on a Windows runner, and publishes both,
with their SHA-256, as a GitHub release.
Installed copies of Executor pick it up on their next check.

- Pushes that only touch Markdown, `assets/`, `LICENSE` or `.gitignore` don't
  release anything, and neither does a commit with `[skip ci]` in its message.
- For a bigger step (`0.3.0`, `1.0.0`), set that version in `Cargo.toml` and
  push: it's used when it's higher than the next patch.
- The version comes from the tags, not from `Cargo.toml`: `bin/install` builds
  `0.2.3` on a tagged commit and `0.2.3.r2.gabc1234` two commits later.

## License

[MIT](LICENSE) © 2026 Camilo404
