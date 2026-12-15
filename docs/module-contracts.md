# Module Contracts

These are conceptual contracts. Exact Rust names may vary, but behavior and ownership must remain stable.

## `main.rs`

Owns the application lifecycle and main message loop.

Responsibilities:

- Initialize process-wide Windows settings.
- Construct `AppState`.
- Dispatch Win32 messages and internal `AppMessage` values.
- Apply commands to the model.
- Request redraw and persistence.
- Perform orderly shutdown.

Must not contain Progman discovery details, Direct2D drawing details, or low-level hook logic.

## `desktop.rs`

Public responsibilities:

```text
attach_primary(hwnd) -> Result<DesktopAttachment>
refresh_attachment(&mut attachment, hwnd) -> Result<bool>
detach(&mut attachment)
is_desktop_visible(point) -> bool
```

Rules:

- Keep all undocumented shell behavior and magic constants here.
- Never assume a single WorkerW structure.
- Do not destroy shell-owned windows.
- `detach` must be idempotent.

## `model.rs`

Contains serializable domain types and pure mutation helpers.

```text
Board
Task
Note
NoteColor
BoardCommand
```

Model functions must not call Win32, Direct2D, filesystem, or channels.

## `persistence.rs`

```text
load(path) -> LoadResult<Board>
save_atomic(path, &Board) -> Result<()>
```

It owns JSON conversion and filesystem behavior. It does not own debounce timers; the main thread does.

## `render.rs`

```text
Renderer::new(hwnd, dpi) -> Result<Renderer>
Renderer::resize(size, dpi)
Renderer::draw(&Board, &RenderContext)
Renderer::recreate_if_needed()
```

Rendering is read-only with respect to the model. It must not mutate tasks, notes, z-order, or persistence state.

## `input.rs`

```text
start_hook(sender) -> Result<HookHandle>
```

The hook sends `MouseEvent` values only. Main-thread hit testing and interaction state live outside the hook thread.

## `editor.rs`

Creates standard Win32 popup editor windows. It returns semantic results:

```text
EditorResult::Save(EditPatch)
EditorResult::Cancel
EditorResult::Closed
```

The editor does not write JSON directly and does not redraw the board directly.

## `tray.rs`

Owns shell notification icon registration and menu creation. Menu selections become `AppMessage` values; mutation remains on the main thread.

## `commands.rs`

Centralizes semantic application actions:

```text
AddNote
AddTask
ToggleTask(id)
MoveNote { id, x, y }
ResizeNote { id, w, h }
EditItem(...)
ChangeNoteColor(...)
TogglePinned(...)
DeleteNote(...)
Reload
DetachAndQuit
```

## Internal message contract

```text
AppMessage
├── Mouse(MouseEvent)
├── Tray(TrayCommand)
├── Hotkey(HotkeyCommand)
├── Editor(EditorResult)
├── SaveDue
├── DateChanged
├── ShellChanged
├── DisplayChanged
└── Quit
```

All messages are processed on the main thread.

