use crate::leetcode::{
    format_daily_display_date, format_short_date, DailyStatus, LeetCodeSnapshot,
};
use crate::model::{
    Board, BoardPhoto, BoardTheme, CountdownWidget, FolderPin, Note, NoteColor, PhotoStyle,
    ResizeEdge, Task, TaskStatus, ThemePalette,
};
#[cfg(feature = "pro-ui")]
use crate::model::WidgetInstance;
use chrono::{Local, TimeZone};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::{Interface, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{BOOL, GENERIC_READ, HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_REGULAR,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_RANGE, DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapScaler, IWICBitmapSource,
    IWICFormatConverter, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardView {
    Active,
    Archives,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropHighlight {
    Board,
    Note(String),
    Photo(String),
    Rack,
    MinFolder(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RackItemKind {
    Note,
    Photo,
    Folder,
    Countdown,
}

#[derive(Debug, Clone)]
pub struct FileSlot {
    pub kind: RackItemKind,
    pub id: String,
    pub title: String,
    pub color_hex: u32,
    pub badge_hex: u32,
    pub stagger_idx: usize,
    pub rect: D2D_RECT_F,
    pub close_rect: D2D_RECT_F,
}

#[derive(Debug, Clone)]
pub struct FolderBlock {
    pub folder_id: Option<String>,
    pub name: String,
    pub color: NoteColor,
    pub expanded: bool,
    pub count: usize,
    pub rect: D2D_RECT_F,
    pub header_rect: D2D_RECT_F,
    pub toggle_rect: D2D_RECT_F,
    pub menu_rect: D2D_RECT_F,
    pub slots: Vec<FileSlot>,
}

pub struct RackLayout {
    pub new_folder_rect: D2D_RECT_F,
    pub blocks: Vec<FolderBlock>,
}

pub struct LeetCodeLayout {
    pub rect: D2D_RECT_F,
    pub header_rect: D2D_RECT_F,
    pub collapse_rect: D2D_RECT_F,
    pub username_rect: D2D_RECT_F,
    pub refresh_rect: D2D_RECT_F,
    pub menu_rect: D2D_RECT_F,
    pub daily_rect: D2D_RECT_F,
}

pub struct HeaderCountdownSlot {
    pub id: String,
    pub rect: D2D_RECT_F,
    pub close_rect: D2D_RECT_F,
}

pub struct HeaderButtons {
    pub add_note: D2D_RECT_F,
    pub add_task: D2D_RECT_F,
    pub add_photo: D2D_RECT_F,
    pub add_folder: D2D_RECT_F,
    pub add_countdown: D2D_RECT_F,
    pub search: D2D_RECT_F,
    pub pomodoro: D2D_RECT_F,
    pub archives: D2D_RECT_F,
    /// Pro-only Settings & Widget Gallery Hub gear (zero rect in Core builds).
    #[cfg(feature = "pro-ui")]
    pub settings: D2D_RECT_F,
}

/// Edition gate: Pro-only header buttons (folder, timer, search, Pomodoro),
/// workspace tabs, the Settings gear and live widgets render and hit-test
/// only when `deskboard-core` is built with the `pro-ui` feature
/// (enabled by `apps/deskboard-pro`). Core builds keep notes, checklists,
/// tasks, photos and Archives active.
pub const PRO_HEADER_UI: bool = cfg!(feature = "pro-ui");

/// Zero-area rect used for Pro-only controls in Core builds.
pub fn zero_rect() -> D2D_RECT_F {
    D2D_RECT_F {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    }
}

#[derive(Debug, Clone)]
pub struct WorkspaceTabSlot {
    pub id: String,
    pub name: String,
    pub active: bool,
    pub rect: D2D_RECT_F,
}

#[derive(Debug, Clone)]
pub struct TagChipSlot {
    pub tag: Option<String>,
    pub label: String,
    pub rect: D2D_RECT_F,
}

#[derive(Debug, Clone)]
pub struct PomodoroDisplay {
    pub running: bool,
    pub is_break: bool,
    pub remaining_secs: u32,
    pub sessions_done: u32,
}

impl Default for PomodoroDisplay {
    fn default() -> Self {
        Self {
            running: false,
            is_break: false,
            remaining_secs: 25 * 60,
            sessions_done: 0,
        }
    }
}

pub struct RenderState<'a> {
    pub date_str: &'a str,
    pub view: BoardView,
    pub show_archived: bool,
    pub drop_highlight: Option<&'a DropHighlight>,
    pub note_scrolls: &'a HashMap<String, f32>,
    pub hovered_resize: Option<&'a (String, ResizeEdge)>,
    pub editing_note_id: Option<&'a str>,
    pub editing_task_id: Option<&'a str>,
    pub leetcode_loading: bool,
    pub task_scroll: f32,
    pub archive_task_scroll: f32,
    pub archive_card_scroll: f32,
    pub active_tag_filter: Option<&'a str>,
    pub pomodoro: &'a PomodoroDisplay,
    pub paused: bool,
    pub snap_guides: Option<(f32, f32)>,
}

const BG: u32 = 0xF8FAF5;
const TEXT: u32 = 0x191C1A;
const MUTED: u32 = 0x404943;
const PRIMARY: u32 = 0x054F33;
const OUTLINE: u32 = 0xBFC9C1;

pub fn parse_checklist_line(line: &str) -> Option<(bool, &str)> {
    let trimmed = line.trim_start();
    if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
        Some((false, rest))
    } else if let Some(rest) = trimmed
        .strip_prefix("- [x] ")
        .or_else(|| trimmed.strip_prefix("- [X] "))
    {
        Some((true, rest))
    } else if let Some(rest) = trimmed.strip_prefix("[ ] ") {
        Some((false, rest))
    } else if let Some(rest) = trimmed
        .strip_prefix("[x] ")
        .or_else(|| trimmed.strip_prefix("[X] "))
    {
        Some((true, rest))
    } else {
        None
    }
}

pub fn note_has_checklist(note: &Note) -> bool {
    note.body.lines().any(|l| parse_checklist_line(l).is_some())
}

fn color_f(hex: u32, alpha: f32) -> D2D1_COLOR_F {
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r, g, b, a: alpha }
}
fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}
fn wide_slice(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().collect()
}

thread_local! {
    static MEASURE_DWRITE: RefCell<Option<IDWriteFactory>> = const { RefCell::new(None) };
}

fn measure_wrapped_height(text: &str, max_width: f32, font_size: f32, semi_bold: bool) -> f32 {
    if text.trim().is_empty() {
        return font_size * 1.35;
    }
    let w = max_width.max(20.0);
    let measured = MEASURE_DWRITE.with(|cell| {
        let mut guard = cell.borrow_mut();
        if guard.is_none() {
            unsafe {
                *guard = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok();
            }
        }
        let dwrite = guard.as_ref()?;
        unsafe {
            let family = wide("Segoe UI");
            let locale = wide("en-us");
            let weight = if semi_bold {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_REGULAR
            };
            let fmt = dwrite
                .CreateTextFormat(
                    PCWSTR(family.as_ptr()),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    windows::Win32::Graphics::DirectWrite::DWRITE_FONT_STRETCH_NORMAL,
                    font_size,
                    PCWSTR(locale.as_ptr()),
                )
                .ok()?;
            let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            let slice = wide_slice(text);
            let tl = dwrite.CreateTextLayout(&slice, &fmt, w, 4096.0).ok()?;
            let mut metrics = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
            tl.GetMetrics(&mut metrics).ok()?;
            Some(metrics.height)
        }
    });
    measured.unwrap_or_else(|| {
        let chars_per_line = (w / (font_size * 0.55)).max(1.0);
        let lines = (text.chars().count() as f32 / chars_per_line)
            .ceil()
            .max(1.0);
        lines * font_size * 1.35
    })
}

pub struct Layout {
    pub dpi: f32,
    pub scale: f32,
    pub window_w: f32,
    pub window_h: f32,
    pub outer_margin: f32,
    pub board_corner: f32,
    pub header_h: f32,
    pub content_gap: f32,
    pub task_col_w: f32,
    pub content_pad: f32,
    pub grid_spacing: f32,
    pub task_row_h: f32,
    pub task_gap: f32,
    pub note_handle: f32,
}
impl Layout {
    pub fn new(window_w: i32, window_h: i32, dpi: u32) -> Self {
        let scale = dpi as f32 / 96.0;
        let win_w = window_w as f32;
        let win_h = window_h as f32;
        let task_col_w = (win_w * 0.30).max(280.0 * scale);
        Self {
            dpi: dpi as f32,
            scale,
            window_w: win_w,
            window_h: win_h,
            outer_margin: 16.0 * scale,
            board_corner: 12.0 * scale,
            header_h: 82.0 * scale,
            content_gap: 16.0 * scale,
            task_col_w,
            content_pad: 24.0 * scale,
            grid_spacing: 20.0 * scale,
            task_row_h: 64.0 * scale,
            task_gap: 12.0 * scale,
            note_handle: 18.0 * scale,
        }
    }
    pub fn board_rect(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.outer_margin,
            top: self.outer_margin,
            right: self.window_w - self.outer_margin,
            bottom: self.window_h - self.outer_margin,
        }
    }
    pub fn header_rect(&self) -> D2D_RECT_F {
        let b = self.board_rect();
        D2D_RECT_F {
            left: b.left + self.content_pad,
            top: b.top + self.content_pad,
            right: b.right - self.content_pad,
            bottom: b.top + self.content_pad + self.header_h,
        }
    }
    pub fn content_rect(&self) -> D2D_RECT_F {
        let b = self.board_rect();
        let hdr = self.header_rect();
        D2D_RECT_F {
            left: b.left + self.content_pad,
            top: hdr.bottom + self.content_gap,
            right: b.right - self.content_pad,
            bottom: b.bottom - self.content_pad,
        }
    }
    pub fn task_column_rect(&self) -> D2D_RECT_F {
        let c = self.content_rect();
        D2D_RECT_F {
            left: c.left,
            top: c.top,
            right: c.left + self.task_col_w,
            bottom: c.bottom,
        }
    }
    pub fn pinboard_rect(&self) -> D2D_RECT_F {
        let c = self.content_rect();
        let t = self.task_column_rect();
        D2D_RECT_F {
            left: t.right + self.content_gap,
            top: c.top,
            right: c.right,
            bottom: c.bottom,
        }
    }
    pub fn task_row_rect(&self, index: usize) -> D2D_RECT_F {
        let col = self.task_column_rect();
        let top = col.top + index as f32 * (self.task_row_h + self.task_gap);
        D2D_RECT_F {
            left: col.left,
            top,
            right: col.right,
            bottom: top + self.task_row_h,
        }
    }
    pub fn task_row_rect_for_task(&self, task: &Task, top: f32) -> D2D_RECT_F {
        let s = self.scale;
        let col = self.task_column_rect();
        let text_left = col.left + 40.0 * s;
        let buttons_w = 8.0 * s + 4.0 * 20.0 * s + 3.0 * 4.0 * s + 8.0 * s;
        let text_right = (col.right - buttons_w).max(text_left + 40.0 * s);
        let text_h = measure_wrapped_height(&task.text, text_right - text_left, 15.0 * s, true)
            .max(20.0 * s);
        let row_h = (8.0 * s + text_h + 8.0 * s + 22.0 * s + 8.0 * s).max(self.task_row_h);
        D2D_RECT_F {
            left: col.left,
            top,
            right: col.right,
            bottom: top + row_h,
        }
    }
    pub fn task_row_rects(&self, board: &Board, show_archived: bool) -> Vec<(String, D2D_RECT_F)> {
        self.task_row_rects_scrolled(board, show_archived, 0.0).0
    }
    pub fn task_row_rects_scrolled(
        &self,
        board: &Board,
        show_archived: bool,
        scroll_y: f32,
    ) -> (Vec<(String, D2D_RECT_F)>, f32) {
        let col = self.task_column_rect();
        let active_tasks = ordered_active_tasks(board, show_archived);
        let mut all_rows: Vec<(String, D2D_RECT_F)> = Vec::with_capacity(active_tasks.len());
        let mut y = col.top;
        for task in active_tasks {
            let row = self.task_row_rect_for_task(task, y);
            y = row.bottom + self.task_gap;
            all_rows.push((task.id.clone(), row));
        }
        let total_h = if all_rows.is_empty() {
            0.0
        } else {
            y - self.task_gap - col.top
        };
        let view_h = (col.bottom - col.top).max(10.0);
        let max_scroll = (total_h - view_h).max(0.0);
        let s = scroll_y.clamp(0.0, max_scroll);
        let visible = all_rows
            .into_iter()
            .filter_map(|(id, mut r)| {
                r.top -= s;
                r.bottom -= s;
                if r.bottom <= col.top || r.top >= col.bottom {
                    None
                } else {
                    Some((id, r))
                }
            })
            .collect();
        (visible, max_scroll)
    }
    pub fn checkbox_rect(&self, row: D2D_RECT_F) -> D2D_RECT_F {
        let size = 18.0 * self.scale;
        let top = row.top + 11.0 * self.scale;
        D2D_RECT_F {
            left: row.left + 12.0 * self.scale,
            top,
            right: row.left + 12.0 * self.scale + size,
            bottom: top + size,
        }
    }
    pub fn task_status_pill_rect(&self, row: D2D_RECT_F) -> D2D_RECT_F {
        let s = self.scale;
        let cb = self.checkbox_rect(row);
        D2D_RECT_F {
            left: cb.right + 10.0 * s,
            top: row.bottom - 28.0 * s,
            right: cb.right + 86.0 * s,
            bottom: row.bottom - 8.0 * s,
        }
    }
    pub fn note_rect(&self, note: &Note) -> D2D_RECT_F {
        D2D_RECT_F {
            left: note.x * self.scale,
            top: note.y * self.scale,
            right: note.x * self.scale + note.w * self.scale,
            bottom: note.y * self.scale + note.h * self.scale,
        }
    }
    pub fn photo_rect(&self, photo: &BoardPhoto) -> D2D_RECT_F {
        D2D_RECT_F {
            left: photo.x * self.scale,
            top: photo.y * self.scale,
            right: photo.x * self.scale + photo.w * self.scale,
            bottom: photo.y * self.scale + photo.h * self.scale,
        }
    }
    pub fn folder_rect(&self, folder: &FolderPin) -> D2D_RECT_F {
        D2D_RECT_F {
            left: folder.x * self.scale,
            top: folder.y * self.scale,
            right: folder.x * self.scale + folder.w * self.scale,
            bottom: folder.y * self.scale + folder.h * self.scale,
        }
    }
    pub fn countdown_rect(&self, countdown: &CountdownWidget) -> D2D_RECT_F {
        D2D_RECT_F {
            left: countdown.x * self.scale,
            top: countdown.y * self.scale,
            right: countdown.x * self.scale + countdown.w * self.scale,
            bottom: countdown.y * self.scale + countdown.h * self.scale,
        }
    }
    /// Pro widget card rect (collapsed/minimized cards shrink to a title bar).
    #[cfg(feature = "pro-ui")]
    pub fn widget_rect(&self, w: &WidgetInstance) -> D2D_RECT_F {
        let h = if w.collapsed || w.minimized {
            44.0
        } else {
            w.h
        };
        D2D_RECT_F {
            left: w.x * self.scale,
            top: w.y * self.scale,
            right: w.x * self.scale + w.w * self.scale,
            bottom: w.y * self.scale + h * self.scale,
        }
    }
    /// Pro widget chrome buttons: (menu, collapse, close).
    #[cfg(feature = "pro-ui")]
    pub fn widget_chrome_rects(&self, w: &WidgetInstance) -> (D2D_RECT_F, D2D_RECT_F, D2D_RECT_F) {
        let r = self.widget_rect(w);
        let s = self.scale;
        let btn = 22.0 * s;
        let top = r.top + 11.0 * s;
        let close = D2D_RECT_F {
            left: r.right - 8.0 * s - btn,
            top,
            right: r.right - 8.0 * s,
            bottom: top + btn,
        };
        let collapse = D2D_RECT_F {
            left: close.left - 4.0 * s - btn,
            top,
            right: close.left - 4.0 * s,
            bottom: top + btn,
        };
        let menu = D2D_RECT_F {
            left: collapse.left - 4.0 * s - btn,
            top,
            right: collapse.left - 4.0 * s,
            bottom: top + btn,
        };
        (menu, collapse, close)
    }
    /// Returns the top header action button rects.
    pub fn header_buttons(&self) -> HeaderButtons {
        let hdr = self.header_rect();
        let h = 30.0 * self.scale;
        let top = hdr.top + 8.0 * self.scale;
        let bottom = top + h;
        let gap = 6.0 * self.scale;

        let archives_w = 108.0 * self.scale;
        let archives = D2D_RECT_F {
            left: hdr.right - archives_w,
            top,
            right: hdr.right,
            bottom,
        };
        if !PRO_HEADER_UI {
            // Core layout: only note / task / photo / archives entry points.
            // Pro-only controls collapse to zero rects (never drawn, never hit).
            let photo_w = 68.0 * self.scale;
            let add_photo = D2D_RECT_F {
                left: archives.left - gap - photo_w,
                top,
                right: archives.left - gap,
                bottom,
            };
            let task_w = 62.0 * self.scale;
            let add_task = D2D_RECT_F {
                left: add_photo.left - gap - task_w,
                top,
                right: add_photo.left - gap,
                bottom,
            };
            let note_w = 62.0 * self.scale;
            let add_note = D2D_RECT_F {
                left: add_task.left - gap - note_w,
                top,
                right: add_task.left - gap,
                bottom,
            };
            return HeaderButtons {
                add_note,
                add_task,
                add_photo,
                add_folder: zero_rect(),
                add_countdown: zero_rect(),
                search: zero_rect(),
                pomodoro: zero_rect(),
                archives,
                #[cfg(feature = "pro-ui")]
                settings: zero_rect(),
            };
        }
        let settings_w = 84.0 * self.scale;
        let settings = D2D_RECT_F {
            left: archives.left - gap - settings_w,
            top,
            right: archives.left - gap,
            bottom,
        };
        let search_w = 68.0 * self.scale;
        let search = D2D_RECT_F {
            left: settings.left - gap - search_w,
            top,
            right: settings.left - gap,
            bottom,
        };
        let pomo_w = 88.0 * self.scale;
        let pomodoro = D2D_RECT_F {
            left: search.left - gap - pomo_w,
            top,
            right: search.left - gap,
            bottom,
        };
        let countdown_w = 92.0 * self.scale;
        let add_countdown = D2D_RECT_F {
            left: pomodoro.left - gap - countdown_w,
            top,
            right: pomodoro.left - gap,
            bottom,
        };
        let folder_w = 72.0 * self.scale;
        let add_folder = D2D_RECT_F {
            left: add_countdown.left - gap - folder_w,
            top,
            right: add_countdown.left - gap,
            bottom,
        };
        let photo_w = 68.0 * self.scale;
        let add_photo = D2D_RECT_F {
            left: add_folder.left - gap - photo_w,
            top,
            right: add_folder.left - gap,
            bottom,
        };
        let task_w = 62.0 * self.scale;
        let add_task = D2D_RECT_F {
            left: add_photo.left - gap - task_w,
            top,
            right: add_photo.left - gap,
            bottom,
        };
        let note_w = 62.0 * self.scale;
        let add_note = D2D_RECT_F {
            left: add_task.left - gap - note_w,
            top,
            right: add_task.left - gap,
            bottom,
        };
        HeaderButtons {
            add_note,
            add_task,
            add_photo,
            add_folder,
            add_countdown,
            search,
            pomodoro,
            archives,
            #[cfg(feature = "pro-ui")]
            settings,
        }
    }
    pub fn header_workspace_tabs(&self, board: &Board) -> (Vec<WorkspaceTabSlot>, D2D_RECT_F) {
        if !PRO_HEADER_UI {
            // Core builds ship a single workspace with no tab strip.
            return (Vec::new(), zero_rect());
        }
        let s = self.scale;
        let hdr = self.header_rect();
        let hb = self.header_buttons();
        let top = hdr.top + 48.0 * s;
        let bottom = hdr.top + 72.0 * s;
        let max_right = (hb.archives.right).max(hdr.left + 320.0 * s);
        let mut x = hdr.left + 216.0 * s;
        let mut slots = Vec::new();
        for (id, name, active) in board.workspace_tabs() {
            let text_w = (name.chars().count() as f32 * 7.2 * s + 22.0 * s).clamp(58.0 * s, 130.0 * s);
            if x + text_w + 30.0 * s > max_right {
                break;
            }
            slots.push(WorkspaceTabSlot {
                id,
                name,
                active,
                rect: D2D_RECT_F {
                    left: x,
                    top,
                    right: x + text_w,
                    bottom,
                },
            });
            x += text_w + 6.0 * s;
        }
        let add_ws = D2D_RECT_F {
            left: x,
            top,
            right: (x + 26.0 * s).min(max_right),
            bottom,
        };
        (slots, add_ws)
    }
    pub fn header_countdown_overflow_rect(&self, board: &Board) -> Option<D2D_RECT_F> {
        let (cd_slots, overflow) = self.header_countdown_slots(board);
        if overflow == 0 {
            return None;
        }
        let last = cd_slots.last()?;
        let s = self.scale;
        Some(D2D_RECT_F {
            left: last.rect.right + 6.0 * s,
            top: last.rect.top + 10.0 * s,
            right: last.rect.right + 36.0 * s,
            bottom: last.rect.top + 38.0 * s,
        })
    }
    pub fn pinboard_tag_chips(&self, board: &Board) -> Vec<TagChipSlot> {
        let tags = board.all_tags();
        if tags.is_empty() {
            return Vec::new();
        }
        let s = self.scale;
        let pb = self.pinboard_rect();
        let rl = self.build_rack_layout(board);
        let max_r = (rl.new_folder_rect.left - 10.0 * s).max(pb.left + 120.0 * s);
        let top = pb.top + 2.0 * s;
        let bottom = pb.top + 24.0 * s;
        let mut x = pb.left + 4.0 * s;
        let mut out = Vec::new();
        let all_w = 42.0 * s;
        out.push(TagChipSlot {
            tag: None,
            label: "All".to_string(),
            rect: D2D_RECT_F {
                left: x,
                top,
                right: x + all_w,
                bottom,
            },
        });
        x += all_w + 6.0 * s;
        for tag in tags {
            let w = (tag.chars().count() as f32 * 6.8 * s + 18.0 * s).clamp(46.0 * s, 128.0 * s);
            if x + w > max_r {
                break;
            }
            out.push(TagChipSlot {
                tag: Some(tag.clone()),
                label: format!("#{tag}"),
                rect: D2D_RECT_F {
                    left: x,
                    top,
                    right: x + w,
                    bottom,
                },
            });
            x += w + 6.0 * s;
        }
        out
    }
    /// Computes responsive horizontal countdown card slots in the top header
    /// between the date block and the header action buttons.
    /// Returns `(slots, hidden_overflow_count)`.
    pub fn header_countdown_slots(&self, board: &Board) -> (Vec<HeaderCountdownSlot>, usize) {
        let s = self.scale;
        let hdr = self.header_rect();
        let hb = self.header_buttons();
        let active: Vec<&CountdownWidget> = board
            .countdowns
            .iter()
            .filter(|c| !c.archived && !c.minimized)
            .collect();
        if active.is_empty() {
            return (Vec::new(), 0);
        }
        let strip_left = hdr.left + 216.0 * s;
        let strip_right = hb.add_note.left - 14.0 * s;
        let avail_w = strip_right - strip_left;
        let min_card_w = 128.0 * s;
        let max_card_w = 204.0 * s;
        let gap = 10.0 * s;
        if avail_w < min_card_w {
            return (Vec::new(), active.len());
        }

        let mut max_fit = ((avail_w + gap) / (min_card_w + gap)).floor() as usize;
        max_fit = max_fit.max(1);
        let mut shown = active.len().min(max_fit);
        let mut usable_w = avail_w;
        if shown < active.len() {
            let overflow_reserve = 38.0 * s;
            usable_w = (avail_w - overflow_reserve).max(0.0);
            let fit_with_badge = ((usable_w + gap) / (min_card_w + gap)).floor() as usize;
            shown = active.len().min(fit_with_badge.max(1));
        }

        let card_w = ((usable_w - gap * (shown.saturating_sub(1) as f32)) / shown as f32)
            .clamp(min_card_w, max_card_w);
        let card_h = 44.0 * s;
        let top = hdr.top + 2.0 * s;
        let bottom = top + card_h;

        let mut slots = Vec::with_capacity(shown);
        for (idx, cd) in active.iter().take(shown).enumerate() {
            let left = strip_left + idx as f32 * (card_w + gap);
            let right = left + card_w;
            let rect = D2D_RECT_F {
                left,
                top,
                right,
                bottom,
            };
            let close_sz = 14.0 * s;
            let close_rect = D2D_RECT_F {
                left: right - 6.0 * s - close_sz,
                top: top + 5.0 * s,
                right: right - 6.0 * s,
                bottom: top + 5.0 * s + close_sz,
            };
            slots.push(HeaderCountdownSlot {
                id: cd.id.clone(),
                rect,
                close_rect,
            });
        }
        let overflow = active.len().saturating_sub(shown);
        (slots, overflow)
    }
    /// Returns `(clock_rect, pin_rect, archive_rect, close_rect)` at the top-right edge of a task row.
    pub fn task_row_buttons(
        &self,
        row: D2D_RECT_F,
    ) -> (D2D_RECT_F, D2D_RECT_F, D2D_RECT_F, D2D_RECT_F) {
        let size = 20.0 * self.scale;
        let gap = 4.0 * self.scale;
        let pad_right = 8.0 * self.scale;
        let top = row.top + 9.0 * self.scale;
        let bottom = top + size;
        let close = D2D_RECT_F {
            left: row.right - pad_right - size,
            top,
            right: row.right - pad_right,
            bottom,
        };
        let archive = D2D_RECT_F {
            left: close.left - gap - size,
            top,
            right: close.left - gap,
            bottom,
        };
        let pin = D2D_RECT_F {
            left: archive.left - gap - size,
            top,
            right: archive.left - gap,
            bottom,
        };
        let clock = D2D_RECT_F {
            left: pin.left - gap - size,
            top,
            right: pin.left - gap,
            bottom,
        };
        (clock, pin, archive, close)
    }
    pub fn task_text_rect(&self, row: D2D_RECT_F) -> D2D_RECT_F {
        let s = self.scale;
        let cb = self.checkbox_rect(row);
        let (t_clock, _, _, _) = self.task_row_buttons(row);
        let text_right = (t_clock.left - 8.0 * s).max(cb.right + 30.0 * s);
        D2D_RECT_F {
            left: cb.right + 10.0 * s,
            top: row.top + 8.0 * s,
            right: text_right,
            bottom: (row.bottom - 34.0 * s).max(row.top + 28.0 * s),
        }
    }
    pub fn note_title_rect(&self, note: &Note) -> D2D_RECT_F {
        let s = self.scale;
        let rect = self.note_rect(note);
        let pin_rect = self.note_pin_rect(rect);
        let title_right = pin_rect.left - 6.0 * s;
        D2D_RECT_F {
            left: rect.left + 12.0 * s,
            top: rect.top + 8.0 * s,
            right: title_right.max(rect.left + 24.0 * s),
            bottom: rect.top + 30.0 * s,
        }
    }
    pub fn note_body_viewport(&self, note: &Note) -> D2D_RECT_F {
        let s = self.scale;
        let rect = self.note_rect(note);
        let has_footer = note.tag.is_some() || note.show_mark_done || note.done;
        let footer_reserve = if has_footer { 36.0 * s } else { 10.0 * s };
        let body_bottom = (rect.bottom - footer_reserve).max(rect.top + 36.0 * s);
        let mut body_top = rect.top + 34.0 * s;
        if note.image_path.is_some() {
            let avail_h = body_bottom - body_top;
            let img_h = if note.body.trim().is_empty() && note.shortcuts.is_empty() {
                avail_h.max(40.0 * s)
            } else {
                (avail_h * 0.56).max(52.0 * s)
            };
            body_top = (body_top + img_h).min(body_bottom) + 6.0 * s;
        }
        D2D_RECT_F {
            left: rect.left + 12.0 * s,
            top: body_top,
            right: (rect.right - 16.0 * s).max(rect.left + 32.0 * s),
            bottom: body_bottom,
        }
    }
    pub fn note_max_scroll(&self, note: &Note) -> f32 {
        if !note.shortcuts.is_empty() {
            return 0.0;
        }
        let vp = self.note_body_viewport(note);
        let view_h = (vp.bottom - vp.top).max(12.0);
        let view_w = (vp.right - vp.left).max(20.0);
        let content_h = if note_has_checklist(note) {
            note.body.lines().count().max(1) as f32 * 22.0 * self.scale
        } else {
            measure_wrapped_height(&note.body, view_w, 14.0 * self.scale, false)
        };
        (content_h - view_h).max(0.0)
    }
    pub fn note_checklist_hits(&self, note: &Note, scroll_y: f32) -> Vec<(usize, D2D_RECT_F)> {
        if !note.shortcuts.is_empty() || !note_has_checklist(note) {
            return Vec::new();
        }
        let s = self.scale;
        let vp = self.note_body_viewport(note);
        let max_s = self.note_max_scroll(note);
        let clamped_scroll = scroll_y.clamp(0.0, max_s);
        let row_h = 22.0 * s;
        let box_sz = 13.0 * s;
        let mut hits = Vec::new();
        for (idx, line) in note.body.lines().enumerate() {
            if parse_checklist_line(line).is_some() {
                let top = vp.top + idx as f32 * row_h - clamped_scroll;
                let bottom = top + row_h;
                if bottom > vp.top && top < vp.bottom {
                    hits.push((
                        idx,
                        D2D_RECT_F {
                            left: vp.left,
                            top: top + (row_h - box_sz) * 0.5 - 2.0 * s,
                            right: vp.left + box_sz + 8.0 * s,
                            bottom: top + (row_h + box_sz) * 0.5 + 2.0 * s,
                        },
                    ));
                }
            }
        }
        hits
    }
    pub fn hit_test_note_resize_edge(
        &self,
        rect: D2D_RECT_F,
        lx: f32,
        ly: f32,
    ) -> Option<ResizeEdge> {
        let s = self.scale;
        let pad = 7.0 * s;
        let corner = 11.0 * s;
        let near_l = lx <= rect.left + pad;
        let near_r = lx >= rect.right - pad;
        let near_t = ly <= rect.top + pad;
        let near_b = ly >= rect.bottom - pad;
        if (lx <= rect.left + corner && ly <= rect.top + corner) || (near_l && near_t) {
            return Some(ResizeEdge::TopLeft);
        }
        if (lx >= rect.right - corner && ly <= rect.top + corner) || (near_r && near_t) {
            return Some(ResizeEdge::TopRight);
        }
        if (lx <= rect.left + corner && ly >= rect.bottom - corner) || (near_l && near_b) {
            return Some(ResizeEdge::BottomLeft);
        }
        if (lx >= rect.right - corner && ly >= rect.bottom - corner) || (near_r && near_b) {
            return Some(ResizeEdge::BottomRight);
        }
        if near_l {
            return Some(ResizeEdge::Left);
        }
        if near_r {
            return Some(ResizeEdge::Right);
        }
        if near_t {
            return Some(ResizeEdge::Top);
        }
        if near_b {
            return Some(ResizeEdge::Bottom);
        }
        None
    }
    /// Returns `(menu_dots_rect, minimize_rect, archive_rect, close_rect)` in the top-right header of a note/photo.
    pub fn note_button_rects(
        &self,
        note_rect: D2D_RECT_F,
    ) -> (D2D_RECT_F, D2D_RECT_F, D2D_RECT_F, D2D_RECT_F) {
        let size = 18.0 * self.scale;
        let gap = 3.5 * self.scale;
        let pad_top = 6.0 * self.scale;
        let pad_right = 8.0 * self.scale;
        let top = note_rect.top + pad_top;
        let bottom = top + size;

        let close_right = note_rect.right - pad_right;
        let close_rect = D2D_RECT_F {
            left: close_right - size,
            top,
            right: close_right,
            bottom,
        };
        let archive_right = close_rect.left - gap;
        let archive_rect = D2D_RECT_F {
            left: archive_right - size,
            top,
            right: archive_right,
            bottom,
        };
        let min_right = archive_rect.left - gap;
        let min_rect = D2D_RECT_F {
            left: min_right - size,
            top,
            right: min_right,
            bottom,
        };
        let menu_right = min_rect.left - gap;
        let menu_rect = D2D_RECT_F {
            left: menu_right - size,
            top,
            right: menu_right,
            bottom,
        };
        (menu_rect, min_rect, archive_rect, close_rect)
    }
    pub fn note_pin_rect(&self, card_rect: D2D_RECT_F) -> D2D_RECT_F {
        let (menu_rect, _, _, _) = self.note_button_rects(card_rect);
        let size = 18.0 * self.scale;
        let gap = 4.0 * self.scale;
        D2D_RECT_F {
            left: menu_rect.left - gap - size,
            top: menu_rect.top,
            right: menu_rect.left - gap,
            bottom: menu_rect.bottom,
        }
    }
    pub fn note_mark_done_rect(&self, note_rect: D2D_RECT_F) -> D2D_RECT_F {
        let w = 78.0 * self.scale;
        let h = 25.0 * self.scale;
        let pad_r = 12.0 * self.scale;
        let pad_b = 10.0 * self.scale;
        D2D_RECT_F {
            left: (note_rect.right - pad_r - w).max(note_rect.left + 12.0 * self.scale),
            top: (note_rect.bottom - pad_b - h).max(note_rect.top + 30.0 * self.scale),
            right: note_rect.right - pad_r,
            bottom: note_rect.bottom - pad_b,
        }
    }
    pub fn folder_open_rect(&self, folder_rect: D2D_RECT_F) -> D2D_RECT_F {
        let sz = 22.0 * self.scale;
        let top =
            (folder_rect.top + 34.0 * self.scale).min(folder_rect.bottom - sz - 8.0 * self.scale);
        D2D_RECT_F {
            left: folder_rect.right - 10.0 * self.scale - sz,
            top,
            right: folder_rect.right - 10.0 * self.scale,
            bottom: top + sz,
        }
    }
    pub fn build_rack_layout(&self, board: &Board) -> RackLayout {
        let pb = self.pinboard_rect();
        let s = self.scale;
        let block_w = 224.0 * s;
        let gap = 14.0 * s;

        let new_folder_rect = D2D_RECT_F {
            left: (pb.right - 92.0 * s).max(pb.left),
            top: pb.top,
            right: pb.right,
            bottom: pb.top + 26.0 * s,
        };

        struct MinEntry {
            kind: RackItemKind,
            id: String,
            title: String,
            color_hex: u32,
            badge_hex: u32,
            folder_id: Option<String>,
        }
        let mut all_min: Vec<MinEntry> = Vec::new();
        for n in &board.notes {
            if n.minimized && !n.archived {
                let (bg, _) = n.color.colors();
                let badge = match n.color {
                    NoteColor::Butter => 0xD97706,
                    NoteColor::Mint => 0x059669,
                    NoteColor::Blush => 0xE11D48,
                    NoteColor::Sky => 0x0284C7,
                };
                all_min.push(MinEntry {
                    kind: RackItemKind::Note,
                    id: n.id.clone(),
                    title: n.title.clone(),
                    color_hex: bg,
                    badge_hex: badge,
                    folder_id: n.min_folder_id.clone(),
                });
            }
        }
        for p in &board.photos {
            if p.minimized && !p.archived {
                all_min.push(MinEntry {
                    kind: RackItemKind::Photo,
                    id: p.id.clone(),
                    title: p.caption.clone(),
                    color_hex: 0xF4EBCD,
                    badge_hex: PRIMARY,
                    folder_id: p.min_folder_id.clone(),
                });
            }
        }
        for f in &board.folders {
            if f.minimized && !f.archived {
                all_min.push(MinEntry {
                    kind: RackItemKind::Folder,
                    id: f.id.clone(),
                    title: f.title.clone(),
                    color_hex: 0xFDE68A,
                    badge_hex: 0xD97706,
                    folder_id: f.min_folder_id.clone(),
                });
            }
        }
        for c in &board.countdowns {
            if c.minimized && !c.archived {
                let (bg, _) = c.color.colors();
                let badge = match c.color {
                    NoteColor::Butter => 0xD97706,
                    NoteColor::Mint => 0x059669,
                    NoteColor::Blush => 0xE11D48,
                    NoteColor::Sky => 0x0284C7,
                };
                all_min.push(MinEntry {
                    kind: RackItemKind::Countdown,
                    id: c.id.clone(),
                    title: c.title.clone(),
                    color_hex: bg,
                    badge_hex: badge,
                    folder_id: c.min_folder_id.clone(),
                });
            }
        }

        let mut blocks: Vec<FolderBlock> = Vec::new();
        let mut auto_col_right = pb.right;
        let mut auto_y = pb.top + 34.0 * s;

        let make_block = |folder_id: Option<String>,
                          name: String,
                          color: NoteColor,
                          expanded: bool,
                          entries: Vec<&MinEntry>,
                          custom_pos: Option<(f32, f32)>,
                          auto_col_right: &mut f32,
                          auto_y: &mut f32|
         -> FolderBlock {
            let count = entries.len();
            let header_h = 32.0 * s;
            let slot_step = 40.0 * s;
            let body_h = if !expanded {
                4.0 * s
            } else if entries.is_empty() {
                36.0 * s
            } else {
                entries.len() as f32 * slot_step + 8.0 * s
            };
            let block_h = (header_h + body_h + 6.0 * s).min((pb.bottom - pb.top).max(76.0 * s));

            let (bx, by) = if let Some((cx, cy)) = custom_pos {
                let min_x = pb.left;
                let max_x = (pb.right - block_w).max(pb.left);
                let min_y = pb.top;
                let max_y = (pb.bottom - block_h).max(pb.top);
                ((cx * s).clamp(min_x, max_x), (cy * s).clamp(min_y, max_y))
            } else {
                let lc_reserve = if !PRO_HEADER_UI {
                    0.0
                } else if board.leetcode_collapsed {
                    42.0 * s + 12.0 * s
                } else {
                    294.0 * s + 12.0 * s
                };
                let col_limit = if (*auto_col_right - pb.right).abs() < 1.0 {
                    (pb.bottom - lc_reserve).max(pb.top + 80.0 * s)
                } else {
                    pb.bottom
                };
                if *auto_y + block_h > col_limit && *auto_y > pb.top + 40.0 * s {
                    *auto_y = pb.top + 34.0 * s;
                    *auto_col_right = (*auto_col_right - block_w - gap).max(pb.left + block_w);
                }
                let x = (*auto_col_right - block_w).max(pb.left);
                let y = *auto_y;
                *auto_y += block_h + gap;
                (x, y)
            };

            let rect = D2D_RECT_F {
                left: bx,
                top: by,
                right: bx + block_w,
                bottom: by + block_h,
            };
            let header_rect = D2D_RECT_F {
                left: bx,
                top: by,
                right: bx + block_w,
                bottom: by + header_h,
            };
            let toggle_rect = D2D_RECT_F {
                left: bx + 6.0 * s,
                top: by + 6.0 * s,
                right: bx + 28.0 * s,
                bottom: by + 26.0 * s,
            };
            let menu_rect = D2D_RECT_F {
                left: bx + block_w - 24.0 * s,
                top: by + 7.0 * s,
                right: bx + block_w - 6.0 * s,
                bottom: by + 25.0 * s,
            };

            let mut slots = Vec::new();
            if expanded {
                let slot_left = bx + 10.0 * s;
                let slot_right = bx + block_w - 10.0 * s;
                let mut sy = by + header_h + 2.0 * s;
                for (idx, item) in entries.into_iter().enumerate() {
                    let tab_h = 34.0 * s;
                    if sy + tab_h > rect.bottom - 4.0 * s {
                        break;
                    }
                    let tab_rect = D2D_RECT_F {
                        left: slot_left,
                        top: sy,
                        right: slot_right,
                        bottom: sy + tab_h,
                    };
                    let csz = 15.0 * s;
                    let close_rect = D2D_RECT_F {
                        left: slot_right - 6.0 * s - csz,
                        top: sy + 13.0 * s,
                        right: slot_right - 6.0 * s,
                        bottom: sy + 13.0 * s + csz,
                    };
                    slots.push(FileSlot {
                        kind: item.kind,
                        id: item.id.clone(),
                        title: item.title.clone(),
                        color_hex: item.color_hex,
                        badge_hex: item.badge_hex,
                        stagger_idx: idx,
                        rect: tab_rect,
                        close_rect,
                    });
                    sy += slot_step;
                }
            }

            FolderBlock {
                folder_id,
                name,
                color,
                expanded,
                count,
                rect,
                header_rect,
                toggle_rect,
                menu_rect,
                slots,
            }
        };

        for mf in &board.min_folders {
            let matching: Vec<&MinEntry> = all_min
                .iter()
                .filter(|e| e.folder_id.as_deref() == Some(mf.id.as_str()))
                .collect();
            let custom_pos = match (mf.x, mf.y) {
                (Some(x), Some(y)) => Some((x, y)),
                _ => None,
            };
            blocks.push(make_block(
                Some(mf.id.clone()),
                mf.name.clone(),
                mf.color,
                mf.expanded,
                matching,
                custom_pos,
                &mut auto_col_right,
                &mut auto_y,
            ));
        }

        let unfiled: Vec<&MinEntry> = all_min
            .iter()
            .filter(|e| match &e.folder_id {
                Some(fid) => !board.min_folders.iter().any(|mf| &mf.id == fid),
                None => true,
            })
            .collect();
        if !unfiled.is_empty() {
            blocks.push(make_block(
                None,
                "Unsorted".to_string(),
                NoteColor::Sky,
                true,
                unfiled,
                None,
                &mut auto_col_right,
                &mut auto_y,
            ));
        }

        RackLayout {
            new_folder_rect,
            blocks,
        }
    }
    pub fn leetcode_layout(&self, board: &Board, rack: &RackLayout) -> LeetCodeLayout {
        if !PRO_HEADER_UI {
            // Core builds exclude live widgets (Pro-only).
            let z = zero_rect();
            return LeetCodeLayout {
                rect: z,
                header_rect: z,
                collapse_rect: z,
                username_rect: z,
                refresh_rect: z,
                menu_rect: z,
                daily_rect: z,
            };
        }
        let pb = self.pinboard_rect();
        let s = self.scale;
        let card_w = (256.0 * s).min((pb.right - pb.left).max(180.0 * s));
        let card_h = if board.leetcode_collapsed {
            42.0 * s
        } else {
            294.0 * s
        };
        let right = pb.right;
        let left = (right - card_w).max(pb.left);

        // Place below the lowest folder block in the rightmost sidebar column
        let right_col_bottom = rack
            .blocks
            .iter()
            .filter(|b| b.rect.right >= pb.right - 260.0 * s)
            .map(|b| b.rect.bottom)
            .fold(pb.top + 22.0 * s, f32::max);
        let top = (right_col_bottom + 12.0 * s)
            .min((pb.bottom - card_h).max(pb.top + 34.0 * s))
            .max(pb.top + 34.0 * s);
        let bottom = (top + card_h).min(pb.bottom);

        let rect = D2D_RECT_F {
            left,
            top,
            right,
            bottom,
        };
        let header_rect = D2D_RECT_F {
            left,
            top,
            right,
            bottom: (top + 42.0 * s).min(bottom),
        };
        let btn_sz = 22.0 * s;
        let btn_top = top + 10.0 * s;
        let menu_rect = D2D_RECT_F {
            left: right - 8.0 * s - btn_sz,
            top: btn_top,
            right: right - 8.0 * s,
            bottom: btn_top + btn_sz,
        };
        let refresh_rect = D2D_RECT_F {
            left: menu_rect.left - 4.0 * s - btn_sz,
            top: btn_top,
            right: menu_rect.left - 4.0 * s,
            bottom: btn_top + btn_sz,
        };
        let collapse_rect = D2D_RECT_F {
            left: refresh_rect.left - 4.0 * s - btn_sz,
            top: btn_top,
            right: refresh_rect.left - 4.0 * s,
            bottom: btn_top + btn_sz,
        };
        let username_rect = D2D_RECT_F {
            left: left + 36.0 * s,
            top: top + 22.0 * s,
            right: (collapse_rect.left - 4.0 * s).max(left + 72.0 * s),
            bottom: top + 38.0 * s,
        };
        let daily_rect = if board.leetcode_collapsed {
            D2D_RECT_F::default()
        } else {
            D2D_RECT_F {
                left: left + 10.0 * s,
                top: top + 46.0 * s,
                right: right - 10.0 * s,
                bottom: top + 86.0 * s,
            }
        };
        LeetCodeLayout {
            rect,
            header_rect,
            collapse_rect,
            username_rect,
            refresh_rect,
            menu_rect,
            daily_rect,
        }
    }
    pub fn archive_tasks_column_rect(&self) -> D2D_RECT_F {
        let c = self.content_rect();
        let w = ((c.right - c.left) * 0.42).max(340.0 * self.scale);
        D2D_RECT_F {
            left: c.left,
            top: c.top,
            right: c.left + w,
            bottom: c.bottom,
        }
    }
    pub fn archive_notes_column_rect(&self) -> D2D_RECT_F {
        let c = self.content_rect();
        let t = self.archive_tasks_column_rect();
        D2D_RECT_F {
            left: t.right + self.content_gap,
            top: c.top,
            right: c.right,
            bottom: c.bottom,
        }
    }
    pub fn archive_completed_button_rect(&self) -> D2D_RECT_F {
        let col = self.archive_tasks_column_rect();
        D2D_RECT_F {
            left: col.right - 134.0 * self.scale,
            top: col.top + 4.0 * self.scale,
            right: col.right - 6.0 * self.scale,
            bottom: col.top + 30.0 * self.scale,
        }
    }
    pub fn archive_task_row_rect(&self, index: usize) -> D2D_RECT_F {
        let col = self.archive_tasks_column_rect();
        let top =
            col.top + 40.0 * self.scale + index as f32 * (self.task_row_h + 10.0 * self.scale);
        D2D_RECT_F {
            left: col.left,
            top,
            right: col.right,
            bottom: top + self.task_row_h,
        }
    }
    pub fn archive_task_row_buttons(&self, row: D2D_RECT_F) -> (D2D_RECT_F, D2D_RECT_F) {
        let h = 24.0 * self.scale;
        let top = row.top + (row.bottom - row.top - h) / 2.0;
        let bottom = top + h;
        let close = D2D_RECT_F {
            left: row.right - 8.0 * self.scale - h,
            top,
            right: row.right - 8.0 * self.scale,
            bottom,
        };
        let restore = D2D_RECT_F {
            left: close.left - 6.0 * self.scale - 68.0 * self.scale,
            top,
            right: close.left - 6.0 * self.scale,
            bottom,
        };
        (restore, close)
    }
    pub fn archive_task_rows_scrolled(
        &self,
        board: &Board,
        scroll_y: f32,
    ) -> (Vec<(String, D2D_RECT_F)>, f32) {
        let col = self.archive_tasks_column_rect();
        let past_tasks: Vec<&Task> = board
            .tasks
            .iter()
            .filter(|t| t.archived || t.done)
            .collect();
        let count = past_tasks.len();
        let step = self.task_row_h + 10.0 * self.scale;
        let total_h = if count == 0 {
            0.0
        } else {
            count as f32 * step - 10.0 * self.scale
        };
        let view_top = col.top + 40.0 * self.scale;
        let view_h = (col.bottom - view_top).max(20.0);
        let max_scroll = (total_h - view_h).max(0.0);
        let s = scroll_y.clamp(0.0, max_scroll);
        let rows = past_tasks
            .into_iter()
            .enumerate()
            .filter_map(|(idx, t)| {
                let mut r = self.archive_task_row_rect(idx);
                r.top -= s;
                r.bottom -= s;
                if r.bottom <= view_top || r.top >= col.bottom {
                    None
                } else {
                    Some((t.id.clone(), r))
                }
            })
            .collect();
        (rows, max_scroll)
    }
    pub fn archive_item_card_rect(&self, index: usize) -> D2D_RECT_F {
        let col = self.archive_notes_column_rect();
        let avail_w = (col.right - col.left).max(260.0 * self.scale);
        let gap = 12.0 * self.scale;
        let cols = if avail_w >= 540.0 * self.scale { 2 } else { 1 };
        let card_w = (avail_w - gap * (cols as f32 - 1.0)) / cols as f32;
        let card_h = 116.0 * self.scale;
        let r = index / cols;
        let c = index % cols;
        let left = col.left + c as f32 * (card_w + gap);
        let top = col.top + 40.0 * self.scale + r as f32 * (card_h + gap);
        D2D_RECT_F {
            left,
            top,
            right: left + card_w,
            bottom: top + card_h,
        }
    }
    pub fn archive_cards_max_scroll(&self, total_cards: usize) -> f32 {
        if total_cards == 0 {
            return 0.0;
        }
        let col = self.archive_notes_column_rect();
        let avail_w = (col.right - col.left).max(260.0 * self.scale);
        let gap = 12.0 * self.scale;
        let cols = if avail_w >= 540.0 * self.scale { 2 } else { 1 };
        let card_h = 116.0 * self.scale;
        let num_rows = (total_cards + cols - 1) / cols;
        let total_h = num_rows as f32 * (card_h + gap) - gap;
        let view_h = (col.bottom - (col.top + 40.0 * self.scale)).max(20.0);
        (total_h - view_h).max(0.0)
    }
    pub fn archive_card_buttons(&self, card: D2D_RECT_F) -> (D2D_RECT_F, D2D_RECT_F) {
        let h = 22.0 * self.scale;
        let top = card.bottom - 8.0 * self.scale - h;
        let bottom = top + h;
        let close = D2D_RECT_F {
            left: card.right - 8.0 * self.scale - h,
            top,
            right: card.right - 8.0 * self.scale,
            bottom,
        };
        let restore = D2D_RECT_F {
            left: close.left - 6.0 * self.scale - 68.0 * self.scale,
            top,
            right: close.left - 6.0 * self.scale,
            bottom,
        };
        (restore, close)
    }
}

pub(crate) fn rect_contains(rect: D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

pub struct Renderer {
    _hwnd: HWND,
    dpi: u32,
    size_w: i32,
    size_h: i32,
    factory: Option<ID2D1Factory>,
    dwrite: Option<IDWriteFactory>,
    wic: Option<IWICImagingFactory>,
    target: Option<ID2D1DCRenderTarget>,
    bitmap_cache: HashMap<String, Option<ID2D1Bitmap>>,
    text_title: Option<IDWriteTextFormat>,
    text_body: Option<IDWriteTextFormat>,
    text_label: Option<IDWriteTextFormat>,
    text_pill: Option<IDWriteTextFormat>,
    text_date: Option<IDWriteTextFormat>,
    text_countdown: Option<IDWriteTextFormat>,
}
impl Renderer {
    pub fn new(hwnd: HWND, dpi: u32) -> windows::core::Result<Self> {
        let mut r = Self {
            _hwnd: hwnd,
            dpi,
            size_w: 800,
            size_h: 600,
            factory: None,
            dwrite: None,
            wic: None,
            target: None,
            bitmap_cache: HashMap::new(),
            text_title: None,
            text_body: None,
            text_label: None,
            text_pill: None,
            text_date: None,
            text_countdown: None,
        };
        r.init_resources()?;
        Ok(r)
    }
    fn init_text_formats(&mut self) -> windows::core::Result<()> {
        unsafe {
            if let Some(dwrite) = &self.dwrite {
                let locale = wide("en-us");
                let family = wide("Segoe UI");
                let title_fmt: IDWriteTextFormat = dwrite.CreateTextFormat(
                    PCWSTR(family.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    windows::Win32::Graphics::DirectWrite::DWRITE_FONT_STRETCH_NORMAL,
                    15.0 * self.dpi as f32 / 96.0,
                    PCWSTR(locale.as_ptr()),
                )?;
                title_fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
                title_fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                title_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
                let body_fmt: IDWriteTextFormat = dwrite.CreateTextFormat(
                    PCWSTR(family.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_FONT_STYLE_NORMAL,
                    windows::Win32::Graphics::DirectWrite::DWRITE_FONT_STRETCH_NORMAL,
                    14.0 * self.dpi as f32 / 96.0,
                    PCWSTR(locale.as_ptr()),
                )?;
                body_fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
                let label_fmt: IDWriteTextFormat = dwrite.CreateTextFormat(
                    PCWSTR(family.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_FONT_STYLE_NORMAL,
                    windows::Win32::Graphics::DirectWrite::DWRITE_FONT_STRETCH_NORMAL,
                    11.0 * self.dpi as f32 / 96.0,
                    PCWSTR(locale.as_ptr()),
                )?;
                label_fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
                let pill_fmt: IDWriteTextFormat = dwrite.CreateTextFormat(
                    PCWSTR(family.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    windows::Win32::Graphics::DirectWrite::DWRITE_FONT_STRETCH_NORMAL,
                    11.5 * self.dpi as f32 / 96.0,
                    PCWSTR(locale.as_ptr()),
                )?;
                pill_fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                pill_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let date_fmt: IDWriteTextFormat = dwrite.CreateTextFormat(
                    PCWSTR(family.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    windows::Win32::Graphics::DirectWrite::DWRITE_FONT_STRETCH_NORMAL,
                    18.0 * self.dpi as f32 / 96.0,
                    PCWSTR(locale.as_ptr()),
                )?;
                date_fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                date_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let countdown_fmt: IDWriteTextFormat = dwrite.CreateTextFormat(
                    PCWSTR(family.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    windows::Win32::Graphics::DirectWrite::DWRITE_FONT_STRETCH_NORMAL,
                    22.0 * self.dpi as f32 / 96.0,
                    PCWSTR(locale.as_ptr()),
                )?;
                countdown_fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
                countdown_fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                countdown_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
                self.text_title = Some(title_fmt);
                self.text_body = Some(body_fmt);
                self.text_label = Some(label_fmt);
                self.text_pill = Some(pill_fmt);
                self.text_date = Some(date_fmt);
                self.text_countdown = Some(countdown_fmt);
            }
        }
        Ok(())
    }
    fn init_resources(&mut self) -> windows::core::Result<()> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            self.factory = Some(factory);
            self.dwrite = Some(dwrite);
            if let Ok(wic) = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
            {
                self.wic = Some(wic);
            }
        }
        self.init_text_formats()?;
        self.recreate_target()?;
        Ok(())
    }
    pub fn resize(&mut self, w: i32, h: i32, dpi: u32) {
        self.size_w = w;
        self.size_h = h;
        if self.dpi != dpi {
            self.dpi = dpi;
            let _ = self.init_text_formats();
        }
    }
    fn recreate_target(&mut self) -> windows::core::Result<()> {
        unsafe {
            if let Some(factory) = &self.factory {
                let props = D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_IGNORE,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                };
                let target = factory.CreateDCRenderTarget(&props)?;
                self.target = Some(target);
                self.bitmap_cache.clear();
            }
        }
        Ok(())
    }
    pub fn recreate_if_needed(&mut self) {
        if self.target.is_none() {
            let _ = self.recreate_target();
        }
    }
    fn get_or_load_bitmap(
        &mut self,
        target: &ID2D1DCRenderTarget,
        path: &str,
    ) -> Option<ID2D1Bitmap> {
        if let Some(cached) = self.bitmap_cache.get(path) {
            return cached.clone();
        }
        let loaded = unsafe { load_d2d_bitmap(self.wic.as_ref(), target, path) };
        self.bitmap_cache.insert(path.to_string(), loaded.clone());
        loaded
    }
    pub fn invalidate_image(&mut self, path: &str) {
        self.bitmap_cache.remove(path);
    }
    pub fn prune_image_cache(&mut self, board: &Board) {
        let mut active: HashSet<&str> = HashSet::new();
        for p in &board.photos {
            active.insert(p.path.as_str());
        }
        for n in &board.notes {
            if let Some(p) = n.image_path.as_deref() {
                active.insert(p);
            }
        }
        for ws in &board.other_workspaces {
            for p in &ws.photos {
                active.insert(p.path.as_str());
            }
            for n in &ws.notes {
                if let Some(p) = n.image_path.as_deref() {
                    active.insert(p);
                }
            }
        }
        self.bitmap_cache.retain(|k, _| active.contains(k.as_str()));
    }
    pub fn draw(
        &mut self,
        hdc: HDC,
        client_rect: RECT,
        board: &Board,
        state: &RenderState<'_>,
    ) -> windows::core::Result<()> {
        #[cfg(debug_assertions)]
        crate::debug_trace(&format!(
            "[DEBUG-BOARD-TRACE] drawing board {}x{} with {} tasks and {} notes",
            self.size_w,
            self.size_h,
            board.tasks.len(),
            board.notes.len()
        ));
        let w = (client_rect.right - client_rect.left).max(self.size_w);
        let h = (client_rect.bottom - client_rect.top).max(self.size_h);
        if w <= 0 || h <= 0 {
            return Ok(());
        }
        self.size_w = w;
        self.size_h = h;
        let pal = board.theme.palette();
        let target = match &self.target {
            Some(t) => t.clone(),
            None => {
                self.recreate_target()?;
                match &self.target {
                    Some(t) => t.clone(),
                    None => return Ok(()),
                }
            }
        };
        unsafe {
            target.BindDC(hdc, &client_rect)?;
            target.BeginDraw();
            target.Clear(Some(&color_f(pal.bg, 1.0)));
            let layout = Layout::new(self.size_w, self.size_h, self.dpi);
            if state.paused {
                let br = layout.board_rect();
                if let Ok(bg_b) =
                    (&*target).CreateSolidColorBrush(&color_f(pal.board_bg, 0.72), None)
                {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: br,
                        radiusX: layout.board_corner,
                        radiusY: layout.board_corner,
                    };
                    target.FillRoundedRectangle(&rr, &bg_b);
                }
                if let (Some(dwrite), Some(fmt_title)) = (&self.dwrite, &self.text_title) {
                    if let Ok(tb) = (&*target).CreateSolidColorBrush(&color_f(pal.muted, 1.0), None)
                    {
                        let msg = wide_slice("DeskBoard Paused — Use tray menu to resume");
                        if let Ok(tl) = dwrite.CreateTextLayout(&msg, fmt_title, 420.0 * layout.scale, 32.0 * layout.scale) {
                            let _ = tl.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                            target.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: (br.left + br.right) * 0.5 - 210.0 * layout.scale,
                                    y: (br.top + br.bottom) * 0.5 - 16.0 * layout.scale,
                                },
                                &tl,
                                &tb,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }
                    }
                }
                let hr = target.EndDraw(None, None);
                if hr.is_err() {
                    self.target = None;
                    self.bitmap_cache.clear();
                }
                return Ok(());
            }

            let board_rect = layout.board_rect();
            let shadow_rect = D2D_RECT_F {
                left: board_rect.left + 4.0 * layout.scale,
                top: board_rect.top + 4.0 * layout.scale,
                right: board_rect.right + 4.0 * layout.scale,
                bottom: board_rect.bottom + 4.0 * layout.scale,
            };
            if let Ok(shadow_brush) =
                (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.06), None)
            {
                let shadow_round = D2D1_ROUNDED_RECT {
                    rect: shadow_rect,
                    radiusX: layout.board_corner,
                    radiusY: layout.board_corner,
                };
                target.FillRoundedRectangle(&shadow_round, &shadow_brush);
            }
            if let Ok(board_brush) = (&*target)
                .CreateSolidColorBrush(&color_f(pal.board_bg, board.board_opacity), None)
            {
                let board_round = D2D1_ROUNDED_RECT {
                    rect: board_rect,
                    radiusX: layout.board_corner,
                    radiusY: layout.board_corner,
                };
                target.FillRoundedRectangle(&board_round, &board_brush);
                if let Ok(outline_brush) =
                    (&*target).CreateSolidColorBrush(&color_f(pal.outline, 1.0), None)
                {
                    target.DrawRoundedRectangle(&board_round, &outline_brush, 1.0, None);
                }
            }
            let header = layout.header_rect();
            if let (Some(dwrite), Some(fmt_title), Some(fmt_label)) =
                (&self.dwrite, &self.text_title, &self.text_label)
            {
                if let Ok(text_brush) =
                    (&*target).CreateSolidColorBrush(&color_f(pal.text, 1.0), None)
                {
                    if let Ok(muted_brush) =
                        (&*target).CreateSolidColorBrush(&color_f(pal.muted, 1.0), None)
                    {
                        let clean_date = state
                            .date_str
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        let date_rect = D2D_RECT_F {
                            left: header.left + 4.0 * layout.scale,
                            top: header.top + 4.0 * layout.scale,
                            right: header.left + 212.0 * layout.scale,
                            bottom: header.top + 34.0 * layout.scale,
                        };
                        let d_slice = wide_slice(&clean_date);
                        let date_fmt = self.text_date.as_ref().unwrap_or(fmt_title);
                        if !d_slice.is_empty() {
                            if let Ok(d_layout) = dwrite.CreateTextLayout(
                                &d_slice,
                                date_fmt,
                                (date_rect.right - date_rect.left).max(120.0),
                                date_rect.bottom - date_rect.top,
                            ) {
                                target.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: date_rect.left,
                                        y: date_rect.top,
                                    },
                                    &d_layout,
                                    &text_brush,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                        }
                        let incomplete = board.incomplete_task_count();
                        let pins = board
                            .tasks
                            .iter()
                            .filter(|t| !t.archived && t.pinned)
                            .count()
                            + board
                                .notes
                                .iter()
                                .filter(|n| !n.archived && n.pinned)
                                .count()
                            + board
                                .photos
                                .iter()
                                .filter(|p| !p.archived && p.pinned)
                                .count()
                            + board
                                .folders
                                .iter()
                                .filter(|f| !f.archived && f.pinned)
                                .count()
                            + board
                                .countdowns
                                .iter()
                                .filter(|c| !c.archived && c.pinned)
                                .count();
                        let past_and_archived =
                            board.tasks.iter().filter(|t| t.archived || t.done).count()
                                + board.notes.iter().filter(|n| n.archived).count()
                                + board.photos.iter().filter(|p| p.archived).count()
                                + board.folders.iter().filter(|f| f.archived).count()
                                + board.countdowns.iter().filter(|c| c.archived).count();
                        let count_str = format!(
                            "{} tasks \u{00B7} {} pins \u{00B7} {} archived",
                            incomplete, pins, past_and_archived
                        );
                        let count_slice = wide_slice(&count_str);
                        let count_rect = D2D_RECT_F {
                            left: header.left + 4.0 * layout.scale,
                            top: header.top + 38.0 * layout.scale,
                            right: header.left + 212.0 * layout.scale,
                            bottom: header.top + 56.0 * layout.scale,
                        };
                        if let Ok(c_layout) = dwrite.CreateTextLayout(
                            &count_slice,
                            fmt_label,
                            (count_rect.right - count_rect.left).max(80.0),
                            count_rect.bottom - count_rect.top,
                        ) {
                            target.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: count_rect.left,
                                    y: count_rect.top,
                                },
                                &c_layout,
                                &muted_brush,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }

                        // Horizontal countdown strip in top header beside date and before action buttons
                        let (cd_slots, cd_overflow) = layout.header_countdown_slots(board);
                        for slot in &cd_slots {
                            if let Some(cd) = board.countdowns.iter().find(|c| c.id == slot.id) {
                                self.draw_header_countdown_card(&target, layout.scale, slot, cd);
                            }
                        }
                        if cd_overflow > 0 {
                            if let Some(ov_rect) = layout.header_countdown_overflow_rect(board) {
                                if let Some(fmt_pill) = &self.text_pill {
                                    let ov_lbl = format!("+{}", cd_overflow);
                                    draw_themed_pill_button(
                                        &target,
                                        dwrite,
                                        fmt_pill,
                                        layout.scale,
                                        ov_rect,
                                        &ov_lbl,
                                        false,
                                        &pal,
                                    );
                                }
                            }
                        }

                        if let Some(fmt_pill) = &self.text_pill {
                            let hb = layout.header_buttons();
                            let arch_label = if state.view == BoardView::Archives {
                                "Back to Board".to_string()
                            } else if past_and_archived > 0 {
                                format!("Archives ({})", past_and_archived)
                            } else {
                                "Archives".to_string()
                            };
                            let pomo_m = state.pomodoro.remaining_secs / 60;
                            let pomo_s = state.pomodoro.remaining_secs % 60;
                            let pomo_lbl = if state.pomodoro.is_break {
                                format!("Break {:02}:{:02}", pomo_m, pomo_s)
                            } else {
                                format!("Focus {:02}:{:02}", pomo_m, pomo_s)
                            };
                            draw_themed_pill_button(
                                &target, dwrite, fmt_pill, layout.scale, hb.add_note, "+ Note", false, &pal,
                            );
                            draw_themed_pill_button(
                                &target, dwrite, fmt_pill, layout.scale, hb.add_task, "+ Task", false, &pal,
                            );
                            draw_themed_pill_button(
                                &target, dwrite, fmt_pill, layout.scale, hb.add_photo, "+ Photo", false, &pal,
                            );
                            if PRO_HEADER_UI {
                                draw_themed_pill_button(
                                    &target, dwrite, fmt_pill, layout.scale, hb.add_folder, "+ Folder", false, &pal,
                                );
                                draw_themed_pill_button(
                                    &target, dwrite, fmt_pill, layout.scale, hb.add_countdown, "+ Timer", false, &pal,
                                );
                                draw_themed_pill_button(
                                    &target,
                                    dwrite,
                                    fmt_pill,
                                    layout.scale,
                                    hb.pomodoro,
                                    &pomo_lbl,
                                    state.pomodoro.running,
                                    &pal,
                                );
                                draw_themed_pill_button(
                                    &target, dwrite, fmt_pill, layout.scale, hb.search, "Search", false, &pal,
                                );
                                #[cfg(feature = "pro-ui")]
                                draw_themed_pill_button(
                                    &target, dwrite, fmt_pill, layout.scale, hb.settings, "Settings", false, &pal,
                                );
                            }
                            draw_themed_pill_button(
                                &target,
                                dwrite,
                                fmt_pill,
                                layout.scale,
                                hb.archives,
                                &arch_label,
                                state.view == BoardView::Archives,
                                &pal,
                            );

                            let (ws_tabs, add_ws_r) = layout.header_workspace_tabs(board);
                            for tab in &ws_tabs {
                                draw_themed_pill_button(
                                    &target,
                                    dwrite,
                                    fmt_pill,
                                    layout.scale,
                                    tab.rect,
                                    &tab.name,
                                    tab.active,
                                    &pal,
                                );
                            }
                            if PRO_HEADER_UI {
                                draw_themed_pill_button(
                                    &target, dwrite, fmt_pill, layout.scale, add_ws_r, "+", false, &pal,
                                );
                            }
                        }
                    }
                }
            }
            if state.view == BoardView::Archives {
                self.draw_archives_view(
                    &target,
                    &layout,
                    board,
                    &pal,
                    state.archive_task_scroll,
                    state.archive_card_scroll,
                );
            } else {
                self.draw_active_view(&target, &layout, board, &pal, state);
            }
            let hr = target.EndDraw(None, None);
            if hr.is_err() {
                #[cfg(debug_assertions)]
                crate::debug_trace(&format!(
                    "[DEBUG-BOARD-TRACE] Direct2D EndDraw failed: {hr:?}"
                ));
                self.target = None;
                self.bitmap_cache.clear();
            }
        }
        Ok(())
    }
    unsafe fn draw_active_view(
        &mut self,
        target: &ID2D1DCRenderTarget,
        layout: &Layout,
        board: &Board,
        pal: &ThemePalette,
        state: &RenderState<'_>,
    ) {
        let show_archived = state.show_archived;
        let drop_highlight = state.drop_highlight;
        let note_scrolls = state.note_scrolls;
        let hovered_resize = state.hovered_resize;
        let editing_note_id = state.editing_note_id;
        let editing_task_id = state.editing_task_id;
        let leetcode_loading = state.leetcode_loading;

        let task_col = layout.task_column_rect();
        if let Ok(task_bg) = (&*target).CreateSolidColorBrush(&color_f(pal.task_col_bg, 0.9), None)
        {
            let r = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: task_col.left - 8.0 * layout.scale,
                    top: task_col.top - 8.0 * layout.scale,
                    right: task_col.right + 8.0 * layout.scale,
                    bottom: task_col.bottom + 8.0 * layout.scale,
                },
                radiusX: 8.0 * layout.scale,
                radiusY: 8.0 * layout.scale,
            };
            target.FillRoundedRectangle(&r, &task_bg);
        }
        let divider_x = task_col.right + layout.content_gap / 2.0;
        if let Ok(div_brush) = (&*target).CreateSolidColorBrush(&color_f(pal.outline, 0.6), None) {
            target.DrawLine(
                D2D_POINT_2F {
                    x: divider_x,
                    y: task_col.top,
                },
                D2D_POINT_2F {
                    x: divider_x,
                    y: task_col.bottom,
                },
                &div_brush,
                1.0,
                None,
            );
        }
        let pinboard = layout.pinboard_rect();
        if let Ok(dot_brush) = (&*target).CreateSolidColorBrush(&color_f(pal.dot_grid, 0.35), None)
        {
            let grid = layout.grid_spacing;
            let mut y = pinboard.top + 10.0 * layout.scale;
            while y < pinboard.bottom {
                let mut x = pinboard.left + 10.0 * layout.scale;
                while x < pinboard.right {
                    let e = D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x, y },
                        radiusX: 1.2 * layout.scale,
                        radiusY: 1.2 * layout.scale,
                    };
                    target.FillEllipse(&e, &dot_brush);
                    x += grid;
                }
                y += grid;
            }
        }
        if let Some((gx, gy)) = state.snap_guides {
            if let Ok(gb) = (&*target).CreateSolidColorBrush(&color_f(pal.primary, 0.35), None) {
                let sx = gx * layout.scale;
                let sy = gy * layout.scale;
                if sx >= pinboard.left && sx <= pinboard.right {
                    target.DrawLine(
                        D2D_POINT_2F { x: sx, y: pinboard.top },
                        D2D_POINT_2F { x: sx, y: pinboard.bottom },
                        &gb,
                        1.0,
                        None,
                    );
                }
                if sy >= pinboard.top && sy <= pinboard.bottom {
                    target.DrawLine(
                        D2D_POINT_2F { x: pinboard.left, y: sy },
                        D2D_POINT_2F { x: pinboard.right, y: sy },
                        &gb,
                        1.0,
                        None,
                    );
                }
            }
        }
        if matches!(drop_highlight, Some(DropHighlight::Board)) {
            if let Ok(hl_brush) = (&*target).CreateSolidColorBrush(&color_f(pal.primary, 0.75), None)
            {
                if let Ok(hl_fill) =
                    (&*target).CreateSolidColorBrush(&color_f(pal.primary, 0.06), None)
                {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: pinboard,
                        radiusX: 10.0 * layout.scale,
                        radiusY: 10.0 * layout.scale,
                    };
                    target.FillRoundedRectangle(&rr, &hl_fill);
                    target.DrawRoundedRectangle(&rr, &hl_brush, 2.0 * layout.scale, None);
                }
            }
        }
        if let (Some(dwrite), Some(fmt_title), Some(fmt_label)) =
            (&self.dwrite, &self.text_title, &self.text_label)
        {
            if let Some(fmt_pill) = &self.text_pill {
                for chip in layout.pinboard_tag_chips(board) {
                    let is_active = match (&chip.tag, state.active_tag_filter) {
                        (None, None) => true,
                        (Some(t), Some(f)) => t.eq_ignore_ascii_case(f),
                        _ => false,
                    };
                    draw_themed_pill_button(
                        target,
                        dwrite,
                        fmt_pill,
                        layout.scale,
                        chip.rect,
                        &chip.label,
                        is_active,
                        pal,
                    );
                }
            }

            let active_tasks = ordered_active_tasks(board, show_archived);
            let (visible_rows, task_max_scroll) =
                layout.task_row_rects_scrolled(board, show_archived, state.task_scroll);
            target.PushAxisAlignedClip(&task_col, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            for (tid, row) in visible_rows {
                let Some(task) = active_tasks.iter().copied().find(|t| t.id == tid) else {
                    continue;
                };
                let (t_clock, t_pin, t_arch, t_close) = layout.task_row_buttons(row);
                let row_alpha = if task.archived { 0.55 } else { 0.90 };
                if let Ok(row_brush) =
                    (&*target).CreateSolidColorBrush(&color_f(pal.task_row_bg, row_alpha), None)
                {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: row,
                        radiusX: 8.0 * layout.scale,
                        radiusY: 8.0 * layout.scale,
                    };
                    target.FillRoundedRectangle(&rr, &row_brush);
                    if let Ok(outline) =
                        (&*target).CreateSolidColorBrush(&color_f(pal.outline, 1.0), None)
                    {
                        target.DrawRoundedRectangle(&rr, &outline, 1.0, None);
                    }
                }
                let status = task.effective_status();
                let cb = layout.checkbox_rect(row);
                let cb_border_hex = match status {
                    TaskStatus::NotStarted => pal.outline,
                    TaskStatus::Started => 0x0369A1,
                    TaskStatus::Completed => pal.primary,
                };
                if let Ok(cb_brush) =
                    (&*target).CreateSolidColorBrush(&color_f(pal.card_surface, 1.0), None)
                {
                    if let Ok(cb_border) =
                        (&*target).CreateSolidColorBrush(&color_f(cb_border_hex, 1.0), None)
                    {
                        let crr = D2D1_ROUNDED_RECT {
                            rect: cb,
                            radiusX: 3.0 * layout.scale,
                            radiusY: 3.0 * layout.scale,
                        };
                        target.FillRoundedRectangle(&crr, &cb_brush);
                        target.DrawRoundedRectangle(&crr, &cb_border, 1.5, None);
                        if status == TaskStatus::Completed {
                            if let Ok(check) =
                                (&*target).CreateSolidColorBrush(&color_f(pal.primary, 1.0), None)
                            {
                                let inner = D2D_RECT_F {
                                    left: cb.left + 3.0 * layout.scale,
                                    top: cb.top + 3.0 * layout.scale,
                                    right: cb.right - 3.0 * layout.scale,
                                    bottom: cb.bottom - 3.0 * layout.scale,
                                };
                                let irr = D2D1_ROUNDED_RECT {
                                    rect: inner,
                                    radiusX: 2.0 * layout.scale,
                                    radiusY: 2.0 * layout.scale,
                                };
                                target.FillRoundedRectangle(&irr, &check);
                            }
                        } else if status == TaskStatus::Started {
                            if let Ok(dot) =
                                (&*target).CreateSolidColorBrush(&color_f(0x0369A1, 1.0), None)
                            {
                                let inner = D2D1_ELLIPSE {
                                    point: D2D_POINT_2F {
                                        x: (cb.left + cb.right) * 0.5,
                                        y: (cb.top + cb.bottom) * 0.5,
                                    },
                                    radiusX: 3.5 * layout.scale,
                                    radiusY: 3.5 * layout.scale,
                                };
                                target.FillEllipse(&inner, &dot);
                            }
                        }
                    }
                }
                let is_editing_task = editing_task_id == Some(task.id.as_str());
                let text_color = if task.done { pal.muted } else { pal.text };
                let txt_rect = layout.task_text_rect(row);
                if !is_editing_task {
                    if let Ok(txt_brush) =
                        (&*target).CreateSolidColorBrush(&color_f(text_color, 1.0), None)
                    {
                        let t_slice = wide_slice(&task.text);
                        if let Ok(t_layout) = dwrite.CreateTextLayout(
                            &t_slice,
                            fmt_title,
                            (txt_rect.right - txt_rect.left).max(20.0),
                            (txt_rect.bottom - txt_rect.top).max(20.0),
                        ) {
                            if task.done {
                                let _ = t_layout.SetStrikethrough(
                                    BOOL(1),
                                    DWRITE_TEXT_RANGE {
                                        startPosition: 0,
                                        length: t_slice.len() as u32,
                                    },
                                );
                            }
                            target.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: txt_rect.left,
                                    y: txt_rect.top,
                                },
                                &t_layout,
                                &txt_brush,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }
                    }
                }

                // Task Status pill ("Not started" / "Started" / "Completed")
                let status_r = layout.task_status_pill_rect(row);
                let (pill_bg, pill_border, pill_fg) = match status {
                    TaskStatus::NotStarted => (0xF1F5F9, 0xCBD5E1, 0x475569),
                    TaskStatus::Started => (0xE0F2FE, 0x7DD3FC, 0x0369A1),
                    TaskStatus::Completed => (0xD1FAE5, 0x6EE7B7, 0x065F46),
                };
                if let Ok(pb) = (&*target).CreateSolidColorBrush(&color_f(pill_bg, 1.0), None) {
                    let pr = D2D1_ROUNDED_RECT {
                        rect: status_r,
                        radiusX: 5.0 * layout.scale,
                        radiusY: 5.0 * layout.scale,
                    };
                    target.FillRoundedRectangle(&pr, &pb);
                    if let Ok(bd) =
                        (&*target).CreateSolidColorBrush(&color_f(pill_border, 1.0), None)
                    {
                        target.DrawRoundedRectangle(&pr, &bd, 1.0, None);
                    }
                }
                if let Some(fmt_pill) = &self.text_pill {
                    if let Ok(ptb) = (&*target).CreateSolidColorBrush(&color_f(pill_fg, 1.0), None)
                    {
                        let sl = wide_slice(status.short_label());
                        if let Ok(tl) = dwrite.CreateTextLayout(
                            &sl,
                            fmt_pill,
                            status_r.right - status_r.left,
                            status_r.bottom - status_r.top,
                        ) {
                            target.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: status_r.left,
                                    y: status_r.top,
                                },
                                &tl,
                                &ptb,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }
                    }
                }

                // Due date & live remaining timer next to status pill
                let now_ts = Local::now().timestamp();
                let mut due_parts = Vec::new();
                if let Some(due) = &task.due {
                    if !due.trim().is_empty() {
                        due_parts.push(due.trim().to_string());
                    }
                }
                let mut due_color = pal.muted;
                if let Some(dts) = task.due_ts {
                    if status != TaskStatus::Completed {
                        let (rem, rem_col) = format_remaining_short(dts, now_ts);
                        due_color = if rem_col == MUTED { pal.muted } else { rem_col };
                        due_parts.push(rem);
                    }
                }
                let due_display = due_parts.join(" \u{00B7} ");
                let due_right = (row.right - 10.0 * layout.scale).max(status_r.right + 16.0);
                if !due_display.is_empty() && status_r.right + 16.0 * layout.scale < due_right {
                    let due_rect = D2D_RECT_F {
                        left: status_r.right + 8.0 * layout.scale,
                        top: status_r.top + 2.0 * layout.scale,
                        right: due_right,
                        bottom: row.bottom - 4.0 * layout.scale,
                    };
                    let d_slice = wide_slice(&due_display);
                    if let Ok(d_layout) = dwrite.CreateTextLayout(
                        &d_slice,
                        fmt_label,
                        (due_rect.right - due_rect.left).max(16.0),
                        16.0 * layout.scale,
                    ) {
                        if let Ok(db) =
                            (&*target).CreateSolidColorBrush(&color_f(due_color, 1.0), None)
                        {
                            target.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: due_rect.left,
                                    y: due_rect.top,
                                },
                                &d_layout,
                                &db,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }
                    }
                }
                draw_task_row_buttons(
                    target,
                    layout.scale,
                    task.pinned,
                    task.archived,
                    task.due_ts.is_some() || task.due.is_some(),
                    t_clock,
                    t_pin,
                    t_arch,
                    t_close,
                );
            }
            if task_max_scroll > 1.0 {
                draw_scrollbar(target, layout.scale, task_col, state.task_scroll, task_max_scroll, pal.muted);
            }
            target.PopAxisAlignedClip();
        }

        enum PinItem<'a> {
            Note(&'a Note),
            Photo(&'a BoardPhoto),
            Folder(&'a FolderPin),
        }
        let mut items: Vec<(i32, PinItem)> = Vec::new();
        for n in &board.notes {
            if (!n.archived || show_archived) && !(n.minimized && !n.archived) {
                if let Some(tag_f) = state.active_tag_filter {
                    let matches = n
                        .tag
                        .as_deref()
                        .map_or(false, |t| t.trim().eq_ignore_ascii_case(tag_f));
                    if !matches {
                        continue;
                    }
                }
                items.push((n.z, PinItem::Note(n)));
            }
        }
        if state.active_tag_filter.is_none() {
            for p in &board.photos {
                if (!p.archived || show_archived) && !(p.minimized && !p.archived) {
                    items.push((p.z, PinItem::Photo(p)));
                }
            }
            for f in &board.folders {
                if (!f.archived || show_archived) && !(f.minimized && !f.archived) {
                    items.push((f.z, PinItem::Folder(f)));
                }
            }
        }
        items.sort_by_key(|(z, _)| *z);

        for (_, item) in items {
            match item {
                PinItem::Note(note) => {
                    let is_hl =
                        matches!(drop_highlight, Some(DropHighlight::Note(id)) if id == &note.id);
                    let scroll = note_scrolls.get(&note.id).copied().unwrap_or(0.0);
                    let active_edge = hovered_resize
                        .filter(|(nid, _)| nid == &note.id)
                        .map(|(_, edge)| *edge);
                    let is_editing = editing_note_id == Some(note.id.as_str());
                    self.draw_note_card(
                        target,
                        layout,
                        note,
                        is_hl,
                        scroll,
                        active_edge,
                        is_editing,
                    );
                }
                PinItem::Photo(photo) => {
                    let is_hl =
                        matches!(drop_highlight, Some(DropHighlight::Photo(id)) if id == &photo.id);
                    self.draw_photo_card(target, layout, photo, is_hl);
                }
                PinItem::Folder(folder) => {
                    self.draw_folder_card(target, layout, folder);
                }
            }
        }
        self.draw_minimized_rack(target, layout, board, drop_highlight);
        self.draw_leetcode_widget(target, layout, board, leetcode_loading);
        #[cfg(feature = "pro-ui")]
        self.draw_widget_cards(target, layout, board);
    }
    unsafe fn draw_minimized_rack(
        &self,
        target: &ID2D1DCRenderTarget,
        layout: &Layout,
        board: &Board,
        drop_highlight: Option<&DropHighlight>,
    ) {
        let s = layout.scale;
        let rl = layout.build_rack_layout(board);

        // Standalone "+ Folder" pill button at top-right of the pinboard
        if let Ok(shadow) = (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.14), None) {
            let sr = D2D_RECT_F {
                left: rl.new_folder_rect.left + 2.0 * s,
                top: rl.new_folder_rect.top + 2.0 * s,
                right: rl.new_folder_rect.right + 2.0 * s,
                bottom: rl.new_folder_rect.bottom + 3.0 * s,
            };
            let srr = D2D1_ROUNDED_RECT {
                rect: sr,
                radiusX: 7.0 * s,
                radiusY: 7.0 * s,
            };
            target.FillRoundedRectangle(&srr, &shadow);
        }
        if let Ok(btn_bg) = (&*target).CreateSolidColorBrush(&color_f(0x161817, 0.96), None) {
            let rr = D2D1_ROUNDED_RECT {
                rect: rl.new_folder_rect,
                radiusX: 7.0 * s,
                radiusY: 7.0 * s,
            };
            target.FillRoundedRectangle(&rr, &btn_bg);
            if let Ok(border) = (&*target).CreateSolidColorBrush(&color_f(0x424A45, 1.0), None) {
                target.DrawRoundedRectangle(&rr, &border, 1.0, None);
            }
        }
        if let (Some(dw), Some(fmt_pill)) = (&self.dwrite, &self.text_pill) {
            if let Ok(btn_fg) = (&*target).CreateSolidColorBrush(&color_f(0xE8EFEA, 1.0), None) {
                let lbl = wide_slice("+ Folder");
                if let Ok(tl) = dw.CreateTextLayout(
                    &lbl,
                    fmt_pill,
                    (rl.new_folder_rect.right - rl.new_folder_rect.left).max(10.0),
                    (rl.new_folder_rect.bottom - rl.new_folder_rect.top).max(10.0),
                ) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: rl.new_folder_rect.left,
                            y: rl.new_folder_rect.top,
                        },
                        &tl,
                        &btn_fg,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
            }
        }

        // Each folder renders as its own separate black file-holder block
        for block in &rl.blocks {
            if let Ok(shadow) = (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.16), None) {
                let sr = D2D_RECT_F {
                    left: block.rect.left + 4.0 * s,
                    top: block.rect.top + 4.0 * s,
                    right: block.rect.right + 4.0 * s,
                    bottom: block.rect.bottom + 6.0 * s,
                };
                let srr = D2D1_ROUNDED_RECT {
                    rect: sr,
                    radiusX: 10.0 * s,
                    radiusY: 10.0 * s,
                };
                target.FillRoundedRectangle(&srr, &shadow);
            }
            let is_drop_hl = match (drop_highlight, &block.folder_id) {
                (Some(DropHighlight::MinFolder(hid)), Some(fid)) => hid == fid,
                (Some(DropHighlight::Rack), None) => true,
                _ => false,
            };
            if let Ok(cabinet) = (&*target).CreateSolidColorBrush(&color_f(0x141615, 0.97), None) {
                let rr = D2D1_ROUNDED_RECT {
                    rect: block.rect,
                    radiusX: 10.0 * s,
                    radiusY: 10.0 * s,
                };
                target.FillRoundedRectangle(&rr, &cabinet);
                let (border_hex, border_w) = if is_drop_hl {
                    (0x34D399, 2.4 * s)
                } else {
                    (0x2B312E, 1.0 * s)
                };
                if let Ok(border) =
                    (&*target).CreateSolidColorBrush(&color_f(border_hex, 1.0), None)
                {
                    target.DrawRoundedRectangle(&rr, &border, border_w, None);
                }
            }

            target.PushAxisAlignedClip(&block.rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

            // Subtle header divider & accent dot
            if let Ok(hdr_bg) = (&*target).CreateSolidColorBrush(&color_f(0x1D211F, 1.0), None) {
                target.FillRectangle(&block.header_rect, &hdr_bg);
            }
            if let Ok(div) = (&*target).CreateSolidColorBrush(&color_f(0x2C322F, 1.0), None) {
                target.DrawLine(
                    D2D_POINT_2F {
                        x: block.rect.left,
                        y: block.header_rect.bottom,
                    },
                    D2D_POINT_2F {
                        x: block.rect.right,
                        y: block.header_rect.bottom,
                    },
                    &div,
                    1.0,
                    None,
                );
            }
            let dot_hex = match block.color {
                NoteColor::Butter => 0xF59E0B,
                NoteColor::Mint => 0x10B981,
                NoteColor::Blush => 0xF43F5E,
                NoteColor::Sky => 0x0EA5E9,
            };
            if let Ok(db) = (&*target).CreateSolidColorBrush(&color_f(dot_hex, 1.0), None) {
                let mid_y = (block.header_rect.top + block.header_rect.bottom) * 0.5;
                let dot = D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: block.header_rect.left + 13.0 * s,
                        y: mid_y,
                    },
                    radiusX: 4.0 * s,
                    radiusY: 4.0 * s,
                };
                target.FillEllipse(&dot, &db);
            }

            if let (Some(dw), Some(fmt_lbl)) = (&self.dwrite, &self.text_label) {
                if let Ok(tb) = (&*target).CreateSolidColorBrush(&color_f(0xEFF4F1, 1.0), None) {
                    let caret = if block.expanded {
                        "\u{25BE}"
                    } else {
                        "\u{25B8}"
                    };
                    let label = format!("{} {} ({})", caret, block.name, block.count);
                    let slice = wide_slice(&label);
                    let right_limit = if block.folder_id.is_some() {
                        block.menu_rect.left - 4.0 * s
                    } else {
                        block.header_rect.right - 8.0 * s
                    };
                    if let Ok(tl) = dw.CreateTextLayout(
                        &slice,
                        fmt_lbl,
                        (right_limit - (block.header_rect.left + 22.0 * s)).max(20.0),
                        20.0 * s,
                    ) {
                        target.DrawTextLayout(
                            D2D_POINT_2F {
                                x: block.header_rect.left + 22.0 * s,
                                y: block.header_rect.top + 6.5 * s,
                            },
                            &tl,
                            &tb,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }
            }

            // Menu "•••" dots on folder block header
            if block.folder_id.is_some() {
                if let Ok(mb) = (&*target).CreateSolidColorBrush(&color_f(0x9BA7A0, 1.0), None) {
                    let mx = (block.menu_rect.left + block.menu_rect.right) * 0.5;
                    let my = (block.menu_rect.top + block.menu_rect.bottom) * 0.5;
                    for dx in [-4.5 * s, 0.0, 4.5 * s] {
                        let dot = D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: mx + dx, y: my },
                            radiusX: 1.5 * s,
                            radiusY: 1.5 * s,
                        };
                        target.FillEllipse(&dot, &mb);
                    }
                }
            }

            if block.expanded {
                if block.slots.is_empty() {
                    let empty_pocket = D2D_RECT_F {
                        left: block.rect.left + 10.0 * s,
                        top: block.header_rect.bottom + 6.0 * s,
                        right: block.rect.right - 10.0 * s,
                        bottom: (block.rect.bottom - 8.0 * s)
                            .max(block.header_rect.bottom + 24.0 * s),
                    };
                    if let Ok(pb) = (&*target).CreateSolidColorBrush(&color_f(0x090B0A, 1.0), None)
                    {
                        let pr = D2D1_ROUNDED_RECT {
                            rect: empty_pocket,
                            radiusX: 5.0 * s,
                            radiusY: 5.0 * s,
                        };
                        target.FillRoundedRectangle(&pr, &pb);
                        if let Ok(lip) =
                            (&*target).CreateSolidColorBrush(&color_f(0x252B28, 1.0), None)
                        {
                            target.DrawRoundedRectangle(&pr, &lip, 1.0, None);
                        }
                    }
                    if let (Some(dw), Some(fmt_lbl)) = (&self.dwrite, &self.text_label) {
                        if let Ok(hb) =
                            (&*target).CreateSolidColorBrush(&color_f(0x6D7871, 1.0), None)
                        {
                            let hint = wide_slice("Drop note here");
                            if let Ok(tl) = dw.CreateTextLayout(
                                &hint,
                                fmt_lbl,
                                (empty_pocket.right - empty_pocket.left - 12.0 * s).max(20.0),
                                18.0 * s,
                            ) {
                                target.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: empty_pocket.left + 8.0 * s,
                                        y: empty_pocket.top + 5.0 * s,
                                    },
                                    &tl,
                                    &hb,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                        }
                    }
                } else {
                    for slot in &block.slots {
                        // Dark recessed file-holder pocket behind each staggered folder tab
                        let pocket = D2D_RECT_F {
                            left: slot.rect.left - 3.0 * s,
                            top: slot.rect.top + 8.0 * s,
                            right: slot.rect.right + 3.0 * s,
                            bottom: slot.rect.bottom + 3.0 * s,
                        };
                        if let Ok(pb) =
                            (&*target).CreateSolidColorBrush(&color_f(0x080A09, 1.0), None)
                        {
                            let pr = D2D1_ROUNDED_RECT {
                                rect: pocket,
                                radiusX: 5.0 * s,
                                radiusY: 5.0 * s,
                            };
                            target.FillRoundedRectangle(&pr, &pb);
                            if let Ok(lip) =
                                (&*target).CreateSolidColorBrush(&color_f(0x262C29, 1.0), None)
                            {
                                target.DrawLine(
                                    D2D_POINT_2F {
                                        x: pocket.left + 3.0 * s,
                                        y: pocket.bottom,
                                    },
                                    D2D_POINT_2F {
                                        x: pocket.right - 3.0 * s,
                                        y: pocket.bottom,
                                    },
                                    &lip,
                                    1.2 * s,
                                    None,
                                );
                            }
                        }

                        // Staggered top folder-tab ear + body inside the pocket
                        let ear_w = 50.0 * s;
                        let span =
                            (slot.rect.right - slot.rect.left - ear_w - 8.0 * s).max(8.0 * s);
                        let ear_left = match slot.stagger_idx % 3 {
                            0 => slot.rect.left + 4.0 * s,
                            1 => slot.rect.left + span * 0.48,
                            _ => slot.rect.left + span,
                        };
                        let ear_rect = D2D_RECT_F {
                            left: ear_left,
                            top: slot.rect.top,
                            right: ear_left + ear_w,
                            bottom: slot.rect.top + 10.0 * s,
                        };
                        let body_rect = D2D_RECT_F {
                            left: slot.rect.left,
                            top: slot.rect.top + 6.0 * s,
                            right: slot.rect.right,
                            bottom: slot.rect.bottom,
                        };
                        if let Ok(ib) =
                            (&*target).CreateSolidColorBrush(&color_f(slot.color_hex, 0.97), None)
                        {
                            let er = D2D1_ROUNDED_RECT {
                                rect: ear_rect,
                                radiusX: 3.5 * s,
                                radiusY: 3.5 * s,
                            };
                            let br = D2D1_ROUNDED_RECT {
                                rect: body_rect,
                                radiusX: 4.5 * s,
                                radiusY: 4.5 * s,
                            };
                            target.FillRoundedRectangle(&er, &ib);
                            target.FillRoundedRectangle(&br, &ib);
                            if let Ok(edge) =
                                (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.12), None)
                            {
                                target.DrawRoundedRectangle(&br, &edge, 1.0, None);
                            }
                        }
                        if let Ok(bb) =
                            (&*target).CreateSolidColorBrush(&color_f(slot.badge_hex, 1.0), None)
                        {
                            let chip = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: ear_rect.left + 5.0 * s,
                                    top: ear_rect.top + 2.2 * s,
                                    right: ear_rect.left + 21.0 * s,
                                    bottom: ear_rect.top + 6.2 * s,
                                },
                                radiusX: 1.5 * s,
                                radiusY: 1.5 * s,
                            };
                            target.FillRoundedRectangle(&chip, &bb);

                            let bar = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: body_rect.left + 4.0 * s,
                                    top: body_rect.top + 4.5 * s,
                                    right: body_rect.left + 7.5 * s,
                                    bottom: body_rect.bottom - 4.5 * s,
                                },
                                radiusX: 1.5 * s,
                                radiusY: 1.5 * s,
                            };
                            target.FillRoundedRectangle(&bar, &bb);
                        }
                        if let (Some(dw), Some(fmt_lbl)) = (&self.dwrite, &self.text_label) {
                            if let Ok(tb) =
                                (&*target).CreateSolidColorBrush(&color_f(TEXT, 1.0), None)
                            {
                                let display = if slot.title.trim().is_empty() {
                                    "Untitled"
                                } else {
                                    slot.title.as_str()
                                };
                                let slice = wide_slice(display);
                                if let Ok(tl) = dw.CreateTextLayout(
                                    &slice,
                                    fmt_lbl,
                                    (slot.close_rect.left - body_rect.left - 14.0 * s).max(20.0),
                                    18.0 * s,
                                ) {
                                    target.DrawTextLayout(
                                        D2D_POINT_2F {
                                            x: body_rect.left + 12.0 * s,
                                            y: body_rect.top + 4.5 * s,
                                        },
                                        &tl,
                                        &tb,
                                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                    );
                                }
                            }
                        }
                        draw_close_only_button(target, s, TEXT, slot.close_rect);
                    }
                }
            }
            target.PopAxisAlignedClip();
        }
    }
    unsafe fn draw_leetcode_widget(
        &self,
        target: &ID2D1DCRenderTarget,
        layout: &Layout,
        board: &Board,
        leetcode_loading: bool,
    ) {
        let s = layout.scale;
        let rl = layout.build_rack_layout(board);
        let lc = layout.leetcode_layout(board, &rl);
        let rect = lc.rect;
        if rect.bottom - rect.top < 24.0 * s || rect.right - rect.left < 120.0 * s {
            return;
        }

        // Soft shadow + white rounded card
        if let Ok(shadow) = (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.08), None) {
            let sr = D2D_RECT_F {
                left: rect.left + 2.0 * s,
                top: rect.top + 3.0 * s,
                right: rect.right + 3.0 * s,
                bottom: rect.bottom + 4.0 * s,
            };
            let srr = D2D1_ROUNDED_RECT {
                rect: sr,
                radiusX: 11.0 * s,
                radiusY: 11.0 * s,
            };
            target.FillRoundedRectangle(&srr, &shadow);
        }
        if let Ok(bg) = (&*target).CreateSolidColorBrush(&color_f(0xFFFFFF, 0.98), None) {
            let rr = D2D1_ROUNDED_RECT {
                rect,
                radiusX: 11.0 * s,
                radiusY: 11.0 * s,
            };
            target.FillRoundedRectangle(&rr, &bg);
            if let Ok(border) = (&*target).CreateSolidColorBrush(&color_f(0xD4DAD5, 1.0), None) {
                target.DrawRoundedRectangle(&rr, &border, 1.0, None);
            }
        }

        target.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

        // LeetCode icon in header
        let icon_x = rect.left + 12.0 * s;
        let icon_y = rect.top + 11.0 * s;
        let icon_sz = 18.0 * s;
        if let Ok(dark_b) = (&*target).CreateSolidColorBrush(&color_f(0x1E293B, 1.0), None) {
            // Left bracket '<'
            target.DrawLine(
                D2D_POINT_2F {
                    x: icon_x + icon_sz * 0.55,
                    y: icon_y + 2.0 * s,
                },
                D2D_POINT_2F {
                    x: icon_x + 2.0 * s,
                    y: icon_y + icon_sz * 0.5,
                },
                &dark_b,
                2.0 * s,
                None,
            );
            target.DrawLine(
                D2D_POINT_2F {
                    x: icon_x + 2.0 * s,
                    y: icon_y + icon_sz * 0.5,
                },
                D2D_POINT_2F {
                    x: icon_x + icon_sz * 0.55,
                    y: icon_y + icon_sz - 2.0 * s,
                },
                &dark_b,
                2.0 * s,
                None,
            );
        }
        if let Ok(amber_b) = (&*target).CreateSolidColorBrush(&color_f(0xF59E0B, 1.0), None) {
            // Amber accent curve / bar on right
            target.DrawLine(
                D2D_POINT_2F {
                    x: icon_x + icon_sz * 0.55,
                    y: icon_y + icon_sz * 0.30,
                },
                D2D_POINT_2F {
                    x: icon_x + icon_sz * 0.90,
                    y: icon_y + icon_sz * 0.50,
                },
                &amber_b,
                2.0 * s,
                None,
            );
            target.DrawLine(
                D2D_POINT_2F {
                    x: icon_x + icon_sz * 0.55,
                    y: icon_y + icon_sz * 0.70,
                },
                D2D_POINT_2F {
                    x: icon_x + icon_sz * 0.90,
                    y: icon_y + icon_sz * 0.50,
                },
                &amber_b,
                2.0 * s,
                None,
            );
        }

        // Collapse chevron, Refresh icon, Overflow "..." menu
        if let Ok(btn_bg) = (&*target).CreateSolidColorBrush(&color_f(0xF1F5F9, 1.0), None) {
            for r in [lc.collapse_rect, lc.refresh_rect, lc.menu_rect] {
                let rr = D2D1_ROUNDED_RECT {
                    rect: r,
                    radiusX: 5.0 * s,
                    radiusY: 5.0 * s,
                };
                target.FillRoundedRectangle(&rr, &btn_bg);
            }
        }
        if let Ok(icon_b) = (&*target).CreateSolidColorBrush(&color_f(MUTED, 0.9), None) {
            // Collapse chevron
            let cx = (lc.collapse_rect.left + lc.collapse_rect.right) * 0.5;
            let cy = (lc.collapse_rect.top + lc.collapse_rect.bottom) * 0.5;
            let d = 3.2 * s;
            if board.leetcode_collapsed {
                target.DrawLine(
                    D2D_POINT_2F { x: cx - d, y: cy + d * 0.5 },
                    D2D_POINT_2F { x: cx, y: cy - d * 0.6 },
                    &icon_b,
                    1.4 * s,
                    None,
                );
                target.DrawLine(
                    D2D_POINT_2F { x: cx, y: cy - d * 0.6 },
                    D2D_POINT_2F { x: cx + d, y: cy + d * 0.5 },
                    &icon_b,
                    1.4 * s,
                    None,
                );
            } else {
                target.DrawLine(
                    D2D_POINT_2F { x: cx - d, y: cy - d * 0.5 },
                    D2D_POINT_2F { x: cx, y: cy + d * 0.6 },
                    &icon_b,
                    1.4 * s,
                    None,
                );
                target.DrawLine(
                    D2D_POINT_2F { x: cx, y: cy + d * 0.6 },
                    D2D_POINT_2F { x: cx + d, y: cy - d * 0.5 },
                    &icon_b,
                    1.4 * s,
                    None,
                );
            }

            // Refresh circular glyph
            let rx = (lc.refresh_rect.left + lc.refresh_rect.right) * 0.5;
            let ry = (lc.refresh_rect.top + lc.refresh_rect.bottom) * 0.5;
            let ref_col = if leetcode_loading { PRIMARY } else { MUTED };
            if let Ok(rb) = (&*target).CreateSolidColorBrush(&color_f(ref_col, 0.95), None) {
                let circle = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: rx, y: ry },
                    radiusX: 4.5 * s,
                    radiusY: 4.5 * s,
                };
                target.DrawEllipse(&circle, &rb, 1.3 * s, None);
                target.DrawLine(
                    D2D_POINT_2F { x: rx + 2.2 * s, y: ry - 4.2 * s },
                    D2D_POINT_2F { x: rx + 5.2 * s, y: ry - 4.2 * s },
                    &rb,
                    1.3 * s,
                    None,
                );
                target.DrawLine(
                    D2D_POINT_2F { x: rx + 5.2 * s, y: ry - 4.2 * s },
                    D2D_POINT_2F { x: rx + 5.2 * s, y: ry - 1.4 * s },
                    &rb,
                    1.3 * s,
                    None,
                );
            }

            // Menu dots "..."
            let mx = (lc.menu_rect.left + lc.menu_rect.right) * 0.5;
            let my = (lc.menu_rect.top + lc.menu_rect.bottom) * 0.5;
            for dx in [-4.0 * s, 0.0, 4.0 * s] {
                let dot = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: mx + dx, y: my },
                    radiusX: 1.3 * s,
                    radiusY: 1.3 * s,
                };
                target.FillEllipse(&dot, &icon_b);
            }
        }

        if let (Some(dwrite), Some(fmt_title), Some(fmt_label)) =
            (&self.dwrite, &self.text_title, &self.text_label)
        {
            if let Ok(txt_b) = (&*target).CreateSolidColorBrush(&color_f(TEXT, 1.0), None) {
                let title_w = (lc.collapse_rect.left - (rect.left + 36.0 * s) - 4.0 * s).max(40.0);
                let ts = wide_slice("LeetCode Tracker");
                if let Ok(tl) = dwrite.CreateTextLayout(&ts, fmt_title, title_w, 18.0 * s) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: rect.left + 36.0 * s,
                            y: rect.top + 6.0 * s,
                        },
                        &tl,
                        &txt_b,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
            }

            let err_hint = board
                .leetcode_cache
                .as_ref()
                .and_then(|c| c.last_error.as_deref());
            let uname_text = match board
                .leetcode_username
                .as_deref()
                .map(str::trim)
                .filter(|u| !u.is_empty())
            {
                Some(u) if leetcode_loading => format!("@{} · Syncing...", u),
                Some(u) if err_hint.is_some() => format!("@{} · {}", u, err_hint.unwrap()),
                Some(u) => format!("@{}", u),
                None if leetcode_loading => "Syncing daily...".to_string(),
                None => "Set username".to_string(),
            };
            let uname_col = if board
                .leetcode_username
                .as_deref()
                .map_or(true, |u| u.trim().is_empty())
            {
                0x0369A1
            } else if err_hint.is_some() && !leetcode_loading {
                0xDC2626
            } else {
                MUTED
            };
            if let Ok(ub) = (&*target).CreateSolidColorBrush(&color_f(uname_col, 0.95), None) {
                let us = wide_slice(&uname_text);
                if let Ok(ul) = dwrite.CreateTextLayout(
                    &us,
                    fmt_label,
                    (lc.username_rect.right - lc.username_rect.left).max(40.0),
                    14.0 * s,
                ) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: lc.username_rect.left,
                            y: lc.username_rect.top,
                        },
                        &ul,
                        &ub,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
            }

            if board.leetcode_collapsed {
                target.PopAxisAlignedClip();
                return;
            }

            let snap: Option<&LeetCodeSnapshot> = board.leetcode_cache.as_ref();
            let daily = snap.and_then(|sn| sn.daily.as_ref());
            let probs = snap.and_then(|sn| sn.problems.as_ref());
            let contest = snap.and_then(|sn| sn.contest.as_ref());

            // 1. Daily Challenge Banner
            let d_status = daily.map(|d| d.status).unwrap_or_else(|| {
                if board
                    .leetcode_username
                    .as_deref()
                    .map_or(true, |u| u.trim().is_empty())
                {
                    DailyStatus::NoUsername
                } else {
                    DailyStatus::Unavailable
                }
            });
            let (d_bg, d_border, d_fg, d_badge, d_label) = match d_status {
                DailyStatus::Solved => (
                    0xDCFCE7,
                    0x86EFAC,
                    0x166534,
                    0x16A34A,
                    "Daily Challenge Solved!",
                ),
                DailyStatus::NotSolved => (
                    0xFEF2F2,
                    0xFECACA,
                    0x991B1B,
                    0xDC2626,
                    "Daily · Not Solved",
                ),
                DailyStatus::UncertainRecentLimit => (
                    0xFEF3C7,
                    0xFDE68A,
                    0x92400E,
                    0xD97706,
                    "Daily · Outside 20 AC",
                ),
                DailyStatus::NoUsername => (
                    0xF1F5F9,
                    0xCBD5E1,
                    0x475569,
                    0x64748B,
                    "Daily · Set username",
                ),
                DailyStatus::Unavailable => (
                    0xF1F5F9,
                    0xCBD5E1,
                    0x475569,
                    0x64748B,
                    "Daily · Unavailable",
                ),
            };
            let dr = lc.daily_rect;
            if let Ok(dbb) = (&*target).CreateSolidColorBrush(&color_f(d_bg, 1.0), None) {
                let drr = D2D1_ROUNDED_RECT {
                    rect: dr,
                    radiusX: 8.0 * s,
                    radiusY: 8.0 * s,
                };
                target.FillRoundedRectangle(&drr, &dbb);
                if let Ok(dbd) = (&*target).CreateSolidColorBrush(&color_f(d_border, 1.0), None) {
                    target.DrawRoundedRectangle(&drr, &dbd, 1.0, None);
                }
            }
            // Status circle indicator
            let dot_cx = dr.left + 13.0 * s;
            let dot_cy = dr.top + 13.0 * s;
            if let Ok(ib) = (&*target).CreateSolidColorBrush(&color_f(d_badge, 1.0), None) {
                let e = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: dot_cx, y: dot_cy },
                    radiusX: 6.0 * s,
                    radiusY: 6.0 * s,
                };
                target.FillEllipse(&e, &ib);
                if d_status == DailyStatus::Solved {
                    if let Ok(wb) = (&*target).CreateSolidColorBrush(&color_f(0xFFFFFF, 1.0), None) {
                        target.DrawLine(
                            D2D_POINT_2F { x: dot_cx - 2.8 * s, y: dot_cy + 0.2 * s },
                            D2D_POINT_2F { x: dot_cx - 0.6 * s, y: dot_cy + 2.4 * s },
                            &wb,
                            1.4 * s,
                            None,
                        );
                        target.DrawLine(
                            D2D_POINT_2F { x: dot_cx - 0.6 * s, y: dot_cy + 2.4 * s },
                            D2D_POINT_2F { x: dot_cx + 3.0 * s, y: dot_cy - 2.2 * s },
                            &wb,
                            1.4 * s,
                            None,
                        );
                    }
                }
            }
            if let Ok(dfb) = (&*target).CreateSolidColorBrush(&color_f(d_fg, 1.0), None) {
                let date_str = daily
                    .and_then(|d| {
                        d.completed_date
                            .as_deref()
                            .or((!d.date.is_empty()).then_some(d.date.as_str()))
                    })
                    .map(format_daily_display_date)
                    .unwrap_or_default();
                let date_w = if date_str.is_empty() { 0.0 } else { 72.0 * s };
                let lbl_s = wide_slice(d_label);
                if let Ok(ll) = dwrite.CreateTextLayout(
                    &lbl_s,
                    fmt_label,
                    (dr.right - dr.left - 28.0 * s - date_w).max(40.0),
                    15.0 * s,
                ) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: dr.left + 24.0 * s,
                            y: dr.top + 5.0 * s,
                        },
                        &ll,
                        &dfb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
                if !date_str.is_empty() {
                    let ds = wide_slice(&date_str);
                    if let Ok(dl) = dwrite.CreateTextLayout(&ds, fmt_label, date_w, 15.0 * s) {
                        let _ = dl.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                        target.DrawTextLayout(
                            D2D_POINT_2F {
                                x: dr.right - 8.0 * s - date_w,
                                y: dr.top + 5.0 * s,
                            },
                            &dl,
                            &dfb,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }
                let prob_line = match daily {
                    Some(d) => match d.difficulty.as_deref() {
                        Some(diff) if !diff.is_empty() => format!("{} · {}  ↗", d.title, diff),
                        _ => format!("{}  ↗", d.title),
                    },
                    None => snap
                        .and_then(|sn| sn.last_error.as_deref())
                        .unwrap_or("Click refresh to fetch daily challenge")
                        .to_string(),
                };
                let ps = wide_slice(&prob_line);
                if let Ok(pl) = dwrite.CreateTextLayout(
                    &ps,
                    fmt_label,
                    (dr.right - dr.left - 30.0 * s).max(40.0),
                    16.0 * s,
                ) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: dr.left + 24.0 * s,
                            y: dr.top + 21.0 * s,
                        },
                        &pl,
                        &dfb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
            }

            // 2. Compact Metric Cards Row (Today, Total Solved, Contest Rating)
            let stats_top = dr.bottom + 8.0 * s;
            let stats_h = 38.0 * s;
            let inner_l = rect.left + 10.0 * s;
            let inner_r = rect.right - 10.0 * s;
            let gap3 = 6.0 * s;
            let col3_w = ((inner_r - inner_l) - gap3 * 2.0) / 3.0;

            let today_val = match d_status {
                DailyStatus::Solved => "1 / 1".to_string(),
                DailyStatus::NotSolved => "0 / 1".to_string(),
                _ => "—".to_string(),
            };
            let total_val = probs
                .and_then(|p| p.total_solved)
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".to_string());
            let rating_val = contest
                .and_then(|c| c.rating)
                .map(|r| format!("{}", r.round() as i32))
                .unwrap_or_else(|| "—".to_string());

            let cards = [
                (&today_val, "Today"),
                (&total_val, "Total Solved"),
                (&rating_val, "Contest Rating"),
            ];
            for (idx, (val, lbl)) in cards.iter().enumerate() {
                let cr = D2D_RECT_F {
                    left: inner_l + idx as f32 * (col3_w + gap3),
                    top: stats_top,
                    right: inner_l + idx as f32 * (col3_w + gap3) + col3_w,
                    bottom: stats_top + stats_h,
                };
                if let Ok(cbg) = (&*target).CreateSolidColorBrush(&color_f(0xF8FAF5, 1.0), None) {
                    let crr = D2D1_ROUNDED_RECT {
                        rect: cr,
                        radiusX: 7.0 * s,
                        radiusY: 7.0 * s,
                    };
                    target.FillRoundedRectangle(&crr, &cbg);
                    if let Ok(cbd) =
                        (&*target).CreateSolidColorBrush(&color_f(0xE2E8F0, 1.0), None)
                    {
                        target.DrawRoundedRectangle(&crr, &cbd, 1.0, None);
                    }
                }
                if let Ok(vb) = (&*target).CreateSolidColorBrush(&color_f(TEXT, 1.0), None) {
                    let vs = wide_slice(val);
                    let _ = fmt_title.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    if let Ok(vl) = dwrite.CreateTextLayout(&vs, fmt_title, col3_w, 18.0 * s) {
                        target.DrawTextLayout(
                            D2D_POINT_2F { x: cr.left, y: cr.top + 3.0 * s },
                            &vl,
                            &vb,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                    let _ = fmt_title.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                }
                if let Ok(mb) = (&*target).CreateSolidColorBrush(&color_f(MUTED, 0.9), None) {
                    let ls = wide_slice(lbl);
                    if let Ok(ll) = dwrite.CreateTextLayout(&ls, fmt_label, col3_w, 14.0 * s) {
                        let _ = ll.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        target.DrawTextLayout(
                            D2D_POINT_2F { x: cr.left, y: cr.top + 21.0 * s },
                            &ll,
                            &mb,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }
            }

            // 3. Difficulty Breakdown + Total Submissions + Contest Rank/Attended
            let diff_top = stats_top + stats_h + 6.0 * s;
            let diff_h = 20.0 * s;
            let gap4 = 4.0 * s;
            let col4_w = ((inner_r - inner_l) - gap4 * 3.0) / 4.0;
            let easy_s = probs
                .and_then(|p| p.easy_solved)
                .map(|v| format!("E {}", v))
                .unwrap_or_else(|| "E —".to_string());
            let med_s = probs
                .and_then(|p| p.medium_solved)
                .map(|v| format!("M {}", v))
                .unwrap_or_else(|| "M —".to_string());
            let hard_s = probs
                .and_then(|p| p.hard_solved)
                .map(|v| format!("H {}", v))
                .unwrap_or_else(|| "H —".to_string());
            let subs_s = probs
                .and_then(|p| p.total_submissions)
                .map(|v| format!("Sub {}", format_compact_num(v)))
                .unwrap_or_else(|| "Sub —".to_string());
            let diff_pills = [
                (easy_s, 0xECFDF5, 0x059669),
                (med_s, 0xFFFBEB, 0xD97706),
                (hard_s, 0xFFF1F2, 0xE11D48),
                (subs_s, 0xF1F5F9, 0x475569),
            ];
            for (idx, (txt, pbg, pfg)) in diff_pills.iter().enumerate() {
                let pr = D2D_RECT_F {
                    left: inner_l + idx as f32 * (col4_w + gap4),
                    top: diff_top,
                    right: inner_l + idx as f32 * (col4_w + gap4) + col4_w,
                    bottom: diff_top + diff_h,
                };
                if let Ok(bgb) = (&*target).CreateSolidColorBrush(&color_f(*pbg, 1.0), None) {
                    let prr = D2D1_ROUNDED_RECT {
                        rect: pr,
                        radiusX: 5.0 * s,
                        radiusY: 5.0 * s,
                    };
                    target.FillRoundedRectangle(&prr, &bgb);
                }
                if let Ok(fgb) = (&*target).CreateSolidColorBrush(&color_f(*pfg, 1.0), None) {
                    let ts = wide_slice(txt);
                    if let Ok(tl) = dwrite.CreateTextLayout(&ts, fmt_label, col4_w, diff_h) {
                        let _ = tl.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let _ = tl.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        target.DrawTextLayout(
                            D2D_POINT_2F { x: pr.left, y: pr.top },
                            &tl,
                            &fgb,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }
            }

            // Contest Rank & Participation line
            let cmeta_top = diff_top + diff_h + 5.0 * s;
            let rank_str = contest
                .and_then(|c| c.global_ranking)
                .map(|r| format!("Rank #{}", format_with_commas(r)))
                .unwrap_or_else(|| "Rank —".to_string());
            let att_str = contest
                .and_then(|c| c.attended_count)
                .map(|a| format!("Contests: {}", a))
                .unwrap_or_else(|| "Contests: —".to_string());
            let cmeta_str = format!("{}  ·  {}", rank_str, att_str);
            if let Ok(mb) = (&*target).CreateSolidColorBrush(&color_f(MUTED, 0.95), None) {
                let ms = wide_slice(&cmeta_str);
                if let Ok(ml) = dwrite.CreateTextLayout(
                    &ms,
                    fmt_label,
                    (inner_r - inner_l).max(60.0),
                    14.0 * s,
                ) {
                    target.DrawTextLayout(
                        D2D_POINT_2F { x: inner_l, y: cmeta_top },
                        &ml,
                        &mb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
            }

            // 4. Contest Rating History Chart
            let chart_top = cmeta_top + 18.0 * s;
            let chart_bottom = (rect.bottom - 18.0 * s).max(chart_top + 28.0 * s);
            let axis_w = 30.0 * s;
            let plot = D2D_RECT_F {
                left: inner_l + axis_w,
                top: chart_top + 4.0 * s,
                right: inner_r - 6.0 * s,
                bottom: chart_bottom,
            };

            let pts: Vec<&crate::leetcode::RatingPoint> = contest
                .map(|c| {
                    let len = c.history.len();
                    let start = len.saturating_sub(12);
                    c.history[start..].iter().collect()
                })
                .unwrap_or_default();

            if pts.len() >= 2 && plot.right > plot.left + 20.0 && plot.bottom > plot.top + 16.0 {
                let min_r = pts.iter().map(|p| p.rating).fold(f32::INFINITY, f32::min);
                let max_r = pts.iter().map(|p| p.rating).fold(f32::NEG_INFINITY, f32::max);
                let y_min = ((min_r - 60.0) / 100.0).floor() * 100.0;
                let y_max = (((max_r + 60.0) / 100.0).ceil() * 100.0).max(y_min + 200.0);
                let y_mid = ((y_min + y_max) * 0.5).round();

                if let Ok(grid_b) =
                    (&*target).CreateSolidColorBrush(&color_f(0xE2E8F0, 0.9), None)
                {
                    if let Ok(lbl_b) =
                        (&*target).CreateSolidColorBrush(&color_f(MUTED, 0.75), None)
                    {
                        for (val, py) in [
                            (y_max, plot.top),
                            (y_mid, (plot.top + plot.bottom) * 0.5),
                            (y_min, plot.bottom),
                        ] {
                            target.DrawLine(
                                D2D_POINT_2F { x: plot.left, y: py },
                                D2D_POINT_2F { x: plot.right, y: py },
                                &grid_b,
                                0.8,
                                None,
                            );
                            let ys = wide_slice(&format!("{}", val.round() as i32));
                            if let Ok(yl) = dwrite.CreateTextLayout(&ys, fmt_label, axis_w - 4.0 * s, 12.0 * s) {
                                let _ = yl.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                                target.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: inner_l,
                                        y: py - 7.0 * s,
                                    },
                                    &yl,
                                    &lbl_b,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                        }
                    }
                }

                let n = pts.len();
                let plot_w = plot.right - plot.left;
                let plot_h = plot.bottom - plot.top;
                let coords: Vec<D2D_POINT_2F> = pts
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let px = plot.left + (i as f32 / (n - 1) as f32) * plot_w;
                        let frac = ((p.rating - y_min) / (y_max - y_min)).clamp(0.0, 1.0);
                        let py = plot.bottom - frac * plot_h;
                        D2D_POINT_2F { x: px, y: py }
                    })
                    .collect();

                if let Some(factory) = &self.factory {
                    if let Ok(geo) = factory.CreatePathGeometry() {
                        if let Ok(sink) = geo.Open() {
                            sink.BeginFigure(
                                D2D_POINT_2F {
                                    x: coords[0].x,
                                    y: plot.bottom,
                                },
                                D2D1_FIGURE_BEGIN_FILLED,
                            );
                            for pt in &coords {
                                sink.AddLine(*pt);
                            }
                            sink.AddLine(D2D_POINT_2F {
                                x: coords[coords.len() - 1].x,
                                y: plot.bottom,
                            });
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                            let _ = sink.Close();
                            if let Ok(fill_b) =
                                (&*target).CreateSolidColorBrush(&color_f(0x10B981, 0.16), None)
                            {
                                target.FillGeometry(&geo, &fill_b, None);
                            }
                        }
                    }
                }

                if let Ok(line_b) =
                    (&*target).CreateSolidColorBrush(&color_f(0x10B981, 1.0), None)
                {
                    for pair in coords.windows(2) {
                        target.DrawLine(pair[0], pair[1], &line_b, 1.6 * s, None);
                    }
                    for pt in &coords {
                        let dot = D2D1_ELLIPSE {
                            point: *pt,
                            radiusX: 2.3 * s,
                            radiusY: 2.3 * s,
                        };
                        target.FillEllipse(&dot, &line_b);
                    }
                }

                if let Ok(lbl_b) = (&*target).CreateSolidColorBrush(&color_f(MUTED, 0.8), None) {
                    let first_dt = format_short_date(pts[0].start_time);
                    let last_dt = format_short_date(pts[pts.len() - 1].start_time);
                    let f_s = wide_slice(&first_dt);
                    if let Ok(fl) = dwrite.CreateTextLayout(&f_s, fmt_label, 60.0 * s, 14.0 * s) {
                        target.DrawTextLayout(
                            D2D_POINT_2F {
                                x: plot.left,
                                y: plot.bottom + 2.0 * s,
                            },
                            &fl,
                            &lbl_b,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                    let l_s = wide_slice(&last_dt);
                    if let Ok(ll) = dwrite.CreateTextLayout(&l_s, fmt_label, 60.0 * s, 14.0 * s) {
                        let _ = ll.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                        target.DrawTextLayout(
                            D2D_POINT_2F {
                                x: plot.right - 60.0 * s,
                                y: plot.bottom + 2.0 * s,
                            },
                            &ll,
                            &lbl_b,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }
            } else {
                if let Ok(bg_c) = (&*target).CreateSolidColorBrush(&color_f(0xF8FAF5, 1.0), None) {
                    let cr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: inner_l,
                            top: chart_top,
                            right: inner_r,
                            bottom: chart_bottom + 8.0 * s,
                        },
                        radiusX: 6.0 * s,
                        radiusY: 6.0 * s,
                    };
                    target.FillRoundedRectangle(&cr, &bg_c);
                }
                if let Ok(mb) = (&*target).CreateSolidColorBrush(
                    &color_f(
                        if snap.and_then(|sn| sn.last_error.as_ref()).is_some() {
                            0xDC2626
                        } else {
                            MUTED
                        },
                        0.85,
                    ),
                    None,
                ) {
                    let msg = if let Some(err) = snap.and_then(|sn| sn.last_error.as_deref()) {
                        err.to_string()
                    } else if pts.len() == 1 {
                        format!("1 contest: {:.0}", pts[0].rating)
                    } else {
                        "No contest rating history".to_string()
                    };
                    let ms = wide_slice(&msg);
                    if let Ok(ml) = dwrite.CreateTextLayout(
                        &ms,
                        fmt_label,
                        (inner_r - inner_l).max(40.0),
                        (chart_bottom + 8.0 * s - chart_top).max(20.0),
                    ) {
                        let _ = ml.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let _ = ml.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        target.DrawTextLayout(
                            D2D_POINT_2F { x: inner_l, y: chart_top },
                            &ml,
                            &mb,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }
            }
        }

        target.PopAxisAlignedClip();
    }
    unsafe fn draw_note_card(
        &mut self,
        target: &ID2D1DCRenderTarget,
        layout: &Layout,
        note: &Note,
        drop_hl: bool,
        scroll_y: f32,
        _active_resize_edge: Option<ResizeEdge>,
        is_editing: bool,
    ) {
        let rect = layout.note_rect(note);
        let s = layout.scale;
        let cx = (rect.left + rect.right) / 2.0;
        let cy = (rect.top + rect.bottom) / 2.0;
        if note.rotation.abs() > 0.05 {
            target.SetTransform(&rotation_matrix(cx, cy, note.rotation));
        }
        let (bg_hex, text_hex) = note.color.colors();
        let bg_alpha = if note.archived || note.done {
            0.72
        } else {
            1.0
        };
        let (menu_rect, min_rect, archive_rect, close_rect) = layout.note_button_rects(rect);
        let pin_rect = layout.note_pin_rect(rect);

        if let Ok(note_shadow) = (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.08), None) {
            let sr = D2D_RECT_F {
                left: rect.left + 3.0 * s,
                top: rect.top + 3.0 * s,
                right: rect.right + 3.0 * s,
                bottom: rect.bottom + 3.0 * s,
            };
            let srr = D2D1_ROUNDED_RECT {
                rect: sr,
                radiusX: 8.0 * s,
                radiusY: 8.0 * s,
            };
            target.FillRoundedRectangle(&srr, &note_shadow);
        }
        if let Ok(note_bg) = (&*target).CreateSolidColorBrush(&color_f(bg_hex, bg_alpha), None) {
            let outline_hex = if drop_hl { PRIMARY } else { OUTLINE };
            let outline_w = if drop_hl { 2.2 * s } else { 1.0 };
            if let Ok(note_outline) =
                (&*target).CreateSolidColorBrush(&color_f(outline_hex, 0.85), None)
            {
                let rr = D2D1_ROUNDED_RECT {
                    rect,
                    radiusX: 8.0 * s,
                    radiusY: 8.0 * s,
                };
                target.FillRoundedRectangle(&rr, &note_bg);
                target.DrawRoundedRectangle(&rr, &note_outline, outline_w, None);
            }
        }
        target.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        let bmp = note
            .image_path
            .as_deref()
            .and_then(|p| self.get_or_load_bitmap(target, p));

        let has_footer = note.tag.is_some() || note.show_mark_done || note.done;
        let footer_reserve = if has_footer { 36.0 * s } else { 10.0 * s };
        let body_bottom = (rect.bottom - footer_reserve).max(rect.top + 36.0 * s);

        if let (Some(dwrite), Some(fmt_title), Some(fmt_body), Some(fmt_label)) = (
            &self.dwrite,
            &self.text_title,
            &self.text_body,
            &self.text_label,
        ) {
            draw_card_pin_glyph(target, s, text_hex, pin_rect, note.pinned);

            if let Ok(title_brush) = (&*target).CreateSolidColorBrush(&color_f(text_hex, 1.0), None)
            {
                if let Ok(body_brush) =
                    (&*target).CreateSolidColorBrush(&color_f(text_hex, 0.9), None)
                {
                    let title_right = pin_rect.left - 6.0 * s;
                    let title_rect = D2D_RECT_F {
                        left: rect.left + 12.0 * s,
                        top: rect.top + 8.0 * s,
                        right: title_right.max(rect.left + 24.0 * s),
                        bottom: rect.top + 30.0 * s,
                    };
                    if !is_editing {
                        let t_slice = wide_slice(&note.title);
                        if !t_slice.is_empty() {
                            if let Ok(t_layout) = dwrite.CreateTextLayout(
                                &t_slice,
                                fmt_title,
                                title_rect.right - title_rect.left,
                                22.0 * s,
                            ) {
                                target.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: title_rect.left,
                                        y: title_rect.top,
                                    },
                                    &t_layout,
                                    &title_brush,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                        }
                    }

                    let mut body_top = rect.top + 34.0 * s;
                    if let Some(bitmap) = bmp {
                        let avail_h = body_bottom - body_top;
                        let img_h = if note.body.trim().is_empty() && note.shortcuts.is_empty() {
                            avail_h.max(40.0 * s)
                        } else {
                            (avail_h * 0.56).max(52.0 * s)
                        };
                        let img_rect = D2D_RECT_F {
                            left: rect.left + 12.0 * s,
                            top: body_top,
                            right: rect.right - 12.0 * s,
                            bottom: (body_top + img_h).min(body_bottom),
                        };
                        draw_bitmap_cover(target, &bitmap, img_rect);
                        body_top = img_rect.bottom + 6.0 * s;
                    }

                    if !note.shortcuts.is_empty() {
                        let mut row_y = body_top + 2.0 * s;
                        let row_step = 24.0 * s;
                        let left_x = rect.left + 12.0 * s;
                        let right_x = rect.right - 12.0 * s;
                        let row_w = (right_x - left_x).max(60.0);
                        for sc in &note.shortcuts {
                            if row_y + 18.0 * s > body_bottom {
                                break;
                            }
                            let l_slice = wide_slice(&sc.label);
                            if let Ok(ll) =
                                dwrite.CreateTextLayout(&l_slice, fmt_label, row_w * 0.55, 18.0 * s)
                            {
                                target.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: left_x,
                                        y: row_y,
                                    },
                                    &ll,
                                    &body_brush,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                            let k_slice = wide_slice(&sc.keys);
                            if let Ok(kl) =
                                dwrite.CreateTextLayout(&k_slice, fmt_label, row_w * 0.55, 18.0 * s)
                            {
                                let _ = kl.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                                target.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: right_x - row_w * 0.55,
                                        y: row_y,
                                    },
                                    &kl,
                                    &title_brush,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                            row_y += row_step;
                        }
                    } else if !is_editing && body_top < body_bottom - 4.0 * s {
                        let body_rect = D2D_RECT_F {
                            left: rect.left + 12.0 * s,
                            top: body_top,
                            right: (rect.right - 16.0 * s).max(rect.left + 32.0 * s),
                            bottom: body_bottom,
                        };
                        let view_w = (body_rect.right - body_rect.left).max(20.0);
                        let view_h = (body_rect.bottom - body_rect.top).max(12.0);
                        let max_scroll = layout.note_max_scroll(note);
                        let clamped_scroll = scroll_y.clamp(0.0, max_scroll);
                        let content_h = if note_has_checklist(note) {
                            let row_h = 22.0 * s;
                            let box_sz = 13.0 * s;
                            let lines: Vec<&str> = note.body.lines().collect();
                            let total_h = lines.len().max(1) as f32 * row_h;
                            target.PushAxisAlignedClip(
                                &body_rect,
                                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                            );
                            for (idx, line) in lines.iter().enumerate() {
                                let y = body_rect.top + idx as f32 * row_h - clamped_scroll;
                                if y + row_h < body_rect.top || y > body_rect.bottom {
                                    continue;
                                }
                                if let Some((checked, item_txt)) = parse_checklist_line(line) {
                                    let cb_rect = D2D_RECT_F {
                                        left: body_rect.left + 1.0 * s,
                                        top: y + (row_h - box_sz) * 0.5,
                                        right: body_rect.left + 1.0 * s + box_sz,
                                        bottom: y + (row_h + box_sz) * 0.5,
                                    };
                                    let crr = D2D1_ROUNDED_RECT {
                                        rect: cb_rect,
                                        radiusX: 2.5 * s,
                                        radiusY: 2.5 * s,
                                    };
                                    target.DrawRoundedRectangle(&crr, &body_brush, 1.3 * s, None);
                                    if checked {
                                        let inner = D2D_RECT_F {
                                            left: cb_rect.left + 2.5 * s,
                                            top: cb_rect.top + 2.5 * s,
                                            right: cb_rect.right - 2.5 * s,
                                            bottom: cb_rect.bottom - 2.5 * s,
                                        };
                                        let irr = D2D1_ROUNDED_RECT {
                                            rect: inner,
                                            radiusX: 1.5 * s,
                                            radiusY: 1.5 * s,
                                        };
                                        target.FillRoundedRectangle(&irr, &title_brush);
                                    }
                                    let t_slice = wide_slice(item_txt);
                                    if !t_slice.is_empty() {
                                        if let Ok(tl) = dwrite.CreateTextLayout(
                                            &t_slice,
                                            fmt_body,
                                            (view_w - box_sz - 10.0 * s).max(16.0),
                                            row_h,
                                        ) {
                                            if checked {
                                                let _ = tl.SetStrikethrough(
                                                    BOOL(1),
                                                    DWRITE_TEXT_RANGE {
                                                        startPosition: 0,
                                                        length: t_slice.len() as u32,
                                                    },
                                                );
                                            }
                                            target.DrawTextLayout(
                                                D2D_POINT_2F {
                                                    x: body_rect.left + box_sz + 8.0 * s,
                                                    y: y + 1.5 * s,
                                                },
                                                &tl,
                                                &body_brush,
                                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                            );
                                        }
                                    }
                                } else {
                                    let t_slice = wide_slice(line);
                                    if !t_slice.is_empty() {
                                        if let Ok(tl) = dwrite.CreateTextLayout(
                                            &t_slice,
                                            fmt_body,
                                            view_w,
                                            row_h,
                                        ) {
                                            target.DrawTextLayout(
                                                D2D_POINT_2F {
                                                    x: body_rect.left,
                                                    y: y + 1.5 * s,
                                                },
                                                &tl,
                                                &body_brush,
                                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                            );
                                        }
                                    }
                                }
                            }
                            target.PopAxisAlignedClip();
                            total_h
                        } else {
                            let content_h = measure_wrapped_height(&note.body, view_w, 14.0 * s, false);
                            let b_slice = wide_slice(&note.body);
                            if !b_slice.is_empty() {
                                if let Ok(b_layout) = dwrite.CreateTextLayout(
                                    &b_slice,
                                    fmt_body,
                                    view_w,
                                    content_h.max(view_h) + 8.0 * s,
                                ) {
                                    target.PushAxisAlignedClip(
                                        &body_rect,
                                        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                                    );
                                    target.DrawTextLayout(
                                        D2D_POINT_2F {
                                            x: body_rect.left,
                                            y: body_rect.top - clamped_scroll,
                                        },
                                        &b_layout,
                                        &body_brush,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                    );
                                    target.PopAxisAlignedClip();
                                }
                            }
                            content_h
                        };
                        if max_scroll > 1.0 && view_h > 18.0 * s {
                            let track = D2D_RECT_F {
                                left: body_rect.right + 4.0 * s,
                                top: body_rect.top + 2.0 * s,
                                right: body_rect.right + 7.5 * s,
                                bottom: body_rect.bottom - 2.0 * s,
                            };
                            let track_h = (track.bottom - track.top).max(12.0 * s);
                            if let Ok(tr_b) =
                                (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.08), None)
                            {
                                let trr = D2D1_ROUNDED_RECT {
                                    rect: track,
                                    radiusX: 2.0 * s,
                                    radiusY: 2.0 * s,
                                };
                                target.FillRoundedRectangle(&trr, &tr_b);
                            }
                            let thumb_h = ((view_h / content_h.max(view_h)) * track_h)
                                .clamp(16.0 * s, track_h);
                            let frac = (clamped_scroll / max_scroll).clamp(0.0, 1.0);
                            let thumb_top = track.top + frac * (track_h - thumb_h);
                            let thumb = D2D_RECT_F {
                                left: track.left,
                                top: thumb_top,
                                right: track.right,
                                bottom: thumb_top + thumb_h,
                            };
                            if let Ok(th_b) =
                                (&*target).CreateSolidColorBrush(&color_f(text_hex, 0.35), None)
                            {
                                let thrr = D2D1_ROUNDED_RECT {
                                    rect: thumb,
                                    radiusX: 2.0 * s,
                                    radiusY: 2.0 * s,
                                };
                                target.FillRoundedRectangle(&thrr, &th_b);
                            }
                        }
                    }

                    if let Some(tag) = &note.tag {
                        let tag_right = if note.show_mark_done || note.done {
                            layout.note_mark_done_rect(rect).left - 8.0 * s
                        } else {
                            rect.right - 12.0 * s
                        };
                        let tag_slice = wide_slice(tag);
                        if let Ok(tl) = dwrite.CreateTextLayout(
                            &tag_slice,
                            fmt_label,
                            (tag_right - (rect.left + 12.0 * s)).max(24.0),
                            18.0 * s,
                        ) {
                            if let Ok(tag_b) =
                                (&*target).CreateSolidColorBrush(&color_f(text_hex, 0.78), None)
                            {
                                target.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: rect.left + 12.0 * s,
                                        y: rect.bottom - 26.0 * s,
                                    },
                                    &tl,
                                    &tag_b,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                        }
                    }
                }
            }

            if note.show_mark_done || note.done {
                if let Some(fmt_pill) = &self.text_pill {
                    let md = layout.note_mark_done_rect(rect);
                    let pill_hex = if note.done { 0x1E7D57 } else { 0x0E5A3E };
                    if let Ok(pb) = (&*target).CreateSolidColorBrush(&color_f(pill_hex, 1.0), None)
                    {
                        let prr = D2D1_ROUNDED_RECT {
                            rect: md,
                            radiusX: 6.0 * s,
                            radiusY: 6.0 * s,
                        };
                        target.FillRoundedRectangle(&prr, &pb);
                    }
                    if let Ok(wb) = (&*target).CreateSolidColorBrush(&color_f(0xFFFFFF, 1.0), None)
                    {
                        let lbl = if note.done {
                            "Done \u{2713}"
                        } else {
                            "Mark done"
                        };
                        let l_slice = wide_slice(lbl);
                        if let Ok(pl) = dwrite.CreateTextLayout(
                            &l_slice,
                            fmt_pill,
                            (md.right - md.left).max(10.0),
                            (md.bottom - md.top).max(10.0),
                        ) {
                            target.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: md.left,
                                    y: md.top,
                                },
                                &pl,
                                &wb,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }
                    }
                }
            }
        }
        draw_note_header_buttons(
            target,
            s,
            text_hex,
            note.archived,
            menu_rect,
            min_rect,
            archive_rect,
            close_rect,
        );
        target.PopAxisAlignedClip();
        if note.rotation.abs() > 0.05 {
            target.SetTransform(&identity_matrix());
        }
    }
    unsafe fn draw_photo_card(
        &mut self,
        target: &ID2D1DCRenderTarget,
        layout: &Layout,
        photo: &BoardPhoto,
        drop_hl: bool,
    ) {
        let rect = layout.photo_rect(photo);
        let s = layout.scale;
        let cx = (rect.left + rect.right) / 2.0;
        let cy = (rect.top + rect.bottom) / 2.0;
        if photo.rotation.abs() > 0.05 {
            target.SetTransform(&rotation_matrix(cx, cy, photo.rotation));
        }
        let (menu_rect, min_rect, archive_rect, close_rect) = layout.note_button_rects(rect);
        let pin_rect = layout.note_pin_rect(rect);

        let corner = match photo.frame_style {
            PhotoStyle::Card => 10.0 * s,
            PhotoStyle::Polaroid => 3.0 * s,
            PhotoStyle::Classic => 4.0 * s,
            PhotoStyle::Minimal => 8.0 * s,
        };

        // Layered soft drop shadow for realistic pinned print depth
        if let Ok(outer_shadow) = (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.06), None) {
            let sr = D2D_RECT_F {
                left: rect.left + 2.0 * s,
                top: rect.top + 4.0 * s,
                right: rect.right + 6.0 * s,
                bottom: rect.bottom + 8.0 * s,
            };
            let srr = D2D1_ROUNDED_RECT {
                rect: sr,
                radiusX: corner,
                radiusY: corner,
            };
            target.FillRoundedRectangle(&srr, &outer_shadow);
        }
        if let Ok(shadow) = (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.12), None) {
            let sr = D2D_RECT_F {
                left: rect.left + 2.0 * s,
                top: rect.top + 3.0 * s,
                right: rect.right + 3.5 * s,
                bottom: rect.bottom + 4.5 * s,
            };
            let srr = D2D1_ROUNDED_RECT {
                rect: sr,
                radiusX: corner,
                radiusY: corner,
            };
            target.FillRoundedRectangle(&srr, &shadow);
        }

        let bg_alpha = if photo.archived { 0.65 } else { 1.0 };
        let frame_hex = match photo.frame_style {
            PhotoStyle::Card | PhotoStyle::Classic | PhotoStyle::Minimal => 0xFFFFFF,
            PhotoStyle::Polaroid => 0xFDFCFA,
        };
        if let Ok(bg) = (&*target).CreateSolidColorBrush(&color_f(frame_hex, bg_alpha), None) {
            let outline_hex = if drop_hl { PRIMARY } else { 0xD4DAD5 };
            let outline_w = if drop_hl { 2.2 * s } else { 1.0 };
            if let Ok(outline) = (&*target).CreateSolidColorBrush(&color_f(outline_hex, 0.95), None)
            {
                let rr = D2D1_ROUNDED_RECT {
                    rect,
                    radiusX: corner,
                    radiusY: corner,
                };
                target.FillRoundedRectangle(&rr, &bg);
                target.DrawRoundedRectangle(&rr, &outline, outline_w, None);
            }
        }

        target.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        let bmp = self.get_or_load_bitmap(target, &photo.path);
        if photo.frame_style == PhotoStyle::Card {
            if let (Some(dwrite), Some(fmt_title), Some(fmt_label)) =
                (&self.dwrite, &self.text_title, &self.text_label)
            {
                if let Ok(tb) = (&*target).CreateSolidColorBrush(&color_f(TEXT, 1.0), None) {
                    let cap_slice = wide_slice(&photo.caption);
                    if let Ok(tl) = dwrite.CreateTextLayout(
                        &cap_slice,
                        fmt_title,
                        (pin_rect.left - (rect.left + 16.0 * s)).max(30.0),
                        22.0 * s,
                    ) {
                        target.DrawTextLayout(
                            D2D_POINT_2F {
                                x: rect.left + 12.0 * s,
                                y: rect.top + 8.0 * s,
                            },
                            &tl,
                            &tb,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }
                if !photo.subtitle.is_empty() {
                    if let Ok(mb) = (&*target).CreateSolidColorBrush(&color_f(MUTED, 1.0), None) {
                        let sub_slice = wide_slice(&photo.subtitle);
                        if let Ok(sl) = dwrite.CreateTextLayout(
                            &sub_slice,
                            fmt_label,
                            (rect.right - rect.left - 24.0 * s).max(30.0),
                            18.0 * s,
                        ) {
                            target.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: rect.left + 12.0 * s,
                                    y: rect.top + 28.0 * s,
                                },
                                &sl,
                                &mb,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }
                    }
                }
            }
            let img_rect = D2D_RECT_F {
                left: rect.left + 12.0 * s,
                top: rect.top + 48.0 * s,
                right: (rect.right - 12.0 * s).max(rect.left + 24.0 * s),
                bottom: (rect.bottom - 12.0 * s).max(rect.top + 60.0 * s),
            };
            if let Some(bitmap) = bmp {
                draw_bitmap_cover(target, &bitmap, img_rect);
            } else if let Ok(ph_brush) =
                (&*target).CreateSolidColorBrush(&color_f(0xE8ECE8, 1.0), None)
            {
                target.FillRectangle(&img_rect, &ph_brush);
            }
            if let Ok(img_border) = (&*target).CreateSolidColorBrush(&color_f(0xDCE2DC, 0.9), None)
            {
                let irr = D2D1_ROUNDED_RECT {
                    rect: img_rect,
                    radiusX: 5.0 * s,
                    radiusY: 5.0 * s,
                };
                target.DrawRoundedRectangle(&irr, &img_border, 1.0, None);
            }
            draw_card_pin_glyph(target, s, PRIMARY, pin_rect, photo.pinned);
            draw_note_header_buttons(
                target,
                s,
                TEXT,
                photo.archived,
                menu_rect,
                min_rect,
                archive_rect,
                close_rect,
            );
        } else {
            let (pad_side, pad_top, pad_bottom) = match photo.frame_style {
                PhotoStyle::Polaroid => (10.0 * s, 11.0 * s, 30.0 * s),
                PhotoStyle::Classic => (8.0 * s, 8.0 * s, 8.0 * s),
                PhotoStyle::Minimal | PhotoStyle::Card => (2.0 * s, 2.0 * s, 2.0 * s),
            };
            let img_rect = D2D_RECT_F {
                left: rect.left + pad_side,
                top: rect.top + pad_top,
                right: (rect.right - pad_side).max(rect.left + pad_side + 10.0),
                bottom: (rect.bottom - pad_bottom).max(rect.top + pad_top + 10.0),
            };
            if let Some(bitmap) = bmp {
                draw_bitmap_cover(target, &bitmap, img_rect);
            } else if let Ok(ph_brush) =
                (&*target).CreateSolidColorBrush(&color_f(0xE8ECE8, 1.0), None)
            {
                target.FillRectangle(&img_rect, &ph_brush);
            }

            if photo.frame_style == PhotoStyle::Polaroid && !photo.caption.is_empty() {
                if let (Some(dwrite), Some(fmt_label)) = (&self.dwrite, &self.text_label) {
                    if let Ok(txt_brush) =
                        (&*target).CreateSolidColorBrush(&color_f(MUTED, 0.95), None)
                    {
                        let cap_rect = D2D_RECT_F {
                            left: rect.left + 12.0 * s,
                            top: img_rect.bottom + 4.0 * s,
                            right: rect.right - 12.0 * s,
                            bottom: rect.bottom - 4.0 * s,
                        };
                        let cap_slice = wide_slice(&photo.caption);
                        if let Ok(cl) = dwrite.CreateTextLayout(
                            &cap_slice,
                            fmt_label,
                            (cap_rect.right - cap_rect.left).max(10.0),
                            (cap_rect.bottom - cap_rect.top).max(10.0),
                        ) {
                            let _ = cl.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                            let _ = cl.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                            target.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: cap_rect.left,
                                    y: cap_rect.top,
                                },
                                &cl,
                                &txt_brush,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }
                    }
                }
            }

            // Sleek frosted pill backing behind the top-right action buttons on photos
            if let Ok(pill_bg) = (&*target).CreateSolidColorBrush(&color_f(0xFFFFFF, 0.88), None) {
                let strip = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: pin_rect.left - 2.0 * s,
                        top: menu_rect.top - 2.0 * s,
                        right: close_rect.right + 2.0 * s,
                        bottom: close_rect.bottom + 2.0 * s,
                    },
                    radiusX: 6.0 * s,
                    radiusY: 6.0 * s,
                };
                target.FillRoundedRectangle(&strip, &pill_bg);
            }
            draw_card_pin_glyph(target, s, PRIMARY, pin_rect, photo.pinned);
            draw_note_header_buttons(
                target,
                s,
                TEXT,
                photo.archived,
                menu_rect,
                min_rect,
                archive_rect,
                close_rect,
            );
        }
        target.PopAxisAlignedClip();

        if photo.pinned && photo.frame_style != PhotoStyle::Card {
            draw_push_pin(target, s, cx, rect.top + 3.0 * s);
        }
        if photo.rotation.abs() > 0.05 {
            target.SetTransform(&identity_matrix());
        }
    }
    unsafe fn draw_folder_card(
        &self,
        target: &ID2D1DCRenderTarget,
        layout: &Layout,
        folder: &FolderPin,
    ) {
        let rect = layout.folder_rect(folder);
        let s = layout.scale;
        let corner = 10.0 * s;
        if let Ok(shadow) = (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.07), None) {
            let sr = D2D_RECT_F {
                left: rect.left + 2.0 * s,
                top: rect.top + 3.0 * s,
                right: rect.right + 3.0 * s,
                bottom: rect.bottom + 4.0 * s,
            };
            let srr = D2D1_ROUNDED_RECT {
                rect: sr,
                radiusX: corner,
                radiusY: corner,
            };
            target.FillRoundedRectangle(&srr, &shadow);
        }
        let bg_alpha = if folder.archived { 0.65 } else { 0.98 };
        if let Ok(bg) = (&*target).CreateSolidColorBrush(&color_f(0xFFFFFF, bg_alpha), None) {
            let rr = D2D1_ROUNDED_RECT {
                rect,
                radiusX: corner,
                radiusY: corner,
            };
            target.FillRoundedRectangle(&rr, &bg);
            if let Ok(outline) = (&*target).CreateSolidColorBrush(&color_f(0xD4DAD5, 0.95), None) {
                target.DrawRoundedRectangle(&rr, &outline, 1.0, None);
            }
        }
        target.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

        let icon_rect = D2D_RECT_F {
            left: rect.left + 14.0 * s,
            top: (rect.top + rect.bottom) / 2.0 - 11.0 * s,
            right: rect.left + 38.0 * s,
            bottom: (rect.top + rect.bottom) / 2.0 + 11.0 * s,
        };
        draw_folder_icon(target, s, icon_rect);

        let (menu_rect, min_rect, archive_rect, close_rect) = layout.note_button_rects(rect);
        let pin_rect = layout.note_pin_rect(rect);
        let open_rect = layout.folder_open_rect(rect);

        if let (Some(dwrite), Some(fmt_title), Some(fmt_label)) =
            (&self.dwrite, &self.text_title, &self.text_label)
        {
            let text_left = icon_rect.right + 12.0 * s;
            let text_right = (pin_rect.left - 8.0 * s).max(text_left + 40.0 * s);
            let cy = (rect.top + rect.bottom) / 2.0;
            if let Ok(tb) = (&*target).CreateSolidColorBrush(&color_f(TEXT, 1.0), None) {
                let t_slice = wide_slice(&folder.title);
                if let Ok(tl) = dwrite.CreateTextLayout(
                    &t_slice,
                    fmt_title,
                    (text_right - text_left).max(20.0),
                    22.0 * s,
                ) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: text_left,
                            y: cy - 19.0 * s,
                        },
                        &tl,
                        &tb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
            }
            if let Ok(mb) = (&*target).CreateSolidColorBrush(&color_f(MUTED, 1.0), None) {
                let sub = folder.display_subtitle();
                let s_slice = wide_slice(&sub);
                if let Ok(sl) = dwrite.CreateTextLayout(
                    &s_slice,
                    fmt_label,
                    (open_rect.left - text_left - 8.0 * s).max(20.0),
                    18.0 * s,
                ) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: text_left,
                            y: cy + 3.0 * s,
                        },
                        &sl,
                        &mb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
            }
        }

        draw_card_pin_glyph(target, s, PRIMARY, pin_rect, folder.pinned);
        draw_note_header_buttons(
            target,
            s,
            MUTED,
            folder.archived,
            menu_rect,
            min_rect,
            archive_rect,
            close_rect,
        );
        draw_external_icon(target, s, MUTED, open_rect);
        target.PopAxisAlignedClip();
    }
    /// Pro multi-instance widget cards (data-driven; fetchers live in Pro).
    #[cfg(feature = "pro-ui")]
    unsafe fn draw_widget_cards(
        &self,
        target: &ID2D1DCRenderTarget,
        layout: &Layout,
        board: &Board,
    ) {
        let mut ws: Vec<&WidgetInstance> = board
            .widgets
            .iter()
            .filter(|w| !w.archived)
            .collect();
        ws.sort_by_key(|w| w.z);
        for w in ws {
            self.draw_widget_card(target, layout, w);
        }
    }
    #[cfg(feature = "pro-ui")]
    unsafe fn draw_widget_card(
        &self,
        target: &ID2D1DCRenderTarget,
        layout: &Layout,
        w: &WidgetInstance,
    ) {
        let rect = layout.widget_rect(w);
        let s = layout.scale;
        let corner = 10.0 * s;
        if rect.right - rect.left < 120.0 * s || rect.bottom - rect.top < 24.0 * s {
            return;
        }
        if let Ok(shadow) = (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.07), None) {
            let sr = D2D_RECT_F {
                left: rect.left + 2.0 * s,
                top: rect.top + 3.0 * s,
                right: rect.right + 3.0 * s,
                bottom: rect.bottom + 4.0 * s,
            };
            let srr = D2D1_ROUNDED_RECT {
                rect: sr,
                radiusX: corner,
                radiusY: corner,
            };
            target.FillRoundedRectangle(&srr, &shadow);
        }
        if let Ok(bg) = (&*target).CreateSolidColorBrush(&color_f(0xFFFFFF, 0.98), None) {
            let rr = D2D1_ROUNDED_RECT {
                rect,
                radiusX: corner,
                radiusY: corner,
            };
            target.FillRoundedRectangle(&rr, &bg);
            if let Ok(outline) = (&*target).CreateSolidColorBrush(&color_f(0xD4DAD5, 0.95), None) {
                target.DrawRoundedRectangle(&rr, &outline, 1.0, None);
            }
        }
        target.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        let (menu_rect, collapse_rect, close_rect) = layout.widget_chrome_rects(w);
        let (bg_hex, text_hex) = w.color.colors();
        if let (Some(dwrite), Some(fmt_title), Some(fmt_label)) =
            (&self.dwrite, &self.text_title, &self.text_label)
        {
            if let Ok(accent) = (&*target).CreateSolidColorBrush(&color_f(bg_hex, 1.0), None) {
                let bar = D2D_RECT_F {
                    left: rect.left,
                    top: rect.top,
                    right: rect.left + 6.0 * s,
                    bottom: rect.top + 44.0 * s,
                };
                target.FillRectangle(&bar, &accent);
            }
            if let Ok(tb) = (&*target).CreateSolidColorBrush(&color_f(TEXT, 1.0), None) {
                let kind = match w.kind {
                    crate::model::WidgetKind::GitHubPrs => "GitHub PRs",
                    crate::model::WidgetKind::Codeforces => "Codeforces",
                    crate::model::WidgetKind::LeetCode => "LeetCode",
                    crate::model::WidgetKind::StudyLinks => "Links",
                };
                let title = format!("{} · {}", w.title, kind);
                let t_slice = wide_slice(&title);
                if let Ok(tl) = dwrite.CreateTextLayout(
                    &t_slice,
                    fmt_title,
                    (menu_rect.left - rect.left - 22.0 * s).max(20.0),
                    22.0 * s,
                ) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: rect.left + 14.0 * s,
                            y: rect.top + 8.0 * s,
                        },
                        &tl,
                        &tb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
            }
            if !(w.collapsed || w.minimized) {
                let mut ly = rect.top + 34.0 * s;
                let mut draw_line = |text: &str, brush: &ID2D1SolidColorBrush| {
                    if ly + 16.0 * s > rect.bottom - 6.0 * s {
                        return;
                    }
                    let slice = wide_slice(text);
                    if let Ok(tl) = dwrite.CreateTextLayout(
                        &slice,
                        fmt_label,
                        (rect.right - rect.left - 24.0 * s).max(20.0),
                        16.0 * s,
                    ) {
                        target.DrawTextLayout(
                            D2D_POINT_2F {
                                x: rect.left + 14.0 * s,
                                y: ly,
                            },
                            &tl,
                            brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                    ly += 17.0 * s;
                };
                if let Ok(mb) = (&*target).CreateSolidColorBrush(&color_f(MUTED, 1.0), None) {
                    if !w.cached_subtitle.is_empty() {
                        draw_line(&w.cached_subtitle, &mb);
                    }
                    for item in w.cached_items.iter().take(5) {
                        let line = if item.detail.is_empty() {
                            item.title.clone()
                        } else {
                            format!("{} — {}", item.title, item.detail)
                        };
                        draw_line(&line, &mb);
                    }
                    if let Some(err) = w.last_error.as_deref() {
                        if !err.is_empty() {
                            if let Ok(rb) =
                                (&*target).CreateSolidColorBrush(&color_f(0xB91C1C, 1.0), None)
                            {
                                draw_line(&format!("! {err}"), &rb);
                            }
                        }
                    }
                    if w.cached_items.is_empty()
                        && w.cached_subtitle.is_empty()
                        && w.last_error.as_deref().unwrap_or("").is_empty()
                    {
                        draw_line("Syncing...", &mb);
                    }
                }
            }
            let _ = text_hex;
        }
        draw_card_pin_glyph(
            target,
            s,
            PRIMARY,
            D2D_RECT_F {
                left: menu_rect.left - 20.0 * s,
                top: menu_rect.top,
                right: menu_rect.left - 4.0 * s,
                bottom: menu_rect.bottom,
            },
            w.pinned,
        );
        if let (Some(dwrite), Some(fmt_label)) = (&self.dwrite, &self.text_label) {
            if let Ok(gb) = (&*target).CreateSolidColorBrush(&color_f(MUTED, 1.0), None) {
                for (r, glyph) in [
                    (menu_rect, "···"),
                    (
                        collapse_rect,
                        if w.collapsed || w.minimized {
                            "+"
                        } else {
                            "–"
                        },
                    ),
                    (close_rect, "×"),
                ] {
                    let gs = wide_slice(glyph);
                    if let Ok(gt) =
                        dwrite.CreateTextLayout(&gs, fmt_label, 24.0 * s, 20.0 * s)
                    {
                        target.DrawTextLayout(
                            D2D_POINT_2F {
                                x: r.left + 4.0 * s,
                                y: r.top,
                            },
                            &gt,
                            &gb,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                        );
                    }
                }
            }
        }
        target.PopAxisAlignedClip();
    }
    unsafe fn draw_header_countdown_card(
        &self,
        target: &ID2D1DCRenderTarget,
        scale: f32,
        slot: &HeaderCountdownSlot,
        countdown: &CountdownWidget,
    ) {
        let s = scale;
        let rect = slot.rect;
        let (bg_hex, text_hex) = countdown.color.colors();
        let accent_hex = match countdown.color {
            NoteColor::Butter => 0xB45309,
            NoteColor::Mint => 0x047857,
            NoteColor::Blush => 0xE11D48,
            NoteColor::Sky => 0x0369A1,
        };
        if let Ok(shadow_brush) = (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.05), None) {
            let sr = D2D_RECT_F {
                left: rect.left + 1.5 * s,
                top: rect.top + 2.0 * s,
                right: rect.right + 1.5 * s,
                bottom: rect.bottom + 2.5 * s,
            };
            let srr = D2D1_ROUNDED_RECT {
                rect: sr,
                radiusX: 10.0 * s,
                radiusY: 10.0 * s,
            };
            target.FillRoundedRectangle(&srr, &shadow_brush);
        }
        let rr = D2D1_ROUNDED_RECT {
            rect,
            radiusX: 10.0 * s,
            radiusY: 10.0 * s,
        };
        if let Ok(bg_brush) = (&*target).CreateSolidColorBrush(&color_f(bg_hex, 0.92), None) {
            target.FillRoundedRectangle(&rr, &bg_brush);
        }
        if let Ok(outline_brush) =
            (&*target).CreateSolidColorBrush(&color_f(accent_hex, 0.20), None)
        {
            target.DrawRoundedRectangle(&rr, &outline_brush, 1.0, None);
        }

        target.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        let now_ts = Local::now().timestamp();
        let diff = countdown.target_ts - now_ts;
        let days = if diff > 0 { diff / 86_400 } else { 0 };
        let hours = if diff > 0 { (diff % 86_400) / 3_600 } else { 0 };
        let mins = if diff > 0 { (diff % 3_600) / 60 } else { 0 };
        let secs = if diff > 0 { diff % 60 } else { 0 };

        let badge_sz = 32.0 * s;
        let badge_rect = D2D_RECT_F {
            left: rect.left + 7.0 * s,
            top: rect.top + (rect.bottom - rect.top - badge_sz) * 0.5,
            right: rect.left + 7.0 * s + badge_sz,
            bottom: rect.top + (rect.bottom - rect.top + badge_sz) * 0.5,
        };
        if let Ok(tb) = (&*target).CreateSolidColorBrush(&color_f(accent_hex, 0.95), None) {
            let brr = D2D1_ROUNDED_RECT {
                rect: badge_rect,
                radiusX: 8.0 * s,
                radiusY: 8.0 * s,
            };
            target.FillRoundedRectangle(&brr, &tb);
        }
        if let (Some(dwrite), Some(fmt_title), Some(fmt_label)) =
            (&self.dwrite, &self.text_title, &self.text_label)
        {
            if let Ok(wb) = (&*target).CreateSolidColorBrush(&color_f(0xFFFFFF, 1.0), None) {
                let badge_txt = if diff <= 0 {
                    "0".to_string()
                } else if days > 0 {
                    format!("{}", days)
                } else {
                    format!("{}h", hours)
                };
                let bs = wide_slice(&badge_txt);
                let _ = fmt_title.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = fmt_title.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let Ok(bl) = dwrite.CreateTextLayout(&bs, fmt_title, badge_sz, badge_sz) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: badge_rect.left,
                            y: badge_rect.top,
                        },
                        &bl,
                        &wb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
                let _ = fmt_title.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                let _ = fmt_title.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            }

            let content_left = badge_rect.right + 9.0 * s;
            let content_right = (slot.close_rect.left - 4.0 * s).max(content_left + 36.0 * s);
            let content_w = content_right - content_left;

            let top_label = if diff <= 0 {
                "Reached!".to_string()
            } else if days > 0 {
                if days == 1 {
                    "Day Left".to_string()
                } else {
                    "Days Left".to_string()
                }
            } else {
                format!("{:02} : {:02} : {:02}", hours, mins, secs)
            };

            if let Ok(tb) = (&*target).CreateSolidColorBrush(&color_f(text_hex, 1.0), None) {
                let ts_slice = wide_slice(&top_label);
                if let Ok(tl) = dwrite.CreateTextLayout(&ts_slice, fmt_title, content_w, 18.0 * s) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: content_left,
                            y: rect.top + 4.0 * s,
                        },
                        &tl,
                        &tb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
            }

            let sub_title = if countdown.title.trim().is_empty() {
                countdown
                    .occasion
                    .as_deref()
                    .unwrap_or("Countdown")
                    .to_string()
            } else {
                countdown.title.clone()
            };
            if let Ok(mb) = (&*target).CreateSolidColorBrush(&color_f(text_hex, 0.78), None) {
                let ss = wide_slice(&sub_title);
                if let Ok(sl) = dwrite.CreateTextLayout(&ss, fmt_label, content_w, 15.0 * s) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: content_left,
                            y: rect.top + 23.0 * s,
                        },
                        &sl,
                        &mb,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
            }
        }

        // Subtle top-right close '×' icon on header countdown card
        if let Ok(cb) = (&*target).CreateSolidColorBrush(&color_f(text_hex, 0.45), None) {
            let cx = (slot.close_rect.left + slot.close_rect.right) * 0.5;
            let cy = (slot.close_rect.top + slot.close_rect.bottom) * 0.5;
            let half = 3.0 * s;
            target.DrawLine(
                D2D_POINT_2F {
                    x: cx - half,
                    y: cy - half,
                },
                D2D_POINT_2F {
                    x: cx + half,
                    y: cy + half,
                },
                &cb,
                1.2 * s,
                None,
            );
            target.DrawLine(
                D2D_POINT_2F {
                    x: cx + half,
                    y: cy - half,
                },
                D2D_POINT_2F {
                    x: cx - half,
                    y: cy + half,
                },
                &cb,
                1.2 * s,
                None,
            );
        }
        target.PopAxisAlignedClip();
    }
    unsafe fn draw_archives_view(
        &mut self,
        target: &ID2D1DCRenderTarget,
        layout: &Layout,
        board: &Board,
        pal: &ThemePalette,
        task_scroll: f32,
        card_scroll: f32,
    ) {
        let t_col = layout.archive_tasks_column_rect();
        let n_col = layout.archive_notes_column_rect();
        if let Ok(col_bg) = (&*target).CreateSolidColorBrush(&color_f(pal.task_col_bg, 0.85), None)
        {
            for r in [t_col, n_col] {
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: r.left - 6.0 * layout.scale,
                        top: r.top - 6.0 * layout.scale,
                        right: r.right + 6.0 * layout.scale,
                        bottom: r.bottom + 6.0 * layout.scale,
                    },
                    radiusX: 10.0 * layout.scale,
                    radiusY: 10.0 * layout.scale,
                };
                target.FillRoundedRectangle(&rr, &col_bg);
            }
        }
        let (Some(dwrite), Some(fmt_title), Some(fmt_label), Some(fmt_pill)) = (
            self.dwrite.clone(),
            self.text_title.clone(),
            self.text_label.clone(),
            self.text_pill.clone(),
        ) else {
            return;
        };
        let dwrite = &dwrite;
        let fmt_title = &fmt_title;
        let fmt_label = &fmt_label;
        let fmt_pill = &fmt_pill;
        let Ok(txt_brush) = (&*target).CreateSolidColorBrush(&color_f(pal.text, 1.0), None) else {
            return;
        };
        let Ok(muted_brush) = (&*target).CreateSolidColorBrush(&color_f(pal.muted, 1.0), None)
        else {
            return;
        };

        // Left column header + "Archive completed" button
        let left_hdr = wide_slice("Past & Archived Tasks");
        if let Ok(lh) = dwrite.CreateTextLayout(&left_hdr, fmt_title, 260.0 * layout.scale, 24.0) {
            target.DrawTextLayout(
                D2D_POINT_2F {
                    x: t_col.left + 4.0 * layout.scale,
                    y: t_col.top + 6.0 * layout.scale,
                },
                &lh,
                &txt_brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        let has_done_active = board.tasks.iter().any(|t| t.done && !t.archived);
        if has_done_active {
            draw_themed_pill_button(
                target,
                dwrite,
                fmt_pill,
                layout.scale,
                layout.archive_completed_button_rect(),
                "Archive completed",
                false,
                pal,
            );
        }

        let past_tasks: Vec<&Task> = board
            .tasks
            .iter()
            .filter(|t| t.archived || t.done)
            .collect();
        if past_tasks.is_empty() {
            let empty = wide_slice("No past or archived tasks yet.");
            if let Ok(el) = dwrite.CreateTextLayout(&empty, fmt_label, 280.0 * layout.scale, 24.0) {
                target.DrawTextLayout(
                    D2D_POINT_2F {
                        x: t_col.left + 6.0 * layout.scale,
                        y: t_col.top + 48.0 * layout.scale,
                    },
                    &el,
                    &muted_brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
        } else {
            let (vis_rows, task_max_scroll) = layout.archive_task_rows_scrolled(board, task_scroll);
            let t_clip = D2D_RECT_F {
                top: t_col.top + 36.0 * layout.scale,
                ..t_col
            };
            target.PushAxisAlignedClip(&t_clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            for (tid, row) in vis_rows {
                let Some(task) = past_tasks.iter().copied().find(|t| t.id == tid) else {
                    continue;
                };
                if let Ok(card_bg) =
                    (&*target).CreateSolidColorBrush(&color_f(pal.card_surface, 0.94), None)
                {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: row,
                        radiusX: 8.0 * layout.scale,
                        radiusY: 8.0 * layout.scale,
                    };
                    target.FillRoundedRectangle(&rr, &card_bg);
                    if let Ok(outline) =
                        (&*target).CreateSolidColorBrush(&color_f(pal.outline, 1.0), None)
                    {
                        target.DrawRoundedRectangle(&rr, &outline, 1.0, None);
                    }
                }
                let (restore_r, close_r) = layout.archive_task_row_buttons(row);
                let text_right = restore_r.left - 8.0 * layout.scale;
                let t_slice = wide_slice(&task.text);
                if let Ok(tl) = dwrite.CreateTextLayout(
                    &t_slice,
                    fmt_title,
                    (text_right - (row.left + 12.0 * layout.scale)).max(40.0),
                    20.0,
                ) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: row.left + 12.0 * layout.scale,
                            y: row.top + 8.0 * layout.scale,
                        },
                        &tl,
                        &txt_brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
                let status_str = match (task.archived, &task.completed_at) {
                    (true, Some(ts)) => format!("Archived \u{00B7} {}", ts),
                    (true, None) => "Archived".to_string(),
                    (false, Some(ts)) => format!("Completed \u{00B7} {}", ts),
                    (false, None) => "Completed".to_string(),
                };
                let s_slice = wide_slice(&status_str);
                if let Ok(sl) = dwrite.CreateTextLayout(
                    &s_slice,
                    fmt_label,
                    (text_right - (row.left + 12.0 * layout.scale)).max(40.0),
                    16.0,
                ) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: row.left + 12.0 * layout.scale,
                            y: row.top + 30.0 * layout.scale,
                        },
                        &sl,
                        &muted_brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
                let restore_label = if task.archived { "Restore" } else { "Reopen" };
                draw_themed_pill_button(
                    target,
                    dwrite,
                    fmt_pill,
                    layout.scale,
                    restore_r,
                    restore_label,
                    false,
                    pal,
                );
                draw_close_only_button(target, layout.scale, pal.text, close_r);
            }
            if task_max_scroll > 1.0 {
                draw_scrollbar(target, layout.scale, t_clip, task_scroll, task_max_scroll, pal.muted);
            }
            target.PopAxisAlignedClip();
        }

        // Right column: Archived Notes & Photos
        let right_hdr = wide_slice("Archived Pins, Notes & Photos");
        if let Ok(rh) = dwrite.CreateTextLayout(&right_hdr, fmt_title, 340.0 * layout.scale, 24.0) {
            target.DrawTextLayout(
                D2D_POINT_2F {
                    x: n_col.left + 4.0 * layout.scale,
                    y: n_col.top + 6.0 * layout.scale,
                },
                &rh,
                &txt_brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }

        let archived_notes: Vec<&Note> = board.notes.iter().filter(|n| n.archived).collect();
        let archived_photos: Vec<&BoardPhoto> =
            board.photos.iter().filter(|p| p.archived).collect();
        let archived_folders: Vec<&FolderPin> =
            board.folders.iter().filter(|f| f.archived).collect();
        let archived_countdowns: Vec<&CountdownWidget> =
            board.countdowns.iter().filter(|c| c.archived).collect();
        let total_cards = archived_notes.len()
            + archived_photos.len()
            + archived_folders.len()
            + archived_countdowns.len();
        if total_cards == 0 {
            let empty =
                wide_slice("No archived notes, photos, or folders yet. Click Archive on any card.");
            if let Ok(el) = dwrite.CreateTextLayout(&empty, fmt_label, 400.0 * layout.scale, 24.0) {
                target.DrawTextLayout(
                    D2D_POINT_2F {
                        x: n_col.left + 6.0 * layout.scale,
                        y: n_col.top + 48.0 * layout.scale,
                    },
                    &el,
                    &muted_brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
        } else {
            let card_max_scroll = layout.archive_cards_max_scroll(total_cards);
            let cs = card_scroll.clamp(0.0, card_max_scroll);
            let n_clip = D2D_RECT_F {
                top: n_col.top + 36.0 * layout.scale,
                ..n_col
            };
            target.PushAxisAlignedClip(&n_clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let mut card_idx = 0usize;
            for note in archived_notes {
                let mut card = layout.archive_item_card_rect(card_idx);
                card_idx += 1;
                card.top -= cs;
                card.bottom -= cs;
                if card.bottom <= n_clip.top || card.top >= n_col.bottom {
                    continue;
                }
                let (bg_hex, text_hex) = note.color.colors();
                if let Ok(bg) = (&*target).CreateSolidColorBrush(&color_f(bg_hex, 0.95), None) {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: card,
                        radiusX: 8.0 * layout.scale,
                        radiusY: 8.0 * layout.scale,
                    };
                    target.FillRoundedRectangle(&rr, &bg);
                    if let Ok(outline) =
                        (&*target).CreateSolidColorBrush(&color_f(pal.outline, 1.0), None)
                    {
                        target.DrawRoundedRectangle(&rr, &outline, 1.0, None);
                    }
                }
                if let Ok(t_brush) = (&*target).CreateSolidColorBrush(&color_f(text_hex, 1.0), None)
                {
                    let t_slice = wide_slice(&note.title);
                    if let Ok(tl) = dwrite.CreateTextLayout(
                        &t_slice,
                        fmt_title,
                        (card.right - card.left - 24.0 * layout.scale).max(40.0),
                        20.0,
                    ) {
                        target.DrawTextLayout(
                            D2D_POINT_2F {
                                x: card.left + 12.0 * layout.scale,
                                y: card.top + 10.0 * layout.scale,
                            },
                            &tl,
                            &t_brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                    let body_preview = if note.image_path.is_some() && note.body.trim().is_empty() {
                        "Photo note"
                    } else {
                        note.body.as_str()
                    };
                    let b_slice = wide_slice(body_preview);
                    if let Ok(bl) = dwrite.CreateTextLayout(
                        &b_slice,
                        fmt_label,
                        (card.right - card.left - 24.0 * layout.scale).max(40.0),
                        42.0 * layout.scale,
                    ) {
                        target.DrawTextLayout(
                            D2D_POINT_2F {
                                x: card.left + 12.0 * layout.scale,
                                y: card.top + 34.0 * layout.scale,
                            },
                            &bl,
                            &t_brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }
                let (restore_r, close_r) = layout.archive_card_buttons(card);
                draw_pill_button(
                    target,
                    dwrite,
                    fmt_pill,
                    layout.scale,
                    restore_r,
                    "Restore",
                    false,
                );
                draw_close_only_button(target, layout.scale, text_hex, close_r);
            }
            for photo in archived_photos {
                let mut card = layout.archive_item_card_rect(card_idx);
                card_idx += 1;
                card.top -= cs;
                card.bottom -= cs;
                if card.bottom <= n_clip.top || card.top >= n_col.bottom {
                    continue;
                }
                if let Ok(bg) =
                    (&*target).CreateSolidColorBrush(&color_f(pal.card_surface, 0.95), None)
                {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: card,
                        radiusX: 8.0 * layout.scale,
                        radiusY: 8.0 * layout.scale,
                    };
                    target.FillRoundedRectangle(&rr, &bg);
                    if let Ok(outline) =
                        (&*target).CreateSolidColorBrush(&color_f(pal.outline, 1.0), None)
                    {
                        target.DrawRoundedRectangle(&rr, &outline, 1.0, None);
                    }
                }
                let thumb = D2D_RECT_F {
                    left: card.left + 10.0 * layout.scale,
                    top: card.top + 10.0 * layout.scale,
                    right: card.left + 80.0 * layout.scale,
                    bottom: card.bottom - 10.0 * layout.scale,
                };
                if let Some(bmp) = self.get_or_load_bitmap(target, &photo.path) {
                    draw_bitmap_cover(target, &bmp, thumb);
                }
                let c_slice = wide_slice(&photo.caption);
                if let Ok(cl) = dwrite.CreateTextLayout(
                    &c_slice,
                    fmt_title,
                    (card.right - thumb.right - 20.0 * layout.scale).max(40.0),
                    24.0,
                ) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: thumb.right + 10.0 * layout.scale,
                            y: card.top + 14.0 * layout.scale,
                        },
                        &cl,
                        &txt_brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
                let (restore_r, close_r) = layout.archive_card_buttons(card);
                draw_themed_pill_button(
                    target,
                    dwrite,
                    fmt_pill,
                    layout.scale,
                    restore_r,
                    "Restore",
                    false,
                    pal,
                );
                draw_close_only_button(target, layout.scale, pal.text, close_r);
            }
            for folder in archived_folders {
                let mut card = layout.archive_item_card_rect(card_idx);
                card_idx += 1;
                card.top -= cs;
                card.bottom -= cs;
                if card.bottom <= n_clip.top || card.top >= n_col.bottom {
                    continue;
                }
                if let Ok(bg) =
                    (&*target).CreateSolidColorBrush(&color_f(pal.card_surface, 0.95), None)
                {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: card,
                        radiusX: 8.0 * layout.scale,
                        radiusY: 8.0 * layout.scale,
                    };
                    target.FillRoundedRectangle(&rr, &bg);
                    if let Ok(outline) =
                        (&*target).CreateSolidColorBrush(&color_f(pal.outline, 1.0), None)
                    {
                        target.DrawRoundedRectangle(&rr, &outline, 1.0, None);
                    }
                }
                let icon_r = D2D_RECT_F {
                    left: card.left + 12.0 * layout.scale,
                    top: card.top + 14.0 * layout.scale,
                    right: card.left + 36.0 * layout.scale,
                    bottom: card.top + 36.0 * layout.scale,
                };
                draw_folder_icon(target, layout.scale, icon_r);
                let t_slice = wide_slice(&folder.title);
                if let Ok(tl) = dwrite.CreateTextLayout(
                    &t_slice,
                    fmt_title,
                    (card.right - icon_r.right - 22.0 * layout.scale).max(40.0),
                    24.0,
                ) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: icon_r.right + 10.0 * layout.scale,
                            y: card.top + 12.0 * layout.scale,
                        },
                        &tl,
                        &txt_brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
                let sub_slice = wide_slice(&folder.display_subtitle());
                if let Ok(sl) = dwrite.CreateTextLayout(
                    &sub_slice,
                    fmt_label,
                    (card.right - icon_r.right - 22.0 * layout.scale).max(40.0),
                    20.0,
                ) {
                    target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: icon_r.right + 10.0 * layout.scale,
                            y: card.top + 36.0 * layout.scale,
                        },
                        &sl,
                        &muted_brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
                let (restore_r, close_r) = layout.archive_card_buttons(card);
                draw_themed_pill_button(
                    target,
                    dwrite,
                    fmt_pill,
                    layout.scale,
                    restore_r,
                    "Restore",
                    false,
                    pal,
                );
                draw_close_only_button(target, layout.scale, pal.text, close_r);
            }
            for cd in archived_countdowns {
                let mut card = layout.archive_item_card_rect(card_idx);
                card_idx += 1;
                card.top -= cs;
                card.bottom -= cs;
                if card.bottom <= n_clip.top || card.top >= n_col.bottom {
                    continue;
                }
                let (bg_hex, text_hex) = cd.color.colors();
                if let Ok(bg) = (&*target).CreateSolidColorBrush(&color_f(bg_hex, 0.95), None) {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: card,
                        radiusX: 8.0 * layout.scale,
                        radiusY: 8.0 * layout.scale,
                    };
                    target.FillRoundedRectangle(&rr, &bg);
                    if let Ok(outline) =
                        (&*target).CreateSolidColorBrush(&color_f(pal.outline, 1.0), None)
                    {
                        target.DrawRoundedRectangle(&rr, &outline, 1.0, None);
                    }
                }
                if let Ok(t_brush) = (&*target).CreateSolidColorBrush(&color_f(text_hex, 1.0), None)
                {
                    let t_slice = wide_slice(&cd.title);
                    if let Ok(tl) = dwrite.CreateTextLayout(
                        &t_slice,
                        fmt_title,
                        (card.right - card.left - 24.0 * layout.scale).max(40.0),
                        24.0,
                    ) {
                        target.DrawTextLayout(
                            D2D_POINT_2F {
                                x: card.left + 12.0 * layout.scale,
                                y: card.top + 10.0 * layout.scale,
                            },
                            &tl,
                            &t_brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                    let target_dt = Local
                        .timestamp_opt(cd.target_ts, 0)
                        .single()
                        .unwrap_or_else(Local::now);
                    let sub_str = target_dt
                        .format("Countdown \u{00B7} %b %e, %Y")
                        .to_string()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    let sub_slice = wide_slice(&sub_str);
                    if let Ok(sl) = dwrite.CreateTextLayout(
                        &sub_slice,
                        fmt_label,
                        (card.right - card.left - 24.0 * layout.scale).max(40.0),
                        20.0,
                    ) {
                        target.DrawTextLayout(
                            D2D_POINT_2F {
                                x: card.left + 12.0 * layout.scale,
                                y: card.top + 36.0 * layout.scale,
                            },
                            &sl,
                            &t_brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }
                let (restore_r, close_r) = layout.archive_card_buttons(card);
                draw_pill_button(
                    target,
                    dwrite,
                    fmt_pill,
                    layout.scale,
                    restore_r,
                    "Restore",
                    false,
                );
                draw_close_only_button(target, layout.scale, text_hex, close_r);
            }
            if card_max_scroll > 1.0 {
                draw_scrollbar(target, layout.scale, n_clip, cs, card_max_scroll, pal.muted);
            }
            target.PopAxisAlignedClip();
        }
    }
    pub fn handle_device_loss(&mut self) {
        self.target = None;
        self.bitmap_cache.clear();
        let _ = self.recreate_target();
    }
}

fn rotation_matrix(cx: f32, cy: f32, deg: f32) -> Matrix3x2 {
    let rad = deg.to_radians();
    let cos = rad.cos();
    let sin = rad.sin();
    Matrix3x2 {
        M11: cos,
        M12: sin,
        M21: -sin,
        M22: cos,
        M31: cx - cx * cos + cy * sin,
        M32: cy - cx * sin - cy * cos,
    }
}

fn identity_matrix() -> Matrix3x2 {
    Matrix3x2 {
        M11: 1.0,
        M12: 0.0,
        M21: 0.0,
        M22: 1.0,
        M31: 0.0,
        M32: 0.0,
    }
}

unsafe fn draw_push_pin(target: &ID2D1DCRenderTarget, scale: f32, cx: f32, cy: f32) {
    let r = 6.5 * scale;
    if let Ok(shadow) = (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.22), None) {
        let se = D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: cx + 1.5 * scale,
                y: cy + 2.5 * scale,
            },
            radiusX: r,
            radiusY: r,
        };
        target.FillEllipse(&se, &shadow);
    }
    if let Ok(cap) = (&*target).CreateSolidColorBrush(&color_f(0xECE9DF, 1.0), None) {
        let e = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: r,
            radiusY: r,
        };
        target.FillEllipse(&e, &cap);
    }
    if let Ok(rim) = (&*target).CreateSolidColorBrush(&color_f(0xAEB4AA, 1.0), None) {
        let e = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: r,
            radiusY: r,
        };
        target.DrawEllipse(&e, &rim, 1.0 * scale, None);
    }
    if let Ok(hi) = (&*target).CreateSolidColorBrush(&color_f(0xFFFFFF, 0.65), None) {
        let he = D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: cx - 1.2 * scale,
                y: cy - 1.2 * scale,
            },
            radiusX: r * 0.52,
            radiusY: r * 0.52,
        };
        target.FillEllipse(&he, &hi);
    }
}

unsafe fn load_d2d_bitmap(
    wic: Option<&IWICImagingFactory>,
    target: &ID2D1DCRenderTarget,
    path: &str,
) -> Option<ID2D1Bitmap> {
    let wic = wic?;
    let wide_path = wide(path);
    let decoder = wic
        .CreateDecoderFromFilename(
            PCWSTR(wide_path.as_ptr()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnLoad,
        )
        .ok()?;
    let frame = decoder.GetFrame(0).ok()?;
    let (mut img_w, mut img_h) = (0u32, 0u32);
    let _ = frame.GetSize(&mut img_w, &mut img_h);
    let max_dim = 1024u32;
    let source_for_conv: IWICBitmapSource = if img_w > max_dim || img_h > max_dim {
        let scale = (max_dim as f32 / img_w.max(1) as f32)
            .min(max_dim as f32 / img_h.max(1) as f32);
        let nw = ((img_w as f32 * scale).round() as u32).max(1);
        let nh = ((img_h as f32 * scale).round() as u32).max(1);
        if let Ok(scaler) = wic.CreateBitmapScaler() as Result<IWICBitmapScaler, _> {
            if scaler
                .Initialize(&frame, nw, nh, WICBitmapInterpolationModeFant)
                .is_ok()
            {
                scaler.cast().ok()?
            } else {
                frame.cast().ok()?
            }
        } else {
            frame.cast().ok()?
        }
    } else {
        frame.cast().ok()?
    };
    let converter: IWICFormatConverter = wic.CreateFormatConverter().ok()?;
    converter
        .Initialize(
            &source_for_conv,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeMedianCut,
        )
        .ok()?;
    let source: IWICBitmapSource = converter.cast().ok()?;
    target.CreateBitmapFromWicBitmap(&source, None).ok()
}

unsafe fn draw_bitmap_cover(target: &ID2D1DCRenderTarget, bitmap: &ID2D1Bitmap, dest: D2D_RECT_F) {
    let dest_w = dest.right - dest.left;
    let dest_h = dest.bottom - dest.top;
    if dest_w <= 1.0 || dest_h <= 1.0 {
        return;
    }
    let bmp_size = bitmap.GetSize();
    if bmp_size.width <= 1.0 || bmp_size.height <= 1.0 {
        return;
    }
    let scale = (dest_w / bmp_size.width).max(dest_h / bmp_size.height);
    let src_w = dest_w / scale;
    let src_h = dest_h / scale;
    let sx = (bmp_size.width - src_w) / 2.0;
    let sy = (bmp_size.height - src_h) / 2.0;
    let src_rect = D2D_RECT_F {
        left: sx,
        top: sy,
        right: sx + src_w,
        bottom: sy + src_h,
    };
    target.PushAxisAlignedClip(&dest, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    target.DrawBitmap(
        bitmap,
        Some(&dest),
        1.0,
        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
        Some(&src_rect),
    );
    target.PopAxisAlignedClip();
}

unsafe fn draw_pill_button(
    target: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    fmt_pill: &IDWriteTextFormat,
    scale: f32,
    rect: D2D_RECT_F,
    label: &str,
    active: bool,
) {
    let pal = BoardTheme::Sage.palette();
    draw_themed_pill_button(target, dwrite, fmt_pill, scale, rect, label, active, &pal);
}

unsafe fn draw_themed_pill_button(
    target: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    fmt_pill: &IDWriteTextFormat,
    scale: f32,
    rect: D2D_RECT_F,
    label: &str,
    active: bool,
    pal: &ThemePalette,
) {
    let (bg_hex, fg_hex, border_hex) = if active {
        (pal.primary, 0xFFFFFF, pal.primary)
    } else {
        (pal.pill_bg, pal.text, pal.outline)
    };
    if let Ok(bg) = (&*target).CreateSolidColorBrush(&color_f(bg_hex, 0.96), None) {
        let rr = D2D1_ROUNDED_RECT {
            rect,
            radiusX: 7.0 * scale,
            radiusY: 7.0 * scale,
        };
        target.FillRoundedRectangle(&rr, &bg);
        if let Ok(border) = (&*target).CreateSolidColorBrush(&color_f(border_hex, 1.0), None) {
            target.DrawRoundedRectangle(&rr, &border, 1.0, None);
        }
    }
    if let Ok(fg) = (&*target).CreateSolidColorBrush(&color_f(fg_hex, 1.0), None) {
        let slice = wide_slice(label);
        if let Ok(tl) = dwrite.CreateTextLayout(
            &slice,
            fmt_pill,
            (rect.right - rect.left).max(10.0),
            (rect.bottom - rect.top).max(10.0),
        ) {
            target.DrawTextLayout(
                D2D_POINT_2F {
                    x: rect.left,
                    y: rect.top,
                },
                &tl,
                &fg,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }
}

unsafe fn draw_scrollbar(
    target: &ID2D1DCRenderTarget,
    s: f32,
    bounds: D2D_RECT_F,
    scroll: f32,
    max_scroll: f32,
    thumb_hex: u32,
) {
    let view_h = (bounds.bottom - bounds.top).max(20.0);
    if max_scroll <= 1.0 || view_h <= 24.0 * s {
        return;
    }
    let track = D2D_RECT_F {
        left: bounds.right - 6.0 * s,
        top: bounds.top + 4.0 * s,
        right: bounds.right - 2.0 * s,
        bottom: bounds.bottom - 4.0 * s,
    };
    let track_h = (track.bottom - track.top).max(12.0 * s);
    let content_h = view_h + max_scroll;
    let thumb_h = ((view_h / content_h) * track_h).clamp(18.0 * s, track_h);
    let frac = (scroll / max_scroll).clamp(0.0, 1.0);
    let thumb_top = track.top + frac * (track_h - thumb_h);
    let thumb = D2D_RECT_F {
        left: track.left,
        top: thumb_top,
        right: track.right,
        bottom: thumb_top + thumb_h,
    };
    if let Ok(tb) = (&*target).CreateSolidColorBrush(&color_f(thumb_hex, 0.35), None) {
        let trr = D2D1_ROUNDED_RECT {
            rect: thumb,
            radiusX: 2.0 * s,
            radiusY: 2.0 * s,
        };
        target.FillRoundedRectangle(&trr, &tb);
    }
}

unsafe fn draw_archive_icon(
    target: &ID2D1DCRenderTarget,
    scale: f32,
    brush: &ID2D1SolidColorBrush,
    rect: D2D_RECT_F,
    archived: bool,
) {
    let acx = (rect.left + rect.right) / 2.0;
    let acy = (rect.top + rect.bottom) / 2.0;
    let stroke = 1.3 * scale;
    let lid_rect = D2D_RECT_F {
        left: acx - 5.2 * scale,
        top: acy - 4.4 * scale,
        right: acx + 5.2 * scale,
        bottom: acy - 2.2 * scale,
    };
    let box_rect = D2D_RECT_F {
        left: acx - 4.4 * scale,
        top: acy - 2.2 * scale,
        right: acx + 4.4 * scale,
        bottom: acy + 4.6 * scale,
    };
    target.DrawRectangle(&lid_rect, brush, stroke, None);
    target.DrawRectangle(&box_rect, brush, stroke, None);
    if archived {
        target.DrawLine(
            D2D_POINT_2F {
                x: acx - 2.0 * scale,
                y: acy + 1.8 * scale,
            },
            D2D_POINT_2F {
                x: acx,
                y: acy - 0.2 * scale,
            },
            brush,
            stroke,
            None,
        );
        target.DrawLine(
            D2D_POINT_2F {
                x: acx,
                y: acy - 0.2 * scale,
            },
            D2D_POINT_2F {
                x: acx + 2.0 * scale,
                y: acy + 1.8 * scale,
            },
            brush,
            stroke,
            None,
        );
    } else {
        target.DrawLine(
            D2D_POINT_2F {
                x: acx - 2.0 * scale,
                y: acy + 1.1 * scale,
            },
            D2D_POINT_2F {
                x: acx + 2.0 * scale,
                y: acy + 1.1 * scale,
            },
            brush,
            stroke,
            None,
        );
    }
}

unsafe fn draw_close_only_button(
    target: &ID2D1DCRenderTarget,
    scale: f32,
    text_hex: u32,
    close_rect: D2D_RECT_F,
) {
    if let Ok(bg) = (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.06), None) {
        let rr = D2D1_ROUNDED_RECT {
            rect: close_rect,
            radiusX: 4.0 * scale,
            radiusY: 4.0 * scale,
        };
        target.FillRoundedRectangle(&rr, &bg);
    }
    if let Ok(icon_brush) = (&*target).CreateSolidColorBrush(&color_f(text_hex, 0.78), None) {
        let ccx = (close_rect.left + close_rect.right) / 2.0;
        let ccy = (close_rect.top + close_rect.bottom) / 2.0;
        let half = 3.8 * scale;
        let stroke = 1.3 * scale;
        target.DrawLine(
            D2D_POINT_2F {
                x: ccx - half,
                y: ccy - half,
            },
            D2D_POINT_2F {
                x: ccx + half,
                y: ccy + half,
            },
            &icon_brush,
            stroke,
            None,
        );
        target.DrawLine(
            D2D_POINT_2F {
                x: ccx + half,
                y: ccy - half,
            },
            D2D_POINT_2F {
                x: ccx - half,
                y: ccy + half,
            },
            &icon_brush,
            stroke,
            None,
        );
    }
}

unsafe fn draw_clock_icon(
    target: &ID2D1DCRenderTarget,
    scale: f32,
    color_hex: u32,
    rect: D2D_RECT_F,
    has_due: bool,
) {
    let cx = (rect.left + rect.right) * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    let alpha = if has_due { 0.95 } else { 0.65 };
    let Ok(brush) = (&*target).CreateSolidColorBrush(&color_f(color_hex, alpha), None) else {
        return;
    };
    let r = 5.2 * scale;
    let circle = D2D1_ELLIPSE {
        point: D2D_POINT_2F { x: cx, y: cy },
        radiusX: r,
        radiusY: r,
    };
    target.DrawEllipse(&circle, &brush, 1.2 * scale, None);
    target.DrawLine(
        D2D_POINT_2F { x: cx, y: cy },
        D2D_POINT_2F {
            x: cx,
            y: cy - 3.0 * scale,
        },
        &brush,
        1.2 * scale,
        None,
    );
    target.DrawLine(
        D2D_POINT_2F { x: cx, y: cy },
        D2D_POINT_2F {
            x: cx + 2.6 * scale,
            y: cy + 1.2 * scale,
        },
        &brush,
        1.2 * scale,
        None,
    );
}

unsafe fn draw_task_row_buttons(
    target: &ID2D1DCRenderTarget,
    scale: f32,
    pinned: bool,
    archived: bool,
    has_due: bool,
    clock_rect: D2D_RECT_F,
    pin_rect: D2D_RECT_F,
    archive_rect: D2D_RECT_F,
    close_rect: D2D_RECT_F,
) {
    if let Ok(btn_bg) = (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.05), None) {
        for r in [clock_rect, pin_rect, archive_rect] {
            let rr = D2D1_ROUNDED_RECT {
                rect: r,
                radiusX: 4.0 * scale,
                radiusY: 4.0 * scale,
            };
            target.FillRoundedRectangle(&rr, &btn_bg);
        }
    }
    let clock_color = if has_due { 0x0369A1 } else { MUTED };
    draw_clock_icon(target, scale, clock_color, clock_rect, has_due);
    let pin_color = if pinned { PRIMARY } else { MUTED };
    draw_card_pin_glyph(target, scale, pin_color, pin_rect, pinned);
    if let Ok(icon_brush) = (&*target).CreateSolidColorBrush(&color_f(MUTED, 0.85), None) {
        draw_archive_icon(target, scale, &icon_brush, archive_rect, archived);
    }
    draw_close_only_button(target, scale, MUTED, close_rect);
}

unsafe fn draw_card_pin_glyph(
    target: &ID2D1DCRenderTarget,
    scale: f32,
    color_hex: u32,
    pin_rect: D2D_RECT_F,
    pinned: bool,
) {
    let cx = (pin_rect.left + pin_rect.right) / 2.0;
    let cy = (pin_rect.top + pin_rect.bottom) / 2.0 - 1.0 * scale;
    let alpha = if pinned { 0.92 } else { 0.45 };
    let Ok(brush) = (&*target).CreateSolidColorBrush(&color_f(color_hex, alpha), None) else {
        return;
    };
    let stroke = 1.3 * scale;
    // Top cap
    target.DrawLine(
        D2D_POINT_2F {
            x: cx - 3.6 * scale,
            y: cy - 4.6 * scale,
        },
        D2D_POINT_2F {
            x: cx + 3.6 * scale,
            y: cy - 4.6 * scale,
        },
        &brush,
        stroke,
        None,
    );
    // Body shoulder trapezoid
    let body = D2D_RECT_F {
        left: cx - 2.4 * scale,
        top: cy - 4.4 * scale,
        right: cx + 2.4 * scale,
        bottom: cy + 0.6 * scale,
    };
    if pinned {
        target.FillRectangle(&body, &brush);
    } else {
        target.DrawRectangle(&body, &brush, stroke, None);
    }
    // Flange line
    target.DrawLine(
        D2D_POINT_2F {
            x: cx - 4.2 * scale,
            y: cy + 0.8 * scale,
        },
        D2D_POINT_2F {
            x: cx + 4.2 * scale,
            y: cy + 0.8 * scale,
        },
        &brush,
        stroke,
        None,
    );
    // Needle
    target.DrawLine(
        D2D_POINT_2F {
            x: cx,
            y: cy + 0.8 * scale,
        },
        D2D_POINT_2F {
            x: cx,
            y: cy + 5.6 * scale,
        },
        &brush,
        stroke,
        None,
    );
}

unsafe fn draw_folder_icon(target: &ID2D1DCRenderTarget, scale: f32, rect: D2D_RECT_F) {
    let tab = D2D_RECT_F {
        left: rect.left,
        top: rect.top,
        right: rect.left + (rect.right - rect.left) * 0.46,
        bottom: rect.top + 6.0 * scale,
    };
    let body = D2D_RECT_F {
        left: rect.left,
        top: rect.top + 4.0 * scale,
        right: rect.right,
        bottom: rect.bottom,
    };
    if let Ok(fill) = (&*target).CreateSolidColorBrush(&color_f(0xF5D08A, 0.35), None) {
        let tr = D2D1_ROUNDED_RECT {
            rect: tab,
            radiusX: 2.0 * scale,
            radiusY: 2.0 * scale,
        };
        let br = D2D1_ROUNDED_RECT {
            rect: body,
            radiusX: 3.0 * scale,
            radiusY: 3.0 * scale,
        };
        target.FillRoundedRectangle(&tr, &fill);
        target.FillRoundedRectangle(&br, &fill);
    }
    if let Ok(stroke_b) = (&*target).CreateSolidColorBrush(&color_f(0x9A6B22, 1.0), None) {
        let br = D2D1_ROUNDED_RECT {
            rect: body,
            radiusX: 3.0 * scale,
            radiusY: 3.0 * scale,
        };
        target.DrawRoundedRectangle(&br, &stroke_b, 1.4 * scale, None);
        target.DrawLine(
            D2D_POINT_2F {
                x: rect.left + 1.0 * scale,
                y: rect.top + 4.0 * scale,
            },
            D2D_POINT_2F {
                x: tab.right,
                y: rect.top + 1.0 * scale,
            },
            &stroke_b,
            1.4 * scale,
            None,
        );
    }
}

unsafe fn draw_external_icon(
    target: &ID2D1DCRenderTarget,
    scale: f32,
    color_hex: u32,
    rect: D2D_RECT_F,
) {
    if let Ok(bg) = (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.04), None) {
        let rr = D2D1_ROUNDED_RECT {
            rect,
            radiusX: 4.0 * scale,
            radiusY: 4.0 * scale,
        };
        target.FillRoundedRectangle(&rr, &bg);
    }
    let Ok(b) = (&*target).CreateSolidColorBrush(&color_f(color_hex, 0.85), None) else {
        return;
    };
    let cx = (rect.left + rect.right) / 2.0;
    let cy = (rect.top + rect.bottom) / 2.0;
    let h = 4.6 * scale;
    let st = 1.3 * scale;
    // Open box (left, bottom, half top, half right)
    target.DrawLine(
        D2D_POINT_2F { x: cx, y: cy - h },
        D2D_POINT_2F {
            x: cx - h,
            y: cy - h,
        },
        &b,
        st,
        None,
    );
    target.DrawLine(
        D2D_POINT_2F {
            x: cx - h,
            y: cy - h,
        },
        D2D_POINT_2F {
            x: cx - h,
            y: cy + h,
        },
        &b,
        st,
        None,
    );
    target.DrawLine(
        D2D_POINT_2F {
            x: cx - h,
            y: cy + h,
        },
        D2D_POINT_2F {
            x: cx + h,
            y: cy + h,
        },
        &b,
        st,
        None,
    );
    target.DrawLine(
        D2D_POINT_2F {
            x: cx + h,
            y: cy + h,
        },
        D2D_POINT_2F { x: cx + h, y: cy },
        &b,
        st,
        None,
    );
    // Diagonal arrow
    target.DrawLine(
        D2D_POINT_2F {
            x: cx - 1.0 * scale,
            y: cy + 1.0 * scale,
        },
        D2D_POINT_2F {
            x: cx + h + 0.5 * scale,
            y: cy - h - 0.5 * scale,
        },
        &b,
        st,
        None,
    );
    target.DrawLine(
        D2D_POINT_2F {
            x: cx + 1.2 * scale,
            y: cy - h - 0.5 * scale,
        },
        D2D_POINT_2F {
            x: cx + h + 0.5 * scale,
            y: cy - h - 0.5 * scale,
        },
        &b,
        st,
        None,
    );
    target.DrawLine(
        D2D_POINT_2F {
            x: cx + h + 0.5 * scale,
            y: cy - h - 0.5 * scale,
        },
        D2D_POINT_2F {
            x: cx + h + 0.5 * scale,
            y: cy - 1.2 * scale,
        },
        &b,
        st,
        None,
    );
}

unsafe fn draw_note_header_buttons(
    target: &ID2D1DCRenderTarget,
    scale: f32,
    text_hex: u32,
    archived: bool,
    menu_rect: D2D_RECT_F,
    min_rect: D2D_RECT_F,
    archive_rect: D2D_RECT_F,
    close_rect: D2D_RECT_F,
) {
    let Ok(btn_bg) = (&*target).CreateSolidColorBrush(&color_f(0x000000, 0.06), None) else {
        return;
    };
    let Ok(icon_brush) = (&*target).CreateSolidColorBrush(&color_f(text_hex, 0.78), None) else {
        return;
    };
    let radius = 4.0 * scale;
    for r in [menu_rect, min_rect, archive_rect, close_rect] {
        let rr = D2D1_ROUNDED_RECT {
            rect: r,
            radiusX: radius,
            radiusY: radius,
        };
        target.FillRoundedRectangle(&rr, &btn_bg);
    }

    // Three-dots options button
    let mcx = (menu_rect.left + menu_rect.right) / 2.0;
    let mcy = (menu_rect.top + menu_rect.bottom) / 2.0;
    let dot_r = 1.25 * scale;
    for dx in [-3.8 * scale, 0.0, 3.8 * scale] {
        let dot = D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: mcx + dx,
                y: mcy,
            },
            radiusX: dot_r,
            radiusY: dot_r,
        };
        target.FillEllipse(&dot, &icon_brush);
    }

    // Minimize ('—') button
    let ncx = (min_rect.left + min_rect.right) / 2.0;
    let ncy = (min_rect.top + min_rect.bottom) / 2.0 + 2.0 * scale;
    let stroke = 1.3 * scale;
    target.DrawLine(
        D2D_POINT_2F {
            x: ncx - 4.0 * scale,
            y: ncy,
        },
        D2D_POINT_2F {
            x: ncx + 4.0 * scale,
            y: ncy,
        },
        &icon_brush,
        stroke,
        None,
    );

    draw_archive_icon(target, scale, &icon_brush, archive_rect, archived);

    let ccx = (close_rect.left + close_rect.right) / 2.0;
    let ccy = (close_rect.top + close_rect.bottom) / 2.0;
    let half = 3.5 * scale;
    target.DrawLine(
        D2D_POINT_2F {
            x: ccx - half,
            y: ccy - half,
        },
        D2D_POINT_2F {
            x: ccx + half,
            y: ccy + half,
        },
        &icon_brush,
        stroke,
        None,
    );
    target.DrawLine(
        D2D_POINT_2F {
            x: ccx + half,
            y: ccy - half,
        },
        D2D_POINT_2F {
            x: ccx - half,
            y: ccy + half,
        },
        &icon_brush,
        stroke,
        None,
    );
}

fn format_remaining_short(target_ts: i64, now_ts: i64) -> (String, u32) {
    let diff = target_ts - now_ts;
    if diff <= 0 {
        return ("Overdue".to_string(), 0xB91C1C);
    }
    let days = diff / 86_400;
    let hours = (diff % 86_400) / 3_600;
    let mins = (diff % 3_600) / 60;
    let secs = diff % 60;
    let text = if days > 0 {
        format!("{}d {}h left", days, hours)
    } else if hours > 0 {
        format!("{}h {}m left", hours, mins)
    } else if mins > 0 {
        format!("{}m {}s left", mins, secs)
    } else {
        format!("{}s left", secs)
    };
    (text, MUTED)
}

pub fn hit_test_header(layout: &Layout, board: &Board, pt_x: f32, pt_y: f32) -> Option<Hit> {
    let hb = layout.header_buttons();
    if rect_contains(hb.add_note, pt_x, pt_y) {
        return Some(Hit::HeaderAddNote);
    }
    if rect_contains(hb.add_task, pt_x, pt_y) {
        return Some(Hit::HeaderAddTask);
    }
    if rect_contains(hb.add_photo, pt_x, pt_y) {
        return Some(Hit::HeaderAddPhoto);
    }
    if PRO_HEADER_UI {
        if rect_contains(hb.add_folder, pt_x, pt_y) {
            return Some(Hit::HeaderAddFolder);
        }
        if rect_contains(hb.add_countdown, pt_x, pt_y) {
            return Some(Hit::HeaderAddCountdown);
        }
        if rect_contains(hb.pomodoro, pt_x, pt_y) {
            return Some(Hit::HeaderPomodoro);
        }
        if rect_contains(hb.search, pt_x, pt_y) {
            return Some(Hit::HeaderSearch);
        }
        #[cfg(feature = "pro-ui")]
        if rect_contains(hb.settings, pt_x, pt_y) {
            return Some(Hit::HeaderSettings);
        }
    }
    if rect_contains(hb.archives, pt_x, pt_y) {
        return Some(Hit::HeaderToggleArchives);
    }
    let (cd_slots, _) = layout.header_countdown_slots(board);
    for slot in cd_slots {
        if rect_contains(slot.close_rect, pt_x, pt_y) {
            return Some(Hit::HeaderCountdownClose(slot.id));
        }
        if rect_contains(slot.rect, pt_x, pt_y) {
            return Some(Hit::HeaderCountdown(slot.id));
        }
    }
    if let Some(ov) = layout.header_countdown_overflow_rect(board) {
        if rect_contains(ov, pt_x, pt_y) {
            return Some(Hit::HeaderCountdownOverflow);
        }
    }
    let (ws_tabs, add_ws) = layout.header_workspace_tabs(board);
    if PRO_HEADER_UI {
        for tab in ws_tabs {
            if rect_contains(tab.rect, pt_x, pt_y) {
                return Some(Hit::HeaderWorkspaceTab(tab.id));
            }
        }
        if rect_contains(add_ws, pt_x, pt_y) {
            return Some(Hit::HeaderAddWorkspace);
        }
    }
    None
}

pub fn ordered_active_tasks(board: &Board, show_archived: bool) -> Vec<&Task> {
    let mut active_tasks: Vec<&Task> = board
        .tasks
        .iter()
        .filter(|t| !t.archived || show_archived)
        .collect();
    active_tasks.sort_by_key(|t| !t.pinned);
    active_tasks
}

pub fn hit_test_task(
    layout: &Layout,
    board: &Board,
    pt_x: f32,
    pt_y: f32,
    show_archived: bool,
) -> Option<Hit> {
    hit_test_task_scrolled(layout, board, pt_x, pt_y, show_archived, 0.0)
}

pub fn hit_test_task_scrolled(
    layout: &Layout,
    board: &Board,
    pt_x: f32,
    pt_y: f32,
    show_archived: bool,
    scroll_y: f32,
) -> Option<Hit> {
    let col = layout.task_column_rect();
    if !rect_contains(col, pt_x, pt_y) {
        return None;
    }
    let (row_rects, _) = layout.task_row_rects_scrolled(board, show_archived, scroll_y);
    for (task_id, row) in row_rects {
        if rect_contains(row, pt_x, pt_y) {
            let (clock_r, pin_r, arch_r, close_r) = layout.task_row_buttons(row);
            if rect_contains(close_r, pt_x, pt_y) {
                return Some(Hit::TaskClose(task_id));
            }
            if rect_contains(arch_r, pt_x, pt_y) {
                return Some(Hit::TaskArchive(task_id));
            }
            if rect_contains(pin_r, pt_x, pt_y) {
                return Some(Hit::TaskPinToggle(task_id));
            }
            if rect_contains(clock_r, pt_x, pt_y) {
                return Some(Hit::TaskClock(task_id));
            }
            let cb = layout.checkbox_rect(row);
            if rect_contains(cb, pt_x, pt_y) {
                return Some(Hit::TaskCheckbox(task_id));
            }
            let status_r = layout.task_status_pill_rect(row);
            if rect_contains(status_r, pt_x, pt_y) {
                return Some(Hit::TaskStatusToggle(task_id));
            }
            return Some(Hit::TaskRow(task_id));
        }
    }
    None
}

/// Returns `Some(Some(folder_id))` when dropping onto a named folder in the rack,
/// `Some(None)` when dropping onto the general rack / unsorted pocket, or `None` outside the rack.
pub fn hit_test_rack_drop(
    layout: &Layout,
    board: &Board,
    pt_x: f32,
    pt_y: f32,
) -> Option<Option<String>> {
    let rl = layout.build_rack_layout(board);
    for block in rl.blocks.iter().rev() {
        if rect_contains(block.rect, pt_x, pt_y) {
            return Some(block.folder_id.clone());
        }
    }
    if rect_contains(rl.new_folder_rect, pt_x, pt_y) {
        return Some(None);
    }
    None
}

/// Collects screen/client interactive regions on DeskBoard so low-level mouse clicks on buttons
/// and cards are handled exclusively by DeskBoard without passing clicks to the desktop shell.
pub fn collect_interactive_rects(
    layout: &Layout,
    board: &Board,
    view: BoardView,
    show_archived: bool,
) -> Vec<D2D_RECT_F> {
    collect_interactive_rects_ex(layout, board, view, show_archived, 0.0, 0.0, 0.0, None, false)
}

#[allow(clippy::too_many_arguments)]
pub fn collect_interactive_rects_ex(
    layout: &Layout,
    board: &Board,
    view: BoardView,
    show_archived: bool,
    task_scroll: f32,
    archive_task_scroll: f32,
    archive_card_scroll: f32,
    active_tag_filter: Option<&str>,
    paused: bool,
) -> Vec<D2D_RECT_F> {
    if paused {
        return Vec::new();
    }
    let mut out = Vec::new();
    let hb = layout.header_buttons();
    out.extend([
        hb.add_note,
        hb.add_task,
        hb.add_photo,
        hb.add_folder,
        hb.add_countdown,
        hb.pomodoro,
        hb.search,
        hb.archives,
    ]);
    let (ws_tabs, add_ws) = layout.header_workspace_tabs(board);
    for tab in ws_tabs {
        out.push(tab.rect);
    }
    out.push(add_ws);
    let (cd_slots, _) = layout.header_countdown_slots(board);
    for slot in cd_slots {
        out.push(slot.rect);
    }
    if let Some(ov) = layout.header_countdown_overflow_rect(board) {
        out.push(ov);
    }
    if view == BoardView::Archives {
        out.push(layout.archive_completed_button_rect());
        let (rows, _) = layout.archive_task_rows_scrolled(board, archive_task_scroll);
        for (_, row) in rows {
            out.push(row);
        }
        let n_col = layout.archive_notes_column_rect();
        let view_top = n_col.top + 40.0 * layout.scale;
        let total_cards = board.notes.iter().filter(|n| n.archived).count()
            + board.photos.iter().filter(|p| p.archived).count()
            + board.folders.iter().filter(|f| f.archived).count()
            + board.countdowns.iter().filter(|c| c.archived).count();
        let card_max_scroll = layout.archive_cards_max_scroll(total_cards);
        let card_s = archive_card_scroll.clamp(0.0, card_max_scroll);
        for idx in 0..total_cards {
            let mut card = layout.archive_item_card_rect(idx);
            card.top -= card_s;
            card.bottom -= card_s;
            if card.bottom <= view_top || card.top >= n_col.bottom {
                continue;
            }
            out.push(card);
        }
        return out;
    }

    for (_, row) in layout
        .task_row_rects_scrolled(board, show_archived, task_scroll)
        .0
    {
        out.push(row);
    }
    for chip in layout.pinboard_tag_chips(board) {
        out.push(chip.rect);
    }
    let rl = layout.build_rack_layout(board);
    out.push(rl.new_folder_rect);
    for block in &rl.blocks {
        out.push(block.rect);
    }
    let lc = layout.leetcode_layout(board, &rl);
    out.push(lc.rect);

    let matches_tag = |tag: Option<&str>| match active_tag_filter {
        Some(f) => tag.is_some_and(|t| t.eq_ignore_ascii_case(f)),
        None => true,
    };
    for n in &board.notes {
        if (!n.archived || show_archived)
            && !(n.minimized && !n.archived)
            && matches_tag(n.tag.as_deref())
        {
            out.push(layout.note_rect(n));
        }
    }
    for p in &board.photos {
        if (!p.archived || show_archived)
            && !(p.minimized && !p.archived)
            && active_tag_filter.is_none()
        {
            out.push(layout.photo_rect(p));
        }
    }
    for f in &board.folders {
        if (!f.archived || show_archived)
            && !(f.minimized && !f.archived)
            && active_tag_filter.is_none()
        {
            out.push(layout.folder_rect(f));
        }
    }
    out
}

pub fn collect_scrollable_note_rects(
    layout: &Layout,
    board: &Board,
    show_archived: bool,
) -> Vec<D2D_RECT_F> {
    collect_scrollable_area_rects(layout, board, BoardView::Active, show_archived, None)
}

pub fn collect_scrollable_area_rects(
    layout: &Layout,
    board: &Board,
    view: BoardView,
    show_archived: bool,
    active_tag_filter: Option<&str>,
) -> Vec<D2D_RECT_F> {
    if view == BoardView::Archives {
        let mut out = Vec::new();
        if layout.archive_task_rows_scrolled(board, 0.0).1 > 1.0 {
            out.push(layout.archive_tasks_column_rect());
        }
        let total_cards = board.notes.iter().filter(|n| n.archived).count()
            + board.photos.iter().filter(|p| p.archived).count()
            + board.folders.iter().filter(|f| f.archived).count()
            + board.countdowns.iter().filter(|c| c.archived).count();
        if layout.archive_cards_max_scroll(total_cards) > 1.0 {
            out.push(layout.archive_notes_column_rect());
        }
        return out;
    }
    let mut out: Vec<D2D_RECT_F> = board
        .notes
        .iter()
        .filter(|n| {
            (!n.archived || show_archived)
                && !(n.minimized && !n.archived)
                && active_tag_filter
                    .is_none_or(|f| n.tag.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(f)))
                && layout.note_max_scroll(n) > 1.0
        })
        .map(|n| layout.note_rect(n))
        .collect();
    if layout.task_row_rects_scrolled(board, show_archived, 0.0).1 > 1.0 {
        out.push(layout.task_column_rect());
    }
    out
}

pub fn hit_test_pin(
    layout: &Layout,
    board: &Board,
    pt_x: f32,
    pt_y: f32,
    show_archived: bool,
) -> Option<Hit> {
    hit_test_pin_with(
        layout,
        board,
        pt_x,
        pt_y,
        show_archived,
        &HashMap::new(),
        None,
    )
}

pub fn hit_test_pin_with(
    layout: &Layout,
    board: &Board,
    pt_x: f32,
    pt_y: f32,
    show_archived: bool,
    note_scrolls: &HashMap<String, f32>,
    active_tag_filter: Option<&str>,
) -> Option<Hit> {
    for chip in layout.pinboard_tag_chips(board) {
        if rect_contains(chip.rect, pt_x, pt_y) {
            return Some(Hit::PinTagFilter(chip.tag));
        }
    }
    let rl = layout.build_rack_layout(board);
    let lc = layout.leetcode_layout(board, &rl);
    if PRO_HEADER_UI && rect_contains(lc.rect, pt_x, pt_y) {
        if rect_contains(lc.menu_rect, pt_x, pt_y) {
            return Some(Hit::LeetCodeMenu);
        }
        if rect_contains(lc.refresh_rect, pt_x, pt_y) {
            return Some(Hit::LeetCodeRefresh);
        }
        if rect_contains(lc.collapse_rect, pt_x, pt_y) {
            return Some(Hit::LeetCodeToggleCollapse);
        }
        if rect_contains(lc.username_rect, pt_x, pt_y) {
            return Some(Hit::LeetCodeSetUser);
        }
        if !board.leetcode_collapsed && rect_contains(lc.daily_rect, pt_x, pt_y) {
            return Some(Hit::LeetCodeDailyLink);
        }
        if rect_contains(lc.header_rect, pt_x, pt_y) {
            return Some(Hit::LeetCodeToggleCollapse);
        }
        return Some(Hit::LeetCodeCard);
    }
    if rect_contains(rl.new_folder_rect, pt_x, pt_y) {
        return Some(Hit::MinRackAddFolder);
    }
    for block in rl.blocks.iter().rev() {
        if rect_contains(block.rect, pt_x, pt_y) {
            for slot in &block.slots {
                if rect_contains(slot.close_rect, pt_x, pt_y) {
                    return Some(match slot.kind {
                        RackItemKind::Note => Hit::MinimizedCloseNote(slot.id.clone()),
                        RackItemKind::Photo => Hit::MinimizedClosePhoto(slot.id.clone()),
                        RackItemKind::Folder => Hit::MinimizedCloseFolder(slot.id.clone()),
                        RackItemKind::Countdown => Hit::MinimizedCloseCountdown(slot.id.clone()),
                    });
                }
                if rect_contains(slot.rect, pt_x, pt_y) {
                    return Some(match slot.kind {
                        RackItemKind::Note => Hit::MinimizedRestoreNote(slot.id.clone()),
                        RackItemKind::Photo => Hit::MinimizedRestorePhoto(slot.id.clone()),
                        RackItemKind::Folder => Hit::MinimizedRestoreFolder(slot.id.clone()),
                        RackItemKind::Countdown => Hit::MinimizedRestoreCountdown(slot.id.clone()),
                    });
                }
            }
            if let Some(fid) = &block.folder_id {
                if rect_contains(block.menu_rect, pt_x, pt_y) {
                    return Some(Hit::MinFolderMenu(fid.clone()));
                }
                if rect_contains(block.toggle_rect, pt_x, pt_y) {
                    return Some(Hit::MinFolderToggle(fid.clone()));
                }
                return Some(Hit::MinFolderBody(fid.clone()));
            }
            return None;
        }
    }

    enum PinRef<'a> {
        Note(&'a Note),
        Photo(&'a BoardPhoto),
        Folder(&'a FolderPin),
    }
    let matches_tag = |tag: Option<&str>| match active_tag_filter {
        Some(f) => tag.is_some_and(|t| t.eq_ignore_ascii_case(f)),
        None => true,
    };
    let mut items: Vec<(i32, PinRef)> = Vec::new();
    for n in &board.notes {
        if (!n.archived || show_archived)
            && !(n.minimized && !n.archived)
            && matches_tag(n.tag.as_deref())
        {
            items.push((n.z, PinRef::Note(n)));
        }
    }
    for p in &board.photos {
        if (!p.archived || show_archived)
            && !(p.minimized && !p.archived)
            && active_tag_filter.is_none()
        {
            items.push((p.z, PinRef::Photo(p)));
        }
    }
    for f in &board.folders {
        if (!f.archived || show_archived)
            && !(f.minimized && !f.archived)
            && active_tag_filter.is_none()
        {
            items.push((f.z, PinRef::Folder(f)));
        }
    }

    items.sort_by_key(|(z, _)| std::cmp::Reverse(*z));
    for (_, item) in items {
        match item {
            PinRef::Note(note) => {
                let rect = layout.note_rect(note);
                let cx = (rect.left + rect.right) / 2.0;
                let cy = (rect.top + rect.bottom) / 2.0;
                let rad = (-note.rotation).to_radians();
                let cos = rad.cos();
                let sin = rad.sin();
                let dx = pt_x - cx;
                let dy = pt_y - cy;
                let lx = dx * cos - dy * sin + cx;
                let ly = dx * sin + dy * cos + cy;
                if rect_contains(rect, lx, ly) {
                    let (menu_rect, min_rect, archive_rect, close_rect) =
                        layout.note_button_rects(rect);
                    let pin_rect = layout.note_pin_rect(rect);
                    if rect_contains(close_rect, lx, ly) {
                        return Some(Hit::NoteClose(note.id.clone()));
                    }
                    if rect_contains(archive_rect, lx, ly) {
                        return Some(Hit::NoteArchive(note.id.clone()));
                    }
                    if rect_contains(min_rect, lx, ly) {
                        return Some(Hit::NoteMinimize(note.id.clone()));
                    }
                    if rect_contains(menu_rect, lx, ly) {
                        return Some(Hit::NoteMenu(note.id.clone()));
                    }
                    if rect_contains(pin_rect, lx, ly) {
                        return Some(Hit::NotePinToggle(note.id.clone()));
                    }
                    if (note.show_mark_done || note.done)
                        && rect_contains(layout.note_mark_done_rect(rect), lx, ly)
                    {
                        return Some(Hit::NoteMarkDone(note.id.clone()));
                    }
                    let note_scroll = note_scrolls.get(&note.id).copied().unwrap_or(0.0);
                    for (line_idx, chk_r) in layout.note_checklist_hits(note, note_scroll) {
                        if rect_contains(chk_r, lx, ly) {
                            return Some(Hit::NoteChecklistItem(note.id.clone(), line_idx));
                        }
                    }
                    if let Some(edge) = layout.hit_test_note_resize_edge(rect, lx, ly) {
                        return Some(Hit::NoteResize(note.id.clone(), edge));
                    }
                    return Some(Hit::NoteBody(note.id.clone()));
                }
            }
            PinRef::Photo(photo) => {
                let rect = layout.photo_rect(photo);
                let cx = (rect.left + rect.right) / 2.0;
                let cy = (rect.top + rect.bottom) / 2.0;
                let rad = (-photo.rotation).to_radians();
                let cos = rad.cos();
                let sin = rad.sin();
                let dx = pt_x - cx;
                let dy = pt_y - cy;
                let lx = dx * cos - dy * sin + cx;
                let ly = dx * sin + dy * cos + cy;
                if rect_contains(rect, lx, ly) {
                    let (menu_rect, min_rect, archive_rect, close_rect) =
                        layout.note_button_rects(rect);
                    let pin_rect = layout.note_pin_rect(rect);
                    if rect_contains(close_rect, lx, ly) {
                        return Some(Hit::PhotoClose(photo.id.clone()));
                    }
                    if rect_contains(archive_rect, lx, ly) {
                        return Some(Hit::PhotoArchive(photo.id.clone()));
                    }
                    if rect_contains(min_rect, lx, ly) {
                        return Some(Hit::PhotoMinimize(photo.id.clone()));
                    }
                    if rect_contains(menu_rect, lx, ly) {
                        return Some(Hit::PhotoMenu(photo.id.clone()));
                    }
                    if rect_contains(pin_rect, lx, ly) {
                        return Some(Hit::PhotoPinToggle(photo.id.clone()));
                    }
                    if let Some(edge) = layout.hit_test_note_resize_edge(rect, lx, ly) {
                        return Some(Hit::PhotoResize(photo.id.clone(), edge));
                    }
                    return Some(Hit::PhotoBody(photo.id.clone()));
                }
            }
            PinRef::Folder(folder) => {
                let rect = layout.folder_rect(folder);
                if rect_contains(rect, pt_x, pt_y) {
                    let (menu_rect, min_rect, archive_rect, close_rect) =
                        layout.note_button_rects(rect);
                    let pin_rect = layout.note_pin_rect(rect);
                    let open_rect = layout.folder_open_rect(rect);
                    if rect_contains(close_rect, pt_x, pt_y) {
                        return Some(Hit::FolderClose(folder.id.clone()));
                    }
                    if rect_contains(archive_rect, pt_x, pt_y) {
                        return Some(Hit::FolderArchive(folder.id.clone()));
                    }
                    if rect_contains(min_rect, pt_x, pt_y) {
                        return Some(Hit::FolderMinimize(folder.id.clone()));
                    }
                    if rect_contains(menu_rect, pt_x, pt_y) {
                        return Some(Hit::FolderMenu(folder.id.clone()));
                    }
                    if rect_contains(pin_rect, pt_x, pt_y) {
                        return Some(Hit::FolderPinToggle(folder.id.clone()));
                    }
                    if rect_contains(open_rect, pt_x, pt_y) {
                        return Some(Hit::FolderOpen(folder.id.clone()));
                    }
                    if let Some(edge) = layout.hit_test_note_resize_edge(rect, pt_x, pt_y) {
                        return Some(Hit::FolderResize(folder.id.clone(), edge));
                    }
                    return Some(Hit::FolderBody(folder.id.clone()));
                }
            }
        }
    }
    None
}

/// Pro widget card hit-testing, topmost-first (Pro builds only).
#[cfg(feature = "pro-ui")]
pub fn hit_test_widgets(
    layout: &Layout,
    board: &Board,
    pt_x: f32,
    pt_y: f32,
) -> Option<Hit> {
    let mut ws: Vec<&WidgetInstance> = board
        .widgets
        .iter()
        .filter(|w| !w.archived)
        .collect();
    ws.sort_by_key(|w| w.z);
    for w in ws.iter().rev() {
        let rect = layout.widget_rect(w);
        if !rect_contains(rect, pt_x, pt_y) {
            continue;
        }
        let (menu_rect, collapse_rect, close_rect) = layout.widget_chrome_rects(w);
        if rect_contains(close_rect, pt_x, pt_y) {
            return Some(Hit::WidgetClose(w.id.clone()));
        }
        if rect_contains(collapse_rect, pt_x, pt_y) {
            return Some(Hit::WidgetCollapse(w.id.clone()));
        }
        if rect_contains(menu_rect, pt_x, pt_y) {
            return Some(Hit::WidgetMenu(w.id.clone()));
        }
        if let Some(edge) = layout.hit_test_note_resize_edge(rect, pt_x, pt_y) {
            return Some(Hit::WidgetResize(w.id.clone(), edge));
        }
        return Some(Hit::WidgetBody(w.id.clone()));
    }
    None
}

pub fn hit_test_archives(layout: &Layout, board: &Board, pt_x: f32, pt_y: f32) -> Option<Hit> {
    hit_test_archives_scrolled(layout, board, pt_x, pt_y, 0.0, 0.0)
}

pub fn hit_test_archives_scrolled(
    layout: &Layout,
    board: &Board,
    pt_x: f32,
    pt_y: f32,
    task_scroll: f32,
    card_scroll: f32,
) -> Option<Hit> {
    if board.tasks.iter().any(|t| t.done && !t.archived)
        && rect_contains(layout.archive_completed_button_rect(), pt_x, pt_y)
    {
        return Some(Hit::ArchiveCompletedTasks);
    }
    let t_col = layout.archive_tasks_column_rect();
    if rect_contains(t_col, pt_x, pt_y) {
        let (rows, _) = layout.archive_task_rows_scrolled(board, task_scroll);
        for (task_id, row) in rows {
            if rect_contains(row, pt_x, pt_y) {
                let (restore_r, close_r) = layout.archive_task_row_buttons(row);
                if rect_contains(restore_r, pt_x, pt_y) {
                    return Some(Hit::TaskRestore(task_id));
                }
                if rect_contains(close_r, pt_x, pt_y) {
                    return Some(Hit::TaskClose(task_id));
                }
            }
        }
    }

    let n_col = layout.archive_notes_column_rect();
    if !rect_contains(n_col, pt_x, pt_y) {
        return None;
    }
    let view_top = n_col.top + 40.0 * layout.scale;
    let total_cards = board.notes.iter().filter(|n| n.archived).count()
        + board.photos.iter().filter(|p| p.archived).count()
        + board.folders.iter().filter(|f| f.archived).count()
        + board.countdowns.iter().filter(|c| c.archived).count();
    let card_max_scroll = layout.archive_cards_max_scroll(total_cards);
    let card_s = card_scroll.clamp(0.0, card_max_scroll);
    let mut card_idx = 0usize;
    for note in board.notes.iter().filter(|n| n.archived) {
        let mut card = layout.archive_item_card_rect(card_idx);
        card_idx += 1;
        card.top -= card_s;
        card.bottom -= card_s;
        if card.bottom <= view_top || card.top >= n_col.bottom {
            continue;
        }
        if rect_contains(card, pt_x, pt_y) {
            let (restore_r, close_r) = layout.archive_card_buttons(card);
            if rect_contains(restore_r, pt_x, pt_y) {
                return Some(Hit::NoteArchive(note.id.clone()));
            }
            if rect_contains(close_r, pt_x, pt_y) {
                return Some(Hit::NoteClose(note.id.clone()));
            }
        }
    }
    for photo in board.photos.iter().filter(|p| p.archived) {
        let mut card = layout.archive_item_card_rect(card_idx);
        card_idx += 1;
        card.top -= card_s;
        card.bottom -= card_s;
        if card.bottom <= view_top || card.top >= n_col.bottom {
            continue;
        }
        if rect_contains(card, pt_x, pt_y) {
            let (restore_r, close_r) = layout.archive_card_buttons(card);
            if rect_contains(restore_r, pt_x, pt_y) {
                return Some(Hit::PhotoArchive(photo.id.clone()));
            }
            if rect_contains(close_r, pt_x, pt_y) {
                return Some(Hit::PhotoClose(photo.id.clone()));
            }
        }
    }
    for folder in board.folders.iter().filter(|f| f.archived) {
        let mut card = layout.archive_item_card_rect(card_idx);
        card_idx += 1;
        card.top -= card_s;
        card.bottom -= card_s;
        if card.bottom <= view_top || card.top >= n_col.bottom {
            continue;
        }
        if rect_contains(card, pt_x, pt_y) {
            let (restore_r, close_r) = layout.archive_card_buttons(card);
            if rect_contains(restore_r, pt_x, pt_y) {
                return Some(Hit::FolderArchive(folder.id.clone()));
            }
            if rect_contains(close_r, pt_x, pt_y) {
                return Some(Hit::FolderClose(folder.id.clone()));
            }
        }
    }
    for countdown in board.countdowns.iter().filter(|c| c.archived) {
        let mut card = layout.archive_item_card_rect(card_idx);
        card_idx += 1;
        card.top -= card_s;
        card.bottom -= card_s;
        if card.bottom <= view_top || card.top >= n_col.bottom {
            continue;
        }
        if rect_contains(card, pt_x, pt_y) {
            let (restore_r, close_r) = layout.archive_card_buttons(card);
            if rect_contains(restore_r, pt_x, pt_y) {
                return Some(Hit::HeaderCountdownArchive(countdown.id.clone()));
            }
            if rect_contains(close_r, pt_x, pt_y) {
                return Some(Hit::HeaderCountdownClose(countdown.id.clone()));
            }
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    HeaderAddNote,
    HeaderAddTask,
    HeaderAddPhoto,
    HeaderAddFolder,
    HeaderAddCountdown,
    HeaderPomodoro,
    HeaderSearch,
    /// Pro-only Settings & Widget Gallery Hub gear (emitted only with `pro-ui`).
    #[cfg(feature = "pro-ui")]
    HeaderSettings,
    HeaderToggleArchives,
    HeaderCountdown(String),
    HeaderCountdownArchive(String),
    HeaderCountdownClose(String),
    HeaderCountdownOverflow,
    HeaderWorkspaceTab(String),
    HeaderAddWorkspace,
    PinTagFilter(Option<String>),
    ArchiveCompletedTasks,
    TaskCheckbox(String),
    TaskClock(String),
    TaskStatusToggle(String),
    TaskRow(String),
    TaskPinToggle(String),
    TaskArchive(String),
    TaskRestore(String),
    TaskClose(String),
    NoteBody(String),
    NoteChecklistItem(String, usize),
    NoteResize(String, ResizeEdge),
    NoteMenu(String),
    NotePinToggle(String),
    NoteMarkDone(String),
    NoteMinimize(String),
    NoteArchive(String),
    NoteClose(String),
    PhotoBody(String),
    PhotoResize(String, ResizeEdge),
    PhotoMenu(String),
    PhotoPinToggle(String),
    PhotoMinimize(String),
    PhotoArchive(String),
    PhotoClose(String),
    FolderBody(String),
    FolderResize(String, ResizeEdge),
    FolderMenu(String),
    FolderPinToggle(String),
    FolderMinimize(String),
    FolderArchive(String),
    FolderClose(String),
    FolderOpen(String),
    MinRackAddFolder,
    MinFolderToggle(String),
    MinFolderMenu(String),
    MinFolderBody(String),
    MinimizedRestoreNote(String),
    MinimizedRestorePhoto(String),
    MinimizedRestoreFolder(String),
    MinimizedRestoreCountdown(String),
    MinimizedCloseNote(String),
    MinimizedClosePhoto(String),
    MinimizedCloseFolder(String),
    MinimizedCloseCountdown(String),
    LeetCodeToggleCollapse,
    LeetCodeRefresh,
    LeetCodeMenu,
    LeetCodeSetUser,
    LeetCodeDailyLink,
    LeetCodeCard,
    /// Pro multi-instance widget card hits (emitted only with `pro-ui`).
    #[cfg(feature = "pro-ui")]
    WidgetBody(String),
    #[cfg(feature = "pro-ui")]
    WidgetResize(String, ResizeEdge),
    #[cfg(feature = "pro-ui")]
    WidgetMenu(String),
    #[cfg(feature = "pro-ui")]
    WidgetCollapse(String),
    #[cfg(feature = "pro-ui")]
    WidgetClose(String),
    #[cfg(feature = "pro-ui")]
    WidgetPinToggle(String),
    Empty,
}

fn format_compact_num(n: u64) -> String {
    if n >= 10_000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

fn format_with_commas(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_header_buttons_hit_test_and_archive_visibility() {
        let mut board = Board::default_board();
        let layout = Layout::new(1920, 1020, 96);
        let note = &board.notes[0];
        let id = note.id.clone();
        let rect = layout.note_rect(note);
        let (menu_r, min_r, archive_r, close_r) = layout.note_button_rects(rect);

        let mid = |r: D2D_RECT_F| ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
        let (mx, my) = mid(menu_r);
        let (nx, ny) = mid(min_r);
        let (ax, ay) = mid(archive_r);
        let (cx, cy) = mid(close_r);

        assert_eq!(
            hit_test_pin(&layout, &board, mx, my, false),
            Some(Hit::NoteMenu(id.clone()))
        );
        assert_eq!(
            hit_test_pin(&layout, &board, nx, ny, false),
            Some(Hit::NoteMinimize(id.clone()))
        );
        assert_eq!(
            hit_test_pin(&layout, &board, ax, ay, false),
            Some(Hit::NoteArchive(id.clone()))
        );
        assert_eq!(
            hit_test_pin(&layout, &board, cx, cy, false),
            Some(Hit::NoteClose(id.clone()))
        );
        let md_r = layout.note_mark_done_rect(rect);
        let (dx, dy) = mid(md_r);
        assert_eq!(
            hit_test_pin(&layout, &board, dx, dy, false),
            Some(Hit::NoteMarkDone(id.clone()))
        );

        let fid = board.min_folders[0].id.clone();
        let rl_before = layout.build_rack_layout(&board);
        let (nf_x, nf_y) = mid(rl_before.new_folder_rect);
        assert_eq!(
            hit_test_pin(&layout, &board, nf_x, nf_y, false),
            Some(Hit::MinRackAddFolder)
        );
        let block_before = rl_before
            .blocks
            .iter()
            .find(|b| b.folder_id.as_deref() == Some(fid.as_str()))
            .expect("folder block in layout");
        let (fh_x, fh_y) = mid(block_before.toggle_rect);
        let (fm_x, fm_y) = mid(block_before.menu_rect);
        assert_eq!(
            hit_test_rack_drop(&layout, &board, fh_x, fh_y),
            Some(Some(fid.clone()))
        );
        assert_eq!(
            hit_test_pin(&layout, &board, fh_x, fh_y, false),
            Some(Hit::MinFolderToggle(fid.clone()))
        );
        assert_eq!(
            hit_test_pin(&layout, &board, fm_x, fm_y, false),
            Some(Hit::MinFolderMenu(fid.clone()))
        );

        assert!(board.minimize_note_to_folder(&id, Some(fid.clone())));
        let rl = layout.build_rack_layout(&board);
        let item_rect = rl
            .blocks
            .iter()
            .flat_map(|b| b.slots.iter())
            .find(|s| s.id == id)
            .map(|s| s.rect)
            .expect("minimized note item in folder block");
        let (tx, ty) = mid(item_rect);
        assert_eq!(
            hit_test_pin(&layout, &board, tx, ty, false),
            Some(Hit::MinimizedRestoreNote(id.clone()))
        );
        assert_eq!(board.restore_min_folder_items(&fid), 1);
        assert!(!board.notes[0].minimized);

        assert!(board.set_archived(&id, true));
        assert_eq!(hit_test_pin(&layout, &board, mx, my, false), None);
        assert_eq!(
            hit_test_pin(&layout, &board, mx, my, true),
            Some(Hit::NoteMenu(id))
        );
    }

    #[test]
    fn header_task_and_archive_views_hit_test() {
        let mut board = Board::default_board();
        let cid = board.add_countdown(
            "GATE Exam".to_string(),
            Some("GATE Exam".to_string()),
            1_850_000_000,
            NoteColor::Blush,
            Some((600.0, 350.0)),
        );
        let layout = Layout::new(1920, 1020, 96);
        let hb = layout.header_buttons();
        let mid = |r: D2D_RECT_F| ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
        assert_eq!(
            hit_test_header(&layout, &board, mid(hb.add_note).0, mid(hb.add_note).1),
            Some(Hit::HeaderAddNote)
        );
        assert_eq!(
            hit_test_header(&layout, &board, mid(hb.add_task).0, mid(hb.add_task).1),
            Some(Hit::HeaderAddTask)
        );
        assert_eq!(
            hit_test_header(&layout, &board, mid(hb.add_photo).0, mid(hb.add_photo).1),
            Some(Hit::HeaderAddPhoto)
        );
        if PRO_HEADER_UI {
            assert_eq!(
                hit_test_header(&layout, &board, mid(hb.add_folder).0, mid(hb.add_folder).1),
                Some(Hit::HeaderAddFolder)
            );
            assert_eq!(
                hit_test_header(&layout, &board, mid(hb.add_countdown).0, mid(hb.add_countdown).1),
                Some(Hit::HeaderAddCountdown)
            );
        } else {
            // Core builds expose no Pro header entry points.
            assert_eq!(
                hit_test_header(&layout, &board, mid(hb.add_folder).0, mid(hb.add_folder).1),
                None
            );
        }
        assert_eq!(
            hit_test_header(&layout, &board, mid(hb.archives).0, mid(hb.archives).1),
            Some(Hit::HeaderToggleArchives)
        );

        let (cd_slots, overflow) = layout.header_countdown_slots(&board);
        assert_eq!(overflow, 0);
        assert_eq!(cd_slots.len(), 1);
        assert_eq!(cd_slots[0].id, cid);
        assert_eq!(
            hit_test_header(
                &layout,
                &board,
                mid(cd_slots[0].rect).0,
                mid(cd_slots[0].rect).1
            ),
            Some(Hit::HeaderCountdown(cid.clone()))
        );
        // Ensure countdown is NOT hit-tested in the draggable pinboard workspace
        assert!(hit_test_pin(&layout, &board, 650.0, 380.0, false).is_none());

        let tid = board.tasks[0].id.clone();
        let row = layout.task_row_rects(&board, false)[0].1;
        let (t_clock, t_pin, t_arch, t_close) = layout.task_row_buttons(row);
        let t_status = layout.task_status_pill_rect(row);
        assert_eq!(
            hit_test_task(&layout, &board, mid(t_clock).0, mid(t_clock).1, false),
            Some(Hit::TaskClock(tid.clone()))
        );
        assert_eq!(
            hit_test_task(&layout, &board, mid(t_status).0, mid(t_status).1, false),
            Some(Hit::TaskStatusToggle(tid.clone()))
        );
        assert_eq!(
            hit_test_task(&layout, &board, mid(t_pin).0, mid(t_pin).1, false),
            Some(Hit::TaskPinToggle(tid.clone()))
        );
        assert_eq!(
            hit_test_task(&layout, &board, mid(t_arch).0, mid(t_arch).1, false),
            Some(Hit::TaskArchive(tid.clone()))
        );
        assert_eq!(
            hit_test_task(&layout, &board, mid(t_close).0, mid(t_close).1, false),
            Some(Hit::TaskClose(tid.clone()))
        );

        // Long task text expands vertically while keeping horizontal width identical
        let long_tid = board.add_task(
            "Complete computer networks subnetting lab, verify CIDR masks, and prepare Q&A notes for Friday review".to_string(),
        );
        let rows_with_long = layout.task_row_rects(&board, false);
        let short_row = rows_with_long.iter().find(|(id, _)| id == &tid).unwrap().1;
        let long_row = rows_with_long
            .iter()
            .find(|(id, _)| id == &long_tid)
            .unwrap()
            .1;
        assert!((long_row.right - long_row.left - (short_row.right - short_row.left)).abs() < 0.5);
        assert!((long_row.bottom - long_row.top) > (short_row.bottom - short_row.top));

        assert!(board.set_task_archived(&tid, true));
        let a_row = layout.archive_task_row_rect(0);
        let (a_restore, _) = layout.archive_task_row_buttons(a_row);
        assert_eq!(
            hit_test_archives(&layout, &board, mid(a_restore).0, mid(a_restore).1),
            Some(Hit::TaskRestore(tid))
        );
    }

    #[test]
    fn note_four_side_resize_and_scrollable_body() {
        let mut board = Board::default_board();
        let layout = Layout::new(1920, 1020, 96);
        let nid = board.notes[0].id.clone();
        board.notes[0].rotation = 0.0;
        let rect = layout.note_rect(&board.notes[0]);
        let mid_x = (rect.left + rect.right) * 0.5;
        let mid_y = (rect.top + rect.bottom) * 0.5;
        assert_eq!(
            hit_test_pin(&layout, &board, rect.left + 3.0, mid_y, false),
            Some(Hit::NoteResize(nid.clone(), ResizeEdge::Left))
        );
        assert_eq!(
            hit_test_pin(&layout, &board, rect.right - 3.0, mid_y, false),
            Some(Hit::NoteResize(nid.clone(), ResizeEdge::Right))
        );
        assert_eq!(
            hit_test_pin(&layout, &board, mid_x, rect.top + 3.0, false),
            Some(Hit::NoteResize(nid.clone(), ResizeEdge::Top))
        );
        assert_eq!(
            hit_test_pin(&layout, &board, mid_x, rect.bottom - 3.0, false),
            Some(Hit::NoteResize(nid.clone(), ResizeEdge::Bottom))
        );
        assert_eq!(
            hit_test_pin(&layout, &board, rect.left + 3.0, rect.top + 3.0, false),
            Some(Hit::NoteResize(nid.clone(), ResizeEdge::TopLeft))
        );
        assert_eq!(
            hit_test_pin(&layout, &board, rect.right - 3.0, rect.top + 3.0, false),
            Some(Hit::NoteResize(nid.clone(), ResizeEdge::TopRight))
        );
        assert_eq!(
            hit_test_pin(&layout, &board, rect.left + 3.0, rect.bottom - 3.0, false),
            Some(Hit::NoteResize(nid.clone(), ResizeEdge::BottomLeft))
        );
        assert_eq!(
            hit_test_pin(&layout, &board, rect.right - 3.0, rect.bottom - 3.0, false),
            Some(Hit::NoteResize(nid.clone(), ResizeEdge::BottomRight))
        );
        // Interior stays NoteBody (not resize)
        assert_eq!(
            hit_test_pin(&layout, &board, mid_x, mid_y, false),
            Some(Hit::NoteBody(nid.clone()))
        );
        assert_eq!(layout.note_max_scroll(&board.notes[0]), 0.0);
        board.notes[0].body = "Line\n".repeat(40);
        assert!(layout.note_max_scroll(&board.notes[0]) > 20.0);

        // Photos and Folders also support 8-direction invisible edge/corner resizing
        let pid = board.add_photo("C:\\temp\\test.png".to_string(), Some((520.0, 260.0)));
        let prect = layout.photo_rect(board.photos.iter().find(|p| p.id == pid).unwrap());
        assert_eq!(
            hit_test_pin(&layout, &board, prect.left + 3.0, prect.top + 3.0, false),
            Some(Hit::PhotoResize(pid.clone(), ResizeEdge::TopLeft))
        );
        assert_eq!(
            hit_test_pin(&layout, &board, prect.right - 3.0, (prect.top + prect.bottom) * 0.5, false),
            Some(Hit::PhotoResize(pid.clone(), ResizeEdge::Right))
        );

        let fid = board.add_folder("C:\\temp".to_string(), Some((520.0, 520.0)));
        let frect = layout.folder_rect(board.folders.iter().find(|f| f.id == fid).unwrap());
        assert_eq!(
            hit_test_pin(&layout, &board, frect.left + 3.0, (frect.top + frect.bottom) * 0.5, false),
            Some(Hit::FolderResize(fid.clone(), ResizeEdge::Left))
        );
        assert_eq!(
            hit_test_pin(&layout, &board, frect.right - 3.0, frect.bottom - 3.0, false),
            Some(Hit::FolderResize(fid.clone(), ResizeEdge::BottomRight))
        );
    }

    #[test]
    fn header_multiple_countdowns_responsive_and_leetcode_sidebar_hit_test() {
        let mut board = Board::default_board();
        for i in 0..8 {
            board.add_countdown(
                format!("Event {i}"),
                None,
                1_850_000_000 + i * 86_400,
                NoteColor::Sky,
                None,
            );
        }
        let layout = Layout::new(1920, 1020, 96);
        let hb = layout.header_buttons();
        let (slots, overflow) = layout.header_countdown_slots(&board);
        assert!(!slots.is_empty());
        if PRO_HEADER_UI {
            assert!(overflow > 0);
        } else {
            // Core header reserves fewer entry points, so the same strip
            // fits more countdown cards before overflowing.
            assert!(overflow < 8);
        }
        for s in &slots {
            assert!(s.rect.left >= layout.header_rect().left + 216.0);
            assert!(s.rect.right < hb.add_note.left);
        }

        // LeetCode Tracker sits below folder groups in the right sidebar
        // (Pro-only live widget; Core builds collapse it to a zero rect).
        let rl = layout.build_rack_layout(&board);
        let lc = layout.leetcode_layout(&board, &rl);
        if PRO_HEADER_UI {
            if let Some(last_block) = rl.blocks.last() {
                assert!(lc.rect.top >= last_block.rect.bottom);
            }
            let mid = |r: D2D_RECT_F| ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
            assert_eq!(
                hit_test_pin(&layout, &board, mid(lc.refresh_rect).0, mid(lc.refresh_rect).1, false),
                Some(Hit::LeetCodeRefresh)
            );
            assert_eq!(
                hit_test_pin(&layout, &board, mid(lc.menu_rect).0, mid(lc.menu_rect).1, false),
                Some(Hit::LeetCodeMenu)
            );
            assert_eq!(
                hit_test_pin(&layout, &board, mid(lc.collapse_rect).0, mid(lc.collapse_rect).1, false),
                Some(Hit::LeetCodeToggleCollapse)
            );
            assert_eq!(
                hit_test_pin(&layout, &board, mid(lc.daily_rect).0, mid(lc.daily_rect).1, false),
                Some(Hit::LeetCodeDailyLink)
            );
            board.leetcode_collapsed = true;
            let lc_collapsed = layout.leetcode_layout(&board, &rl);
            assert!((lc_collapsed.rect.bottom - lc_collapsed.rect.top) < (lc.rect.bottom - lc.rect.top));
        } else {
            assert_eq!(lc.rect.right - lc.rect.left, 0.0);
        }
    }

    #[test]
    fn header_workspace_search_pomodoro_and_checklist_hits() {
        let mut board = Board::default_board();
        let nid = board.add_note("Daily Checklist".to_string(), Some((400.0, 150.0)));
        {
            let n = board.notes.iter_mut().find(|n| n.id == nid).unwrap();
            n.rotation = 0.0;
            n.tag = Some("study".to_string());
            n.body = "- [ ] Practice graphs\n- [x] Review DP".to_string();
        }
        let layout = Layout::new(1920, 1020, 96);
        let hb = layout.header_buttons();
        let mid = |r: D2D_RECT_F| ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
        if PRO_HEADER_UI {
            assert_eq!(
                hit_test_header(&layout, &board, mid(hb.search).0, mid(hb.search).1),
                Some(Hit::HeaderSearch)
            );
            assert_eq!(
                hit_test_header(&layout, &board, mid(hb.pomodoro).0, mid(hb.pomodoro).1),
                Some(Hit::HeaderPomodoro)
            );
            let (ws_tabs, add_ws) = layout.header_workspace_tabs(&board);
            assert_eq!(ws_tabs.len(), 1);
            assert_eq!(
                hit_test_header(&layout, &board, mid(ws_tabs[0].rect).0, mid(ws_tabs[0].rect).1),
                Some(Hit::HeaderWorkspaceTab(ws_tabs[0].id.clone()))
            );
            assert_eq!(
                hit_test_header(&layout, &board, mid(add_ws).0, mid(add_ws).1),
                Some(Hit::HeaderAddWorkspace)
            );
        } else {
            // Core: single workspace, no search/pomodoro/tabs entry points.
            let (ws_tabs, _) = layout.header_workspace_tabs(&board);
            assert!(ws_tabs.is_empty());
            assert_eq!(
                hit_test_header(&layout, &board, mid(hb.search).0, mid(hb.search).1),
                None
            );
        }

        let chips = layout.pinboard_tag_chips(&board);
        assert!(chips.iter().any(|c| c.tag.as_deref() == Some("study")));
        let study_chip = chips.iter().find(|c| c.tag.as_deref() == Some("study")).unwrap();
        assert_eq!(
            hit_test_pin(&layout, &board, mid(study_chip.rect).0, mid(study_chip.rect).1, false),
            Some(Hit::PinTagFilter(Some("study".to_string())))
        );

        let note = board.notes.iter().find(|n| n.id == nid).unwrap();
        let hits = layout.note_checklist_hits(note, 0.0);
        assert_eq!(hits.len(), 2);
        let (hx, hy) = mid(hits[0].1);
        assert_eq!(
            hit_test_pin(&layout, &board, hx, hy, false),
            Some(Hit::NoteChecklistItem(nid, 0))
        );
    }
}
