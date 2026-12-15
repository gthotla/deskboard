use crate::leetcode::LeetCodeSnapshot;
use serde::{Deserialize, Serialize};

fn default_version() -> u32 {
    1
}
fn default_title() -> String {
    "DeskBoard".to_string()
}
fn default_tasks() -> Vec<Task> {
    Vec::new()
}
fn default_notes() -> Vec<Note> {
    Vec::new()
}
fn default_photos() -> Vec<BoardPhoto> {
    Vec::new()
}
fn default_done() -> bool {
    false
}
fn default_note_color() -> NoteColor {
    NoteColor::Butter
}
fn default_w() -> f32 {
    260.0
}
fn default_h() -> f32 {
    150.0
}
fn default_rotation() -> f32 {
    0.0
}
fn default_pinned() -> bool {
    false
}
fn default_z() -> i32 {
    0
}
fn default_archived() -> bool {
    false
}
fn default_minimized() -> bool {
    false
}
fn default_x() -> f32 {
    20.0
}
fn default_y() -> f32 {
    20.0
}

// --- NoteColor ---
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeEdge {
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoteColor {
    Butter,
    Mint,
    Blush,
    Sky,
}

impl Default for NoteColor {
    fn default() -> Self {
        NoteColor::Butter
    }
}

impl NoteColor {
    pub fn all() -> &'static [NoteColor] {
        &[
            NoteColor::Butter,
            NoteColor::Mint,
            NoteColor::Blush,
            NoteColor::Sky,
        ]
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            NoteColor::Butter => "butter",
            NoteColor::Mint => "mint",
            NoteColor::Blush => "blush",
            NoteColor::Sky => "sky",
        }
    }

    /// Background and text colors per rendering-spec
    pub fn colors(&self) -> (u32, u32) {
        match self {
            // background / text
            NoteColor::Butter => (0xFEF3C7, 0x451A03),
            NoteColor::Mint => (0xD1FAE5, 0x064E3B),
            NoteColor::Blush => (0xFFE4E6, 0x4C0519),
            NoteColor::Sky => (0xE0F2FE, 0x0C4A6E),
        }
    }
}

fn default_true() -> bool {
    true
}
fn default_opacity() -> f32 {
    0.96
}
fn default_pomodoro_work() -> u32 {
    25
}
fn default_pomodoro_break() -> u32 {
    5
}
fn default_workspace_id() -> String {
    "ws_main".to_string()
}
fn default_workspace_name() -> String {
    "Main".to_string()
}

pub fn safe_clamp(val: f32, lo: f32, hi: f32) -> f32 {
    let clean_lo = if lo.is_finite() { lo } else { 0.0 };
    let clean_hi = if hi.is_finite() { hi.max(clean_lo) } else { clean_lo };
    if !val.is_finite() {
        return clean_lo;
    }
    val.clamp(clean_lo, clean_hi)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BoardTheme {
    #[default]
    Sage,
    Dark,
    Warm,
}

impl BoardTheme {
    pub fn all() -> &'static [BoardTheme] {
        &[BoardTheme::Sage, BoardTheme::Dark, BoardTheme::Warm]
    }
    pub fn label(&self) -> &'static str {
        match self {
            BoardTheme::Sage => "Sage Light",
            BoardTheme::Dark => "Studio Dark",
            BoardTheme::Warm => "Warm Paper",
        }
    }
    pub fn next(&self) -> Self {
        match self {
            BoardTheme::Sage => BoardTheme::Dark,
            BoardTheme::Dark => BoardTheme::Warm,
            BoardTheme::Warm => BoardTheme::Sage,
        }
    }
    pub fn palette(&self) -> ThemePalette {
        match self {
            BoardTheme::Sage => ThemePalette {
                bg: 0xF8FAF5,
                board_bg: 0xFFFFFF,
                text: 0x191C1A,
                muted: 0x404943,
                primary: 0x054F33,
                outline: 0xBFC9C1,
                task_col_bg: 0xF0F4F0,
                task_row_bg: 0xFFFFFF,
                dot_grid: 0xBFC9C1,
                card_surface: 0xFFFFFF,
                pill_bg: 0xFFFFFF,
            },
            BoardTheme::Dark => ThemePalette {
                bg: 0x0E1210,
                board_bg: 0x161B18,
                text: 0xECF2EE,
                muted: 0x9BA8A0,
                primary: 0x10B981,
                outline: 0x2F3933,
                task_col_bg: 0x1C221F,
                task_row_bg: 0x232A26,
                dot_grid: 0x3A463F,
                card_surface: 0x202723,
                pill_bg: 0x222925,
            },
            BoardTheme::Warm => ThemePalette {
                bg: 0xF7F1E8,
                board_bg: 0xFFFBF5,
                text: 0x2A221B,
                muted: 0x6B5D50,
                primary: 0x9A4B1E,
                outline: 0xD9CCBC,
                task_col_bg: 0xF3EADE,
                task_row_bg: 0xFFFDF9,
                dot_grid: 0xD2C3B0,
                card_surface: 0xFFFDF9,
                pill_bg: 0xFFFDF9,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg: u32,
    pub board_bg: u32,
    pub text: u32,
    pub muted: u32,
    pub primary: u32,
    pub outline: u32,
    pub task_col_bg: u32,
    pub task_row_bg: u32,
    pub dot_grid: u32,
    pub card_surface: u32,
    pub pill_bg: u32,
}

// --- Task ---
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    #[default]
    NotStarted,
    Started,
    Completed,
}

impl TaskStatus {
    pub fn label(&self) -> &'static str {
        match self {
            TaskStatus::NotStarted => "Not Started",
            TaskStatus::Started => "Started",
            TaskStatus::Completed => "Completed",
        }
    }
    pub fn short_label(&self) -> &'static str {
        match self {
            TaskStatus::NotStarted => "Not started",
            TaskStatus::Started => "Started",
            TaskStatus::Completed => "Completed",
        }
    }
    pub fn next(&self) -> Self {
        match self {
            TaskStatus::NotStarted => TaskStatus::Started,
            TaskStatus::Started => TaskStatus::Completed,
            TaskStatus::Completed => TaskStatus::NotStarted,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub due: Option<String>,
    #[serde(default)]
    pub due_ts: Option<i64>,
    #[serde(default)]
    pub status: Option<TaskStatus>,
    #[serde(default = "default_done")]
    pub done: bool,
    #[serde(default = "default_pinned")]
    pub pinned: bool,
    #[serde(default = "default_archived")]
    pub archived: bool,
    #[serde(default)]
    pub completed_at: Option<String>,
}

impl Task {
    pub fn new(id: String, text: String) -> Self {
        Self {
            id,
            text,
            due: None,
            due_ts: None,
            status: Some(TaskStatus::NotStarted),
            done: false,
            pinned: false,
            archived: false,
            completed_at: None,
        }
    }
    pub fn effective_status(&self) -> TaskStatus {
        if self.done {
            TaskStatus::Completed
        } else {
            self.status.unwrap_or(TaskStatus::NotStarted)
        }
    }
    pub fn set_status(&mut self, status: TaskStatus) {
        self.status = Some(status);
        self.done = status == TaskStatus::Completed;
        self.completed_at = if self.done {
            Some(
                chrono::Local::now()
                    .format("%b %e, %l:%M %p")
                    .to_string()
                    .replace("  ", " "),
            )
        } else {
            None
        };
    }
}

fn default_folder_w() -> f32 {
    300.0
}
fn default_folder_h() -> f32 {
    72.0
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutEntry {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub keys: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MinimizedFolder {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_note_color")]
    pub color: NoteColor,
    #[serde(default = "default_true")]
    pub expanded: bool,
    #[serde(default)]
    pub x: Option<f32>,
    #[serde(default)]
    pub y: Option<f32>,
}

// --- Note ---
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default = "default_note_color")]
    pub color: NoteColor,
    #[serde(default = "default_x")]
    pub x: f32,
    #[serde(default = "default_y")]
    pub y: f32,
    #[serde(default = "default_w")]
    pub w: f32,
    #[serde(default = "default_h")]
    pub h: f32,
    #[serde(default = "default_rotation")]
    pub rotation: f32,
    #[serde(default = "default_pinned")]
    pub pinned: bool,
    #[serde(default = "default_z")]
    pub z: i32,
    #[serde(default = "default_archived")]
    pub archived: bool,
    #[serde(default = "default_minimized")]
    pub minimized: bool,
    #[serde(default)]
    pub min_folder_id: Option<String>,
    #[serde(default)]
    pub image_path: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default = "default_done")]
    pub done: bool,
    #[serde(default)]
    pub show_mark_done: bool,
    #[serde(default)]
    pub shortcuts: Vec<ShortcutEntry>,
}

impl Note {
    pub fn new(id: String) -> Self {
        Self {
            id,
            title: "New note".to_string(),
            body: String::new(),
            color: NoteColor::Butter,
            x: 20.0,
            y: 20.0,
            w: 260.0,
            h: 150.0,
            rotation: 0.0,
            pinned: false,
            z: 0,
            archived: false,
            minimized: false,
            min_folder_id: None,
            image_path: None,
            tag: None,
            done: false,
            show_mark_done: false,
            shortcuts: Vec::new(),
        }
    }

    pub fn clamp_size(&mut self) {
        if !self.x.is_finite() {
            self.x = 20.0;
        }
        if !self.y.is_finite() {
            self.y = 20.0;
        }
        self.w = safe_clamp(self.w, 160.0, 2400.0);
        self.h = safe_clamp(self.h, 100.0, 1800.0);
        self.rotation = safe_clamp(self.rotation, -8.0, 8.0);
    }
}

// --- PhotoStyle ---
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PhotoStyle {
    Card,
    Polaroid,
    Classic,
    Minimal,
}

impl Default for PhotoStyle {
    fn default() -> Self {
        PhotoStyle::Card
    }
}

fn default_photo_style() -> PhotoStyle {
    PhotoStyle::Card
}

// --- BoardPhoto ---
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardPhoto {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub caption: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default = "default_x")]
    pub x: f32,
    #[serde(default = "default_y")]
    pub y: f32,
    #[serde(default = "default_w")]
    pub w: f32,
    #[serde(default = "default_h")]
    pub h: f32,
    #[serde(default = "default_rotation")]
    pub rotation: f32,
    #[serde(default = "default_photo_style")]
    pub frame_style: PhotoStyle,
    #[serde(default = "default_pinned")]
    pub pinned: bool,
    #[serde(default = "default_z")]
    pub z: i32,
    #[serde(default = "default_archived")]
    pub archived: bool,
    #[serde(default = "default_minimized")]
    pub minimized: bool,
    #[serde(default)]
    pub min_folder_id: Option<String>,
}

impl BoardPhoto {
    pub fn clamp_size(&mut self) {
        if !self.x.is_finite() {
            self.x = 20.0;
        }
        if !self.y.is_finite() {
            self.y = 20.0;
        }
        self.w = safe_clamp(self.w, 140.0, 2400.0);
        self.h = safe_clamp(self.h, 120.0, 1800.0);
        self.rotation = safe_clamp(self.rotation, -10.0, 10.0);
    }
}

// --- FolderPin ---
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FolderPin {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub cached_item_count: Option<usize>,
    #[serde(default = "default_x")]
    pub x: f32,
    #[serde(default = "default_y")]
    pub y: f32,
    #[serde(default = "default_folder_w")]
    pub w: f32,
    #[serde(default = "default_folder_h")]
    pub h: f32,
    #[serde(default = "default_pinned")]
    pub pinned: bool,
    #[serde(default = "default_z")]
    pub z: i32,
    #[serde(default = "default_archived")]
    pub archived: bool,
    #[serde(default = "default_minimized")]
    pub minimized: bool,
    #[serde(default)]
    pub min_folder_id: Option<String>,
}

impl FolderPin {
    pub fn is_url(&self) -> bool {
        let p = self.path.trim();
        p.starts_with("http://") || p.starts_with("https://")
    }

    pub fn clamp_size(&mut self) {
        if !self.x.is_finite() {
            self.x = 20.0;
        }
        if !self.y.is_finite() {
            self.y = 20.0;
        }
        self.w = safe_clamp(self.w, 200.0, 1800.0);
        self.h = safe_clamp(self.h, 64.0, 1000.0);
    }

    /// Refreshes the cached directory entry count on demand (never call from WM_PAINT).
    pub fn refresh_cached_count(&mut self) {
        if self.path.trim().is_empty() || self.is_url() {
            self.cached_item_count = None;
            return;
        }
        if let Ok(entries) = std::fs::read_dir(&self.path) {
            self.cached_item_count = Some(entries.filter_map(Result::ok).take(10_000).count());
        } else {
            self.cached_item_count = None;
        }
    }

    /// Pure non-blocking display subtitle safe to call during rendering.
    pub fn display_subtitle(&self) -> String {
        if let Some(sub) = &self.subtitle {
            if !sub.trim().is_empty() {
                return sub.clone();
            }
        }
        if self.is_url() {
            return self.path.trim().to_string();
        }
        if let Some(count) = self.cached_item_count {
            return if count == 1 {
                "1 pinned item".to_string()
            } else {
                format!("{count} pinned items")
            };
        }
        if !self.path.trim().is_empty() {
            if let Some(ext) = std::path::Path::new(&self.path)
                .extension()
                .and_then(|e| e.to_str())
            {
                if !ext.is_empty() {
                    return format!("{} shortcut", ext.to_ascii_uppercase());
                }
            }
        }
        "Folder shortcut".to_string()
    }
}

fn default_countdown_color() -> NoteColor {
    NoteColor::Sky
}
fn default_countdown_x() -> f32 {
    520.0
}
fn default_countdown_y() -> f32 {
    340.0
}
fn default_countdown_w() -> f32 {
    290.0
}
fn default_countdown_h() -> f32 {
    144.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CountdownWidget {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub occasion: Option<String>,
    #[serde(default)]
    pub target_ts: i64,
    #[serde(default = "default_countdown_color")]
    pub color: NoteColor,
    #[serde(default = "default_countdown_x")]
    pub x: f32,
    #[serde(default = "default_countdown_y")]
    pub y: f32,
    #[serde(default = "default_countdown_w")]
    pub w: f32,
    #[serde(default = "default_countdown_h")]
    pub h: f32,
    #[serde(default)]
    pub z: i32,
    #[serde(default = "default_pinned")]
    pub pinned: bool,
    #[serde(default)]
    pub minimized: bool,
    #[serde(default)]
    pub min_folder_id: Option<String>,
    #[serde(default)]
    pub archived: bool,
}

impl CountdownWidget {
    pub fn clamp_size(&mut self) {
        if !self.x.is_finite() {
            self.x = default_countdown_x();
        }
        if !self.y.is_finite() {
            self.y = default_countdown_y();
        }
        self.w = safe_clamp(self.w, 210.0, 720.0);
        self.h = safe_clamp(self.h, 112.0, 520.0);
    }
}

// --- Multi-instance Pro widgets -------------------------------------------
// These types serialize in Core builds (serde `default`) so a Pro
// `board.json` survives a Core load/save roundtrip untouched, while all Pro
// widget *UI and fetchers* live in `apps/deskboard-pro` behind `pro-ui`.

fn default_widget_max_items() -> usize {
    10
}

/// Minimum expanded card size per widget kind (dip), per widgets-contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WidgetKind {
    #[serde(rename = "github_prs")]
    GitHubPrs,
    #[serde(rename = "codeforces")]
    Codeforces,
    #[serde(rename = "leetcode")]
    LeetCode,
    #[serde(rename = "study_links")]
    StudyLinks,
}

impl Default for WidgetKind {
    fn default() -> Self {
        WidgetKind::StudyLinks
    }
}

impl WidgetKind {
    pub fn min_size(&self) -> (f32, f32) {
        match self {
            WidgetKind::GitHubPrs => (260.0, 170.0),
            WidgetKind::Codeforces => (260.0, 170.0),
            WidgetKind::LeetCode => (256.0, 170.0),
            WidgetKind::StudyLinks => (220.0, 140.0),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            WidgetKind::GitHubPrs => "github_prs",
            WidgetKind::Codeforces => "codeforces",
            WidgetKind::LeetCode => "leetcode",
            WidgetKind::StudyLinks => "study_links",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitHubPrFilter {
    Open,
    Assigned,
    ReviewRequested,
}

impl Default for GitHubPrFilter {
    fn default() -> Self {
        GitHubPrFilter::Open
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudyLinkItem {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub url: String,
}

impl StudyLinkItem {
    /// Only `http://` / `https://` URLs may launch (data-model).
    pub fn validate_url(url: &str) -> bool {
        let u = url.trim().to_lowercase();
        (u.starts_with("http://") || u.starts_with("https://")) && u.len() > 10
    }

    pub fn url_is_valid(&self) -> bool {
        Self::validate_url(&self.url)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum WidgetConfig {
    #[serde(rename = "github_prs")]
    GitHubPrs {
        #[serde(default)]
        repo_slug: String,
        #[serde(default)]
        filter: GitHubPrFilter,
        #[serde(default = "default_widget_max_items")]
        max_items: usize,
        /// Credential Manager target name ONLY (never a raw PAT).
        #[serde(default)]
        credential_key: Option<String>,
    },
    #[serde(rename = "codeforces")]
    Codeforces {
        #[serde(default)]
        handle: String,
        #[serde(default = "default_true")]
        show_contests: bool,
        #[serde(default = "default_true")]
        show_recent_submissions: bool,
    },
    #[serde(rename = "leetcode")]
    LeetCode {
        #[serde(default)]
        username: String,
    },
    #[serde(rename = "study_links")]
    StudyLinks {
        #[serde(default)]
        links: Vec<StudyLinkItem>,
    },
}

impl Default for WidgetConfig {
    fn default() -> Self {
        WidgetConfig::StudyLinks { links: Vec::new() }
    }
}

impl WidgetConfig {
    pub fn kind(&self) -> WidgetKind {
        match self {
            WidgetConfig::GitHubPrs { .. } => WidgetKind::GitHubPrs,
            WidgetConfig::Codeforces { .. } => WidgetKind::Codeforces,
            WidgetConfig::LeetCode { .. } => WidgetKind::LeetCode,
            WidgetConfig::StudyLinks { .. } => WidgetKind::StudyLinks,
        }
    }

    /// Clamp `max_items` into `1..=12` (widgets-contract).
    pub fn clamp_max_items(&mut self) {
        if let WidgetConfig::GitHubPrs { max_items, .. } = self {
            *max_items = (*max_items).clamp(1, 12);
        }
    }

    /// Validate fetch parameters before any network request.
    pub fn validate_for_fetch(&self) -> Result<(), String> {
        match self {
            WidgetConfig::GitHubPrs { repo_slug, filter, .. } => {
                let slug = repo_slug.trim();
                if matches!(
                    filter,
                    GitHubPrFilter::Assigned | GitHubPrFilter::ReviewRequested
                ) && (slug.eq_ignore_ascii_case("@me") || slug.is_empty())
                {
                    return Ok(());
                }
                let mut parts = slug.split('/');
                match (parts.next(), parts.next(), parts.next()) {
                    (Some(owner), Some(repo), None)
                        if !owner.trim().is_empty() && !repo.trim().is_empty() => Ok(()),
                    _ => Err(format!("invalid repo_slug: {slug}")),
                }
            }
            WidgetConfig::Codeforces { handle, .. } => {
                if handle.trim().is_empty() {
                    Err("codeforces handle must be non-empty".to_string())
                } else {
                    Ok(())
                }
            }
            WidgetConfig::LeetCode { username } => {
                if username.trim().is_empty() {
                    Err("leetcode username must be non-empty".to_string())
                } else {
                    Ok(())
                }
            }
            WidgetConfig::StudyLinks { links } => {
                for link in links {
                    if !link.url_is_valid() {
                        return Err(format!("invalid study link url: {}", link.url));
                    }
                }
                Ok(())
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedItem {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WidgetInstance {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub kind: WidgetKind,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub color: NoteColor,
    #[serde(default = "default_x")]
    pub x: f32,
    #[serde(default = "default_y")]
    pub y: f32,
    #[serde(default = "default_w")]
    pub w: f32,
    #[serde(default = "default_h")]
    pub h: f32,
    #[serde(default)]
    pub z: i32,
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub minimized: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub min_folder_id: Option<String>,
    #[serde(default)]
    pub config: WidgetConfig,
    #[serde(default)]
    pub last_fetched_ts: i64,
    #[serde(default)]
    pub last_error: Option<String>,
    /// Runtime-only display cache (never serialized; refilled by Pro fetchers).
    #[serde(skip, default)]
    pub cached_items: Vec<CachedItem>,
    /// Runtime-only subtitle line (rating, counts...; never serialized).
    #[serde(skip, default)]
    pub cached_subtitle: String,
}

impl WidgetInstance {
    pub fn new(kind: WidgetKind, title: String, config: WidgetConfig) -> Self {
        Self {
            id: generate_id("w"),
            kind,
            title,
            color: NoteColor::Butter,
            x: default_x(),
            y: default_y(),
            w: default_w(),
            h: default_h(),
            z: 0,
            collapsed: false,
            pinned: false,
            minimized: false,
            archived: false,
            min_folder_id: None,
            config,
            last_fetched_ts: 0,
            last_error: None,
            cached_items: Vec::new(),
            cached_subtitle: String::new(),
        }
    }

    /// Clamp geometry to pinboard bounds and per-kind minimums (data-model).
    pub fn clamp_geometry(&mut self) {
        if !self.x.is_finite() {
            self.x = default_x();
        }
        if !self.y.is_finite() {
            self.y = default_y();
        }
        let (min_w, min_h) = self.kind.min_size();
        self.w = safe_clamp(self.w, min_w.max(240.0), 1200.0);
        self.h = safe_clamp(self.h, min_h.max(150.0), 900.0);
        self.config.clamp_max_items();
    }

    /// Validate id/kind/geometry/config bounds (data-model validation rules).
    pub fn validate_instance(&mut self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            self.id = generate_id("w");
        }
        if self.config.kind() != self.kind {
            self.kind = self.config.kind();
        }
        self.clamp_geometry();
        Ok(())
    }

    pub fn clear_error(&mut self) {
        self.last_error = None;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceData {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_tasks")]
    pub tasks: Vec<Task>,
    #[serde(default = "default_notes")]
    pub notes: Vec<Note>,
    #[serde(default = "default_photos")]
    pub photos: Vec<BoardPhoto>,
    #[serde(default)]
    pub folders: Vec<FolderPin>,
    #[serde(default)]
    pub countdowns: Vec<CountdownWidget>,
    #[serde(default)]
    pub min_folders: Vec<MinimizedFolder>,
    #[serde(default)]
    pub widgets: Vec<WidgetInstance>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Board {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_title")]
    pub title: String,
    #[serde(default = "default_workspace_id")]
    pub active_workspace_id: String,
    #[serde(default = "default_workspace_name")]
    pub active_workspace_name: String,
    #[serde(default = "default_tasks")]
    pub tasks: Vec<Task>,
    #[serde(default = "default_notes")]
    pub notes: Vec<Note>,
    #[serde(default = "default_photos")]
    pub photos: Vec<BoardPhoto>,
    #[serde(default)]
    pub folders: Vec<FolderPin>,
    #[serde(default)]
    pub countdowns: Vec<CountdownWidget>,
    #[serde(default)]
    pub min_folders: Vec<MinimizedFolder>,
    #[serde(default)]
    pub other_workspaces: Vec<WorkspaceData>,
    #[serde(default)]
    pub start_with_windows: bool,
    #[serde(default)]
    pub theme: BoardTheme,
    #[serde(default = "default_opacity")]
    pub board_opacity: f32,
    #[serde(default)]
    pub snap_to_grid: bool,
    #[serde(default)]
    pub target_monitor: Option<String>,
    #[serde(default = "default_pomodoro_work")]
    pub pomodoro_work_mins: u32,
    #[serde(default = "default_pomodoro_break")]
    pub pomodoro_break_mins: u32,
    #[serde(default)]
    pub pomodoro_sessions_done: u32,
    #[serde(default)]
    pub leetcode_username: Option<String>,
    #[serde(default)]
    pub leetcode_collapsed: bool,
    #[serde(default)]
    pub leetcode_cache: Option<LeetCodeSnapshot>,
    #[serde(default)]
    pub widgets: Vec<WidgetInstance>,
    #[serde(default)]
    pub onboarding_completed: bool,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            version: 1,
            title: default_title(),
            active_workspace_id: default_workspace_id(),
            active_workspace_name: default_workspace_name(),
            tasks: Vec::new(),
            notes: Vec::new(),
            photos: Vec::new(),
            folders: Vec::new(),
            countdowns: Vec::new(),
            min_folders: Vec::new(),
            other_workspaces: Vec::new(),
            start_with_windows: false,
            theme: BoardTheme::Sage,
            board_opacity: default_opacity(),
            snap_to_grid: false,
            target_monitor: None,
            pomodoro_work_mins: default_pomodoro_work(),
            pomodoro_break_mins: default_pomodoro_break(),
            pomodoro_sessions_done: 0,
            leetcode_username: None,
            leetcode_collapsed: false,
            leetcode_cache: None,
            widgets: Vec::new(),
            onboarding_completed: false,
        }
    }
}

impl Board {
    pub fn default_board() -> Self {
        Self {
            version: 1,
            title: "Studio DeskBoard".to_string(),
            active_workspace_id: default_workspace_id(),
            active_workspace_name: default_workspace_name(),
            tasks: vec![
                Task {
                    id: "t1".to_string(),
                    text: "Review PR #412".to_string(),
                    due: Some("4:30 PM".to_string()),
                    due_ts: None,
                    status: Some(TaskStatus::Started),
                    done: false,
                    pinned: true,
                    archived: false,
                    completed_at: None,
                },
                Task {
                    id: "t2".to_string(),
                    text: "Prepare demo notes".to_string(),
                    due: None,
                    due_ts: None,
                    status: Some(TaskStatus::NotStarted),
                    done: false,
                    pinned: false,
                    archived: false,
                    completed_at: None,
                },
                Task {
                    id: "t3".to_string(),
                    text: "Email Maya".to_string(),
                    due: Some("Tomorrow".to_string()),
                    due_ts: None,
                    status: Some(TaskStatus::Completed),
                    done: true,
                    pinned: false,
                    archived: false,
                    completed_at: Some("Today".to_string()),
                },
            ],
            notes: vec![
                Note {
                    id: "n1".to_string(),
                    title: "Call Maya at 3 PM".to_string(),
                    body: "Walk through the Q4 roadmap deck and confirm Wednesday's user testing slots.".to_string(),
                    color: NoteColor::Butter,
                    x: 490.0,
                    y: 120.0,
                    w: 310.0,
                    h: 162.0,
                    rotation: -1.0,
                    pinned: true,
                    z: 1,
                    archived: false,
                    minimized: false,
                    min_folder_id: None,
                    image_path: None,
                    tag: Some("Sticky · Work".to_string()),
                    done: false,
                    show_mark_done: true,
                    shortcuts: Vec::new(),
                },
                Note {
                    id: "n2".to_string(),
                    title: "Keyboard shortcuts".to_string(),
                    body: String::new(),
                    color: NoteColor::Mint,
                    x: 825.0,
                    y: 124.0,
                    w: 310.0,
                    h: 162.0,
                    rotation: 1.0,
                    pinned: true,
                    z: 2,
                    archived: false,
                    minimized: false,
                    min_folder_id: None,
                    image_path: None,
                    tag: None,
                    done: false,
                    show_mark_done: false,
                    shortcuts: vec![
                        ShortcutEntry {
                            label: "Quick sticky".to_string(),
                            keys: "Ctrl + Alt + N".to_string(),
                        },
                        ShortcutEntry {
                            label: "Peek board".to_string(),
                            keys: "Win + D".to_string(),
                        },
                    ],
                },
                Note {
                    id: "n3".to_string(),
                    title: "Grocery pickup".to_string(),
                    body: "Oat milk, sourdough, coffee beans, and sparkling water on the way home.".to_string(),
                    color: NoteColor::Blush,
                    x: 825.0,
                    y: 304.0,
                    w: 310.0,
                    h: 120.0,
                    rotation: 0.0,
                    pinned: false,
                    z: 3,
                    archived: false,
                    minimized: false,
                    min_folder_id: None,
                    image_path: None,
                    tag: None,
                    done: false,
                    show_mark_done: false,
                    shortcuts: Vec::new(),
                },
            ],
            photos: Vec::new(),
            folders: Vec::new(),
            countdowns: Vec::new(),
            min_folders: vec![MinimizedFolder {
                id: "mf1".to_string(),
                name: "Inbox".to_string(),
                color: NoteColor::Butter,
                expanded: true,
                x: None,
                y: None,
            }],
            other_workspaces: Vec::new(),
            start_with_windows: false,
            theme: BoardTheme::Sage,
            board_opacity: default_opacity(),
            snap_to_grid: false,
            target_monitor: None,
            pomodoro_work_mins: default_pomodoro_work(),
            pomodoro_break_mins: default_pomodoro_break(),
            pomodoro_sessions_done: 0,
            leetcode_username: None,
            leetcode_collapsed: false,
            leetcode_cache: None,
            widgets: Vec::new(),
            onboarding_completed: false,
        }
    }

    fn validate_workspace_items(
        tasks: &mut Vec<Task>,
        notes: &mut Vec<Note>,
        photos: &mut Vec<BoardPhoto>,
        folders: &mut Vec<FolderPin>,
        countdowns: &mut Vec<CountdownWidget>,
        min_folders: &mut Vec<MinimizedFolder>,
    ) {
        for note in notes.iter_mut() {
            note.clamp_size();
            if note.archived {
                note.minimized = false;
            }
            if note.id.is_empty() {
                note.id = generate_id("n");
            }
        }
        for task in tasks.iter_mut() {
            if task.id.is_empty() {
                task.id = generate_id("t");
            }
            if task.done {
                task.status = Some(TaskStatus::Completed);
            } else if task.status == Some(TaskStatus::Completed) {
                task.done = true;
            } else if task.status.is_none() {
                task.status = Some(TaskStatus::NotStarted);
            }
        }
        for photo in photos.iter_mut() {
            photo.clamp_size();
            if photo.archived {
                photo.minimized = false;
            }
            if photo.id.is_empty() {
                photo.id = generate_id("p");
            }
        }
        for folder in folders.iter_mut() {
            folder.clamp_size();
            if folder.archived {
                folder.minimized = false;
            }
            if folder.id.is_empty() {
                folder.id = generate_id("f");
            }
        }
        for c in countdowns.iter_mut() {
            c.clamp_size();
            if c.archived {
                c.minimized = false;
            }
            if c.id.is_empty() {
                c.id = generate_id("c");
            }
        }
        for mf in min_folders.iter_mut() {
            if mf.id.is_empty() {
                mf.id = generate_id("mf");
            }
            if mf.name.trim().is_empty() {
                mf.name = "Folder".to_string();
            }
        }

        // Deduplicate IDs across all entity collections
        Self::deduplicate_ids(tasks, "t");
        Self::deduplicate_notes(notes);
        Self::deduplicate_photos(photos);
        Self::deduplicate_folders(folders);
        Self::deduplicate_countdowns(countdowns);
        Self::deduplicate_min_folders(min_folders);

        // Prune dangling min_folder_id references
        let mf_ids: std::collections::HashSet<&str> =
            min_folders.iter().map(|m| m.id.as_str()).collect();
        for n in notes.iter_mut() {
            if let Some(fid) = &n.min_folder_id {
                if !mf_ids.contains(fid.as_str()) {
                    n.min_folder_id = None;
                }
            }
        }
        for p in photos.iter_mut() {
            if let Some(fid) = &p.min_folder_id {
                if !mf_ids.contains(fid.as_str()) {
                    p.min_folder_id = None;
                }
            }
        }
        for f in folders.iter_mut() {
            if let Some(fid) = &f.min_folder_id {
                if !mf_ids.contains(fid.as_str()) {
                    f.min_folder_id = None;
                }
            }
        }
        for c in countdowns.iter_mut() {
            if let Some(fid) = &c.min_folder_id {
                if !mf_ids.contains(fid.as_str()) {
                    c.min_folder_id = None;
                }
            }
        }

        // Normalize z-order if all pin items have z == 0
        let all_zero = notes.iter().all(|n| n.z == 0)
            && photos.iter().all(|p| p.z == 0)
            && folders.iter().all(|f| f.z == 0)
            && countdowns.iter().all(|c| c.z == 0);
        if all_zero {
            let mut z = 1i32;
            for n in notes.iter_mut() {
                n.z = z;
                z = z.saturating_add(1);
            }
            for p in photos.iter_mut() {
                p.z = z;
                z = z.saturating_add(1);
            }
            for f in folders.iter_mut() {
                f.z = z;
                z = z.saturating_add(1);
            }
            for c in countdowns.iter_mut() {
                c.z = z;
                z = z.saturating_add(1);
            }
        }
    }

    /// Ensure invariants: sizes, defaults, z normalization, workspace integrity
    pub fn validate(&mut self) {
        if self.title.is_empty() {
            self.title = default_title();
        }
        if self.version == 0 {
            self.version = 1;
        }
        if self.active_workspace_id.trim().is_empty() {
            self.active_workspace_id = default_workspace_id();
        }
        if self.active_workspace_name.trim().is_empty() {
            self.active_workspace_name = default_workspace_name();
        }
        self.board_opacity = safe_clamp(self.board_opacity, 0.35, 1.0);
        if self.pomodoro_work_mins == 0 {
            self.pomodoro_work_mins = 25;
        }
        if self.pomodoro_break_mins == 0 {
            self.pomodoro_break_mins = 5;
        }
        Self::validate_workspace_items(
            &mut self.tasks,
            &mut self.notes,
            &mut self.photos,
            &mut self.folders,
            &mut self.countdowns,
            &mut self.min_folders,
        );
        for ws in &mut self.other_workspaces {
            if ws.id.is_empty() || ws.id == self.active_workspace_id {
                ws.id = generate_id("ws");
            }
            if ws.name.trim().is_empty() {
                ws.name = "Board".to_string();
            }
            Self::validate_workspace_items(
                &mut ws.tasks,
                &mut ws.notes,
                &mut ws.photos,
                &mut ws.folders,
                &mut ws.countdowns,
                &mut ws.min_folders,
            );
            Self::validate_widgets(&mut ws.widgets);
        }
        Self::validate_widgets(&mut self.widgets);
        self.migrate_legacy_leetcode();
    }

    fn validate_widgets(widgets: &mut [WidgetInstance]) {
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for w in widgets.iter_mut() {
            let mut id = w.id.clone();
            if id.trim().is_empty() {
                id = generate_id("w");
            }
            while !seen.insert(id.clone()) {
                id = generate_id("w");
            }
            w.id = id;
            if w.config.kind() != w.kind {
                w.kind = w.config.kind();
            }
            w.clamp_geometry();
        }
    }

    /// Migrate legacy `leetcode_username` / `leetcode_cache` fields into a
    /// multi-instance LeetCode widget (data-model). Keeps the header
    /// `leetcode_username` slot untouched; Pro header modules stay separate.
    pub fn migrate_legacy_leetcode(&mut self) {
        let Some(username) = self.leetcode_username.clone() else {
            return;
        };
        if username.trim().is_empty() {
            return;
        }
        let already = self.widgets.iter().any(|existing| {
            matches!(&existing.config, WidgetConfig::LeetCode { username: existing_name } if existing_name == &username)
        });
        if already {
            return;
        }
        let mut widget = WidgetInstance::new(
            WidgetKind::LeetCode,
            format!("LeetCode · {username}"),
            WidgetConfig::LeetCode { username: username.clone() },
        );
        widget.collapsed = self.leetcode_collapsed;
        self.widgets.push(widget);
    }

    /// Typed Pro widget accessors. Only compiled with `pro-ui`; Core builds
    /// (default features) keep `widgets` as opaque serde-compatible data so
    /// Pro `board.json` files roundtrip untouched without Pro UI.
    #[cfg(feature = "pro-ui")]
    pub fn pro_widgets(&self) -> &[WidgetInstance] {
        &self.widgets
    }

    /// Typed Pro widget accessors. Only compiled with `pro-ui`.
    #[cfg(feature = "pro-ui")]
    pub fn pro_widgets_mut(&mut self) -> &mut Vec<WidgetInstance> {
        &mut self.widgets
    }

    /// Typed per-workspace Pro widget accessor. Only compiled with `pro-ui`.
    #[cfg(feature = "pro-ui")]
    pub fn pro_workspace_widgets(&self, workspace_id: &str) -> Option<&[WidgetInstance]> {
        if workspace_id == self.active_workspace_id {
            Some(&self.widgets)
        } else {
            self.other_workspaces
                .iter()
                .find(|w| w.id == workspace_id)
                .map(|w| w.widgets.as_slice())
        }
    }

    fn deduplicate_min_folders(min_folders: &mut [MinimizedFolder]) {
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for mf in min_folders.iter_mut() {
            let mut id = mf.id.clone();
            while !seen.insert(id.clone()) {
                id = generate_id("mf");
            }
            mf.id = id;
        }
    }

    fn deduplicate_countdowns(countdowns: &mut [CountdownWidget]) {
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for c in countdowns.iter_mut() {
            let mut id = c.id.clone();
            while !seen.insert(id.clone()) {
                id = generate_id("c");
            }
            c.id = id;
        }
    }

    fn deduplicate_folders(folders: &mut [FolderPin]) {
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for f in folders.iter_mut() {
            let mut id = f.id.clone();
            while !seen.insert(id.clone()) {
                id = generate_id("f");
            }
            f.id = id;
        }
    }

    fn deduplicate_ids(tasks: &mut [Task], prefix: &str) {
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for t in tasks.iter_mut() {
            let mut id = t.id.clone();
            while !seen.insert(id.clone()) {
                id = generate_id(prefix);
            }
            t.id = id;
        }
    }

    fn deduplicate_notes(notes: &mut [Note]) {
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for n in notes.iter_mut() {
            let mut id = n.id.clone();
            while !seen.insert(id.clone()) {
                id = generate_id("n");
            }
            n.id = id;
        }
    }

    fn deduplicate_photos(photos: &mut [BoardPhoto]) {
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for p in photos.iter_mut() {
            let mut id = p.id.clone();
            while !seen.insert(id.clone()) {
                id = generate_id("p");
            }
            p.id = id;
        }
    }

    pub fn incomplete_task_count(&self) -> usize {
        self.tasks.iter().filter(|t| !t.archived && !t.done).count()
    }

    pub fn toggle_task(&mut self, id: &str) -> bool {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id) {
            let next = if t.done {
                TaskStatus::NotStarted
            } else {
                TaskStatus::Completed
            };
            t.set_status(next);
            return true;
        }
        false
    }

    pub fn set_task_status(&mut self, id: &str, status: TaskStatus) -> bool {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id) {
            t.set_status(status);
            return true;
        }
        false
    }

    pub fn cycle_task_status(&mut self, id: &str) -> bool {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id) {
            let next = t.effective_status().next();
            t.set_status(next);
            return true;
        }
        false
    }

    pub fn update_task_details(
        &mut self,
        id: &str,
        text: String,
        due: Option<String>,
        due_ts: Option<i64>,
        status: TaskStatus,
    ) -> bool {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id) {
            t.text = text;
            t.due = due;
            t.due_ts = due_ts;
            t.set_status(status);
            return true;
        }
        false
    }

    pub fn toggle_task_pinned(&mut self, id: &str) -> bool {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id) {
            t.pinned = !t.pinned;
            return true;
        }
        false
    }

    pub fn add_task(&mut self, text: String) -> String {
        let id = generate_unique_id(
            &self.tasks.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            "t",
        );
        self.tasks.push(Task::new(id.clone(), text));
        id
    }

    pub fn set_task_archived(&mut self, id: &str, archived: bool) -> bool {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id) {
            t.archived = archived;
            return true;
        }
        false
    }

    pub fn toggle_task_archived(&mut self, id: &str) -> bool {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id) {
            t.archived = !t.archived;
            return true;
        }
        false
    }

    pub fn archive_completed_tasks(&mut self) -> usize {
        let mut count = 0;
        for t in &mut self.tasks {
            if t.done && !t.archived {
                t.archived = true;
                count += 1;
            }
        }
        count
    }

    pub fn delete_task(&mut self, id: &str) -> bool {
        let len = self.tasks.len();
        self.tasks.retain(|t| t.id != id);
        self.tasks.len() != len
    }

    fn max_pin_z(&self) -> i32 {
        let nz = self.notes.iter().map(|n| n.z).max().unwrap_or(0);
        let pz = self.photos.iter().map(|p| p.z).max().unwrap_or(0);
        let fz = self.folders.iter().map(|f| f.z).max().unwrap_or(0);
        let cz = self.countdowns.iter().map(|c| c.z).max().unwrap_or(0);
        nz.max(pz).max(fz).max(cz)
    }

    pub fn add_note(&mut self, title: String, pos: Option<(f32, f32)>) -> String {
        let id = generate_unique_id(
            &self.notes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
            "n",
        );
        let max_z = self.max_pin_z();
        let (x, y) = pos.unwrap_or_else(|| self.next_note_position());
        let note = Note {
            id: id.clone(),
            title,
            body: String::new(),
            color: NoteColor::Butter,
            x,
            y,
            w: 280.0,
            h: 155.0,
            rotation: 0.0,
            pinned: false,
            z: max_z + 1,
            archived: false,
            minimized: false,
            min_folder_id: None,
            image_path: None,
            tag: None,
            done: false,
            show_mark_done: true,
            shortcuts: Vec::new(),
        };
        self.notes.push(note);
        id
    }

    pub fn add_shortcuts_note(&mut self, pos: Option<(f32, f32)>) -> String {
        let id = generate_unique_id(
            &self.notes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
            "n",
        );
        let max_z = self.max_pin_z();
        let (x, y) = pos.unwrap_or_else(|| self.next_note_position());
        let note = Note {
            id: id.clone(),
            title: "Keyboard shortcuts".to_string(),
            body: String::new(),
            color: NoteColor::Mint,
            x,
            y,
            w: 310.0,
            h: 162.0,
            rotation: 1.0,
            pinned: true,
            z: max_z + 1,
            archived: false,
            minimized: false,
            min_folder_id: None,
            image_path: None,
            tag: None,
            done: false,
            show_mark_done: false,
            shortcuts: vec![
                ShortcutEntry {
                    label: "Quick sticky".to_string(),
                    keys: "Ctrl + Alt + N".to_string(),
                },
                ShortcutEntry {
                    label: "Peek board".to_string(),
                    keys: "Win + D".to_string(),
                },
                ShortcutEntry {
                    label: "Card options".to_string(),
                    keys: "Right-click".to_string(),
                },
            ],
        };
        self.notes.push(note);
        id
    }

    pub fn toggle_note_done(&mut self, id: &str) -> bool {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.done = !n.done;
            return true;
        }
        false
    }

    pub fn toggle_note_mark_done_button(&mut self, id: &str) -> bool {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.show_mark_done = !n.show_mark_done;
            return true;
        }
        false
    }

    fn next_note_position(&self) -> (f32, f32) {
        // Place new notes in the pinboard area to the right of the task column.
        let count = (self.notes.iter().filter(|n| !n.archived).count()
            + self.photos.iter().filter(|p| !p.archived).count()
            + self.folders.iter().filter(|f| !f.archived).count()) as f32;
        let x = 500.0 + (count * 32.0) % 360.0;
        let y = 130.0 + (count * 24.0) % 220.0;
        (x, y)
    }

    pub fn move_note(
        &mut self,
        id: &str,
        x: f32,
        y: f32,
        bounds: Option<(f32, f32, f32, f32)>,
    ) -> bool {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            let mut nx = x;
            let mut ny = y;
            if let Some((min_x, min_y, max_x, max_y)) = bounds {
                nx = safe_clamp(nx, min_x, max_x - n.w);
                ny = safe_clamp(ny, min_y, max_y - n.h);
            }
            n.x = nx;
            n.y = ny;
            return true;
        }
        false
    }

    pub fn resize_note(&mut self, id: &str, w: f32, h: f32) -> bool {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.w = w.max(160.0);
            n.h = h.max(100.0);
            return true;
        }
        false
    }

    pub fn set_note_rect(&mut self, id: &str, x: f32, y: f32, w: f32, h: f32) -> bool {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.x = x;
            n.y = y;
            n.w = w;
            n.h = h;
            n.clamp_size();
            return true;
        }
        false
    }

    pub fn bump_z(&mut self, id: &str) -> bool {
        let max_z = self.max_pin_z();
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            if n.z != max_z {
                n.z = max_z + 1;
                return true;
            }
        }
        false
    }

    pub fn change_note_color(&mut self, id: &str, color: NoteColor) -> bool {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.color = color;
            return true;
        }
        false
    }

    pub fn toggle_pinned(&mut self, id: &str) -> bool {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.pinned = !n.pinned;
            return true;
        }
        false
    }

    pub fn set_archived(&mut self, id: &str, archived: bool) -> bool {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.archived = archived;
            if n.archived {
                n.minimized = false;
            }
            return true;
        }
        false
    }

    pub fn toggle_archived(&mut self, id: &str) -> bool {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.archived = !n.archived;
            if n.archived {
                n.minimized = false;
            }
            return true;
        }
        false
    }

    pub fn set_minimized(&mut self, id: &str, minimized: bool) -> bool {
        let max_z = self.max_pin_z();
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.minimized = minimized;
            if !minimized {
                n.z = max_z + 1;
            }
            return true;
        }
        false
    }

    pub fn toggle_minimized(&mut self, id: &str) -> bool {
        let current = self.notes.iter().find(|n| n.id == id).map(|n| n.minimized);
        if let Some(m) = current {
            return self.set_minimized(id, !m);
        }
        false
    }

    pub fn set_note_image(&mut self, id: &str, image_path: Option<String>) -> bool {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.image_path = image_path;
            if n.image_path.is_some() && n.h < 220.0 {
                n.h = 220.0;
            }
            return true;
        }
        false
    }

    pub fn reset_note_geometry(&mut self, id: &str) -> bool {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.w = 260.0;
            n.h = if n.image_path.is_some() { 220.0 } else { 150.0 };
            n.rotation = 0.0;
            return true;
        }
        false
    }

    pub fn delete_note(&mut self, id: &str) -> bool {
        let len = self.notes.len();
        self.notes.retain(|n| n.id != id);
        self.notes.len() != len
    }

    pub fn add_photo(&mut self, path: String, pos: Option<(f32, f32)>) -> String {
        let id = generate_unique_id(
            &self
                .photos
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            "p",
        );
        let max_z = self.max_pin_z();
        let (x, y) = pos.unwrap_or_else(|| self.next_note_position());
        let p_obj = std::path::Path::new(&path);
        let caption = p_obj
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Pinned photo")
            .to_string();
        let folder_name = p_obj
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Files");
        let now_str = chrono::Local::now().format("%I:%M %p").to_string();
        let time_trim = now_str.trim_start_matches('0');
        let subtitle = format!("From {folder_name} · {time_trim}");
        self.photos.push(BoardPhoto {
            id: id.clone(),
            path,
            caption,
            subtitle,
            x,
            y,
            w: 310.0,
            h: 225.0,
            rotation: 0.0,
            frame_style: PhotoStyle::Card,
            pinned: true,
            z: max_z + 1,
            archived: false,
            minimized: false,
            min_folder_id: None,
        });
        id
    }

    pub fn set_photo_minimized(&mut self, id: &str, minimized: bool) -> bool {
        let max_z = self.max_pin_z();
        if let Some(p) = self.photos.iter_mut().find(|p| p.id == id) {
            p.minimized = minimized;
            if !minimized {
                p.z = max_z + 1;
            }
            return true;
        }
        false
    }

    pub fn toggle_photo_minimized(&mut self, id: &str) -> bool {
        let current = self.photos.iter().find(|p| p.id == id).map(|p| p.minimized);
        if let Some(m) = current {
            return self.set_photo_minimized(id, !m);
        }
        false
    }

    pub fn set_photo_style(&mut self, id: &str, style: PhotoStyle) -> bool {
        if let Some(p) = self.photos.iter_mut().find(|p| p.id == id) {
            p.frame_style = style;
            return true;
        }
        false
    }

    pub fn toggle_photo_tilt(&mut self, id: &str) -> bool {
        if let Some(p) = self.photos.iter_mut().find(|p| p.id == id) {
            p.rotation = if p.rotation.abs() < 0.2 { -2.2 } else { 0.0 };
            return true;
        }
        false
    }

    pub fn move_photo(&mut self, id: &str, x: f32, y: f32) -> bool {
        if let Some(p) = self.photos.iter_mut().find(|p| p.id == id) {
            p.x = x;
            p.y = y;
            return true;
        }
        false
    }

    pub fn resize_photo(&mut self, id: &str, w: f32, h: f32) -> bool {
        if let Some(p) = self.photos.iter_mut().find(|p| p.id == id) {
            p.w = w.max(140.0);
            p.h = h.max(120.0);
            return true;
        }
        false
    }

    pub fn set_photo_rect(&mut self, id: &str, x: f32, y: f32, w: f32, h: f32) -> bool {
        if let Some(p) = self.photos.iter_mut().find(|p| p.id == id) {
            p.x = x;
            p.y = y;
            p.w = w;
            p.h = h;
            p.clamp_size();
            return true;
        }
        false
    }

    pub fn bump_photo_z(&mut self, id: &str) -> bool {
        let max_z = self.max_pin_z();
        if let Some(p) = self.photos.iter_mut().find(|p| p.id == id) {
            if p.z != max_z {
                p.z = max_z + 1;
                return true;
            }
        }
        false
    }

    pub fn toggle_photo_pinned(&mut self, id: &str) -> bool {
        if let Some(p) = self.photos.iter_mut().find(|p| p.id == id) {
            p.pinned = !p.pinned;
            return true;
        }
        false
    }

    pub fn toggle_photo_archived(&mut self, id: &str) -> bool {
        if let Some(p) = self.photos.iter_mut().find(|p| p.id == id) {
            p.archived = !p.archived;
            if p.archived {
                p.minimized = false;
            }
            return true;
        }
        false
    }

    pub fn set_photo_archived(&mut self, id: &str, archived: bool) -> bool {
        if let Some(p) = self.photos.iter_mut().find(|p| p.id == id) {
            p.archived = archived;
            if p.archived {
                p.minimized = false;
            }
            return true;
        }
        false
    }

    pub fn delete_photo(&mut self, id: &str) -> bool {
        let len = self.photos.len();
        self.photos.retain(|p| p.id != id);
        self.photos.len() != len
    }

    pub fn add_folder(&mut self, path: String, pos: Option<(f32, f32)>) -> String {
        let id = generate_unique_id(
            &self
                .folders
                .iter()
                .map(|f| f.id.as_str())
                .collect::<Vec<_>>(),
            "f",
        );
        let max_z = self.max_pin_z();
        let (x, y) = pos.unwrap_or_else(|| self.next_note_position());
        let trimmed = path.trim().to_string();
        let is_url = trimmed.starts_with("http://") || trimmed.starts_with("https://");
        let title = if is_url {
            trimmed
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .trim_start_matches("www.")
                .split('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("Web Bookmark")
                .to_string()
        } else {
            std::path::Path::new(&trimmed)
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Pinned Shortcut")
                .to_string()
        };
        let mut pin = FolderPin {
            id: id.clone(),
            title,
            path: trimmed,
            subtitle: None,
            cached_item_count: None,
            x,
            y,
            w: 300.0,
            h: 72.0,
            pinned: true,
            z: max_z.saturating_add(1),
            archived: false,
            minimized: false,
            min_folder_id: None,
        };
        pin.refresh_cached_count();
        self.folders.push(pin);
        id
    }

    pub fn move_folder(&mut self, id: &str, x: f32, y: f32) -> bool {
        if let Some(f) = self.folders.iter_mut().find(|f| f.id == id) {
            f.x = x;
            f.y = y;
            return true;
        }
        false
    }

    pub fn resize_folder(&mut self, id: &str, w: f32, h: f32) -> bool {
        if let Some(f) = self.folders.iter_mut().find(|f| f.id == id) {
            f.w = w.max(200.0);
            f.h = h.max(64.0);
            return true;
        }
        false
    }

    pub fn set_folder_rect(&mut self, id: &str, x: f32, y: f32, w: f32, h: f32) -> bool {
        if let Some(f) = self.folders.iter_mut().find(|f| f.id == id) {
            f.x = x;
            f.y = y;
            f.w = w;
            f.h = h;
            f.clamp_size();
            return true;
        }
        false
    }

    pub fn bump_folder_z(&mut self, id: &str) -> bool {
        let max_z = self.max_pin_z();
        if let Some(f) = self.folders.iter_mut().find(|f| f.id == id) {
            if f.z != max_z {
                f.z = max_z + 1;
                return true;
            }
        }
        false
    }

    pub fn set_folder_minimized(&mut self, id: &str, minimized: bool) -> bool {
        let max_z = self.max_pin_z();
        if let Some(f) = self.folders.iter_mut().find(|f| f.id == id) {
            f.minimized = minimized;
            if !minimized {
                f.z = max_z + 1;
            }
            return true;
        }
        false
    }

    pub fn toggle_folder_minimized(&mut self, id: &str) -> bool {
        let current = self
            .folders
            .iter()
            .find(|f| f.id == id)
            .map(|f| f.minimized);
        if let Some(m) = current {
            return self.set_folder_minimized(id, !m);
        }
        false
    }

    pub fn toggle_folder_archived(&mut self, id: &str) -> bool {
        if let Some(f) = self.folders.iter_mut().find(|f| f.id == id) {
            f.archived = !f.archived;
            if f.archived {
                f.minimized = false;
            }
            return true;
        }
        false
    }

    pub fn set_folder_archived(&mut self, id: &str, archived: bool) -> bool {
        if let Some(f) = self.folders.iter_mut().find(|f| f.id == id) {
            f.archived = archived;
            if f.archived {
                f.minimized = false;
            }
            return true;
        }
        false
    }

    pub fn toggle_folder_pinned(&mut self, id: &str) -> bool {
        if let Some(f) = self.folders.iter_mut().find(|f| f.id == id) {
            f.pinned = !f.pinned;
            return true;
        }
        false
    }

    pub fn delete_folder(&mut self, id: &str) -> bool {
        let len = self.folders.len();
        self.folders.retain(|f| f.id != id);
        self.folders.len() != len
    }

    pub fn add_min_folder(&mut self, name: String, color: NoteColor) -> String {
        let id = generate_unique_id(
            &self
                .min_folders
                .iter()
                .map(|f| f.id.as_str())
                .collect::<Vec<_>>(),
            "mf",
        );
        self.min_folders.push(MinimizedFolder {
            id: id.clone(),
            name,
            color,
            expanded: true,
            x: None,
            y: None,
        });
        id
    }

    pub fn move_min_folder(&mut self, id: &str, x: f32, y: f32) -> bool {
        if let Some(f) = self.min_folders.iter_mut().find(|f| f.id == id) {
            f.x = Some(x);
            f.y = Some(y);
            return true;
        }
        false
    }

    pub fn rename_min_folder(&mut self, id: &str, name: String, color: NoteColor) -> bool {
        if let Some(f) = self.min_folders.iter_mut().find(|f| f.id == id) {
            if !name.trim().is_empty() {
                f.name = name.trim().to_string();
            }
            f.color = color;
            return true;
        }
        false
    }

    pub fn toggle_min_folder_expanded(&mut self, id: &str) -> bool {
        if let Some(f) = self.min_folders.iter_mut().find(|f| f.id == id) {
            f.expanded = !f.expanded;
            return true;
        }
        false
    }

    pub fn delete_min_folder(&mut self, id: &str) -> bool {
        let len = self.min_folders.len();
        self.min_folders.retain(|f| f.id != id);
        if self.min_folders.len() != len {
            let mut z = self.max_pin_z();
            for n in &mut self.notes {
                if n.min_folder_id.as_deref() == Some(id) {
                    z = z.saturating_add(1);
                    n.min_folder_id = None;
                    n.minimized = false;
                    n.z = z;
                }
            }
            for p in &mut self.photos {
                if p.min_folder_id.as_deref() == Some(id) {
                    z = z.saturating_add(1);
                    p.min_folder_id = None;
                    p.minimized = false;
                    p.z = z;
                }
            }
            for f in &mut self.folders {
                if f.min_folder_id.as_deref() == Some(id) {
                    z = z.saturating_add(1);
                    f.min_folder_id = None;
                    f.minimized = false;
                    f.z = z;
                }
            }
            for c in &mut self.countdowns {
                if c.min_folder_id.as_deref() == Some(id) {
                    z = z.saturating_add(1);
                    c.min_folder_id = None;
                    c.minimized = false;
                    c.z = z;
                }
            }
            return true;
        }
        false
    }

    pub fn restore_min_folder_items(&mut self, id: &str) -> usize {
        let mut count = 0;
        let mut z = self.max_pin_z();
        for n in &mut self.notes {
            if n.minimized && n.min_folder_id.as_deref() == Some(id) {
                z += 1;
                n.minimized = false;
                n.z = z;
                count += 1;
            }
        }
        for p in &mut self.photos {
            if p.minimized && p.min_folder_id.as_deref() == Some(id) {
                z += 1;
                p.minimized = false;
                p.z = z;
                count += 1;
            }
        }
        for f in &mut self.folders {
            if f.minimized && f.min_folder_id.as_deref() == Some(id) {
                z += 1;
                f.minimized = false;
                f.z = z;
                count += 1;
            }
        }
        for c in &mut self.countdowns {
            if c.minimized && c.min_folder_id.as_deref() == Some(id) {
                z += 1;
                c.minimized = false;
                c.z = z;
                count += 1;
            }
        }
        count
    }

    pub fn add_countdown(
        &mut self,
        title: String,
        occasion: Option<String>,
        target_ts: i64,
        color: NoteColor,
        pos: Option<(f32, f32)>,
    ) -> String {
        let id = generate_unique_id(
            &self
                .countdowns
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            "c",
        );
        let max_z = self.max_pin_z();
        let (x, y) = pos.unwrap_or_else(|| {
            let offset = (self.countdowns.len() as f32 * 24.0) % 160.0;
            (520.0 + offset, 330.0 + offset)
        });
        let mut cw = CountdownWidget {
            id: id.clone(),
            title,
            occasion,
            target_ts,
            color,
            x,
            y,
            w: default_countdown_w(),
            h: default_countdown_h(),
            z: max_z + 1,
            pinned: false,
            minimized: false,
            min_folder_id: None,
            archived: false,
        };
        cw.clamp_size();
        self.countdowns.push(cw);
        id
    }

    pub fn update_countdown(
        &mut self,
        id: &str,
        title: String,
        occasion: Option<String>,
        target_ts: i64,
        color: NoteColor,
    ) -> bool {
        if let Some(c) = self.countdowns.iter_mut().find(|c| c.id == id) {
            c.title = title;
            c.occasion = occasion;
            c.target_ts = target_ts;
            c.color = color;
            return true;
        }
        false
    }

    pub fn move_countdown(&mut self, id: &str, x: f32, y: f32) -> bool {
        if let Some(c) = self.countdowns.iter_mut().find(|c| c.id == id) {
            c.x = x;
            c.y = y;
            return true;
        }
        false
    }

    pub fn resize_countdown(&mut self, id: &str, w: f32, h: f32) -> bool {
        if let Some(c) = self.countdowns.iter_mut().find(|c| c.id == id) {
            c.w = w;
            c.h = h;
            c.clamp_size();
            return true;
        }
        false
    }

    pub fn bump_countdown_z(&mut self, id: &str) -> bool {
        let max_z = self.max_pin_z();
        if let Some(c) = self.countdowns.iter_mut().find(|c| c.id == id) {
            if c.z != max_z {
                c.z = max_z + 1;
                return true;
            }
        }
        false
    }

    pub fn toggle_countdown_pinned(&mut self, id: &str) -> bool {
        if let Some(c) = self.countdowns.iter_mut().find(|c| c.id == id) {
            c.pinned = !c.pinned;
            return true;
        }
        false
    }

    pub fn change_countdown_color(&mut self, id: &str, color: NoteColor) -> bool {
        if let Some(c) = self.countdowns.iter_mut().find(|c| c.id == id) {
            c.color = color;
            return true;
        }
        false
    }

    pub fn set_countdown_minimized(&mut self, id: &str, minimized: bool) -> bool {
        let max_z = self.max_pin_z();
        if let Some(c) = self.countdowns.iter_mut().find(|c| c.id == id) {
            c.minimized = minimized;
            if !minimized {
                c.z = max_z + 1;
            }
            return true;
        }
        false
    }

    pub fn toggle_countdown_minimized(&mut self, id: &str) -> bool {
        let cur = self
            .countdowns
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.minimized);
        if let Some(m) = cur {
            return self.set_countdown_minimized(id, !m);
        }
        false
    }

    pub fn toggle_countdown_archived(&mut self, id: &str) -> bool {
        if let Some(c) = self.countdowns.iter_mut().find(|c| c.id == id) {
            c.archived = !c.archived;
            if c.archived {
                c.minimized = false;
            }
            return true;
        }
        false
    }

    pub fn set_countdown_archived(&mut self, id: &str, archived: bool) -> bool {
        if let Some(c) = self.countdowns.iter_mut().find(|c| c.id == id) {
            c.archived = archived;
            if c.archived {
                c.minimized = false;
            }
            return true;
        }
        false
    }

    pub fn delete_countdown(&mut self, id: &str) -> bool {
        let len = self.countdowns.len();
        self.countdowns.retain(|c| c.id != id);
        self.countdowns.len() != len
    }

    pub fn minimize_countdown_to_folder(
        &mut self,
        card_id: &str,
        folder_id: Option<String>,
    ) -> bool {
        let valid_folder = folder_id
            .filter(|fid| self.min_folders.iter().any(|m| &m.id == fid));
        if let Some(c) = self.countdowns.iter_mut().find(|c| c.id == card_id) {
            c.archived = false;
            c.minimized = true;
            c.min_folder_id = valid_folder.clone();
            if let Some(fid) = valid_folder {
                if let Some(mf) = self.min_folders.iter_mut().find(|m| m.id == fid) {
                    mf.expanded = true;
                }
            }
            return true;
        }
        false
    }

    pub fn minimize_note_to_folder(&mut self, note_id: &str, folder_id: Option<String>) -> bool {
        let valid_folder = folder_id
            .filter(|fid| self.min_folders.iter().any(|m| &m.id == fid));
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == note_id) {
            n.archived = false;
            n.minimized = true;
            n.min_folder_id = valid_folder.clone();
            if let Some(fid) = valid_folder {
                if let Some(mf) = self.min_folders.iter_mut().find(|m| m.id == fid) {
                    mf.expanded = true;
                }
            }
            return true;
        }
        false
    }

    pub fn minimize_photo_to_folder(&mut self, photo_id: &str, folder_id: Option<String>) -> bool {
        let valid_folder = folder_id
            .filter(|fid| self.min_folders.iter().any(|m| &m.id == fid));
        if let Some(p) = self.photos.iter_mut().find(|p| p.id == photo_id) {
            p.archived = false;
            p.minimized = true;
            p.min_folder_id = valid_folder.clone();
            if let Some(fid) = valid_folder {
                if let Some(mf) = self.min_folders.iter_mut().find(|m| m.id == fid) {
                    mf.expanded = true;
                }
            }
            return true;
        }
        false
    }

    pub fn minimize_folder_to_folder(&mut self, card_id: &str, folder_id: Option<String>) -> bool {
        let valid_folder = folder_id
            .filter(|fid| self.min_folders.iter().any(|m| &m.id == fid));
        if let Some(f) = self.folders.iter_mut().find(|f| f.id == card_id) {
            f.archived = false;
            f.minimized = true;
            f.min_folder_id = valid_folder.clone();
            if let Some(fid) = valid_folder {
                if let Some(mf) = self.min_folders.iter_mut().find(|m| m.id == fid) {
                    mf.expanded = true;
                }
            }
            return true;
        }
        false
    }

    // --- Interactive checklists inside sticky note body ---
    pub fn toggle_note_checklist_line(&mut self, note_id: &str, line_idx: usize) -> bool {
        let Some(note) = self.notes.iter_mut().find(|n| n.id == note_id) else {
            return false;
        };
        let mut lines: Vec<String> = note.body.split('\n').map(|s| s.to_string()).collect();
        let Some(line) = lines.get_mut(line_idx) else {
            return false;
        };
        let trimmed = line.trim_start();
        let indent_len = line.len() - trimmed.len();
        let indent = &line[..indent_len];
        let toggled = if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
            Some(format!("{indent}- [x] {rest}"))
        } else if let Some(rest) = trimmed
            .strip_prefix("- [x] ")
            .or_else(|| trimmed.strip_prefix("- [X] "))
        {
            Some(format!("{indent}- [ ] {rest}"))
        } else if let Some(rest) = trimmed.strip_prefix("[ ] ") {
            Some(format!("{indent}[x] {rest}"))
        } else if let Some(rest) = trimmed
            .strip_prefix("[x] ")
            .or_else(|| trimmed.strip_prefix("[X] "))
        {
            Some(format!("{indent}[ ] {rest}"))
        } else {
            None
        };
        if let Some(new_line) = toggled {
            *line = new_line;
            note.body = lines.join("\n");
            return true;
        }
        false
    }

    // --- Task reordering & sorting ---
    pub fn move_task_relative(&mut self, id: &str, delta: isize) -> bool {
        let Some(idx) = self.tasks.iter().position(|t| t.id == id) else {
            return false;
        };
        let new_idx = (idx as isize + delta).clamp(0, self.tasks.len().saturating_sub(1) as isize)
            as usize;
        if new_idx == idx {
            return false;
        }
        let item = self.tasks.remove(idx);
        self.tasks.insert(new_idx, item);
        true
    }

    pub fn sort_tasks_by_priority(&mut self) {
        self.tasks.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| a.done.cmp(&b.done))
                .then_with(|| {
                    a.due_ts
                        .unwrap_or(i64::MAX)
                        .cmp(&b.due_ts.unwrap_or(i64::MAX))
                })
        });
    }

    // --- Tags ---
    pub fn all_tags(&self) -> Vec<String> {
        let mut tags = Vec::new();
        for n in &self.notes {
            if !n.archived {
                if let Some(t) = &n.tag {
                    let clean = t.trim();
                    if !clean.is_empty() && !tags.iter().any(|x: &String| x.eq_ignore_ascii_case(clean)) {
                        tags.push(clean.to_string());
                    }
                }
            }
        }
        tags.sort_by_key(|t| t.to_ascii_lowercase());
        tags
    }

    // --- Tidy / Auto-arrange pinboard cards ---
    pub fn tidy_pinboard(&mut self, min_x: f32, min_y: f32, max_x: f32, max_y: f32) -> bool {
        let gap = 18.0f32;
        let start_x = min_x + 16.0;
        let start_y = min_y + 16.0;
        let limit_x = (max_x - 16.0).max(start_x + 220.0);
        let limit_y = (max_y - 16.0).max(start_y + 160.0);

        enum RefKind {
            Note(usize),
            Photo(usize),
            Folder(usize),
        }
        let mut refs: Vec<(bool, i32, RefKind)> = Vec::new();
        for (i, n) in self.notes.iter().enumerate() {
            if !n.archived && !n.minimized {
                refs.push((n.pinned, n.z, RefKind::Note(i)));
            }
        }
        for (i, p) in self.photos.iter().enumerate() {
            if !p.archived && !p.minimized {
                refs.push((p.pinned, p.z, RefKind::Photo(i)));
            }
        }
        for (i, f) in self.folders.iter().enumerate() {
            if !f.archived && !f.minimized {
                refs.push((f.pinned, f.z, RefKind::Folder(i)));
            }
        }
        if refs.is_empty() {
            return false;
        }
        refs.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        let mut cx = start_x;
        let mut cy = start_y;
        let mut row_h = 0.0f32;
        for (_, _, r) in refs {
            let (w, h) = match r {
                RefKind::Note(i) => (self.notes[i].w, self.notes[i].h),
                RefKind::Photo(i) => (self.photos[i].w, self.photos[i].h),
                RefKind::Folder(i) => (self.folders[i].w, self.folders[i].h),
            };
            if cx > start_x && cx + w > limit_x {
                cx = start_x;
                cy += row_h + gap;
                row_h = 0.0;
            }
            let nx = safe_clamp(cx, start_x, limit_x - w);
            let ny = safe_clamp(cy, start_y, limit_y - h);
            match r {
                RefKind::Note(i) => {
                    self.notes[i].x = nx;
                    self.notes[i].y = ny;
                }
                RefKind::Photo(i) => {
                    self.photos[i].x = nx;
                    self.photos[i].y = ny;
                }
                RefKind::Folder(i) => {
                    self.folders[i].x = nx;
                    self.folders[i].y = ny;
                }
            }
            cx += w + gap;
            row_h = row_h.max(h);
        }
        true
    }

    // --- Workspaces / Multiple Boards ---
    pub fn workspace_tabs(&self) -> Vec<(String, String, bool)> {
        let mut tabs = Vec::with_capacity(1 + self.other_workspaces.len());
        tabs.push((
            self.active_workspace_id.clone(),
            self.active_workspace_name.clone(),
            true,
        ));
        for ws in &self.other_workspaces {
            tabs.push((ws.id.clone(), ws.name.clone(), false));
        }
        tabs.sort_by(|a, b| a.0.cmp(&b.0));
        tabs
    }

    pub fn switch_workspace(&mut self, target_id: &str) -> bool {
        if target_id == self.active_workspace_id {
            return false;
        }
        let Some(pos) = self.other_workspaces.iter().position(|w| w.id == target_id) else {
            return false;
        };
        let target = self.other_workspaces.remove(pos);
        let outgoing = WorkspaceData {
            id: std::mem::replace(&mut self.active_workspace_id, target.id),
            name: std::mem::replace(&mut self.active_workspace_name, target.name),
            tasks: std::mem::replace(&mut self.tasks, target.tasks),
            notes: std::mem::replace(&mut self.notes, target.notes),
            photos: std::mem::replace(&mut self.photos, target.photos),
            folders: std::mem::replace(&mut self.folders, target.folders),
            countdowns: std::mem::replace(&mut self.countdowns, target.countdowns),
            min_folders: std::mem::replace(&mut self.min_folders, target.min_folders),
            widgets: std::mem::replace(&mut self.widgets, target.widgets),
        };
        self.other_workspaces.push(outgoing);
        true
    }

    pub fn add_workspace(&mut self, name: String) -> String {
        let clean = if name.trim().is_empty() {
            format!("Board {}", self.other_workspaces.len() + 2)
        } else {
            name.trim().to_string()
        };
        let id = generate_id("ws");
        self.other_workspaces.push(WorkspaceData {
            id: id.clone(),
            name: clean,
            tasks: Vec::new(),
            notes: Vec::new(),
            photos: Vec::new(),
            folders: Vec::new(),
            countdowns: Vec::new(),
            widgets: Vec::new(),
            min_folders: vec![MinimizedFolder {
                id: generate_id("mf"),
                name: "Inbox".to_string(),
                color: NoteColor::Butter,
                expanded: true,
                x: None,
                y: None,
            }],
        });
        let _ = self.switch_workspace(&id);
        id
    }

    pub fn rename_workspace(&mut self, id: &str, name: String) -> bool {
        let clean = name.trim();
        if clean.is_empty() {
            return false;
        }
        if id == self.active_workspace_id {
            self.active_workspace_name = clean.to_string();
            return true;
        }
        if let Some(ws) = self.other_workspaces.iter_mut().find(|w| w.id == id) {
            ws.name = clean.to_string();
            return true;
        }
        false
    }

    pub fn delete_workspace(&mut self, id: &str) -> bool {
        if self.other_workspaces.is_empty() {
            return false;
        }
        if id == self.active_workspace_id {
            let next_id = self.other_workspaces[0].id.clone();
            self.switch_workspace(&next_id);
        }
        let before = self.other_workspaces.len();
        self.other_workspaces.retain(|w| w.id != id);
        self.other_workspaces.len() != before
    }
}

#[derive(Debug, Default)]
pub struct BoardHistory {
    undo_stack: Vec<Board>,
    redo_stack: Vec<Board>,
}

impl BoardHistory {
    const MAX_ENTRIES: usize = 40;

    pub fn push_snapshot(&mut self, board: &Board) {
        if self.undo_stack.last().map_or(false, |b| b == board) {
            return;
        }
        self.undo_stack.push(board.clone());
        if self.undo_stack.len() > Self::MAX_ENTRIES {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, current: &mut Board) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        let cur_snap = current.clone();
        self.redo_stack.push(cur_snap);
        *current = prev;
        true
    }

    pub fn redo(&mut self, current: &mut Board) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let cur_snap = current.clone();
        self.undo_stack.push(cur_snap);
        *current = next;
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }
}

static ID_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn generate_id(prefix: &str) -> String {
    use std::sync::atomic::Ordering;
    use std::time::{SystemTime, UNIX_EPOCH};
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{}{}_{:x}", prefix, ms, seq)
}

fn generate_unique_id(existing: &[&str], prefix: &str) -> String {
    use std::collections::HashSet;
    let set: HashSet<&str> = existing.iter().copied().collect();
    for _ in 0..100 {
        let id = generate_id(prefix);
        if !set.contains(id.as_str()) {
            return id;
        }
    }
    format!(
        "{}{}_{}",
        prefix,
        chrono::Utc::now().timestamp_millis(),
        ID_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}

// Helpers for tests
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_roundtrip() {
        for c in NoteColor::all() {
            let s = serde_json::to_string(c).unwrap();
            let de: NoteColor = serde_json::from_str(&s).unwrap();
            assert_eq!(*c, de);
        }
    }

    #[test]
    fn board_defaults_missing_fields() {
        let json = r#"{"tasks":[{"id":"t1","text":"hello"}]}"#;
        let board: Board = serde_json::from_str(json).unwrap();
        assert_eq!(board.version, 1);
        assert_eq!(board.title, "DeskBoard");
        assert_eq!(board.tasks.len(), 1);
        assert_eq!(board.tasks[0].done, false);
        assert_eq!(board.notes.len(), 0);
    }

    #[test]
    fn unknown_fields_ignored() {
        let json =
            r#"{"version":1,"title":"X","tasks":[],"notes":[],"extra":"field","nested":{"a":1}}"#;
        let board: Board = serde_json::from_str(json).unwrap();
        assert_eq!(board.title, "X");
    }

    #[test]
    fn toggle_task_works() {
        let mut b = Board::default_board();
        let id = b.tasks[0].id.clone();
        let before = b.tasks[0].done;
        b.toggle_task(&id);
        assert_ne!(b.tasks[0].done, before);
    }

    #[test]
    fn move_note_clamps() {
        let mut b = Board::default_board();
        let id = b.notes[0].id.clone();
        b.move_note(&id, 5000.0, 5000.0, Some((0.0, 0.0, 1000.0, 800.0)));
        let n = b.notes.iter().find(|n| n.id == id).unwrap();
        assert!(n.x + n.w <= 1000.0);
        assert!(n.y + n.h <= 800.0);
    }

    #[test]
    fn resize_minimum() {
        let mut b = Board::default_board();
        let id = b.notes[0].id.clone();
        b.resize_note(&id, 10.0, 10.0);
        let n = b.notes.iter().find(|n| n.id == id).unwrap();
        assert!(n.w >= 160.0);
        assert!(n.h >= 100.0);
    }

    #[test]
    fn z_bump() {
        let mut b = Board::default_board();
        let id = b.notes[0].id.clone();
        let max_before = b.notes.iter().map(|n| n.z).max().unwrap();
        // Ensure second is max
        b.bump_z(&id);
        let n = b.notes.iter().find(|n| n.id == id).unwrap();
        assert!(n.z > max_before || n.z == max_before);
    }

    #[test]
    fn incomplete_count() {
        let b = Board::default_board();
        assert_eq!(
            b.incomplete_task_count(),
            b.tasks.iter().filter(|t| !t.done).count()
        );
    }

    #[test]
    fn note_color_default() {
        let json = r#"{"version":1,"title":"t","tasks":[],"notes":[{"id":"n1","title":"hi"}]}"#;
        let b: Board = serde_json::from_str(json).unwrap();
        assert_eq!(b.notes[0].color, NoteColor::Butter);
        assert_eq!(b.notes[0].w, 260.0);
        assert_eq!(b.notes[0].h, 150.0);
        assert!(!b.notes[0].archived);
    }

    #[test]
    fn archive_toggle_and_roundtrip() {
        let mut b = Board::default_board();
        let id = b.notes[0].id.clone();
        assert!(!b.notes[0].archived);
        assert!(b.set_archived(&id, true));
        assert!(b.notes[0].archived);
        let json = serde_json::to_string(&b).unwrap();
        let de: Board = serde_json::from_str(&json).unwrap();
        assert!(de.notes[0].archived);
        assert!(b.toggle_archived(&id));
        assert!(!b.notes[0].archived);
    }

    #[test]
    fn tasks_archive_and_photos_roundtrip() {
        let mut b = Board::default_board();
        let tid = b.tasks[0].id.clone();
        assert!(b.toggle_task(&tid));
        assert!(b.tasks[0].completed_at.is_some());
        let archived_count = b.archive_completed_tasks();
        assert!(archived_count >= 1);
        assert!(b.tasks[0].archived);

        let pid = b.add_photo("C:\\temp\\pic.png".to_string(), Some((600.0, 200.0)));
        assert_eq!(b.photos.len(), 1);
        assert!(b.resize_photo(&pid, 50.0, 50.0));
        assert!(b.photos[0].w >= 140.0);
        assert!(b.photos[0].h >= 120.0);
        assert!(b.toggle_photo_archived(&pid));
        assert!(b.photos[0].archived);

        let nid = b.notes[0].id.clone();
        assert!(b.set_note_image(&nid, Some("C:\\temp\\note.jpg".to_string())));
        assert!(b.notes[0].h >= 220.0);
        let json = serde_json::to_string(&b).unwrap();
        let de: Board = serde_json::from_str(&json).unwrap();
        assert_eq!(de.photos.len(), 1);
        assert_eq!(
            de.notes[0].image_path.as_deref(),
            Some("C:\\temp\\note.jpg")
        );

        assert!(b.toggle_note_done(&nid));
        assert!(b.notes[0].done);
        let fid = b.add_folder("C:\\temp".to_string(), Some((540.0, 420.0)));
        assert_eq!(b.folders.len(), 1);
        assert!(b.toggle_folder_minimized(&fid));
        assert!(b.folders[0].minimized);
        assert!(b.toggle_folder_archived(&fid));
        assert!(b.folders[0].archived);
        assert!(!b.folders[0].minimized);
    }

    #[test]
    fn task_status_and_countdown_roundtrip() {
        let mut b = Board::default_board();
        let tid = b.tasks[1].id.clone();
        assert_eq!(b.tasks[1].effective_status(), TaskStatus::NotStarted);
        assert!(b.cycle_task_status(&tid));
        assert_eq!(b.tasks[1].effective_status(), TaskStatus::Started);
        assert!(!b.tasks[1].done);
        assert!(b.cycle_task_status(&tid));
        assert_eq!(b.tasks[1].effective_status(), TaskStatus::Completed);
        assert!(b.tasks[1].done);
        assert!(b.update_task_details(
            &tid,
            "Demo Ready".to_string(),
            Some("Dec 10, 5:00 PM".to_string()),
            Some(1_800_000_000),
            TaskStatus::Started,
        ));
        assert_eq!(b.tasks[1].effective_status(), TaskStatus::Started);
        assert_eq!(b.tasks[1].due_ts, Some(1_800_000_000));

        let cid = b.add_countdown(
            "GATE 2027".to_string(),
            Some("GATE Exam".to_string()),
            1_802_000_000,
            NoteColor::Blush,
            Some((560.0, 320.0)),
        );
        assert_eq!(b.countdowns.len(), 1);
        assert!(b.toggle_countdown_pinned(&cid));
        assert!(b.countdowns[0].pinned);
        assert!(b.change_countdown_color(&cid, NoteColor::Mint));
        let json = serde_json::to_string(&b).unwrap();
        let de: Board = serde_json::from_str(&json).unwrap();
        assert_eq!(de.countdowns.len(), 1);
        assert_eq!(de.countdowns[0].title, "GATE 2027");
        assert_eq!(de.countdowns[0].color, NoteColor::Mint);
    }

    #[test]
    fn checklist_task_reorder_sort_workspaces_undo_and_tidy() {
        let mut b = Board::default_board();
        let nid = b.add_note("Checklist".to_string(), None);
        {
            let n = b.notes.iter_mut().find(|n| n.id == nid).unwrap();
            n.body = "- [ ] First item\n- [x] Second item".to_string();
        }
        assert!(b.toggle_note_checklist_line(&nid, 0));
        assert!(b
            .notes
            .iter()
            .find(|n| n.id == nid)
            .unwrap()
            .body
            .starts_with("- [x] First item"));
        assert!(b.toggle_note_checklist_line(&nid, 1));
        assert!(b
            .notes
            .iter()
            .find(|n| n.id == nid)
            .unwrap()
            .body
            .contains("- [ ] Second item"));

        // Task reorder and sort
        let first_id = b.tasks[0].id.clone();
        let second_id = b.tasks[1].id.clone();
        assert!(b.move_task_relative(&first_id, 1));
        assert_eq!(b.tasks[1].id, first_id);
        b.tasks.iter_mut().find(|t| t.id == second_id).unwrap().pinned = true;
        b.sort_tasks_by_priority();
        assert_eq!(b.tasks[0].id, second_id);

        // Undo/Redo history
        let mut hist = BoardHistory::default();
        hist.push_snapshot(&b);
        let ws1 = b.active_workspace_id.clone();
        let original_title = b.active_workspace_name.clone();
        let ws2 = b.add_workspace("Work".to_string());
        assert_eq!(b.active_workspace_id, ws2);
        assert!(b.switch_workspace(&ws1));
        assert_eq!(b.active_workspace_name, original_title);
        assert!(b.rename_workspace(&ws2, "Career".to_string()));
        assert!(b
            .workspace_tabs()
            .iter()
            .any(|(id, name, _)| id == &ws2 && name == "Career"));
        assert!(b.delete_workspace(&ws2));
        assert!(hist.can_undo());
        assert!(hist.undo(&mut b));
        assert!(hist.can_redo());
        assert!(hist.redo(&mut b));

        // Tidy & safe clamp
        assert_eq!(safe_clamp(50.0, 100.0, 80.0), 100.0);
        assert_eq!(safe_clamp(f32::NAN, 10.0, 20.0), 10.0);
        assert!(b.tidy_pinboard(300.0, 100.0, 1100.0, 800.0));
    }

    #[test]
    fn validate_dedups_min_folders_and_fixes_nan() {
        let mut b = Board::default_board();
        let dup = b.min_folders[0].clone();
        b.min_folders.push(dup);
        b.notes[0].x = f32::NAN;
        b.notes[0].min_folder_id = Some("nonexistent-folder".to_string());
        b.validate();
        assert_eq!(
            b.min_folders
                .iter()
                .filter(|m| m.id == b.min_folders[0].id)
                .count(),
            1
        );
        assert!(b.notes[0].x.is_finite());
        assert!(b.notes[0].min_folder_id.is_none());
    }

    #[test]
    fn pro_json_roundtrips_through_core_untouched() {
        // Core must preserve Pro keys (widgets, onboarding, theme, opacity,
        // workspaces) on load/save without Pro UI (edition contract).
        let json = r#"{
            "version": 1, "title": "Pro Board",
            "active_workspace_id": "ws-main", "active_workspace_name": "Main",
            "tasks": [], "notes": [],
            "theme": "dark", "board_opacity": 0.85, "snap_to_grid": true,
            "onboarding_completed": true,
            "widgets": [{
                "id": "w-1", "kind": "github_prs", "title": "rust PRs",
                "color": "sky", "x": 10.0, "y": 10.0, "w": 300.0, "h": 200.0,
                "z": 1, "collapsed": false, "pinned": false, "minimized": false,
                "archived": false, "min_folder_id": null,
                "config": {"kind": "github_prs", "repo_slug": "rust-lang/rust",
                           "filter": "open", "max_items": 8,
                           "credential_key": "DeskBoard/GitHubPAT/default"},
                "last_fetched_ts": 0, "last_error": null
            }],
            "other_workspaces": [{
                "id": "ws-2", "name": "Side", "tasks": [], "notes": [],
                "photos": [], "folders": [], "countdowns": [], "min_folders": [],
                "widgets": [{
                    "id": "w-2", "kind": "study_links", "title": "Docs",
                    "color": "butter", "x": 0.0, "y": 0.0, "w": 220.0,
                    "h": 140.0, "z": 0, "collapsed": false, "pinned": false,
                    "minimized": false, "archived": false, "min_folder_id": null,
                    "config": {"kind": "study_links", "links": [
                        {"label": "Rust", "url": "https://doc.rust-lang.org"}
                    ]},
                    "last_fetched_ts": 0, "last_error": null
                }]
            }]
        }"#;
        let board: Board = serde_json::from_str(json).unwrap();
        assert!(board.onboarding_completed);
        assert_eq!(board.widgets.len(), 1);
        assert_eq!(board.widgets[0].kind, WidgetKind::GitHubPrs);
        // No PAT materializes in the parsed board beyond the key name.
        let reser = serde_json::to_string(&board).unwrap();
        assert!(!reser.contains("ghp_"));
        assert!(reser.contains("DeskBoard/GitHubPAT/default"));
        let de: Board = serde_json::from_str(&reser).unwrap();
        assert_eq!(de.widgets.len(), 1);
        assert_eq!(de.other_workspaces.len(), 1);
        assert_eq!(de.other_workspaces[0].widgets.len(), 1);
        assert_eq!(
            de.other_workspaces[0].widgets[0].kind,
            WidgetKind::StudyLinks
        );
    }

    #[test]
    fn widget_validation_rules_hold() {
        // id/kind/geometry validation (data-model).
        let mut w = WidgetInstance::new(
            WidgetKind::GitHubPrs,
            "t".to_string(),
            WidgetConfig::GitHubPrs {
                repo_slug: "rust-lang/rust".to_string(),
                filter: GitHubPrFilter::Open,
                max_items: 99,
                credential_key: None,
            },
        );
        w.id = String::new();
        w.w = 10.0;
        w.validate_instance().unwrap();
        assert!(!w.id.is_empty());
        assert!(w.w >= 240.0 && w.h >= 150.0);
        assert_eq!(w.kind, WidgetKind::GitHubPrs);
        if let WidgetConfig::GitHubPrs { max_items, .. } = w.config {
            assert_eq!(max_items, 12);
        } else {
            panic!("expected github_prs config");
        }

        // repo_slug / handle / url validation.
        assert!(WidgetConfig::GitHubPrs {
            repo_slug: "bad-slug".to_string(),
            filter: GitHubPrFilter::Open,
            max_items: 5,
            credential_key: None,
        }
        .validate_for_fetch()
        .is_err());
        assert!(WidgetConfig::Codeforces {
            handle: "   ".to_string(),
            show_contests: true,
            show_recent_submissions: true,
        }
        .validate_for_fetch()
        .is_err());
        assert!(WidgetConfig::Codeforces {
            handle: "tourist".to_string(),
            show_contests: true,
            show_recent_submissions: true,
        }
        .validate_for_fetch()
        .is_ok());
        assert!(!StudyLinkItem::validate_url("ftp://example.com/x"));
        assert!(StudyLinkItem::validate_url("https://example.com/x"));

        // Legacy leetcode migration.
        let mut b = Board::default();
        b.leetcode_username = Some("alex".to_string());
        b.migrate_legacy_leetcode();
        assert_eq!(b.widgets.len(), 1);
        assert_eq!(b.widgets[0].kind, WidgetKind::LeetCode);
        b.migrate_legacy_leetcode();
        assert_eq!(b.widgets.len(), 1);

        // Workspace switch swaps widget sets (per-workspace isolation).
        let mut board = Board::default();
        board.widgets.push(WidgetInstance::new(
            WidgetKind::StudyLinks,
            "main card".to_string(),
            WidgetConfig::StudyLinks { links: Vec::new() },
        ));
        let ws = board.add_workspace("Second".to_string());
        assert!(board.widgets.is_empty());
        let back_id = board.other_workspaces[0].id.clone();
        assert!(board.switch_workspace(&back_id));
        assert_eq!(board.widgets.len(), 1);
        let _ = ws;
    }
}
