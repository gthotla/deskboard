# ADR-001: Use Native Win32 and Direct2D

## Status

Accepted

## Context

DeskBoard must live behind desktop icons, remain lightweight for an all-day process, and ship as one Windows executable. Web runtimes and browser surfaces add memory, startup, and integration costs.

## Decision

Use Rust with the `windows` crate, Win32 windows/messages, Direct2D, and DirectWrite. Use serde/serde_json for the local data file.

## Alternatives considered

### Electron, Tauri, or WebView2

Rejected because the product explicitly forbids web technology and the runtime overhead conflicts with the memory target.

### Custom software rasterizer

Rejected because Direct2D/DirectWrite provide native text layout and compositing with less implementation risk.

## Consequences

- Windows-only code is acceptable.
- Shell integration is more fragile and requires explicit build testing.
- The UI must be implemented with Win32 controls rather than HTML.

