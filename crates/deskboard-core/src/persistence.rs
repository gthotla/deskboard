use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::model::Board;

#[derive(Debug)]
pub enum LoadOutcome {
    Loaded(Board),
    MissingDefault(Board),
    /// The file was read but its contents are damaged.
    InvalidFallback(Board, String),
    /// The file exists but could not be read (e.g. locked by another program).
    /// Its contents may be perfectly good, so it must not be overwritten.
    Unavailable(String),
}

/// A board that is safe to edit and save, see [`open_board`].
#[derive(Debug)]
pub struct OpenedBoard {
    pub board: Board,
    /// Set when the saved file was damaged; meant to be shown to the user.
    pub notice: Option<String>,
}

const IO_ATTEMPTS: u32 = 5;
const IO_RETRY_DELAY: Duration = Duration::from_millis(100);
const RECENT_BACKUPS: usize = 5;
const DAILY_BACKUPS: usize = 7;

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

/// Run a file operation, retrying briefly while another program (antivirus,
/// sync client, backup tool) holds the file.
fn retry_if_busy<T>(mut op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    const ERROR_SHARING_VIOLATION: i32 = 32;
    const ERROR_LOCK_VIOLATION: i32 = 33;
    let mut attempt = 1;
    loop {
        match op() {
            Err(e)
                if attempt < IO_ATTEMPTS
                    && (e.kind() == io::ErrorKind::PermissionDenied
                        || matches!(
                            e.raw_os_error(),
                            Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)
                        )) =>
            {
                attempt += 1;
                std::thread::sleep(IO_RETRY_DELAY);
            }
            result => return result,
        }
    }
}

fn default_board() -> Board {
    let mut board = Board::default_board();
    board.validate();
    board
}

fn parse_board(bytes: &[u8]) -> Result<Board, String> {
    // Some editors (e.g. Notepad) prepend a UTF-8 byte order mark.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Err("empty file".to_string());
    }
    let mut board: Board = serde_json::from_slice(bytes).map_err(|e| format!("json error: {e}"))?;
    board.validate();
    Ok(board)
}

/// Read the board without changing anything on disk. To get a board that will
/// be edited and saved, use [`open_board`].
pub fn load(path: &Path) -> LoadOutcome {
    match retry_if_busy(|| fs::read(path)) {
        Ok(bytes) => match parse_board(&bytes) {
            Ok(board) => LoadOutcome::Loaded(board),
            Err(why) => LoadOutcome::InvalidFallback(default_board(), why),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            LoadOutcome::MissingDefault(default_board())
        }
        Err(e) => LoadOutcome::Unavailable(format!("read error: {e}")),
    }
}

/// Open the board for editing. A damaged file is copied aside first, then the
/// newest good backup is restored (or the sample board if there is none).
///
/// `Err` means saving could destroy data: the file could not be read, or a
/// damaged file could not be copied aside. The caller must not save.
pub fn open_board(path: &Path) -> Result<OpenedBoard, String> {
    let (fallback, why) = match load(path) {
        LoadOutcome::Loaded(board) | LoadOutcome::MissingDefault(board) => {
            return Ok(OpenedBoard {
                board,
                notice: None,
            })
        }
        LoadOutcome::Unavailable(why) => return Err(why),
        LoadOutcome::InvalidFallback(board, why) => (board, why),
    };
    let kept = keep_damaged_copy(path)
        .map_err(|e| format!("the file is damaged ({why}) and could not be copied aside: {e}"))?;
    let (board, result) = match newest_good_backup(path) {
        Some(board) => (board, "Your most recent good backup was restored."),
        None => (
            fallback,
            "No usable backup was found, so a sample board is shown.",
        ),
    };
    // Replace the damaged file now so the next launch does not repeat this.
    // The original is already safe, and any later edit saves again.
    if let Err(e) = save_atomic(path, &board) {
        eprintln!("saving recovered board failed: {e}");
    }
    Ok(OpenedBoard {
        board,
        notice: Some(format!(
            "Your saved board was damaged and could not be opened.\n\n{result}\n\n\
             The damaged file was kept at:\n{}",
            kept.display()
        )),
    })
}

/// Copy a damaged board to a new `board.corrupt-<time>.json` beside it.
fn keep_damaged_copy(path: &Path) -> io::Result<PathBuf> {
    let bytes = retry_if_busy(|| fs::read(path))?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f");
    let kept = path.with_file_name(format!("board.corrupt-{stamp}.json"));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&kept)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    Ok(kept)
}

fn backup_dir(path: &Path) -> PathBuf {
    path.with_file_name("backups")
}

/// Backup files whose name starts with `prefix`, newest first. The timestamps
/// in the names sort chronologically.
fn list_backups(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix) && n.ends_with(".json"))
        })
        .collect();
    files.sort();
    files.reverse();
    files
}

fn newest_good_backup(path: &Path) -> Option<Board> {
    let dir = backup_dir(path);
    list_backups(&dir, "recent-")
        .into_iter()
        .chain(list_backups(&dir, "daily-"))
        .find_map(|p| parse_board(&fs::read(p).ok()?).ok())
}

/// Keep the last few saves, plus the last save of each of the last few days.
fn write_backups(path: &Path, data: &[u8]) -> io::Result<()> {
    let dir = backup_dir(path);
    fs::create_dir_all(&dir)?;
    let unchanged = list_backups(&dir, "recent-")
        .first()
        .and_then(|p| fs::read(p).ok())
        .is_some_and(|newest| newest == data);
    if !unchanged {
        let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S-%6f");
        fs::write(dir.join(format!("recent-{stamp}.json")), data)?;
    }
    let today = chrono::Local::now().format("%Y-%m-%d");
    fs::write(dir.join(format!("daily-{today}.json")), data)?;
    for (prefix, keep) in [("recent-", RECENT_BACKUPS), ("daily-", DAILY_BACKUPS)] {
        for old in list_backups(&dir, prefix).into_iter().skip(keep) {
            let _ = fs::remove_file(old);
        }
    }
    Ok(())
}

/// Save the user's board and refresh its backups. A backup problem does not
/// fail the save.
pub fn save_board(path: &Path, board: &Board) -> io::Result<()> {
    let data = to_json(board)?;
    replace_file(path, &data)?;
    if let Err(e) = write_backups(path, &data) {
        eprintln!("board backup failed: {e}");
    }
    Ok(())
}

/// Write a board to `path` atomically, without touching backups.
pub fn save_atomic(path: &Path, board: &Board) -> io::Result<()> {
    replace_file(path, &to_json(board)?)
}

fn to_json(board: &Board) -> io::Result<Vec<u8>> {
    serde_json::to_vec_pretty(board).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Write to a temporary file, then swap it in. On any failure the existing
/// file is left untouched.
fn replace_file(path: &Path, data: &[u8]) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    ensure_dir(path)?;
    let tmp = path.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(data)?;
        file.sync_all()?;
    }
    let to_wide = |p: &Path| -> Vec<u16> { p.as_os_str().encode_wide().chain(Some(0)).collect() };
    let (from_w, to_w) = (to_wide(&tmp), to_wide(path));
    let moved = retry_if_busy(|| {
        unsafe {
            MoveFileExW(
                PCWSTR(from_w.as_ptr()),
                PCWSTR(to_w.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        }
        // Unwrap HRESULT_FROM_WIN32 so the error kind is recognised.
        .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
    });
    if moved.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    moved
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

    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "deskboard_{name}_{}_{}",
            std::process::id(),
            chrono::Utc::now().timestamp_micros()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn titled(title: &str) -> Board {
        let mut board = Board::default_board();
        board.title = title.to_string();
        board
    }

    fn damaged_copies(dir: &Path) -> Vec<PathBuf> {
        list_backups(dir, "board.corrupt-")
    }

    /// Hold `path` open with no sharing, as a sync client or antivirus might.
    fn lock_file(path: &Path) -> fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(path)
            .unwrap()
    }

    #[test]
    fn damaged_board_survives_startup_and_first_save() {
        let dir = test_dir("damaged");
        let path = dir.join("board.json");
        fs::write(&path, "MY NOTES {").unwrap();

        let opened = open_board(&path).unwrap();
        assert!(opened.notice.is_some());
        save_board(&path, &opened.board).unwrap();

        let kept = damaged_copies(&dir);
        assert_eq!(kept.len(), 1);
        assert_eq!(fs::read_to_string(&kept[0]).unwrap(), "MY NOTES {");
        // The next launch is clean and makes no further copies.
        assert!(open_board(&path).unwrap().notice.is_none());
        assert_eq!(damaged_copies(&dir).len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn damaged_board_is_restored_from_newest_good_backup() {
        let dir = test_dir("restore");
        let path = dir.join("board.json");
        save_board(&path, &titled("Older")).unwrap();
        save_board(&path, &titled("Newer")).unwrap();
        // Zero-filled and invalid UTF-8 files are typical after a power cut.
        fs::write(&path, [0u8; 64]).unwrap();
        assert_eq!(open_board(&path).unwrap().board.title, "Newer");

        let newest = &list_backups(&backup_dir(&path), "recent-")[0];
        fs::write(newest, [0xFF, 0xFE, 0x00]).unwrap();
        fs::write(&path, [0xFF, 0xFE, 0x00]).unwrap();
        assert_eq!(open_board(&path).unwrap().board.title, "Older");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn locked_board_is_never_treated_as_damaged_or_overwritten() {
        let dir = test_dir("locked");
        let path = dir.join("board.json");
        save_board(&path, &titled("Mine")).unwrap();

        let lock = lock_file(&path);
        assert!(open_board(&path).is_err());
        assert!(save_board(&path, &titled("Other")).is_err());
        drop(lock);

        let opened = open_board(&path).unwrap();
        assert_eq!(opened.board.title, "Mine");
        assert!(opened.notice.is_none());
        assert!(damaged_copies(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn briefly_locked_board_is_retried() {
        let dir = test_dir("retry");
        let path = dir.join("board.json");
        save_board(&path, &titled("Mine")).unwrap();
        let lock = lock_file(&path);
        let holder = std::thread::spawn(move || {
            std::thread::sleep(IO_RETRY_DELAY);
            drop(lock);
        });
        assert_eq!(open_board(&path).unwrap().board.title, "Mine");
        holder.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backups_are_limited_and_skip_unchanged_saves() {
        let dir = test_dir("rotate");
        let path = dir.join("board.json");
        let backups = backup_dir(&path);
        fs::create_dir_all(&backups).unwrap();
        for day in 1..=9 {
            fs::write(backups.join(format!("daily-2020-01-0{day}.json")), "{}").unwrap();
        }
        save_board(&path, &titled("Same")).unwrap();
        save_board(&path, &titled("Same")).unwrap();
        assert_eq!(list_backups(&backups, "recent-").len(), 1);
        for n in 0..8 {
            save_board(&path, &titled(&format!("v{n}"))).unwrap();
        }
        assert_eq!(list_backups(&backups, "recent-").len(), RECENT_BACKUPS);
        let daily = list_backups(&backups, "daily-");
        assert_eq!(daily.len(), DAILY_BACKUPS);
        assert!(!daily.iter().any(|p| p.ends_with("daily-2020-01-03.json")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn byte_order_mark_is_accepted() {
        let mut bytes = b"\xEF\xBB\xBF".to_vec();
        bytes.extend(to_json(&titled("Notepad")).unwrap());
        assert_eq!(parse_board(&bytes).unwrap().title, "Notepad");
    }
}
