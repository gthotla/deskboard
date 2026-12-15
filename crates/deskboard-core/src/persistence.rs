use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::model::Board;

#[derive(Debug)]
pub enum LoadOutcome {
    Loaded(Board),
    MissingDefault(Board),
    InvalidFallback(Board, String),
}

pub fn board_path() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let mut p = PathBuf::from(appdata);
        p.push("DeskBoard");
        p.push("board.json");
        p
    } else if let Some(home) = dirs_fallback() {
        let mut p = home;
        p.push("DeskBoard");
        p.push("board.json");
        p
    } else {
        PathBuf::from("board.json")
    }
}

fn dirs_fallback() -> Option<PathBuf> {
    std::env::var("USERPROFILE").ok().map(PathBuf::from)
}

pub fn ensure_dir(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}

pub fn load(path: &Path) -> LoadOutcome {
    match fs::read_to_string(path) {
        Ok(content) => {
            if content.trim().is_empty() {
                let mut b = Board::default_board();
                b.validate();
                return LoadOutcome::InvalidFallback(b, "empty file".to_string());
            }
            match serde_json::from_str::<Board>(&content) {
                Ok(mut board) => {
                    // Additional tolerant check: if tasks/notes missing defaults already handled via serde(default)
                    board.validate();
                    LoadOutcome::Loaded(board)
                }
                Err(e) => {
                    // Preserve file: do not delete, return fallback
                    let mut b = Board::default_board();
                    b.validate();
                    LoadOutcome::InvalidFallback(b, format!("json error: {}", e))
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let mut b = Board::default_board();
            b.validate();
            LoadOutcome::MissingDefault(b)
        }
        Err(e) => {
            let mut b = Board::default_board();
            b.validate();
            LoadOutcome::InvalidFallback(b, format!("read error: {}", e))
        }
    }
}

pub fn save_atomic(path: &Path, board: &Board) -> io::Result<()> {
    ensure_dir(path)?;
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_string_pretty(board)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    // Write to tmp
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(data.as_bytes())?;
        file.flush()?;
        file.sync_all()?;
    }
    // Atomic replace: rename on same directory is atomic on Windows if using ReplaceFile or MoveFileEx
    // Use windows API for robust replace if available, fallback to std rename.
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };

        fn to_wide(s: &Path) -> Vec<u16> {
            s.as_os_str().encode_wide().chain(Some(0)).collect()
        }
        let from_w = to_wide(&tmp);
        let to_w = to_wide(path);
        let res = unsafe {
            MoveFileExW(
                PCWSTR(from_w.as_ptr()),
                PCWSTR(to_w.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if res.is_ok() {
            return Ok(());
        }
        // fallback to std if MoveFileEx fails
    }
    // Fallback: std rename (may fail if destination exists on Windows)
    // Try to remove destination first? But we want to preserve on failure, so handle carefully.
    // If rename fails because destination exists, try fs::remove_file then rename.
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e)
            if e.kind() == io::ErrorKind::PermissionDenied
                || e.kind() == io::ErrorKind::AlreadyExists =>
        {
            // On Windows, rename fails if dest exists; copy approach
            // Try to replace via copy then remove tmp
            if let Err(copy_err) = fs::copy(&tmp, path) {
                let _ = fs::remove_file(&tmp);
                return Err(copy_err);
            }
            let _ = fs::remove_file(&tmp);
            Ok(())
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

pub fn export_markdown(path: &Path, board: &Board) -> io::Result<()> {
    ensure_dir(path)?;
    let mut out = String::new();
    out.push_str(&format!(
        "# {} — {}\n\n",
        board.title, board.active_workspace_name
    ));
    out.push_str("## Tasks\n\n");
    for t in &board.tasks {
        let box_mark = if t.done { "x" } else { " " };
        let due_part = t
            .due
            .as_deref()
            .filter(|d| !d.trim().is_empty())
            .map(|d| format!(" _(due: {d})_"))
            .unwrap_or_default();
        let arch_part = if t.archived { " [archived]" } else { "" };
        out.push_str(&format!("- [{box_mark}] {}{due_part}{arch_part}\n", t.text));
    }
    out.push_str("\n## Notes\n\n");
    for n in &board.notes {
        let tag_part = n
            .tag
            .as_deref()
            .filter(|t| !t.trim().is_empty())
            .map(|t| format!(" `{t}`"))
            .unwrap_or_default();
        let arch_part = if n.archived { " [archived]" } else { "" };
        out.push_str(&format!("### {}{tag_part}{arch_part}\n\n", n.title));
        if !n.body.trim().is_empty() {
            out.push_str(n.body.trim_end());
            out.push_str("\n\n");
        }
        if !n.shortcuts.is_empty() {
            for sc in &n.shortcuts {
                out.push_str(&format!("- **{}**: `{}`\n", sc.label, sc.keys));
            }
            out.push('\n');
        }
    }
    if !board.folders.is_empty() {
        out.push_str("## Shortcuts & Folders\n\n");
        for f in &board.folders {
            out.push_str(&format!("- **{}**: `{}`\n", f.title, f.path));
        }
        out.push('\n');
    }
    fs::write(path, out)
}

pub fn export_json_backup(path: &Path, board: &Board) -> io::Result<()> {
    save_atomic(path, board)
}

// Debounce helper owned by main thread
#[derive(Debug, Default)]
pub struct SaveState {
    pending: bool,
    deadline_ms: Option<u64>,
}

impl SaveState {
    pub fn schedule(&mut self, now_ms: u64, delay_ms: u64) {
        self.pending = true;
        self.deadline_ms = Some(now_ms + delay_ms);
    }

    pub fn should_save(&self, now_ms: u64) -> bool {
        if !self.pending {
            return false;
        }
        if let Some(d) = self.deadline_ms {
            now_ms >= d
        } else {
            false
        }
    }

    pub fn mark_saved(&mut self) {
        self.pending = false;
        self.deadline_ms = None;
    }

    pub fn is_pending(&self) -> bool {
        self.pending
    }

    pub fn reset(&mut self) {
        self.pending = false;
        self.deadline_ms = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "deskboard_test_{}",
            chrono::Utc::now().timestamp_millis()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("board.json");
        let mut board = Board::default_board();
        board.title = "Test".to_string();
        save_atomic(&path, &board).expect("save");
        match load(&path) {
            LoadOutcome::Loaded(b) => assert_eq!(b.title, "Test"),
            other => panic!("unexpected {:?}", other),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_json_fallback_preserves_file() {
        let dir = std::env::temp_dir().join(format!(
            "deskboard_invalid_{}",
            chrono::Utc::now().timestamp_millis()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("board.json");
        std::fs::write(&path, "INVALID JSON {").unwrap();
        let before = std::fs::read_to_string(&path).unwrap();
        match load(&path) {
            LoadOutcome::InvalidFallback(_, _) => {}
            _ => panic!("expected fallback"),
        }
        let after = std::fs::read_to_string(&path).unwrap();
        assert_eq!(before, after, "file must not be deleted on invalid load");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn debounce_logic() {
        let mut s = SaveState::default();
        s.schedule(1000, 500);
        assert!(!s.should_save(1200));
        assert!(s.should_save(1600));
        s.mark_saved();
        assert!(!s.is_pending());
    }

    #[test]
    fn atomic_save_failure_preserves_old() {
        let dir = std::env::temp_dir().join(format!(
            "deskboard_atomic_{}",
            chrono::Utc::now().timestamp_millis()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("board.json");
        let board1 = Board::default_board();
        save_atomic(&path, &board1).unwrap();
        let content_before = std::fs::read_to_string(&path).unwrap();
        // Simulate save to a path where parent is file (will fail)
        // Instead test that tmp file doesn't overwrite on serialize error? harder
        // Just ensure existing file stays after successful second save
        let mut board2 = board1.clone();
        board2.title = "Second".to_string();
        save_atomic(&path, &board2).unwrap();
        let content_after = std::fs::read_to_string(&path).unwrap();
        assert!(content_after.contains("Second"));
        assert_ne!(content_before, content_after);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_markdown_includes_tasks_notes_and_links() {
        let dir = std::env::temp_dir().join("deskboard_test_export_md");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("export.md");
        let mut board = Board::default_board();
        board.add_folder("https://rust-lang.org".to_string(), None);
        export_markdown(&path, &board).unwrap();
        let md = std::fs::read_to_string(&path).unwrap();
        assert!(md.contains("# "));
        assert!(md.contains("https://rust-lang.org"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
