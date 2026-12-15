# Contributing to DeskBoard

Thank you for your interest in contributing to DeskBoard!

## Getting Started

1. Fork the repository and clone your fork.
2. Ensure you have **Windows 10/11**, **Rust (stable `x86_64-pc-windows-msvc`)**, and **Visual Studio 2022 Build Tools** installed.
3. Run checks and tests before making changes:

```powershell
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && cargo check --workspace --all-targets && cargo test --workspace'
```

## Engineering Guidelines

DeskBoard is a native Win32/Direct2D application with strict performance and reliability goals:
- **No WebView2 / Electron / HTML**: All UI is native Win32 + Direct2D/DirectWrite (`windows` crate).
- **Event-driven rendering**: Never add a continuous render loop; only invalidate/redraw on input, state, or timer events.
- **Hook safety**: Keep `WH_MOUSE_LL` strictly non-blocking and non-allocating.
- **Clean detach**: Ensure Progman/WorkerW attachment detaches cleanly on exit or panic.

See [docs/README.md](docs/README.md) and [docs/architecture.md](docs/architecture.md) for the full engineering handbook.

## Submitting a Pull Request

1. Create a feature branch from `main`.
2. Format your code with `cargo fmt`.
3. Ensure `cargo check --workspace --all-targets` and `cargo test --workspace` pass.
4. Keep PRs focused and include a clear description of the change and how it was tested.
