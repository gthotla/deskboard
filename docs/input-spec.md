# Input Specification

## Hook behavior

Use `WH_MOUSE_LL` on a dedicated thread with a message loop. The callback:

1. Reads the event type and screen coordinates.
2. Copies a fixed-size `MouseEvent`.
3. Sends it through a pre-created channel.
4. Returns immediately.

The callback must not allocate, lock application state, call `WindowFromPoint`, draw, save, or log synchronously.

## Mouse event

Minimum fields:

```text
kind: Move | LeftDown | LeftUp | RightDown | RightUp | DoubleClick
screen_x: i32
screen_y: i32
timestamp: u32
```

Coordinates are screen pixels from the hook and are converted by the main thread.

## Filtering

The main thread discards events when:

- The point is outside the primary board bounds.
- The desktop is not visible.
- A normal foreground window covers the point.
- The board is detached or reattaching.

## Hit-test priority

At a point, test in this order:

1. Active resize handle.
2. Topmost note body, descending z-order.
3. Task checkbox.
4. Task row.
5. Empty pinboard.

Rotated notes must be inverse-transformed into local note coordinates before testing.

## Interaction states

```text
Idle
├── LeftDown on checkbox → ToggleTask
├── LeftDown on note → PressedNote
├── LeftDown on resize handle → ResizingNote
├── DoubleClick note/task → OpenEditor
└── RightDown note → OpenContextMenu

PressedNote
├── movement beyond threshold → DraggingNote
├── release before threshold → Select/Open behavior
└── release after threshold → CommitMove

DraggingNote
└── move → update preview; release → clamp, save, redraw

ResizingNote
└── move → update preview with minimum size; release → save, redraw
```

Use a movement threshold of 4 logical pixels to distinguish click from drag.

## Drag rules

- On pickup, bump the note to the highest z-order.
- Preserve pointer offset from note origin.
- Clamp note bounds to the pinboard content rectangle.
- Preview movement in memory.
- Save after release, not every move.
- Redraw for each received move while dragging.

## Right-click menu

The menu is a normal Win32 popup and includes:

- Change color: Butter, Mint, Blush, Sky.
- Pin/unpin.
- Delete.

Menu commands return to the main thread and mutate the model there.

## Desktop click limitation

The hook observes global mouse input, but it must not make the entire desktop interactive when another application is visible. Conservative rejection is preferred over accidental board actions.

