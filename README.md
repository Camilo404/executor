# Executor

**A desktop launcher for your development projects, written in Rust with [GPUI](https://www.gpui.rs/).**

Add a folder and Executor works out how to run it (`pnpm run dev`, `cargo run`,
`uv run python -m uvicorn …`, `docker compose up` and many more). Start it with
<kbd>F5</kbd> and follow each project in its own highlighted, searchable log.
No terminal tab per dev server, and closing Executor leaves no stray processes
behind.

![Executor running a Vite + React project and a FastAPI service, with a Rust worker, a Go gateway and Hugo docs stopped in the sidebar](assets/screenshot.png)

## Features

- **Detection**: suggests the commands to run each folder, the most likely one first. Pick another, or write your own.
- **Processes**: each command runs in your login shell (so it picks up mise, nvm, asdf…) in its own process group; on Windows, through `cmd.exe` in a job object. **Stop** sends <kbd>Ctrl</kbd> <kbd>C</kbd> and escalates if needed. Quitting Executor stops everything it started, and if it crashes, it closes the leftovers the next time it opens.
- **Logs**: each program's own colors (or Executor's highlighting of levels, URLs, paths and status codes where it has none); long stack traces fold to their useful frames; filter to warnings or errors; search; jump between errors with <kbd>F8</kbd>; <kbd>Ctrl</kbd>-click a URL or a `file:line:col` path to open it. Keeps the last 10,000 lines per project, and the last 2,000 across restarts of Executor.
- **Ready, not just running**: a project shows *Starting…* until it prints its local URL, says something like `ready in 300 ms`, `listening on` or `ready to accept connections`, or starts listening on a port; then the log notes how long it took. Under **Ready when** in its settings you can pin it to a port (`5432`), to text from its output, or to a **health URL** (`http://localhost:3000/health`): it's ready when that answers 2xx or 3xx, and Executor keeps asking every 5 s afterwards; after three bad answers in a row it flags the project as *not responding* (with a desktop notification and a **Restart** button), even though the process is still running. Without any signal it counts as started after 10 s of silence, or after 30 s.
- **Groups**: start several projects in order with one click, each one when the previous one is ready (`db → migrations → api → web`). A task that exits with code 0, like migrations, counts as done. Drag to reorder them, and stop them all together.
- **Metrics**: uptime, time to ready, CPU, memory, processes and listening ports, with a 30-second chart. Click the address to open it in the browser.
- **Problems**: flags a port already in use, and offers to close whoever holds it and retry, or to **use another port**: it runs again on the next free one, with `PORT` and, for tools that don't read it (Vite, Angular, uvicorn, Django, `http.server`…), their own option, until you close Executor. It also flags a program that isn't installed. A desktop notification tells you when something fails out of sight.
- **Ports in use** (<kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>P</kbd>): everything listening on the machine, whether only this machine or the network can reach it, which program and project has it, and which project it blocks; open it in the browser, stop the project or close the program.
- **Public link**: **Share** opens a tunnel to the project's port with [cloudflared](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/do-more-with-tunnels/trycloudflare/) (no account) or, if that isn't installed, ngrok, to try a webhook or show your work. Copy the link or close it; it survives restarts and closes when the project stops or Executor quits.
- **Tray** (Linux): closing the window keeps Executor and its processes running in the system tray (Waybar, quickshell, KDE…); its menu starts or stops each project and group, opens the window again or quits. Opening Executor again brings back the window instead of starting a second copy.
- **Dependencies**: under **Starts after** in a project's settings (or `depends_on` in its `executor.toml`), name what it needs (`db, migrations`). Running it starts those first, in order and each one when the previous one is ready, while it shows *Waiting for "db"*; a task that exits with code 0 counts as done. Unknown names and circular dependencies are noted in its log and skipped; stopping it while it waits cancels the wait.
- **Several commands from one folder**: run another of its commands alongside (Vite and Tailwind, an API and its worker) in an entry of its own, with its own log, status and history.
- **Restart on save**: optionally restarts a project when a file in its folder changes (ignoring `node_modules`, `target`, build output, logs and local databases), or starts it again if it had crashed.
- **Git**: the branch of each project and, for the one in view, how many files have uncommitted changes and how many commits there are to pull (↓) and to push (↑). Opening the branch list (<kbd>Ctrl</kbd> <kbd>B</kbd>) looks for changes on the remote; **Pull** brings them with `git pull --ff-only`, so it never creates a merge commit or leaves conflicts, and tells you how many commits and files arrived and whether the dependencies changed (a lockfile, `requirements.txt`…). Git never waits for a password: if the remote asks for one, it says so.
- **Per project**: display name, environment variables (`PORT=4000 DEBUG=1`), its `.env` files (`.env`, `.env.local`, `.env.development`… one click each, applied in Vite's order and under the variables you type), restart on crash (with a growing delay) and run when Executor opens.
- **Write to the process**: send a line to its standard input, e.g. `r` to reload Vite.
- **Command palette** (<kbd>Ctrl</kbd> <kbd>K</kbd>): jump to a project or run any action with a few letters; `stpay` finds *Stop payments-api*.
- **Updates**: checks the [GitHub releases](https://github.com/Camilo404/executor/releases) on its own. **Update** downloads the package, checks its published SHA-256 (it won't install one without it) and installs it: with `sudo pacman -U` in a terminal on Arch, or by swapping the `.exe` on Windows.
- **English and Spanish**, following the system locale; switch with the **EN/ES** button.

## executor.toml

A repository can carry its own settings, so the whole team gets the same commands. Its commands come first; what each person sets under **Settings** wins over the file.

```toml
ready = "5173"                     # like "Ready when": a port, text from the output or a health URL
env_files = [".env", ".env.local"]
depends_on = ["db"]                # like "Starts after": what starts first

[env]
PORT = 5173

[[commands]]
name = "dev"
run = "pnpm dev --host"
```

## Command line

With Executor open, the same binary controls it from a terminal: `executor status`, `executor run <project|group>`, `executor stop …`, `executor restart …` and `executor logs <project> [-n 50] [-f]`. A part of the name is enough when it's unambiguous.

## AI agents (MCP)

`executor mcp` is an [MCP](https://modelcontextprotocol.io) server over stdio, so an agent (Claude Code, Cursor, Codex…) uses the projects of the open window instead of starting dev servers in its own shell. What it does shows up in Executor as if you had done it.

| Tool | |
| --- | --- |
| `list_projects` | State of each project and group: `ready`, `starting`, `failed`…, URL, public link, ports, uptime, time to ready, errors and warnings, and known problems (port in use, program not installed) |
| `start` · `stop` · `restart` | A project, or a group in order |
| `use_another_port` | Runs again on the next free port a project whose port is in use |
| `logs` | Its last lines, only warnings or errors, or just what's new since the last call |
| `wait_until_ready` | Waits until it's ready (or a group is); if it fails, returns the end of its log |

```sh
claude mcp add executor -- executor mcp
```

Other clients take the same command in their MCP settings (`"command": "executor", "args": ["mcp"]`).

## Supported stacks

| Ecosystem | What it detects |
| --- | --- |
| **Node.js** | npm, pnpm, yarn and bun (lockfile or `packageManager`, monorepos included); Next.js, Nuxt, Angular, Remix, SvelteKit, Astro, NestJS, Expo, Electron, Tauri, Vite and more. Installs dependencies first if `node_modules` is missing |
| **Deno** | Tasks from `deno.json(c)`, or `main.ts` |
| **Python** | Django, FastAPI, Flask, Streamlit, `pyproject` scripts and pytest, with `uv`, `poetry` or a virtual environment |
| **Rust** | `cargo run` (binaries only), `cargo test`, `trunk serve` |
| **Go** | `air`, `go run`, one command per binary in `cmd/`, `go test` |
| **Others** | .NET, Maven and Gradle (Spring Boot), Laravel and PHP, Rails and Rack, Mix and Phoenix, Flutter and Dart, Zig, Swift, Hugo, Jekyll, a plain `index.html` |
| **Task runners** | Makefile, justfile, Taskfile, Procfile and Docker Compose |

## Installation

Executor runs on **Linux** (Wayland or X11) and **Windows 10 and 11**.

**Arch Linux (and Omarchy)**: install the package from the
[latest release](https://github.com/Camilo404/executor/releases/latest) with
`sudo pacman -U executor-*.pkg.tar.zst`, or build it from a checkout with
`bin/install` (it needs Rust from [rustup](https://rustup.rs/)). From then on,
Executor updates itself.

**Windows**: from PowerShell, in a clone of the repository, run
`bin\install.ps1 -Release` to download the latest release, or `bin\install.ps1`
to build it (Rust and the Visual Studio Build Tools with *Desktop development
with C++*). It installs for your user, without administrator rights, and adds a
Start menu entry. If scripts are blocked, run
`powershell -ExecutionPolicy Bypass -File bin\install.ps1 -Release`.

**Other Linux distributions**: install Rust and the libraries GPUI needs
(Vulkan, `fontconfig`, `freetype`, `libxkbcommon`, `wayland`, `libxcb`), then:

```sh
cargo install --path .
install -Dm644 pkgbuild/executor.desktop ~/.local/share/applications/executor.desktop
install -Dm644 pkgbuild/executor.svg ~/.local/share/icons/hicolor/scalable/apps/executor.svg
```

## Usage

1. **Add a project** with <kbd>Ctrl</kbd> <kbd>O</kbd>, or drop a folder onto the window.
2. **Check the command** under **COMMAND**: pick another, or add yours with **+ command**.
3. **Run it** with <kbd>F5</kbd>. Stop it with <kbd>Shift</kbd> <kbd>F5</kbd> and restart it with <kbd>Ctrl</kbd> <kbd>R</kbd>.
4. **Read the output**: search, filter, jump to errors, or save the log.

| Shortcut | | Shortcut | |
| --- | --- | --- | --- |
| <kbd>Ctrl</kbd> <kbd>K</kbd> | Command palette | <kbd>Ctrl</kbd> <kbd>F</kbd> | Search the log |
| <kbd>F5</kbd> · <kbd>Shift</kbd> <kbd>F5</kbd> | Run · stop | <kbd>F8</kbd> · <kbd>Shift</kbd> <kbd>F8</kbd> | Next · previous error |
| <kbd>Ctrl</kbd> <kbd>F5</kbd> · <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>F5</kbd> | Run all · stop all | <kbd>Alt</kbd> <kbd>1</kbd> · <kbd>2</kbd> · <kbd>3</kbd> | All · warnings · errors |
| <kbd>Ctrl</kbd> <kbd>1</kbd>…<kbd>9</kbd> | Go to project *n* | <kbd>Ctrl</kbd> <kbd>I</kbd> | Write to the process |
| <kbd>Ctrl</kbd> <kbd>E</kbd> · <kbd>Ctrl</kbd> <kbd>T</kbd> | Open editor · terminal | <kbd>Ctrl</kbd> <kbd>,</kbd> | Project settings |
| <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>P</kbd> | Ports in use | | |

Shortcuts aren't drawn on screen: hover a button to see its shortcut, or press <kbd>F1</kbd> or <kbd>Ctrl</kbd> <kbd>/</kbd> to see them all.

## Configuration

Executor saves everything in `~/.config/executor/config.json`
(`%APPDATA%\executor\config.json` on Windows) whenever something changes. If the
file can't be read, it's renamed to `config.json.ilegible-<date>` and Executor
starts fresh, so nothing gets overwritten.

| Variable | Purpose |
| --- | --- |
| `EXECUTOR_CONFIG` | Use another configuration file |
| `EXECUTOR_EDITOR` | Editor for files (`code`, `zed`, `nvim`…). Otherwise the first installed of VS Code, Cursor, VSCodium, Zed and Sublime Text, then `$VISUAL` / `$EDITOR` |
| `TERMINAL` | Terminal to open. Otherwise the first installed of the usual ones (Ghostty, Alacritty, kitty, foot…; Windows Terminal or PowerShell on Windows) |
| `SHELL` | Login shell that runs the commands (`$SHELL -lc "<command>"`) |

Commands run with `NO_COLOR=1`, `FORCE_COLOR=0`, `BROWSER=none` and
`PYTHONUNBUFFERED=1`, so output arrives as plain text right away and dev
servers don't open browser tabs.

## Development

```sh
cargo test
cargo clippy --all-targets
cargo fmt
EXECUTOR_CONFIG=/tmp/executor-test.json cargo run   # without touching your project list
```

From Linux, `cargo clippy --target x86_64-pc-windows-msvc --all-targets` checks
the Windows code (after `rustup target add x86_64-pc-windows-msvc`); the
[Tests workflow](.github/workflows/pruebas.yml) runs the tests on both systems.
To try the update card, set `EXECUTOR_RELEASES=file:///tmp/release.json` to a
file shaped like GitHub's release API answer.

The code is split into layers that don't depend on GPUI (`deteccion`, `proceso`,
`salida`, `sistema`, `config`, `formato`), so they're tested without a window,
and the ones that draw (`ui`, `panel`). Identifiers and comments are in Spanish.

**Releases**: every push to `main` that changes code publishes one: the
[Release workflow](.github/workflows/release.yml) bumps the patch of the last
`v…` tag, builds the Arch package and the Windows `.exe`, and publishes them
with their SHA-256. Changes to Markdown, `assets/` or `LICENSE`, and commits with
`[skip ci]`, don't release. For a bigger step, set the version in `Cargo.toml`.

## License

[MIT](LICENSE) © 2026 Camilo404
