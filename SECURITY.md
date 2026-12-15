# Security Policy

## Reporting a Vulnerability

If you discover a security vulnerability in DeskBoard, please **do not** open a public GitHub issue.

Instead, report it privately via GitHub Security Advisories (the **Security** tab -> **Report a vulnerability**) or contact the maintainers directly. Please include:
- A description of the issue and potential impact.
- Steps to reproduce or a minimal proof of concept.
- Your Windows version and build details.

## Scope

DeskBoard Core is a local-first desktop application with zero telemetry and no network calls. Security reports are especially relevant for:
- Local persistence (`%APPDATA%\DeskBoard\board.json`) parsing/handling.
- Drag-and-drop / clipboard image handling.
- Win32 windowing and low-level hook safety.
