# Desktop Integration

## Goal

Place the DeskBoard window in the wallpaper layer, behind desktop icons and normal windows, without replacing or modifying the user's wallpaper.

## Required initialization

Call Per-Monitor V2 DPI awareness before creating any HWND:

```text
SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
```

Use physical screen coordinates for shell APIs and convert only at rendering/layout boundaries.

## Attachment strategy

1. Find `Progman`.
2. Send message `0x052C` to request the shell's desktop WorkerW arrangement.
3. Enumerate top-level windows.
4. Locate the `WorkerW` that contains `SHELLDLL_DefView` (the desktop icon host).
5. In the classic layout, select the following top-level `WorkerW` as the wallpaper host; never parent the board to the icon-host `WorkerW`.
6. Detect the Windows 11 24H2 layout where the usable attachment is under `Progman`.
7. Create a borderless board HWND and apply `WS_CHILD` when attaching it.
8. Set its parent to the selected shell host.
9. Set its position to the primary monitor work area.

The exact shell discovery code belongs only in `desktop.rs`. Add comments describing observed Windows builds and why each fallback exists.

## Window requirements

- Borderless.
- No activation on creation or redraw.
- No taskbar button.
- No Alt-Tab presence.
- Child of the selected shell host.
- Avoid transparent styles that prevent reliable painting unless measured necessary.
- Do not use `WS_EX_TOPMOST`.

## Shell restart

Register the `TaskbarCreated` message. When received:

1. Mark the current attachment invalid.
2. Stop accepting board input temporarily.
3. Re-run shell discovery.
4. Reparent/reposition the existing board HWND or recreate it.
5. Reinitialize renderer if the window was recreated.
6. Invalidate and resume input.

## Display and DPI changes

Handle:

- `WM_DISPLAYCHANGE`
- `WM_DPICHANGED`
- `WM_SETTINGCHANGE` where work-area updates are relevant.

Re-query the primary monitor work area instead of trusting only message dimensions. Preserve model coordinates in logical board units and clamp to the new board bounds.

## Desktop visibility

Input is accepted only when the cursor is over the board and the desktop is showing. Use both:

- Foreground-window classification for shell/desktop windows.
- `WindowFromPoint` sanity checking.

The check is advisory, not a security boundary. If uncertain, discard the event.

## Detach

Detach is idempotent:

1. Stop hook and input.
2. Remove tray/hotkey.
3. Destroy editor windows.
4. Hide/destroy board HWND.
5. Restore/release parent relationship if needed.
6. Release D2D resources.

Never destroy Progman, WorkerW, Shell_TrayWnd, or shell-owned child windows.

## Manual test matrix

Record the exact Windows build:

| Scenario | Expected result |
|---|---|
| Windows 10 22H2 | Board attaches and detaches |
| Windows 11 23H2 | Board attaches and detaches |
| Windows 11 24H2 | Correct fallback selected |
| Windows 11 26H2 / current build | Attachment and visibility are verified on the recorded build |
| Minimize all windows after launch | Board is visible behind desktop icons |
| Explorer restart | Board reappears |
| Display scaling 100/125/150% | Layout remains aligned |
| Resolution change | Board resizes and notes remain visible |

