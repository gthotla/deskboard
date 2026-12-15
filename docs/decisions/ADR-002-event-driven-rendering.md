# ADR-002: Event-Driven Rendering Without a Render Loop

## Status

Accepted

## Context

The app remains visible all day and must use approximately 0% CPU while idle.

## Decision

Render only in response to invalidation caused by model changes, interaction events, window/display/DPI changes, shell reattachment, device recreation, or the date-boundary event.

## Alternatives considered

### Continuous render loop

Rejected because it wastes CPU and provides no visual benefit for a static board.

### Periodic polling

Rejected because desktop visibility and mouse state can be handled through event messages and the low-level hook.

## Consequences

- Animations are out of scope.
- Dragging redraws only as hook events arrive.
- Date handling needs one scheduled boundary event.

