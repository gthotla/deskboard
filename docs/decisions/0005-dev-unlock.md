# ADR 0005: Debug-Only Dev Unlock for Local Testing

**Date**: 2026-12-09 | **Status**: Accepted | **Approved by**: product owner (explicit request)

## Context

DeskBoard Pro activation is server-validated against Lemon Squeezy. Before the store/checkout is wired, the owner needs to exercise Pro end-to-end (onboarding, Settings Hub, widgets, deactivation flow) with no issuable keys.

## Decision

Add `license::dev_unlock_active()` + `license::dev_lease()`, honored **only** when all of the following hold:

1. `#[cfg(debug_assertions)]` — release builds return `false` unconditionally; the bypass branch is compiled out of shipped binaries entirely.
2. Runtime env `DESKBOARD_DEV_UNLOCK=1` — no rebuild needed for debug testing, and nothing persists: the lease is **in-memory only** (never sealed to `license.dat`).
3. While active: the Activation Window is skipped, the background `/validate` worker is not spawned (nothing real to check), Settings shows `DEV-UNLOCK (debug testing only)`, and Deactivate is a no-op with guidance.

## Consequences

- Debug builds with the env var behave like activated Pro with zero server contact (zero telemetry posture unchanged).
- Release/CI builds (`--release`, installer, portable ZIP) contain no bypass: `cargo build --release` output can be audited for the absence of the `DESKBOARD_DEV_UNLOCK` string.
- No change to Core, DPAPI/Credential-Manager boundaries, or the hook/rendering guarantees.
- Revisit (remove or keep) once live Lemon Squeezy trial keys exist.
