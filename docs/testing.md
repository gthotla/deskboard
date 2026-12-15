# Testing Strategy

## Automated tests

Pure tests should cover:

- JSON defaults and unknown fields.
- Round-trip serialization.
- Malformed document fallback.
- ID uniqueness.
- Task toggle.
- Note movement and clamping.
- Note resize minimums.
- Z-order bump.
- Color parsing.
- Date/count calculations.
- Debounce state transitions.

Keep Win32-dependent tests small and manually verifiable on Windows.

## Build checks

```powershell
cargo fmt --check
cargo check
cargo test
cargo build --release
```

## Manual smoke test

1. Launch with no `board.json`.
2. Confirm default board appears behind icons.
3. Toggle a task.
4. Drag and resize a note.
5. Double-click and edit a note.
6. Right-click and change color.
7. Add and delete a task/note.
8. Quit from tray.
9. Relaunch and verify persistence.

## Shell test

- Minimize all windows: board visible.
- Open a normal app: board hidden behind it.
- Restart Explorer: board reattaches.
- Change display scaling.
- Change primary resolution.
- Toggle desktop icons off and on.
- Confirm board does not steal focus on redraw.

## Failure tests

- Kill process during a save and verify the previous JSON remains readable.
- Make JSON invalid and verify the app starts with defaults without deleting the file.
- Force renderer/device recreation if test support exists.
- Trigger detach twice and confirm no crash.
- Close editor through the window close button.
- Fail hotkey registration and verify normal operation continues.

## Test report format

```text
Windows build:
Rust/toolchain:
Commit:
Tests:
Manual scenarios:
CPU idle:
Private memory idle:
Known failures:
```

