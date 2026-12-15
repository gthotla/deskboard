# ADR-003: Main Thread Owns Model and Rendering

## Status

Accepted

## Context

Mouse hooks, editor windows, tray callbacks, and rendering interact with shared board state. Unrestricted cross-thread mutation would create races and make shutdown unsafe.

## Decision

The main/UI thread exclusively owns the mutable model, Direct2D resources, interaction state, and application commands. Other threads send immutable messages.

## Alternatives considered

### Shared `Arc<Mutex<Board>>`

Rejected for the initial design because it permits rendering, hook, and persistence code to contend on shared state and encourages work in callbacks.

### Worker-owned event loop

Rejected because Win32 window and Direct2D affinity already favors one UI thread.

## Consequences

- Hook callbacks stay fast.
- Semantic commands are easy to test.
- Long filesystem operations may need a worker later if measurements show UI stalls.

