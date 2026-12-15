# DeskBoard

A fast, native Windows 10/11 desktop-wallpaper whiteboard built in Rust with event-driven Direct2D/DirectWrite rendering. DeskBoard pins notes, checklists, tasks, and photos **behind your desktop icons** (`Progman`/`WorkerW` host) — no Electron, no WebView2, no continuous render loop, and zero telemetry.

![DeskBoard Preview](assets/preview.jpg)

## Why DeskBoard?

Most sticky-note or whiteboard apps float on top of your windows or run inside heavy browser runtimes. DeskBoard attaches directly to the Windows desktop wallpaper layer (`Progman`/`WorkerW`), so your notes and tasks stay on your desktop **behind your icons** and out of the way of your active windows.

## Features

- **Desktop-Integrated Whiteboard**: Lives behind your desktop icons and survives Explorer restarts, DPI changes, and display changes.
- **Sticky Notes & Checklists**: Create, drag, resize, pin, and organize notes with interactive `- [ ]` checklists.
- **Tasks & Archives**: Built-in task column and archive view to keep your board clean.
- **Photos**: Drag-and-drop or paste images directly onto your desktop board.
- **Event-Driven Rendering**: Direct2D/DirectWrite redraws only on input or state changes — near-zero idle CPU.
- **Local-First & Private**: Zero telemetry. Everything is stored locally at `%APPDATA%\DeskBoard\board.json` using atomic writes.

## Usage & Controls

- **Double-click** on the desktop board or press **`Ctrl+Alt+N`** to create a new note.
- **Drag** note headers to move; **drag edges/corners** to resize.
- **System Tray** icon provides quick actions (add note, toggle visibility, export, startup on boot, quit).

## Project Structure

```text
deskboard/
├── Cargo.toml                  # Workspace manifest
├── crates/deskboard-core/      # Core engine & keyless binary
│   └── src/
│       ├── desktop.rs          # Progman/WorkerW host, monitors & DPI
│       ├── render.rs           # Direct2D/DirectWrite renderer & hit testing
│       ├── input.rs            # WH_MOUSE_LL hook & interaction state
│       ├── model.rs            # Notes, checklists, tasks, photos
│       ├── persistence.rs      # Atomic %APPDATA%\DeskBoard\board.json
│       ├── dragdrop.rs         # OLE file drops & clipboard images
│       ├── editor.rs           # Win32 note/task editor
│       ├── popup.rs            # Context menus & popups
│       └── startup.rs          # HKCU Run key management
├── assets/                     # Application icon (app.ico)
├── build/deskboard.rc          # Win32 icon & version resource
└── docs/                       # Engineering handbook & architecture specs
```

## Building from Source

**Requirements**: Windows 10/11, Rust (stable `x86_64-pc-windows-msvc`), and Visual Studio 2022 Build Tools.

```powershell
# Check and run tests
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && cargo check --workspace --all-targets && cargo test --workspace'

# Build release binary
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && cargo build --release --workspace'
```

The compiled executable will be at `target\release\deskboard-core.exe` (with embedded icon and version info via `build/deskboard.rc`).

## Documentation & Community

- Engineering Handbook: [docs/README.md](docs/README.md)
- Contributing Guidelines: [CONTRIBUTING.md](CONTRIBUTING.md)
- Code of Conduct: [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)
- Security Policy: [SECURITY.md](SECURITY.md)

## License

MIT — see [LICENSE](LICENSE) for details.
