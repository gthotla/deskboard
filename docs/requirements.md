# DeskBoard Requirements

## Product goal

Provide a quiet, always-available task and sticky-note board that visually occupies the desktop wallpaper layer without covering application windows or requiring a browser runtime.

## In scope for v1

- Primary-monitor board.
- Header with title, current date, incomplete-task count, and pin count.
- Task list with checkbox, text, due label, completed styling, and completed/total counter.
- Dot-grid pinboard.
- Sticky notes with title, body, color, position, size, rotation, pin state, and z-order.
- Click-to-toggle tasks.
- Drag notes.
- Resize notes from the lower-right corner.
- Double-click task/note editor popup.
- Global `Ctrl+Alt+N` add-note shortcut.
- Right-click note menu.
- Tray icon and required commands.
- JSON load/save with atomic debounced persistence.
- Explorer restart recovery.
- DPI and primary-monitor work-area changes.
- Clean detach and quit.

## Explicitly out of scope for v1

- Multiple monitors.
- Rich text editing.
- Embedded browser content.
- Network synchronization.
- Collaboration.
- Attachments or image cards.
- Full keyboard navigation.
- User-configurable themes beyond note colors and optional background.
- Installer or auto-update service.
- Start-with-Windows UI (the registry option may be implemented behind a setting later).

## Performance requirements

- No periodic render loop.
- Idle CPU should measure approximately 0%.
- Target idle private memory below 20 MB where practical; record actual measurements.
- Hook callback must return quickly and never allocate.
- No file writes on every mouse-move; drag persistence occurs after movement settles or on release.
- Date refresh requires one timer event around the next local midnight, not a per-second timer.

## Safety requirements

- Normal quit restores the ordinary wallpaper layer.
- Panic handling must attempt detach before process exit.
- Explorer restart must not leave a black or stuck desktop.
- Failed JSON load must fall back to a valid default board without deleting the user's file.
- Failed save must leave the previous valid file intact.
- Rendering/device failure must be recoverable or detach safely.

## Acceptance criteria

1. Board appears behind desktop icons after launch.
2. Board is hidden behind any normal foreground window.
3. Tasks toggle and persist.
4. Notes can be edited, dragged, resized, recolored, pinned/unpinned, and deleted.
5. Data survives process restart.
6. Explorer can be restarted without permanently removing the board.
7. DPI/resolution changes do not misplace or crash the board.
8. Tray “Detach and quit” restores normal wallpaper.
9. Idle behavior meets the CPU target and has a documented memory measurement.

