# DeskBoard Engineering Handbook

DeskBoard is a native Rust desktop-wallpaper whiteboard for Windows 10 and 11. It renders a task column and draggable sticky-note board behind desktop icons and normal application windows.

This directory is the source of truth for implementation agents. Agents must read this file and the document for their assigned area before changing code.

## Non-negotiable constraints

- Rust stable; Windows 10/11 only.
- Native Win32, Direct2D, and DirectWrite through the `windows` crate (`0.58`).
- No Electron, Tauri, WebView2, HTML UI, or render loop.
- Two-edition Cargo workspace: `crates/deskboard-core` (MIT, keyless by default) + `apps/deskboard-pro` (commercial, enables `deskboard-core/pro-ui`).
- Inno Setup installer + portable archive for commercial releases (see `docs/decisions/0004-edition-split-and-installer.md`); Core also ships as a portable exe.
- Multi-monitor target selection in Pro; Core attaches to the primary monitor.
- Data file: `%APPDATA%\DeskBoard\board.json`. License lease: `%APPDATA%\DeskBoard\license.dat` (DPAPI). PATs: Windows Credential Manager only.
- Redraw only after a state change, display/DPI change, device recreation, or date rollover.
- Mouse hook callback must not allocate, block, render, or perform file I/O. All HTTP runs on worker threads (`WinHttp`, `<= 2 MB`, `IsWindow` before `PostMessageW`).
- Detach cleanly on normal exit, panic, and device/window failure; installer signals `WM_DESKBOARD_SHUTDOWN` for clean upgrade/uninstall.

## Source-of-truth order

1. `docs/requirements.md` — what must exist.
2. `docs/architecture.md` — how the pieces connect.
3. `docs/module-contracts.md` — exact boundaries and messages.
4. Specialized specs — rendering, input, data, persistence, editor/tray.
5. ADRs in `docs/decisions/` — why a choice was made.
6. Code — implementation of the documents.

If implementation reveals a conflict, stop and update the relevant document or add an ADR before proceeding.

## Required agent workflow

1. Read this file, the assigned brief in `docs/agent-briefs/`, and all linked specs.
2. Inspect existing code before editing.
3. Implement only the assigned scope.
4. Preserve public contracts unless the contract document is updated in the same change.
5. Run the verification commands in the brief.
6. Report changed files, tests run, manual checks, and unresolved risks.

## Project documents

| Document | Purpose |
|---|---|
| `requirements.md` | Product scope and acceptance criteria |
| `architecture.md` | Threads, ownership, event flow, and lifecycle |
| `module-contracts.md` | Module APIs and invariants |
| `desktop-integration.md` | Progman/WorkerW and Windows shell behavior |
| `rendering-spec.md` | Native visual design and layout |
| `input-spec.md` | Hook, hit testing, and interaction state machines |
| `data-model.md` | Rust/JSON model and compatibility rules |
| `persistence-spec.md` | Debounced atomic saves and reload behavior |
| `editor-and-tray.md` | Popup editor, hotkey, and tray behavior |
| `performance.md` | CPU/RAM budgets and measurement procedure |
| `testing.md` | Unit, integration, manual, and failure testing |
| `milestones.md` | Ordered implementation plan and checkpoints |
| `agent-briefs/` | Small, bounded tasks for delegated agents |
| `decisions/` | Architecture Decision Records |

## Default commands

These commands become valid after the foundation milestone.
Run them inside the VS 2022 Build Tools environment (`vcvars64.bat`)
so `link.exe` and `rc.exe` are available:

```powershell
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && cargo check --workspace --all-targets && cargo test --workspace'
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && cargo build --release --workspace'
```

The final binaries must use the Windows GUI subsystem and must not open a console window.
Both `deskboard-core.exe` and `deskboard-pro.exe` embed `assets/app.ico` and `VS_VERSION_INFO` via `build/deskboard.rc`.

