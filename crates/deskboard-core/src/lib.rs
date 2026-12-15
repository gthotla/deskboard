//! DeskBoard Core - MIT open-source native Windows desktop whiteboard engine.
//!
//! Keyless library + binary. Default features carry no licensing code and no
//! Pro widget APIs. Pro extensions live in `apps/deskboard-pro` behind the
//! `pro-ui` Cargo feature.

//! Mirrors the crate-level lint policy of the Core binary (`src/main.rs`):
//! Win32-heavy modules keep forward-compatible imports across feature flags.
#![allow(unused)]

pub mod commands;
pub mod desktop;
pub mod dragdrop;
pub mod editor;
pub mod input;
pub mod leetcode;
pub mod model;
pub mod persistence;
pub mod popup;
pub mod render;
pub mod startup;
pub mod tray;

#[cfg(debug_assertions)]
fn debug_trace_path() -> std::path::PathBuf {
    std::env::temp_dir().join("deskboard-debug-trace.log")
}

#[cfg(debug_assertions)]
pub(crate) fn debug_trace(message: &str) {
    use std::io::Write;
    let result = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(debug_trace_path())
        .and_then(|mut file| writeln!(file, "{message}"));
    if let Err(error) = result {
        eprintln!("[DEBUG-BOARD-TRACE] log write failed: {error}");
    }
}

#[cfg(not(debug_assertions))]
pub(crate) fn debug_trace(_: &str) {}
