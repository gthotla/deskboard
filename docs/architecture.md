# DeskBoard Architecture

## Overview

DeskBoard is an event-driven native Windows process:

```text
Windows shell / desktop
        │
        ├── attached board HWND
        │       ├── WM_PAINT → Direct2D renderer
        │       ├── WM_DISPLAYCHANGE / WM_DPICHANGED
        │       └── app messages from main event loop
        │
        ├── low-level mouse hook thread
        │       └── compact MouseEvent channel
        │
        └── tray/hotkey/editor windows
                └── commands → main thread
```

## Thread ownership

### Main/UI thread

Owns:

- The board HWND.
- The Win32 message loop.
- The mutable `BoardState`.
- Direct2D/DirectWrite resources.
- Hit testing and interaction state.
- Tray window and editor windows.
- Save debounce timer.

Only this thread may mutate board state or call rendering APIs.

### Mouse-hook thread

Owns:

- `WH_MOUSE_LL` hook registration.
- A message-only window or thread message loop.
- The hook callback.

It sends `MouseEvent` values to the main thread. It must not access the model, renderer, HWND state, filesystem, or allocation-heavy APIs.

### Optional worker threads

Do not add worker threads unless a measured need exists. Persistence can run on the main thread initially because writes are debounced and infrequent. If later moved to a worker, the worker must receive an immutable serialized snapshot and return only a result event.

## Event flow

```text
Win32 input / tray / hotkey / timer
              │
              ▼
       Main event loop
              │
      ┌───────┴────────┐
      ▼                ▼
  mutate model      invalidate board HWND
      │                │
      └───────┬────────┘
              ▼
       debounced save
```

The renderer never decides business behavior. It draws the current model. Input translates screen events into model commands.

## Main state

```text
AppState
├── board: Board
├── board_window: BoardWindow
├── desktop_attachment: DesktopAttachment
├── renderer: Renderer
├── interaction: InteractionState
├── save_state: SaveState
├── editor: optional EditorSession
├── tray: TrayState
└── date_timer: DateTimer
```

## Redraw policy

Call `InvalidateRect(board_hwnd, None, FALSE)` only for:

- Model mutation.
- Completed drag movement or an active drag frame.
- Date change.
- Window size/DPI/display change.
- Renderer/device recreation.
- Explorer reattachment.
- Explicit reload.

There is no `WM_TIMER` render loop. An active drag may invalidate in response to received mouse events, but it must not use a polling timer.

## Lifecycle

1. Install panic cleanup guard.
2. Initialize DPI awareness before creating windows.
3. Load or create the board model.
4. Initialize desktop attachment and renderer.
5. Start mouse hook and register hotkey/tray.
6. Enter the main message loop.
7. On shutdown, stop input, close editor, remove tray/hotkey, destroy board HWND, detach from shell, release graphics resources, and exit.

## Error policy

- Recoverable model errors: log/debug-report and use defaults.
- Recoverable renderer errors: recreate device/context and invalidate.
- Shell attachment errors: retry through a bounded delayed message; if still unavailable, remain running with a safe hidden/normal top-level board or exit without altering wallpaper.
- Fatal initialization errors: detach anything already attached, show a standard error, and exit.

