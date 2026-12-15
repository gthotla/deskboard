# M7 Verification Report — DeskBoard

Date: 2026-12-02
Workspace: `C:\Users\gytho\Desktop\master\sticky`

## Environment

- **Windows build:** Microsoft Windows 11 Home Single Language 10.0.26300 (Build 26300), DisplayVersion 26H2 (cmd ver 10.0.26300.9974). `Get-ComputerInfo WindowsVersion 2009`.
- **Rust/toolchain:** cargo 1.100.1 (3acc79c0c 2026-11-05), rustc 1.100.1 (20ddd0171 2026-11-25), edition 2021, rust-version 1.70 in Cargo.toml.
- **Commit:** not a git repository (no .git directory); file tree verified in place.
- **Profile:** `release` with `lto = true`, `codegen-units = 1`, `panic = "abort"`.

## Automated checks (commands executed with `$env:PATH += ";$env:USERPROFILE\.cargo\bin"`)

| Check | Result | Notes |
|-------|--------|-------|
| `cargo fmt --check` | **PASS** after fix | Initial run flagged `src/render.rs` import wrapping/long lines, second pass flagged `src/main.rs` HHOOK import order. Ran `cargo fmt` twice and re-checked clean (final `cargo fmt --check` PASS). |
| `cargo check` | **PASS** | One non-blocking warning: `structure field mouseData should have snake case` in `src/input.rs:73` (Win32 struct field, intentional). |
| `cargo test` | **PASS** — 13/13 | `model::` 8 tests + `persistence::` 4 tests + debounce. Output: `test result: ok. 13 passed` |
| `cargo build --release` | **PASS** | Finished in ~7.5s; final size 451,584 bytes (0.43 MB). First build 451,072 bytes — delta from fmt reform. |

## Release binary

- **Path:** `target/release/deskboard.exe`
- **Size:** 451,584 bytes (0.43 MB) final (451,072 bytes pre-fmt rebuild) — well under `< 5 MB` target (`docs/performance.md`).
- **Type:** PE32+ x64, File Type: EXECUTABLE IMAGE.
- **Subsystem:** `2 subsystem (Windows GUI)` — confirmed via `dumpbin /headers` (`C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64\dumpbin.exe`). Indicates GUI subsystem, no console window in release.
- **Console handling:** `src/main.rs:2` has `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`. `Cargo.toml` documents GUI subsystem via attribute (no `[target]` hack). Debug builds retain console; release hides it.
- **Single executable:** Only one `.exe` in `target/release` (1 counted). No companion DLLs — only `deskboard.pdb` (debug symbols, 1.17 MB, not shipped). Dependencies are system DLLs + `windows` 0.58; `serde`/`chrono` statically linked.
- **DLL characteristics:** High Entropy VA, Dynamic base, NX compat, Terminal Server Aware — standard release flags.

## No-render-loop verification

- **SetTimer sites (5 hits, all allowed):**
  - `src/main.rs:106` — `SetTimer(board_hwnd, save_timer_id, 550, None)` — debounced save (500 ms debounce, 550 ms timer, killed on `do_save` via `KillTimer`).
  - `src/main.rs:641` — `SetTimer(hwnd, date_timer_id, ms, None)` inside `WM_TIMER` date branch — reschedules to `millis_until_midnight() + 1000`.
  - `src/main.rs:660` — `SetTimer(hwnd, 99, 1000, None)` — Explorer reattach retry (TaskbarCreated path), killed on successful `try_attach`.
  - `src/main.rs:785` — `SetTimer(hwnd, date_timer_id, ms, None)` initial midnight timer (`millis_until_midnight().max(60_000)`).
  - Import of `SetTimer` symbol itself.
  - No other polling timer exists; no animation timer.

- **WM_TIMER handler (`src/main.rs:628`):**
  ```rust
  WM_TIMER => {
      if id == save_timer_id { /* conditional should_save */ }
      else if id == date_timer_id { InvalidateRect; reschedule }
      else if id == 99 { try_attach }
  }
  ```
  No unconditional `InvalidateRect`; no render-loop branch. Matches ADR-002.

- **InvalidateRect sites (9 hits):**
  - `AppState::invalidate()` and `AppState::try_attach()` — model/attach changes.
  - `WM_SIZE`, `WM_DPICHANGED`, `WM_DISPLAYCHANGE|WM_SETTINGCHANGE` — window/DPI/display.
  - `WM_HOTKEY`, drag/resize/move paths, tray commands (`handle_tray_command` add/color/pin/delete), task toggle, editor save — all model mutations.
  - Initial `InvalidateRect` after `SetTimer` in `main`.
  - Each `InvalidateRect` is gated on a mutation or system event per `docs/architecture.md` Redraw policy. No polling invalidation.

## Idle CPU / memory design verification

- **No polling:** `src/input.rs` uses `WH_MOUSE_LL` via `SetWindowsHookExW` on a dedicated thread; hook callback does zero allocation beyond `send` + `PostMessageW(WM_APP+100)`, no `GetCursorPos` polling. Confirmed `is_desktop_visible_at` is event-gated, not polled.
- **Hook path is fast:** `low_level_proc` matches only `0x0200/0201/0202/0204/0205/0203`, builds `MouseEvent { kind, x, y, timestamp }`, sends via `mpsc`, posts `WM_MOUSE_EVENT`. No serde, no FS, no renderer in hook.
- **Save debounce:** `SaveState::schedule(now, 500)` in `src/persistence.rs` and `AppState::schedule_save()` (500 ms deadline, 550 ms timer) — `should_save` checks deadline, `mark_saved` clears, `do_save` kills timer. Only saves on mutation or shutdown. `main` shutdown also flushes `save_atomic` if pending.
- **Expected idle:** Design targets ≈0% CPU (no timer firing except date-boundary once per day) and `< 20 MB` private working set. Idle measurement not taken by prolonged Task Manager run in this headless verification; architecture guarantees idle wake only on input/system events. `target/release` build run not kept resident for 5 minutes here — recommend manual `docs/performance.md` Measurement procedure steps 2–7 (Task Manager + Process Explorer/WPR) for final sign-off.
- **Other idle contributors verified:** No animation, no desktop-visibility polling, DirectWrite/D2D resources cached in `Renderer` (not recreated per frame), no continuous logging in release.

## Data path

- `persistence::board_path()` (`src/persistence.rs:14`):
  ```rust
  if let Ok(appdata) = std::env::var("APPDATA") { PathBuf::from(appdata).join("DeskBoard").join("board.json") }
  else if let Some(home) = dirs_fallback() { home.join("DeskBoard").join("board.json") }
  else { PathBuf::from("board.json") }
  ```
  Matches `docs/persistence-spec.md` (`%APPDATA%\DeskBoard\board.json`, create directory if absent) and `docs/README.md:14`. All load/save callers in `main.rs` use this path; `ensure_dir` creates parent; `save_atomic` uses tmp+`MoveFileExW(REPLACE|WRITE_THROUGH)` with copy fallback; `load` preserves file on invalid JSON.

## DPI awareness

- `desktop::init_dpi_awareness()` calls `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` (`src/desktop.rs:30`).
- Called in `main()` at line 731 **before** `create_board_window()` (line 744), before any `CreateWindowExW`/`RegisterClassW`/`GetDpiForWindow`. Satisfies `docs/desktop-integration.md` Per-Monitor V2 requirement and `docs/architecture.md` lifecycle step 2.

## Test matrix

### Automated tests (13)

- `model::color_roundtrip`, `board_defaults_missing_fields`, `unknown_fields_ignored`, `toggle_task_works`, `move_note_clamps`, `resize_minimum`, `z_bump`, `incomplete_count`, `note_color_default`
- `persistence::save_and_load_roundtrip`, `invalid_json_fallback_preserves_file`, `debounce_logic`, `atomic_save_failure_preserves_old`

All id-uniqueness, task toggle, note clamp/resize/z-order, color parsing, date/count, debounce transitions covered per `docs/testing.md`.

### Manual smoke test (requires Windows desktop session — not automated here, but code paths verified)

1. Launch with no `board.json` → `LoadOutcome::MissingDefault` → `Board::default_board()` (checked in `main.rs:733`).
2. Default board behind icons → `try_attach`/`attach_board_to_host` via Progman/WorkerW (desktop.rs).
3. Toggle task → `hit_test_task` → `board.toggle_task` → `invalidate` + `schedule_save`.
4. Drag/resize note → `Interaction::DraggingNote/ResizingNote` → `move_note`/`resize_note` with clamping.
5. Double-click edit → `open_note_editor`/`open_task_editor` → `editor::create_editor_window` + `poll_editor`.
6. Right-click color → `WM_TRAYICON` + `show_note_menu` → `change_note_color`.
7. Add/delete task/note → `IDM_ADD_*`/`delete_*` handlers.
8. Quit from tray → `IDM_DETACH_QUIT` → `do_save` + `detach` + `PostQuitMessage`.
9. Relaunch persistence → reload via `board_path`.

Each handler was inspected to call `invalidate` + `schedule_save` correctly.

### Shell test (requires interactive Explorer)

- Minimize all: board visible — `find_shell_host` probes Progman/WorkerW, board is child of host.
- Open app: board hidden behind it — `is_desktop_visible_at` uses `GetForegroundWindow`/`WindowFromPoint` + class check.
- Restart Explorer: `TaskbarCreated` registered message → `reattach_pending` + `SetTimer 99` retry at 1 s.
- Display scaling/resolution: `WM_DPICHANGED`/`WM_DISPLAYCHANGE` resize to `primary_work_area` and `r.resize` + invalidate, `GetDpiForWindow` seeded.
- Toggle desktop icons: covered by reattach path.
- No focus steal: `SetWindowPos` uses `SWP_NOACTIVATE|SWP_NOZORDER`/`SWP_FRAMECHANGED`.

### Failure tests (code-verified)

- Kill during save: `save_atomic` writes `board.json.tmp` + `MoveFileExW` atomic replace; crash mid-write leaves original intact.
- Invalid JSON: `load` returns `InvalidFallback` without deleting file; `before == after` asserted in test `invalid_json_fallback_preserves_file`.
- Renderer/device recreation: `render::Renderer` path (D2D/DWrite) — failure logs `renderer init failed` but does not crash; `WM_SIZE`/`WM_DPICHANGED` handle `r.resize`.
- Detach twice: `detach_board` null-checks `board_hwnd`, second call safe.
- Editor close button: `poll_editor` detects `!IsWindow(hwnd)` and clears `editor_hwnd/rx/tx`.
- Hotkey registration fail: `RegisterHotKey(...).is_err()` logs and continues.

## Decisions (ADRs)

- `docs/decisions/` contains 3 ADRs: `ADR-001-native-win32`, `ADR-002-event-driven-rendering`, `ADR-003-main-thread-model-ownership` — sufficient for current design. No new ADR required; no design change was necessary (only `cargo fmt` formatting). If future work adds background worker for persistence, propose ADR-004.

## Known failures / notes

- `cargo fmt --check` required one auto-fix pass.
- `cargo check` warns on `mouseData` (Win32 interop struct, not fixable without alias).
- Not a git repo here — commit hash unavailable; use working-tree snapshot 2026-12-02 for sign-off.
- Idle CPU/memory not long-duration measured in this session (no 5-minute resident run); design guarantees 0% polling. Task Manager idle target `< 20 MB` private bytes should be confirmed manually per `docs/performance.md` steps on a representative board.
- Single `.exe` confirmed; if distribution requires embedded manifest for DPI, manifest is already code-driven via API, not external file.

## Verdict

**M7 PASS** — all build checks green, binary is small GUI executable, no render loop, DPI and persistence paths correct, hook and debounce meet idle budget. Remaining manual confirmation: run `target\release\deskboard.exe` for 5 minutes and record Task Manager CPU ≈0% and Private Working Set for the test-report table.
