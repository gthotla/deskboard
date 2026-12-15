# ADR 0004: Free Core / Commercial Pro Edition Split + Installer and Multi-Monitor Exception

**Date**: 2026-12-08 | **Status**: Accepted | **Supersedes**: `docs/README.md` "One executable; no installer" and "Primary monitor only for v1"

## Context

`docs/README.md` constrained DeskBoard to a single executable with no installer and primary-monitor-only support. Commercial launch requires a paid `$10` lifetime Pro edition, Start Menu integration, clean upgrade/uninstall over a wallpaper-attached process, and multi-monitor support that is already implemented in `src/desktop.rs`.

## Decision

1. Split the codebase into a Cargo workspace: `crates/deskboard-core` (MIT, keyless, default features carry no licensing code) and `apps/deskboard-pro` (commercial, enables `deskboard-core/pro-ui`, owns Lemon Squeezy activation, DPAPI lease, Credential Manager PATs, onboarding, Settings & Widget Gallery Hub, Pro widgets, updater, diagnostics).
2. Ship commercial releases via Inno Setup installer (`build/installer.iss`) plus a portable `.zip`, using single-instance mutex (`Local\DeskBoardRunningMutex`) and `WM_DESKBOARD_SHUTDOWN` for clean detach on upgrade/uninstall.
3. Retain and support the already-implemented multi-monitor target selector in Pro; Core attaches to the primary monitor.

## Consequences

- Core stays genuinely open-source: no license prompts, no Pro widget APIs under default features; Pro JSON keys survive Core load/save untouched.
- Installer/UAC/SmartScreen/multi-monitor behavior is validated on clean Windows 10/11 VMs (manual QA gate `T038`).
- Zero telemetry and DPAPI/Credential-Manager secret boundaries from the constitution are unchanged.
