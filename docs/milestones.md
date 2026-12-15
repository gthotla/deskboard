# Implementation Milestones

Milestones are sequential. Each must leave the repository buildable.

## M0 — Documentation and contracts

Deliverables:

- Cargo layout agreed.
- Docs reviewed.
- Module contracts stable.

Exit criteria: all agents can work from a bounded brief without inventing interfaces.

## M1 — Foundation and model

Implement:

- Cargo project.
- Windows GUI subsystem.
- Model types.
- Default board.
- JSON load/save and unit tests.

Verify: `cargo fmt --check`, `cargo check`, `cargo test`.

## M2 — Desktop attachment

Implement:

- DPI awareness.
- Board HWND.
- Progman/WorkerW discovery.
- Primary work-area sizing.
- Detach.

Verify on the target Windows build with solid-color rendering.

## M3 — Renderer

Implement:

- Direct2D/DirectWrite setup.
- Static board layout.
- Model-driven tasks and notes.
- DPI-aware layout.
- Invalidation-only redraw.

Verify visual layout and no render loop.

## M4 — Input

Implement:

- Dedicated low-level hook.
- Main-thread filtering.
- Hit testing.
- Task toggle.
- Note drag, clamp, resize, and z-order.

Verify with desktop icons hidden and normal windows open.

## M5 — Editing and tray

Implement:

- Editor popup.
- Double-click.
- `Ctrl+Alt+N`.
- Tray icon/menu.
- Add/delete/color/pin actions.

Verify complete user workflow and persistence.

## M6 — Reliability and polish

Implement:

- Explorer restart recovery.
- Display/DPI changes.
- Date-boundary refresh.
- Device-loss recovery.
- Optional background abstraction.
- Shutdown/panic hardening.

Verify the full test matrix.

## M7 — Performance and release

Implement only measured optimizations.

Verify:

- Release binary.
- Idle CPU.
- Idle memory.
- No console window.
- Single executable behavior.

