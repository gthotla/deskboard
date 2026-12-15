# Data Model

## JSON contract

```json
{
  "version": 1,
  "title": "Studio DeskBoard",
  "tasks": [
    {
      "id": "t1",
      "text": "Review PR #412",
      "due": "4:30 PM",
      "done": false
    }
  ],
  "notes": [
    {
      "id": "n1",
      "title": "Call Maya at 3 PM",
      "body": "Walk through the Q4 roadmap.",
      "color": "butter",
      "x": 520,
      "y": 140,
      "w": 260,
      "h": 150,
      "rotation": -1.0,
      "pinned": true,
      "z": 1
    }
  ]
}
```

## Rust shape

```text
Board {
    version: u32,
    title: String,
    tasks: Vec<Task>,
    notes: Vec<Note>,
}

Task {
    id: String,
    text: String,
    due: Option<String>,
    done: bool,
}

Note {
    id: String,
    title: String,
    body: String,
    color: NoteColor,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rotation: f32,
    pinned: bool,
    z: i32,
}
```

Use `serde(default)` for fields that can safely default. `due` is optional in Rust even though older files may contain a string. Unknown JSON fields must be ignored.

## Defaults

- Missing version: `1`.
- Missing title: `DeskBoard`.
- Missing arrays: empty arrays.
- Missing task `done`: `false`.
- Missing note color: `butter`.
- Missing note position: place in a safe default grid position.
- Missing note size: `260 x 150`.
- Missing rotation: `0`.
- Missing pinned: `false`.
- Missing z: list order.

Malformed individual items may be skipped with a diagnostic; malformed whole documents fall back to the default board while preserving the original file.

## IDs

IDs are opaque strings and must remain stable across saves. New IDs must be unique within the relevant collection. Do not use array indexes as IDs.

## Geometry invariants

- `w >= 160`, `h >= 100`.
- `rotation` is degrees and should normally remain between `-8` and `8`.
- Positions are clamped at render/interaction time.
- Z values are normalized only when necessary; do not rewrite every note after every click.

