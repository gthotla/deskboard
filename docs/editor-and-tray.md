# Editor, Hotkey, and Tray

## Editor popup

The editor is a normal top-level Win32 window, never a child of the wallpaper board.

### Note editor fields

- Title: single-line edit.
- Body: multiline edit.
- Color: four-color selector.
- Save and Cancel buttons.

### Task editor fields

- Text: single-line edit.
- Due: single-line edit.
- Save and Cancel buttons.

The popup owns temporary control values. Save returns an `EditPatch` to the main thread. The popup never edits the shared model or writes JSON.

## Double-click

- Double-click a note: open note editor.
- Double-click a task row: open task editor.
- Double-click empty board: no action.

Only one editor session needs to be supported in v1. Opening another editor should focus the existing one or close it after confirmation.

## Global hotkey

Register `Ctrl+Alt+N` with `RegisterHotKey`. On receipt, create a new note with a generated ID and open its editor. If registration fails, show a diagnostic and leave the app running.

## Tray icon

Required menu:

1. Add note
2. Add task
3. Reload
4. Open data folder
5. Detach and quit

The tray icon must be removed before process exit. Commands become `AppMessage` values and execute on the main thread.

## Add defaults

New note:

```text
title: "New note"
body: ""
color: butter
w: 260
h: 150
rotation: 0
pinned: false
```

New task:

```text
text: "New task"
due: none
done: false
```

Place new notes in a visible free/default position and new tasks at the end of the task list.

