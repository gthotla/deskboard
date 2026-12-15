# Rendering Specification

## Visual direction

The native board follows the supplied Studio DeskBoard mockup: calm sage desktop surface, translucent whiteboard shell, dark green typography, warm note colors, subtle borders, and restrained shadows.

No web fonts, CSS, blur shader, or HTML layout are used. Use Segoe UI. Approximate translucency with solid alpha-composited colors only if Direct2D composition is unavailable.

## Coordinate system

- Origin: top-left of the board client area.
- Model note positions and sizes are logical pixels.
- Convert using `dpi / 96.0`.
- All hit testing uses the same transformed layout rectangles used for drawing.
- Clamp notes to the pinboard content rectangle, not the full window.

## Layout

Base dimensions at 96 DPI:

```text
Outer margin:       16 px
Board corner radius: 12 px
Header height:       72 px
Content gap:         16 px
Task column width:   30% of board width, minimum 280 px
Content padding:     24 px
Grid spacing:        20 px
Task row height:     56 px
Task row gap:        12 px
Note minimum size:   160 x 100 px
Note resize handle:  18 px
```

Scale all dimensions with DPI. Use integer device pixels only at draw time.

## Colors

```text
Background:      #F8FAF5
Text:            #191C1A
Muted text:      #404943
Primary green:   #054F33
Outline:         #BFC9C1
Butter:          #FEF3C7 / text #451A03
Mint:            #D1FAE5 / text #064E3B
Blush:           #FFE4E6 / text #4C0519
Sky:             #E0F2FE / text #0C4A6E
```

## Drawing order

1. Background color/image.
2. Board shell and shadow.
3. Header.
4. Task column surface and divider.
5. Dot grid.
6. Notes sorted by ascending `z`.
7. Interaction affordances while active.

## Header

Display:

- Small dashboard mark.
- Board title.
- Local long date, e.g. `Monday, Dec 1`.
- `N tasks left · N pins`.

The date is computed when drawing from current local time. A timer schedules the next local date boundary.

## Tasks

Each task row includes:

- Checkbox at left.
- Main text.
- Due label beneath.

Completed tasks use muted text and a strike-through. The counter shows completed/total, e.g. `2/6`. The header count shows incomplete tasks.

## Notes

Draw each note in its model rotation around its center:

- Rounded rectangle.
- Soft offset shadow.
- Title in semibold.
- Body with word wrapping.
- Pin glyph or simple vector pin mark.
- Optional footer only if future model fields support it; do not invent persisted fields.

Pinned affects the visual pin indicator and context menu state. It does not prevent movement.

## Text rules

- Default font family: Segoe UI.
- Titles: semibold, 15 px at 96 DPI.
- Body: regular, 14 px.
- Labels: 11–12 px.
- Clip text to note/task bounds.
- Use DirectWrite layout for wrapping and ellipsis.

## Resource rules

Cache factory, device context, text formats, and reusable brushes. Recreate device-dependent resources after device loss. Do not allocate a bitmap or brush per mouse event.

