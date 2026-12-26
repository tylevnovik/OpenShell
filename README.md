# OpenShell

OpenShell combines a file workspace with a command shell that understands local folders, archives and remote providers. The Windows x64 desktop uses Rust, GPUI and [gpui-liquid-glass](https://github.com/tylevnovik/gpui-liquid-glass). The command engine supports modern `.osh` and PowerShell-compatible syntax.

OpenShell 把文件管理和命令行放在同一个工作台里。Windows x64 默认启动 Rust 原生窗口，Linux、macOS 与 Windows ARM64 保留兼容界面。当前版本为 **0.1.0-alpha.2**。

[下载 Windows x64 便携版](https://github.com/tylevnovik/OpenShell/releases/download/v0.1.0-alpha.2/openshell-0.1.0-alpha.2-win-x64.zip) · [其他平台与校验文件](https://github.com/tylevnovik/OpenShell/releases/tag/v0.1.0-alpha.2) · [使用指南](docs/native-desktop.md) · [架构](docs/architecture/ADR-0060-native-desktop.md) · [测试与性能](docs/native-desktop-audit.md)

![OpenShell on Windows with tabs, folder details and the command bar](docs/screenshots/native-workspace.png)

## Highlights

- **Unified providers** — one path model over heterogeneous stores: `fs::`, `zip::`, `reg::` (Windows), `sftp::`, plus virtual `variable::`, `env::`, `function::` drives.
- **150+ built-in commands** — item manipulation, filtering (`Where`/`Select`/`Sort` with a filter DSL), formatting, undo/redo journal, favorites & recents, search, preview, and more.
- **Two syntaxes** — PowerShell-compatible mode (`#lang ps1`) and the modern `.osh` mode (default), switchable per session.
- **Desktop workspace** — browse in tabs or two panes, filter results, preview files, inspect local thumbnails and switch between Chinese and English. Use `Ctrl+K` to find an action or insert a command.
- **Recoverable actions** — track transfers, pause or cancel, undo file operations and restore individual items from OpenShell trash.
- **Named layouts** — restore tabs, pane locations and navigation history. The native desktop can import older session layouts without modifying the original files.
- **Extensibility** — plugin/provider packages, IPC channel, structured logging & telemetry hooks.

## Security & maturity notice

OpenShell is alpha software. The following security-sensitive boundaries should be understood before using it in adversarial environments:

| Area | Status |
|------|--------|
| Provider package signature verification | CLI and dotnet tool use Ed25519 verification; NullSignatureVerifier remains test-only and must not be registered in production. |
| Stored SFTP credentials | Metadata is stored separately from secrets; Windows uses DPAPI and Unix uses an owner-protected encrypted secret file. |
| Secure password prompt | Interactive terminals suppress echo; redirected input uses an explicit non-interactive path. |
| macOS update code-signature check | Uses /usr/bin/codesign --verify --deep --strict; missing/invalid signatures are rejected. |
| WinRM remoting transport | Documented in ADR-0059 but not implemented. |

Run `Get-Help about_security` inside the shell (from a repository checkout) for details.

## Getting started

### Run a Windows x64 build

Download the [Windows x64 ZIP](https://github.com/tylevnovik/OpenShell/releases/download/v0.1.0-alpha.2/openshell-0.1.0-alpha.2-win-x64.zip), extract the **entire** archive and start `openshell-gui.exe`. Keep `openshell-cli.exe` in the same directory. The package includes the command runtime. Press `Ctrl+,` to switch to English, `Ctrl+O` to choose a folder and `F1` for shortcuts.

### Build from source

Use .NET SDK 10 or 11 with the .NET 8 runtime for tests. On Windows x64, install Rust via rustup, the Visual Studio C++ build tools for MSVC, and a Windows SDK with `fxc.exe`. The repository pins Rust and the Windows renderer. On the other targets the solution builds the compatible desktop.

```bash
# Build everything
dotnet build OpenShell.slnx

# Run the CLI
dotnet run --project src/OpenShell.Cli.Host

# Run the GUI
dotnet run --project src/OpenShell.Gui.Host

# Full test suite
dotnet test OpenShell.slnx
```

On Windows x64 the following commands test the Rust modules and create a portable archive under `artifacts/portable`. Packaging uses Python 3.11 or later. The optional window check uses PowerShell 7 and an interactive Windows graphics session.

```powershell
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-features --all-targets -- -D warnings
python packaging/windows.py --verify-window
```

[Build and verification instructions](docs/native-desktop.md#开发与复验) cover the Rust-only workspace tests, window replay and integration fixtures. The release workflow builds six RIDs (`win-x64`, `win-arm64`, `linux-x64`, `linux-arm64`, `osx-x64`, `osx-arm64`) for version tags.

### Environment variables

- `OPENSHELL_HOME` — overrides the persistence root (default `~/.openshell`). All state (config, history, sessions, logs, caches) is redirected. Useful for tests and portable installs.

## Repository layout

| Path | Contents |
|------|----------|
| `src/OpenShell.Core` | Language, parser/evaluator, providers, commands, services |
| `src/OpenShell.Cli.Host` | Terminal host (`openshell-cli`) |
| `src/OpenShell.Gui.Host` | Desktop build, run and publish entry point |
| `src/OpenShell.Desktop` | Windows x64 Rust GUI, GPUI controls, assets and replay |
| `src/OpenShell.Workspace` | Rust file model, scan, search, watch, preview, layout and CLI client |
| `src/OpenShell.Gui.Compat` | Avalonia compatibility host for the other targets |
| `packaging/windows.py` | Windows x64 bundle, dependency notices and launch checks |
| `src/OpenShell.Providers.*` | FileSystem / Archive / Registry / Remote(SFTP) / Variables |
| `tests/` | Unit, integration, compliance and E2E suites |
| `docs/architecture/` | ADRs (ADR-0001 …) |
| `docs/*-audit.md` / `docs/*-tasks.md` | Per-theme defect audits and tracked fix task lists |
| `docs/about/` | `Get-Help about_*` topics |

## Development workflow

Start with a written audit, an external task list and compliance tests. Update all three as each fix lands, then verify the solution build and test suites. See [AGENTS.md](AGENTS.md) for the workflow.

CI builds and tests on Ubuntu, Windows, and macOS for every push/PR to `main`.
