use crate::model::{NoteColor, TaskStatus};
use chrono::{Datelike, Local, TimeZone, Timelike};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    BOOL, COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, SYSTEMTIME, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_REGULAR,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CombineRgn, CreateFontW, CreateRectRgn, CreateSolidBrush, DeleteObject, EndPaint,
    InvalidateRect, SetBkColor, SetTextColor, SetWindowRgn, HBRUSH, HDC, HFONT, PAINTSTRUCT,
    RGN_OR,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, DATETIMEPICK_CLASSW, DTM_GETMONTHCAL, DTM_GETSYSTEMTIME,
    DTM_SETSYSTEMTIME, DTN_CLOSEUP, DTN_DROPDOWN, DTS_SHORTDATECENTURYFORMAT, DTS_SHOWNONE,
    DTS_TIMEFORMAT, GDT_NONE, GDT_VALID, ICC_DATE_CLASSES, INITCOMMONCONTROLSEX, NMHDR,
};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, SetFocus, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_EDITOR_EVENT: u32 = WM_APP + 103;

unsafe fn read_window_text(hwnd: HWND) -> String {
    if hwnd.0.is_null() {
        return String::new();
    }
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len as usize) + 1];
    let copied = GetWindowTextW(hwnd, &mut buf);
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..copied as usize])
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}
fn wide_slice(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().collect()
}
fn color_f(hex: u32, alpha: f32) -> D2D1_COLOR_F {
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r, g, b, a: alpha }
}
fn rgb_to_colorref(rgb: u32) -> COLORREF {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    COLORREF((b << 16) | (g << 8) | r)
}

pub const COUNTDOWN_PRESETS: [&str; 4] = ["GATE Exam", "Interview", "Semester Exam", "Custom"];

#[derive(Debug, Clone)]
pub enum SearchTarget {
    Task(String),
    Note(String),
    Photo(String),
    Folder(String),
    Countdown(String),
    Workspace(String),
}

#[derive(Debug, Clone)]
pub struct SearchEntry {
    pub kind_label: String,
    pub title: String,
    pub detail: String,
    pub target: SearchTarget,
}

#[derive(Debug, Clone)]
pub enum EditorKind {
    Note {
        id: String,
        title: String,
        body: String,
        tag: Option<String>,
        color: NoteColor,
        title_rect: RECT,
        body_rect: RECT,
        focus_body: bool,
    },
    NoteMeta {
        id: String,
        tag: Option<String>,
        shortcuts_text: String,
    },
    TaskInline {
        id: String,
        text: String,
        anchor: RECT,
    },
    Task {
        id: String,
        text: String,
        due: Option<String>,
        due_ts: Option<i64>,
        status: TaskStatus,
        anchor: RECT,
        focus_due: bool,
    },
    Photo {
        id: String,
        caption: String,
        subtitle: String,
    },
    Folder {
        id: String,
        title: String,
        subtitle: Option<String>,
    },
    NewLink {
        title: String,
        target: String,
    },
    MinFolder {
        id: Option<String>,
        name: String,
        color: NoteColor,
    },
    Countdown {
        id: Option<String>,
        title: String,
        occasion: Option<String>,
        target_ts: i64,
        color: NoteColor,
    },
    LeetCodeUser {
        username: String,
    },
    Workspace {
        id: Option<String>,
        name: String,
    },
    PomodoroConfig {
        work_mins: u32,
        break_mins: u32,
    },
    QuickSearch {
        entries: Vec<SearchEntry>,
    },
}
#[derive(Debug, Clone)]
pub enum EditorResult {
    SaveNote {
        id: String,
        title: String,
        body: String,
        tag: Option<String>,
        color: NoteColor,
    },
    SaveNoteMeta {
        id: String,
        tag: Option<String>,
        shortcuts_text: String,
    },
    SaveTaskInline {
        id: String,
        text: String,
    },
    SaveTask {
        id: String,
        text: String,
        due: Option<String>,
        due_ts: Option<i64>,
        status: TaskStatus,
    },
    SavePhoto {
        id: String,
        caption: String,
        subtitle: String,
    },
    SaveFolder {
        id: String,
        title: String,
        subtitle: Option<String>,
    },
    SaveNewLink {
        title: String,
        target: String,
    },
    SaveMinFolder {
        id: Option<String>,
        name: String,
        color: NoteColor,
    },
    SaveCountdown {
        id: Option<String>,
        title: String,
        occasion: Option<String>,
        target_ts: i64,
        color: NoteColor,
    },
    SaveLeetCodeUser {
        username: String,
    },
    SaveWorkspace {
        id: Option<String>,
        name: String,
    },
    SavePomodoroConfig {
        work_mins: u32,
        break_mins: u32,
    },
    QuickSearchSelect(SearchTarget),
    Cancel,
    Closed,
}

static EDITOR_HWND_RAW: AtomicIsize = AtomicIsize::new(0);

pub fn get_editor_hwnd() -> Option<HWND> {
    let v = EDITOR_HWND_RAW.load(Ordering::Relaxed);
    if v == 0 {
        None
    } else {
        Some(HWND(v as *mut _))
    }
}
fn set_editor_hwnd(h: Option<HWND>) {
    EDITOR_HWND_RAW.store(h.map(|x| x.0 as isize).unwrap_or(0), Ordering::Relaxed);
}

const ID_TITLE: i32 = 101;
const ID_BODY: i32 = 102;
const ID_DUE: i32 = 103;
const ID_TAG: i32 = 104;
const ID_DATE_PICK: i32 = 105;
const ID_TIME_PICK: i32 = 106;

fn local_ts_to_systemtime(ts: i64) -> SYSTEMTIME {
    let dt = Local
        .timestamp_opt(ts, 0)
        .single()
        .unwrap_or_else(Local::now);
    SYSTEMTIME {
        wYear: dt.year() as u16,
        wMonth: dt.month() as u16,
        wDayOfWeek: dt.weekday().num_days_from_sunday() as u16,
        wDay: dt.day() as u16,
        wHour: dt.hour() as u16,
        wMinute: dt.minute() as u16,
        wSecond: dt.second() as u16,
        wMilliseconds: 0,
    }
}

fn systemtime_pair_to_local(date_st: &SYSTEMTIME, time_st: &SYSTEMTIME) -> chrono::DateTime<Local> {
    Local
        .with_ymd_and_hms(
            date_st.wYear as i32,
            date_st.wMonth as u32,
            date_st.wDay as u32,
            time_st.wHour as u32,
            time_st.wMinute as u32,
            time_st.wSecond as u32,
        )
        .single()
        .unwrap_or_else(Local::now)
}

struct EditorData {
    kind: EditorKind,
    board_hwnd: HWND,
    selected_color: NoteColor,
    selected_status: TaskStatus,
    selected_occasion: String,
    search_query: String,
    search_selected_idx: usize,
    hover_search_row: Option<usize>,
    dpi: u32,
    client_w: f32,
    client_h: f32,
    submitted: bool,
    dropdown_open: bool,
    hwnd_title: HWND,
    hwnd_body: HWND,
    hwnd_due: HWND,
    hwnd_tag: HWND,
    hwnd_date: HWND,
    hwnd_time: HWND,
    ui_font: HFONT,
    title_font: HFONT,
    edit_bg_brush: HBRUSH,
    hover_swatch: Option<usize>,
    hover_status: Option<usize>,
    hover_preset: Option<usize>,
    hover_save: bool,
    hover_cancel: bool,
    factory: Option<ID2D1Factory>,
    dwrite: Option<IDWriteFactory>,
    rt: Option<ID2D1DCRenderTarget>,
    fmt_header: Option<IDWriteTextFormat>,
    fmt_label: Option<IDWriteTextFormat>,
    fmt_btn: Option<IDWriteTextFormat>,
    result_sender: Option<std::sync::mpsc::Sender<EditorResult>>,
}

impl EditorData {
    fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }
    fn is_note(&self) -> bool {
        matches!(self.kind, EditorKind::Note { .. })
    }
    fn is_task(&self) -> bool {
        matches!(self.kind, EditorKind::Task { .. })
    }
    fn is_task_inline(&self) -> bool {
        matches!(self.kind, EditorKind::TaskInline { .. })
    }
    fn is_inline(&self) -> bool {
        self.is_note() || self.is_task_inline() || self.is_task()
    }
    fn is_true_inplace(&self) -> bool {
        self.is_note() || self.is_task_inline()
    }
    fn is_countdown(&self) -> bool {
        matches!(self.kind, EditorKind::Countdown { .. })
    }
    fn is_leetcode_user(&self) -> bool {
        matches!(self.kind, EditorKind::LeetCodeUser { .. })
    }
    fn is_note_meta(&self) -> bool {
        matches!(self.kind, EditorKind::NoteMeta { .. })
    }
    fn is_quick_search(&self) -> bool {
        matches!(self.kind, EditorKind::QuickSearch { .. })
    }
    fn is_compact_modal(&self) -> bool {
        matches!(
            self.kind,
            EditorKind::LeetCodeUser { .. } | EditorKind::Workspace { .. }
        )
    }
    fn has_datetime_pickers(&self) -> bool {
        self.is_task() || self.is_countdown()
    }
    fn has_swatches(&self) -> bool {
        matches!(
            self.kind,
            EditorKind::MinFolder { .. } | EditorKind::Countdown { .. }
        )
    }
    fn has_second_text_field(&self) -> bool {
        matches!(
            self.kind,
            EditorKind::Photo { .. }
                | EditorKind::Folder { .. }
                | EditorKind::NewLink { .. }
                | EditorKind::PomodoroConfig { .. }
                | EditorKind::NoteMeta { .. }
        )
    }
    fn filtered_search_entries(&self) -> Vec<&SearchEntry> {
        let EditorKind::QuickSearch { entries } = &self.kind else {
            return Vec::new();
        };
        let q = self.search_query.trim().to_ascii_lowercase();
        let mut out: Vec<&SearchEntry> = if q.is_empty() {
            entries.iter().collect()
        } else {
            entries
                .iter()
                .filter(|e| {
                    e.title.to_ascii_lowercase().contains(&q)
                        || e.detail.to_ascii_lowercase().contains(&q)
                        || e.kind_label.to_ascii_lowercase().contains(&q)
                })
                .collect()
        };
        out.truncate(8);
        out
    }
    fn search_row_rect(&self, idx: usize) -> D2D_RECT_F {
        let s = self.scale();
        let top = 114.0 * s + idx as f32 * 36.0 * s;
        D2D_RECT_F {
            left: 22.0 * s,
            top,
            right: (self.client_w - 22.0 * s).max(160.0 * s),
            bottom: top + 32.0 * s,
        }
    }
    fn note_bounds_screen(&self) -> (i32, i32, i32, i32) {
        if let EditorKind::Note {
            title_rect,
            body_rect,
            ..
        } = &self.kind
        {
            let left = title_rect.left.min(body_rect.left);
            let top = title_rect.top.min(body_rect.top);
            let right = title_rect.right.max(body_rect.right).max(left + 80);
            let bottom = body_rect.bottom.max(title_rect.bottom).max(top + 28);
            (left, top, right - left, bottom - top)
        } else {
            (0, 0, 260, 150)
        }
    }
    fn inline_note_title_rect(&self) -> D2D_RECT_F {
        if let EditorKind::Note { title_rect, .. } = &self.kind {
            let (wx, wy, _, _) = self.note_bounds_screen();
            return D2D_RECT_F {
                left: (title_rect.left - wx) as f32,
                top: (title_rect.top - wy) as f32,
                right: (title_rect.right - wx).max(40) as f32,
                bottom: (title_rect.bottom - wy).max(20) as f32,
            };
        }
        let s = self.scale();
        D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: (self.client_w).max(60.0 * s),
            bottom: 24.0 * s,
        }
    }
    fn inline_note_body_rect(&self) -> D2D_RECT_F {
        if let EditorKind::Note { body_rect, .. } = &self.kind {
            let (wx, wy, _, _) = self.note_bounds_screen();
            return D2D_RECT_F {
                left: (body_rect.left - wx) as f32,
                top: (body_rect.top - wy) as f32,
                right: (body_rect.right - wx).max(40) as f32,
                bottom: (body_rect.bottom - wy).max((body_rect.top - wy) + 20) as f32,
            };
        }
        let s = self.scale();
        D2D_RECT_F {
            left: 0.0,
            top: 26.0 * s,
            right: (self.client_w).max(60.0 * s),
            bottom: (self.client_h).max(60.0 * s),
        }
    }
    fn inline_task_text_rect(&self) -> D2D_RECT_F {
        if self.is_task_inline() {
            return D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: self.client_w.max(40.0),
                bottom: self.client_h.max(20.0),
            };
        }
        let s = self.scale();
        D2D_RECT_F {
            left: 10.0 * s,
            top: 8.0 * s,
            right: (self.client_w - 10.0 * s).max(120.0 * s),
            bottom: 54.0 * s,
        }
    }
    fn dimensions(&self) -> (i32, i32) {
        let s = self.scale();
        match &self.kind {
            EditorKind::Note { .. } => {
                let (_, _, w, h) = self.note_bounds_screen();
                (w, h)
            }
            EditorKind::TaskInline { anchor, .. } => {
                let w = (anchor.right - anchor.left).max(40);
                let h = (anchor.bottom - anchor.top).max(20);
                (w, h)
            }
            EditorKind::Task { anchor, .. } => {
                let w = ((anchor.right - anchor.left) as f32).max(320.0 * s).round() as i32;
                let h = ((anchor.bottom - anchor.top) as f32).max(134.0 * s).round() as i32;
                (w, h)
            }
            EditorKind::Countdown { .. } => {
                ((420.0 * s).round() as i32, (368.0 * s).round() as i32)
            }
            EditorKind::LeetCodeUser { .. } | EditorKind::Workspace { .. } => {
                ((390.0 * s).round() as i32, (206.0 * s).round() as i32)
            }
            EditorKind::NoteMeta { .. } => {
                ((440.0 * s).round() as i32, (340.0 * s).round() as i32)
            }
            EditorKind::QuickSearch { .. } => {
                ((500.0 * s).round() as i32, (424.0 * s).round() as i32)
            }
            _ => ((420.0 * s).round() as i32, (260.0 * s).round() as i32),
        }
    }
    fn title_box_rect(&self) -> D2D_RECT_F {
        if self.is_note() {
            return self.inline_note_title_rect();
        }
        if self.is_task_inline() || self.is_task() {
            return self.inline_task_text_rect();
        }
        let s = self.scale();
        let top = if self.is_countdown() {
            114.0 * s
        } else {
            72.0 * s
        };
        D2D_RECT_F {
            left: 22.0 * s,
            top,
            right: if self.is_compact_modal() {
                368.0 * s
            } else if self.is_quick_search() {
                478.0 * s
            } else if self.is_note_meta() {
                418.0 * s
            } else {
                398.0 * s
            },
            bottom: top + 34.0 * s,
        }
    }
    fn body_or_due_box_rect(&self) -> D2D_RECT_F {
        if self.is_note() {
            return self.inline_note_body_rect();
        }
        let s = self.scale();
        if self.is_note_meta() {
            return D2D_RECT_F {
                left: 22.0 * s,
                top: 138.0 * s,
                right: 418.0 * s,
                bottom: 272.0 * s,
            };
        }
        D2D_RECT_F {
            left: 22.0 * s,
            top: 138.0 * s,
            right: 398.0 * s,
            bottom: 172.0 * s,
        }
    }
    fn preset_chip_rect(&self, idx: usize) -> D2D_RECT_F {
        let s = self.scale();
        let chip_w = 88.0 * s;
        let gap = 8.0 * s;
        let left = 22.0 * s + idx as f32 * (chip_w + gap);
        D2D_RECT_F {
            left,
            top: 54.0 * s,
            right: left + chip_w,
            bottom: 82.0 * s,
        }
    }
    fn date_picker_rect(&self) -> D2D_RECT_F {
        let s = self.scale();
        if self.is_task() {
            let right_lim = (self.client_w - 72.0 * s).max(200.0 * s);
            let date_w = ((right_lim - 12.0 * s) * 0.56).max(110.0 * s);
            return D2D_RECT_F {
                left: 10.0 * s,
                top: 94.0 * s,
                right: 10.0 * s + date_w,
                bottom: 124.0 * s,
            };
        }
        let top = if self.is_countdown() {
            180.0 * s
        } else {
            138.0 * s
        };
        D2D_RECT_F {
            left: 22.0 * s,
            top,
            right: 230.0 * s,
            bottom: top + 34.0 * s,
        }
    }
    fn time_picker_rect(&self) -> D2D_RECT_F {
        let s = self.scale();
        if self.is_task() {
            let dr = self.date_picker_rect();
            let right_lim = (self.client_w - 70.0 * s).max(dr.right + 70.0 * s);
            return D2D_RECT_F {
                left: dr.right + 6.0 * s,
                top: 94.0 * s,
                right: right_lim,
                bottom: 124.0 * s,
            };
        }
        let top = if self.is_countdown() {
            180.0 * s
        } else {
            138.0 * s
        };
        D2D_RECT_F {
            left: 242.0 * s,
            top,
            right: 398.0 * s,
            bottom: top + 34.0 * s,
        }
    }
    fn status_pill_rect(&self, idx: usize) -> D2D_RECT_F {
        let s = self.scale();
        let avail = (self.client_w - 20.0 * s).max(240.0 * s);
        let gap = 6.0 * s;
        let w = (avail - gap * 2.0) / 3.0;
        let left = 10.0 * s + idx as f32 * (w + gap);
        D2D_RECT_F {
            left,
            top: 60.0 * s,
            right: left + w,
            bottom: 86.0 * s,
        }
    }
    fn swatch_center(&self, idx: usize) -> (f32, f32, f32) {
        let s = self.scale();
        if self.is_note() {
            let r = 8.0 * s;
            let cy = (self.client_h - 20.0 * s).max(112.0 * s);
            return (18.0 * s + idx as f32 * 22.0 * s, cy, r);
        }
        let r = 12.0 * s;
        let cy = if self.is_countdown() { 262.0 } else { 156.0 } * s;
        (36.0 * s + idx as f32 * 40.0 * s, cy, r)
    }
    fn cancel_rect(&self) -> D2D_RECT_F {
        let s = self.scale();
        if self.is_inline() || self.is_quick_search() {
            return D2D_RECT_F::default();
        }
        if self.is_compact_modal() {
            return D2D_RECT_F {
                left: 192.0 * s,
                top: 136.0 * s,
                right: 274.0 * s,
                bottom: 170.0 * s,
            };
        }
        let top = if self.is_countdown() {
            310.0
        } else if self.is_note_meta() {
            288.0
        } else {
            202.0
        } * s;
        let right = if self.is_note_meta() { 324.0 } else { 304.0 } * s;
        D2D_RECT_F {
            left: right - 82.0 * s,
            top,
            right,
            bottom: top + 34.0 * s,
        }
    }
    fn save_rect(&self) -> D2D_RECT_F {
        let s = self.scale();
        if self.is_true_inplace() || self.is_quick_search() {
            return D2D_RECT_F::default();
        }
        if self.is_task() {
            return D2D_RECT_F {
                left: (self.client_w - 62.0 * s).max(200.0 * s),
                top: 94.0 * s,
                right: (self.client_w - 10.0 * s).max(250.0 * s),
                bottom: 124.0 * s,
            };
        }
        if self.is_compact_modal() {
            return D2D_RECT_F {
                left: 284.0 * s,
                top: 136.0 * s,
                right: 368.0 * s,
                bottom: 170.0 * s,
            };
        }
        let top = if self.is_countdown() {
            310.0
        } else if self.is_note_meta() {
            288.0
        } else {
            202.0
        } * s;
        let right = if self.is_note_meta() { 418.0 } else { 398.0 } * s;
        D2D_RECT_F {
            left: right - 84.0 * s,
            top,
            right,
            bottom: top + 34.0 * s,
        }
    }
    fn init_d2d(&mut self) {
        unsafe {
            if self.factory.is_none() {
                self.factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok();
            }
            if self.dwrite.is_none() {
                self.dwrite = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok();
            }
            if let (Some(dw), None) = (&self.dwrite, &self.fmt_header) {
                let fam = wide("Segoe UI");
                let loc = wide("en-us");
                if let Ok(hdr) = dw.CreateTextFormat(
                    PCWSTR(fam.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    16.0 * self.scale(),
                    PCWSTR(loc.as_ptr()),
                ) {
                    let _ = hdr.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    let _ = hdr.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    self.fmt_header = Some(hdr);
                }
                if let Ok(lbl) = dw.CreateTextFormat(
                    PCWSTR(fam.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    12.0 * self.scale(),
                    PCWSTR(loc.as_ptr()),
                ) {
                    let _ = lbl.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    let _ = lbl.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    self.fmt_label = Some(lbl);
                }
                if let Ok(btn) = dw.CreateTextFormat(
                    PCWSTR(fam.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    13.0 * self.scale(),
                    PCWSTR(loc.as_ptr()),
                ) {
                    let _ = btn.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let _ = btn.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    self.fmt_btn = Some(btn);
                }
            }
            if let (Some(f), None) = (&self.factory, &self.rt) {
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
                self.rt = f.CreateDCRenderTarget(&props).ok();
            }
        }
    }
    unsafe fn draw(&mut self, hdc: HDC, client_rect: RECT) {
        self.init_d2d();
        let Some(rt) = self.rt.clone() else {
            return;
        };
        if rt.BindDC(hdc, &client_rect).is_err() {
            return;
        }
        let s = self.scale();
        let w = (client_rect.right - client_rect.left) as f32;
        let h = (client_rect.bottom - client_rect.top) as f32;
        self.client_w = w;
        self.client_h = h;
        rt.BeginDraw();

        if self.is_note() {
            let (bg_hex, _) = self.selected_color.colors();
            rt.Clear(Some(&color_f(bg_hex, 1.0)));
        } else if self.is_task_inline() {
            rt.Clear(Some(&color_f(0xFFFFFF, 1.0)));
        } else if self.is_task() {
            rt.Clear(Some(&color_f(0xFFFFFF, 1.0)));
            if let Ok(border) = (&*rt).CreateSolidColorBrush(&color_f(0x054F33, 1.0), None) {
                let outer = D2D_RECT_F {
                    left: 1.0,
                    top: 1.0,
                    right: w - 1.0,
                    bottom: h - 1.0,
                };
                rt.DrawRectangle(&outer, &border, 2.0 * s, None);
            }
            if let Ok(box_border) = (&*rt).CreateSolidColorBrush(&color_f(0xD2DBD4, 1.0), None) {
                let rr = D2D1_ROUNDED_RECT {
                    rect: self.inline_task_text_rect(),
                    radiusX: 6.0 * s,
                    radiusY: 6.0 * s,
                };
                rt.DrawRoundedRectangle(&rr, &box_border, 1.0 * s, None);
            }
        } else {
            rt.Clear(Some(&color_f(0xF8FAF5, 1.0)));

            // Outer soft frame border
            if let Ok(card_bg) = (&*rt).CreateSolidColorBrush(&color_f(0xFFFFFF, 1.0), None) {
                let card = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: 10.0 * s,
                        top: 10.0 * s,
                        right: w - 10.0 * s,
                        bottom: h - 10.0 * s,
                    },
                    radiusX: 12.0 * s,
                    radiusY: 12.0 * s,
                };
                rt.FillRoundedRectangle(&card, &card_bg);
                if let Ok(border) = (&*rt).CreateSolidColorBrush(&color_f(0xD2DBD4, 1.0), None) {
                    rt.DrawRoundedRectangle(&card, &border, 1.0, None);
                }
            }
        }

        if let (Some(dw), Some(fmt_hdr), Some(fmt_lbl), Some(fmt_btn)) = (
            &self.dwrite,
            &self.fmt_header,
            &self.fmt_label,
            &self.fmt_btn,
        ) {
            if !self.is_inline() {
                if let Ok(txt_b) = (&*rt).CreateSolidColorBrush(&color_f(0x191C1A, 1.0), None) {
                    if let Ok(muted_b) = (&*rt).CreateSolidColorBrush(&color_f(0x404943, 1.0), None)
                    {
                        let (hdr_txt, l1, l2) = match &self.kind {
                            EditorKind::NoteMeta { .. } => (
                                "Edit Tag & Shortcuts",
                                "Tag (optional, e.g. Work)",
                                "Shortcuts (one per line: Label | Keys)",
                            ),
                            EditorKind::Photo { .. } => ("Edit Photo", "Title", "Source / Time"),
                            EditorKind::Folder { .. } => {
                                ("Edit Folder / Link", "Name", "Subtitle (optional)")
                            }
                            EditorKind::NewLink { .. } => {
                                ("Pin Web Link or App", "Title", "URL (https://...) or File/App Path")
                            }
                            EditorKind::MinFolder { id, .. } => (
                                if id.is_some() {
                                    "Rename Folder"
                                } else {
                                    "New Folder"
                                },
                                "Folder Name",
                                "Color",
                            ),
                            EditorKind::Countdown { id, .. } => (
                                if id.is_some() {
                                    "Edit Countdown"
                                } else {
                                    "Add Countdown Widget"
                                },
                                "Occasion Preset",
                                "Event Title",
                            ),
                            EditorKind::LeetCodeUser { .. } => (
                                "LeetCode Username",
                                "Username slug (leetcode.com/u/<username>)",
                                "",
                            ),
                            EditorKind::Workspace { id, .. } => (
                                if id.is_some() {
                                    "Rename Workspace"
                                } else {
                                    "New Workspace"
                                },
                                "Workspace Name",
                                "",
                            ),
                            EditorKind::PomodoroConfig { .. } => (
                                "Focus Timer Settings",
                                "Focus duration (minutes)",
                                "Break duration (minutes)",
                            ),
                            EditorKind::QuickSearch { .. } => (
                                "Quick Search & Jump",
                                "Type to filter tasks, notes, photos, folders, countdowns...",
                                "",
                            ),
                            _ => ("", "", ""),
                        };
                        let hs = wide_slice(hdr_txt);
                        if let Ok(hl) = dw.CreateTextLayout(&hs, fmt_hdr, 280.0 * s, 26.0 * s) {
                            rt.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: 22.0 * s,
                                    y: 18.0 * s,
                                },
                                &hl,
                                &txt_b,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }

                        if self.is_countdown() {
                            let lp = wide_slice(l1);
                            if let Ok(tl) = dw.CreateTextLayout(&lp, fmt_lbl, 260.0 * s, 18.0 * s) {
                                rt.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: 22.0 * s,
                                        y: 36.0 * s,
                                    },
                                    &tl,
                                    &muted_b,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                            let lt = wide_slice(l2);
                            if let Ok(tl) = dw.CreateTextLayout(&lt, fmt_lbl, 260.0 * s, 18.0 * s) {
                                rt.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: 22.0 * s,
                                        y: 94.0 * s,
                                    },
                                    &tl,
                                    &muted_b,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                            let ld = wide_slice("Target Date (Calendar) & Time");
                            if let Ok(tl) = dw.CreateTextLayout(&ld, fmt_lbl, 280.0 * s, 18.0 * s) {
                                rt.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: 22.0 * s,
                                        y: 158.0 * s,
                                    },
                                    &tl,
                                    &muted_b,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                            let lc = wide_slice("Widget Color");
                            if let Ok(tl) = dw.CreateTextLayout(&lc, fmt_lbl, 160.0 * s, 18.0 * s) {
                                rt.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: 22.0 * s,
                                        y: 228.0 * s,
                                    },
                                    &tl,
                                    &muted_b,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                        } else {
                            let l1s = wide_slice(l1);
                            if let Ok(tl) = dw.CreateTextLayout(&l1s, fmt_lbl, 260.0 * s, 18.0 * s)
                            {
                                rt.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: 22.0 * s,
                                        y: 50.0 * s,
                                    },
                                    &tl,
                                    &muted_b,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }

                            let l2s = wide_slice(l2);
                            if let Ok(tl) = dw.CreateTextLayout(&l2s, fmt_lbl, 260.0 * s, 18.0 * s)
                            {
                                rt.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: 22.0 * s,
                                        y: 116.0 * s,
                                    },
                                    &tl,
                                    &muted_b,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                        }
                    }
                }

                // Input field frames for modal editors
                if let Ok(in_bg) = (&*rt).CreateSolidColorBrush(&color_f(0xFFFFFF, 1.0), None) {
                    if let Ok(in_border) =
                        (&*rt).CreateSolidColorBrush(&color_f(0xBFC9C1, 1.0), None)
                    {
                        let mut boxes = vec![self.title_box_rect()];
                        if self.has_second_text_field() {
                            boxes.push(self.body_or_due_box_rect());
                        }
                        for r in boxes {
                            let rr = D2D1_ROUNDED_RECT {
                                rect: r,
                                radiusX: 8.0 * s,
                                radiusY: 8.0 * s,
                            };
                            rt.FillRoundedRectangle(&rr, &in_bg);
                            rt.DrawRoundedRectangle(&rr, &in_border, 1.2 * s, None);
                        }
                    }
                }
            }

            // Occasion preset chips in Countdown editor
            if self.is_countdown() {
                for (idx, preset) in COUNTDOWN_PRESETS.iter().enumerate() {
                    let r = self.preset_chip_rect(idx);
                    let selected = self.selected_occasion.eq_ignore_ascii_case(preset);
                    let hovered = self.hover_preset == Some(idx);
                    let (fill_hex, border_hex, text_hex) = if selected {
                        (0x054F33, 0x054F33, 0xFFFFFF)
                    } else if hovered {
                        (0xEEF3EE, 0x8AA094, 0x191C1A)
                    } else {
                        (0xFFFFFF, 0xBFC9C1, 0x404943)
                    };
                    if let Ok(fb) = (&*rt).CreateSolidColorBrush(&color_f(fill_hex, 1.0), None) {
                        let rr = D2D1_ROUNDED_RECT {
                            rect: r,
                            radiusX: 7.0 * s,
                            radiusY: 7.0 * s,
                        };
                        rt.FillRoundedRectangle(&rr, &fb);
                        if let Ok(bb) =
                            (&*rt).CreateSolidColorBrush(&color_f(border_hex, 1.0), None)
                        {
                            rt.DrawRoundedRectangle(&rr, &bb, 1.0 * s, None);
                        }
                    }
                    if let Ok(tb) = (&*rt).CreateSolidColorBrush(&color_f(text_hex, 1.0), None) {
                        let label = if *preset == "Semester Exam" {
                            "Exam"
                        } else {
                            *preset
                        };
                        let ls = wide_slice(label);
                        if let Ok(tl) =
                            dw.CreateTextLayout(&ls, fmt_btn, r.right - r.left, r.bottom - r.top)
                        {
                            rt.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: r.left,
                                    y: r.top,
                                },
                                &tl,
                                &tb,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }
                    }
                }
            }

            // Task Status segmented selector pills
            if self.is_task() {
                let statuses = [
                    TaskStatus::NotStarted,
                    TaskStatus::Started,
                    TaskStatus::Completed,
                ];
                for (idx, st_val) in statuses.iter().enumerate() {
                    let r = self.status_pill_rect(idx);
                    let selected = self.selected_status == *st_val;
                    let hovered = self.hover_status == Some(idx);
                    let (fill_hex, border_hex, text_hex) = if selected {
                        match st_val {
                            TaskStatus::NotStarted => (0x334155, 0x334155, 0xFFFFFF),
                            TaskStatus::Started => (0x0369A1, 0x0369A1, 0xFFFFFF),
                            TaskStatus::Completed => (0x054F33, 0x054F33, 0xFFFFFF),
                        }
                    } else if hovered {
                        (0xEEF3EE, 0x8AA094, 0x191C1A)
                    } else {
                        (0xFFFFFF, 0xBFC9C1, 0x404943)
                    };
                    if let Ok(fb) = (&*rt).CreateSolidColorBrush(&color_f(fill_hex, 1.0), None) {
                        let rr = D2D1_ROUNDED_RECT {
                            rect: r,
                            radiusX: 7.0 * s,
                            radiusY: 7.0 * s,
                        };
                        rt.FillRoundedRectangle(&rr, &fb);
                        if let Ok(bb) =
                            (&*rt).CreateSolidColorBrush(&color_f(border_hex, 1.0), None)
                        {
                            rt.DrawRoundedRectangle(&rr, &bb, 1.0 * s, None);
                        }
                    }
                    if let Ok(tb) = (&*rt).CreateSolidColorBrush(&color_f(text_hex, 1.0), None) {
                        let ls = wide_slice(st_val.short_label());
                        if let Ok(tl) =
                            dw.CreateTextLayout(&ls, fmt_btn, r.right - r.left, r.bottom - r.top)
                        {
                            rt.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: r.left,
                                    y: r.top,
                                },
                                &tl,
                                &tb,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }
                    }
                }
            }

            // Round color swatches for notes / folders
            if self.has_swatches() {
                for (idx, c) in NoteColor::all().iter().enumerate() {
                    let (bg_hex, _) = c.colors();
                    let (cx, cy, r) = self.swatch_center(idx);
                    let selected = self.selected_color == *c;
                    let hovered = self.hover_swatch == Some(idx);
                    if selected || hovered {
                        let ring_hex = if selected { 0x054F33 } else { 0x8AA094 };
                        if let Ok(ring) =
                            (&*rt).CreateSolidColorBrush(&color_f(ring_hex, 1.0), None)
                        {
                            let e = D2D1_ELLIPSE {
                                point: D2D_POINT_2F { x: cx, y: cy },
                                radiusX: r + 3.5 * s,
                                radiusY: r + 3.5 * s,
                            };
                            rt.DrawEllipse(
                                &e,
                                &ring,
                                if selected { 2.0 * s } else { 1.2 * s },
                                None,
                            );
                        }
                    }
                    if let Ok(fill) = (&*rt).CreateSolidColorBrush(&color_f(bg_hex, 1.0), None) {
                        let e = D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: cx, y: cy },
                            radiusX: r,
                            radiusY: r,
                        };
                        rt.FillEllipse(&e, &fill);
                    }
                    if let Ok(edge) = (&*rt).CreateSolidColorBrush(&color_f(0xBFC9C1, 1.0), None) {
                        let e = D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: cx, y: cy },
                            radiusX: r,
                            radiusY: r,
                        };
                        rt.DrawEllipse(&e, &edge, 1.0, None);
                    }
                }
            }

            // Quick Search live filtered list
            if self.is_quick_search() {
                let entries = self.filtered_search_entries();
                if entries.is_empty() {
                    if let Ok(mb) = (&*rt).CreateSolidColorBrush(&color_f(0x64748B, 1.0), None) {
                        let empty = wide_slice("No matching items on this board.");
                        if let Ok(tl) = dw.CreateTextLayout(&empty, fmt_lbl, 340.0 * s, 24.0 * s) {
                            rt.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: 26.0 * s,
                                    y: 124.0 * s,
                                },
                                &tl,
                                &mb,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }
                    }
                } else {
                    for (idx, entry) in entries.iter().enumerate() {
                        let rr_rect = self.search_row_rect(idx);
                        let active = self.search_selected_idx == idx
                            || self.hover_search_row == Some(idx);
                        let bg_hex = if self.search_selected_idx == idx {
                            0xD1FAE5
                        } else if active {
                            0xEEF3EE
                        } else {
                            0xF8FAF5
                        };
                        if let Ok(bb) = (&*rt).CreateSolidColorBrush(&color_f(bg_hex, 1.0), None) {
                            let rr = D2D1_ROUNDED_RECT {
                                rect: rr_rect,
                                radiusX: 6.0 * s,
                                radiusY: 6.0 * s,
                            };
                            rt.FillRoundedRectangle(&rr, &bb);
                        }
                        if let Ok(kb) = (&*rt).CreateSolidColorBrush(&color_f(0x054F33, 1.0), None) {
                            let ks = wide_slice(&entry.kind_label);
                            if let Ok(kl) =
                                dw.CreateTextLayout(&ks, fmt_lbl, 86.0 * s, rr_rect.bottom - rr_rect.top)
                            {
                                rt.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: rr_rect.left + 10.0 * s,
                                        y: rr_rect.top + 6.0 * s,
                                    },
                                    &kl,
                                    &kb,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                        }
                        if let Ok(tb) = (&*rt).CreateSolidColorBrush(&color_f(0x191C1A, 1.0), None) {
                            let label = if entry.detail.is_empty() {
                                entry.title.clone()
                            } else {
                                format!("{} — {}", entry.title, entry.detail)
                            };
                            let ts = wide_slice(&label);
                            let avail = (rr_rect.right - rr_rect.left - 104.0 * s).max(40.0);
                            if let Ok(tl) =
                                dw.CreateTextLayout(&ts, fmt_btn, avail, rr_rect.bottom - rr_rect.top)
                            {
                                let _ = tl.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                                rt.DrawTextLayout(
                                    D2D_POINT_2F {
                                        x: rr_rect.left + 96.0 * s,
                                        y: rr_rect.top,
                                    },
                                    &tl,
                                    &tb,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                        }
                    }
                }
            }

            // Cancel button (modal editors only)
            if !self.is_inline() && !self.is_quick_search() {
                let cr = self.cancel_rect();
                let cancel_bg_hex = if self.hover_cancel {
                    0xEEF3EE
                } else {
                    0xFFFFFF
                };
                if let Ok(cb) = (&*rt).CreateSolidColorBrush(&color_f(cancel_bg_hex, 1.0), None) {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: cr,
                        radiusX: 8.0 * s,
                        radiusY: 8.0 * s,
                    };
                    rt.FillRoundedRectangle(&rr, &cb);
                    if let Ok(bd) = (&*rt).CreateSolidColorBrush(&color_f(0xBFC9C1, 1.0), None) {
                        rt.DrawRoundedRectangle(&rr, &bd, 1.0, None);
                    }
                }
                if let Ok(ct) = (&*rt).CreateSolidColorBrush(&color_f(0x191C1A, 1.0), None) {
                    let cs = wide_slice("Cancel");
                    if let Ok(cl) =
                        dw.CreateTextLayout(&cs, fmt_btn, cr.right - cr.left, cr.bottom - cr.top)
                    {
                        rt.DrawTextLayout(
                            D2D_POINT_2F {
                                x: cr.left,
                                y: cr.top,
                            },
                            &cl,
                            &ct,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }
            }

            // Save / Done button (only for modal editors and Task due-date editor)
            if !self.is_true_inplace() && !self.is_quick_search() {
                let sr = self.save_rect();
                let save_bg_hex = if self.hover_save { 0x076843 } else { 0x054F33 };
                if let Ok(sb) = (&*rt).CreateSolidColorBrush(&color_f(save_bg_hex, 1.0), None) {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: sr,
                        radiusX: if self.is_inline() { 6.0 * s } else { 8.0 * s },
                        radiusY: if self.is_inline() { 6.0 * s } else { 8.0 * s },
                    };
                    rt.FillRoundedRectangle(&rr, &sb);
                }
                if let Ok(st) = (&*rt).CreateSolidColorBrush(&color_f(0xFFFFFF, 1.0), None) {
                    let save_lbl = if self.is_inline() { "Done" } else { "Save" };
                    let ss = wide_slice(save_lbl);
                    if let Ok(sl) =
                        dw.CreateTextLayout(&ss, fmt_btn, sr.right - sr.left, sr.bottom - sr.top)
                    {
                        rt.DrawTextLayout(
                            D2D_POINT_2F {
                                x: sr.left,
                                y: sr.top,
                            },
                            &sl,
                            &st,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }
            }
        }
        if rt.EndDraw(None, None).is_err() {
            self.rt = None;
        }
    }
    fn hit_swatch(&self, x: f32, y: f32) -> Option<usize> {
        if !self.has_swatches() {
            return None;
        }
        for idx in 0..NoteColor::all().len() {
            let (cx, cy, r) = self.swatch_center(idx);
            let hr = r + 4.0 * self.scale();
            let dx = x - cx;
            let dy = y - cy;
            if dx * dx + dy * dy <= hr * hr {
                return Some(idx);
            }
        }
        None
    }
    fn hit_status(&self, x: f32, y: f32) -> Option<usize> {
        if !self.is_task() {
            return None;
        }
        for idx in 0..3 {
            if Self::rect_contains(self.status_pill_rect(idx), x, y) {
                return Some(idx);
            }
        }
        None
    }
    fn hit_preset(&self, x: f32, y: f32) -> Option<usize> {
        if !self.is_countdown() {
            return None;
        }
        for idx in 0..COUNTDOWN_PRESETS.len() {
            if Self::rect_contains(self.preset_chip_rect(idx), x, y) {
                return Some(idx);
            }
        }
        None
    }
    fn rect_contains(r: D2D_RECT_F, x: f32, y: f32) -> bool {
        x >= r.left && x < r.right && y >= r.top && y < r.bottom
    }
    unsafe fn read_datetime_pickers(&self) -> Option<i64> {
        let mut date_st = SYSTEMTIME::default();
        let date_res = SendMessageW(
            self.hwnd_date,
            DTM_GETSYSTEMTIME,
            WPARAM(0),
            LPARAM(&mut date_st as *mut SYSTEMTIME as isize),
        );
        if date_res.0 != GDT_VALID.0 as isize {
            return None;
        }
        let mut time_st = SYSTEMTIME::default();
        let time_res = SendMessageW(
            self.hwnd_time,
            DTM_GETSYSTEMTIME,
            WPARAM(0),
            LPARAM(&mut time_st as *mut SYSTEMTIME as isize),
        );
        if time_res.0 != GDT_VALID.0 as isize {
            time_st.wHour = 17;
            time_st.wMinute = 0;
            time_st.wSecond = 0;
        }
        let dt = systemtime_pair_to_local(&date_st, &time_st);
        Some(dt.timestamp())
    }
    unsafe fn notify_board(&self) {
        if !self.board_hwnd.0.is_null() && IsWindow(self.board_hwnd).as_bool() {
            let _ = PostMessageW(self.board_hwnd, WM_EDITOR_EVENT, WPARAM(0), LPARAM(0));
        }
    }
    unsafe fn submit_save(&mut self, hwnd: HWND) {
        if self.submitted {
            return;
        }
        self.submitted = true;
        let first_val = read_window_text(self.hwnd_title);
        let result = match &self.kind {
            EditorKind::Note { id, tag, .. } => {
                let body = read_window_text(self.hwnd_body);
                EditorResult::SaveNote {
                    id: id.clone(),
                    title: first_val,
                    body,
                    tag: tag.clone(),
                    color: self.selected_color,
                }
            }
            EditorKind::NoteMeta { id, .. } => {
                let tag = {
                    let t = first_val.trim();
                    if t.is_empty() { None } else { Some(t.to_string()) }
                };
                let shortcuts_text = read_window_text(self.hwnd_due);
                EditorResult::SaveNoteMeta {
                    id: id.clone(),
                    tag,
                    shortcuts_text,
                }
            }
            EditorKind::TaskInline { id, .. } => EditorResult::SaveTaskInline {
                id: id.clone(),
                text: first_val,
            },
            EditorKind::Task { id, .. } => {
                let due_ts = self.read_datetime_pickers();
                let due = due_ts.map(|ts| {
                    Local
                        .timestamp_opt(ts, 0)
                        .single()
                        .unwrap_or_else(Local::now)
                        .format("%b %e, %l:%M %p")
                        .to_string()
                        .replace("  ", " ")
                        .trim()
                        .to_string()
                });
                EditorResult::SaveTask {
                    id: id.clone(),
                    text: first_val,
                    due,
                    due_ts,
                    status: self.selected_status,
                }
            }
            EditorKind::Photo { id, .. } => {
                let subtitle = read_window_text(self.hwnd_due);
                EditorResult::SavePhoto {
                    id: id.clone(),
                    caption: first_val,
                    subtitle,
                }
            }
            EditorKind::Folder { id, .. } => {
                let sub_raw = read_window_text(self.hwnd_due);
                let subtitle = if sub_raw.trim().is_empty() {
                    None
                } else {
                    Some(sub_raw.trim().to_string())
                };
                EditorResult::SaveFolder {
                    id: id.clone(),
                    title: first_val,
                    subtitle,
                }
            }
            EditorKind::NewLink { .. } => {
                let target = read_window_text(self.hwnd_due);
                EditorResult::SaveNewLink {
                    title: first_val,
                    target: target.trim().to_string(),
                }
            }
            EditorKind::MinFolder { id, .. } => EditorResult::SaveMinFolder {
                id: id.clone(),
                name: first_val,
                color: self.selected_color,
            },
            EditorKind::Countdown { id, .. } => {
                let target_ts = self
                    .read_datetime_pickers()
                    .unwrap_or_else(|| Local::now().timestamp() + 86400);
                let occ = if self.selected_occasion.trim().is_empty()
                    || self.selected_occasion == "Custom"
                {
                    None
                } else {
                    Some(self.selected_occasion.clone())
                };
                EditorResult::SaveCountdown {
                    id: id.clone(),
                    title: first_val,
                    occasion: occ,
                    target_ts,
                    color: self.selected_color,
                }
            }
            EditorKind::LeetCodeUser { .. } => EditorResult::SaveLeetCodeUser {
                username: first_val.trim().to_string(),
            },
            EditorKind::Workspace { id, .. } => EditorResult::SaveWorkspace {
                id: id.clone(),
                name: first_val.trim().to_string(),
            },
            EditorKind::PomodoroConfig { .. } => {
                let break_str = read_window_text(self.hwnd_due);
                let work_mins = first_val.trim().parse::<u32>().unwrap_or(25).clamp(1, 180);
                let break_mins = break_str.trim().parse::<u32>().unwrap_or(5).clamp(1, 60);
                EditorResult::SavePomodoroConfig {
                    work_mins,
                    break_mins,
                }
            }
            EditorKind::QuickSearch { .. } => {
                let entries = self.filtered_search_entries();
                if let Some(entry) = entries.get(self.search_selected_idx) {
                    EditorResult::QuickSearchSelect(entry.target.clone())
                } else {
                    EditorResult::Cancel
                }
            }
        };
        if let Some(tx) = self.result_sender.take() {
            let _ = tx.send(result);
        }
        self.notify_board();
        let _ = DestroyWindow(hwnd);
    }
    unsafe fn submit_cancel(&mut self, hwnd: HWND) {
        if self.submitted {
            return;
        }
        self.submitted = true;
        if let Some(tx) = self.result_sender.take() {
            let _ = tx.send(EditorResult::Cancel);
        }
        self.notify_board();
        let _ = DestroyWindow(hwnd);
    }
}

unsafe extern "system" fn editor_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let cs = &*(lparam.0 as *const CREATESTRUCTW);
            let data_ptr = cs.lpCreateParams as *mut EditorData;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, data_ptr as isize);
            let data = &mut *data_ptr;
            let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            let s = data.scale();

            let mut cr = RECT::default();
            let _ = GetClientRect(hwnd, &mut cr);
            if cr.right > cr.left {
                data.client_w = (cr.right - cr.left) as f32;
            }
            if cr.bottom > cr.top {
                data.client_h = (cr.bottom - cr.top) as f32;
            }

            let font_h = -(14.0 * s).round() as i32;
            let title_font_h = -(15.0 * s).round() as i32;
            let fam = wide("Segoe UI");
            data.ui_font = CreateFontW(
                font_h,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                0,
                0,
                0,
                5,
                0,
                PCWSTR(fam.as_ptr()),
            );
            data.title_font = CreateFontW(
                title_font_h,
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                0,
                0,
                0,
                5,
                0,
                PCWSTR(fam.as_ptr()),
            );
            let init_bg_ref = if data.is_note() {
                rgb_to_colorref(data.selected_color.colors().0)
            } else {
                COLORREF(0x00FFFFFF)
            };
            data.edit_bg_brush = CreateSolidBrush(init_bg_ref);

            let tr = data.title_box_rect();
            let pad = if data.is_true_inplace() {
                0
            } else {
                (6.0 * s).round() as i32
            };
            let v_pad = if data.is_true_inplace() {
                0
            } else {
                (4.0 * s).round() as i32
            };
            let title_style = if data.is_task() || data.is_task_inline() {
                (WS_VISIBLE.0 | WS_CHILD.0 | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32) as u32
            } else {
                (WS_VISIBLE.0 | WS_CHILD.0 | ES_AUTOHSCROLL as u32) as u32
            };
            data.hwnd_title = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(wide("EDIT").as_ptr()),
                PCWSTR(wide("").as_ptr()),
                WINDOW_STYLE(title_style),
                tr.left.round() as i32 + pad,
                tr.top.round() as i32 + v_pad,
                ((tr.right - tr.left).round() as i32 - pad * 2).max(20),
                ((tr.bottom - tr.top).round() as i32 - v_pad * 2).max(18),
                hwnd,
                HMENU(ID_TITLE as *mut _),
                hinst,
                None,
            )
            .unwrap_or(HWND(std::ptr::null_mut()));
            let title_hfont =
                if (data.is_note() || data.is_task_inline()) && !data.title_font.0.is_null() {
                    data.title_font
                } else {
                    data.ui_font
                };
            if !title_hfont.0.is_null() {
                SendMessageW(
                    data.hwnd_title,
                    WM_SETFONT,
                    WPARAM(title_hfont.0 as usize),
                    LPARAM(1),
                );
            }
            let init_text = match &data.kind {
                EditorKind::Note { title, .. } => title.clone(),
                EditorKind::NoteMeta { tag, .. } => tag.clone().unwrap_or_default(),
                EditorKind::TaskInline { text, .. } => text.clone(),
                EditorKind::Task { text, .. } => text.clone(),
                EditorKind::Photo { caption, .. } => caption.clone(),
                EditorKind::Folder { title, .. } => title.clone(),
                EditorKind::NewLink { title, .. } => title.clone(),
                EditorKind::MinFolder { name, .. } => name.clone(),
                EditorKind::Countdown { title, .. } => title.clone(),
                EditorKind::LeetCodeUser { username } => username.clone(),
                EditorKind::Workspace { name, .. } => name.clone(),
                EditorKind::PomodoroConfig { work_mins, .. } => work_mins.to_string(),
                EditorKind::QuickSearch { .. } => String::new(),
            };
            let w = wide(&init_text);
            let _ = SetWindowTextW(data.hwnd_title, PCWSTR(w.as_ptr()));

            let br = data.body_or_due_box_rect();
            let mut focus_date_first = false;
            let mut focus_body_first = false;
            match &data.kind {
                EditorKind::Note {
                    body, focus_body, ..
                } => {
                    focus_body_first = *focus_body;
                    let nr = data.inline_note_body_rect();
                    let body_h = (nr.bottom - nr.top).round() as i32;
                    if body_h >= 12 {
                        data.hwnd_body = CreateWindowExW(
                            WINDOW_EX_STYLE(0),
                            PCWSTR(wide("EDIT").as_ptr()),
                            PCWSTR(wide("").as_ptr()),
                            WINDOW_STYLE(
                                (WS_VISIBLE.0
                                    | WS_CHILD.0
                                    | ES_MULTILINE as u32
                                    | ES_AUTOVSCROLL as u32
                                    | ES_WANTRETURN as u32) as u32,
                            ),
                            nr.left.round() as i32,
                            nr.top.round() as i32,
                            ((nr.right - nr.left).round() as i32).max(20),
                            body_h,
                            hwnd,
                            HMENU(ID_BODY as *mut _),
                            hinst,
                            None,
                        )
                        .unwrap_or(HWND(std::ptr::null_mut()));
                        if !data.ui_font.0.is_null() {
                            SendMessageW(
                                data.hwnd_body,
                                WM_SETFONT,
                                WPARAM(data.ui_font.0 as usize),
                                LPARAM(1),
                            );
                        }
                        let wb = wide(body);
                        let _ = SetWindowTextW(data.hwnd_body, PCWSTR(wb.as_ptr()));

                        let r_title = CreateRectRgn(
                            tr.left.floor() as i32,
                            tr.top.floor() as i32,
                            tr.right.ceil() as i32,
                            tr.bottom.ceil() as i32,
                        );
                        let r_body = CreateRectRgn(
                            nr.left.floor() as i32,
                            nr.top.floor() as i32,
                            nr.right.ceil() as i32,
                            nr.bottom.ceil() as i32,
                        );
                        let r_combined = CreateRectRgn(0, 0, 1, 1);
                        let _ = CombineRgn(r_combined, r_title, r_body, RGN_OR);
                        let _ = DeleteObject(r_title);
                        let _ = DeleteObject(r_body);
                        let _ = SetWindowRgn(hwnd, r_combined, BOOL(1));
                    } else {
                        let r_title = CreateRectRgn(
                            tr.left.floor() as i32,
                            tr.top.floor() as i32,
                            tr.right.ceil() as i32,
                            tr.bottom.ceil() as i32,
                        );
                        let _ = SetWindowRgn(hwnd, r_title, BOOL(1));
                    }
                }
                EditorKind::TaskInline { .. } => {}
                EditorKind::Task {
                    due_ts, focus_due, ..
                } => {
                    focus_date_first = *focus_due;
                    create_datetime_pickers(hwnd, hinst, data, *due_ts, true);
                }
                EditorKind::Countdown { target_ts, .. } => {
                    create_datetime_pickers(hwnd, hinst, data, Some(*target_ts), false);
                }
                EditorKind::Photo { subtitle, .. } => {
                    data.hwnd_due = CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        PCWSTR(wide("EDIT").as_ptr()),
                        PCWSTR(wide("").as_ptr()),
                        WINDOW_STYLE((WS_VISIBLE.0 | WS_CHILD.0 | ES_AUTOHSCROLL as u32) as u32),
                        br.left.round() as i32 + pad,
                        br.top.round() as i32 + (7.0 * s).round() as i32,
                        (br.right - br.left).round() as i32 - pad * 2,
                        (br.bottom - br.top).round() as i32 - (12.0 * s).round() as i32,
                        hwnd,
                        HMENU(ID_DUE as *mut _),
                        hinst,
                        None,
                    )
                    .unwrap_or(HWND(std::ptr::null_mut()));
                    if !data.ui_font.0.is_null() {
                        SendMessageW(
                            data.hwnd_due,
                            WM_SETFONT,
                            WPARAM(data.ui_font.0 as usize),
                            LPARAM(1),
                        );
                    }
                    let w = wide(subtitle);
                    let _ = SetWindowTextW(data.hwnd_due, PCWSTR(w.as_ptr()));
                }
                EditorKind::Folder { subtitle, .. } => {
                    data.hwnd_due = CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        PCWSTR(wide("EDIT").as_ptr()),
                        PCWSTR(wide("").as_ptr()),
                        WINDOW_STYLE((WS_VISIBLE.0 | WS_CHILD.0 | ES_AUTOHSCROLL as u32) as u32),
                        br.left.round() as i32 + pad,
                        br.top.round() as i32 + (7.0 * s).round() as i32,
                        (br.right - br.left).round() as i32 - pad * 2,
                        (br.bottom - br.top).round() as i32 - (12.0 * s).round() as i32,
                        hwnd,
                        HMENU(ID_DUE as *mut _),
                        hinst,
                        None,
                    )
                    .unwrap_or(HWND(std::ptr::null_mut()));
                    if !data.ui_font.0.is_null() {
                        SendMessageW(
                            data.hwnd_due,
                            WM_SETFONT,
                            WPARAM(data.ui_font.0 as usize),
                            LPARAM(1),
                        );
                    }
                    let w = wide(subtitle.as_deref().unwrap_or(""));
                    let _ = SetWindowTextW(data.hwnd_due, PCWSTR(w.as_ptr()));
                }
                EditorKind::NewLink { target, .. } => {
                    data.hwnd_due = CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        PCWSTR(wide("EDIT").as_ptr()),
                        PCWSTR(wide("").as_ptr()),
                        WINDOW_STYLE((WS_VISIBLE.0 | WS_CHILD.0 | ES_AUTOHSCROLL as u32) as u32),
                        br.left.round() as i32 + pad,
                        br.top.round() as i32 + (7.0 * s).round() as i32,
                        (br.right - br.left).round() as i32 - pad * 2,
                        (br.bottom - br.top).round() as i32 - (12.0 * s).round() as i32,
                        hwnd,
                        HMENU(ID_DUE as *mut _),
                        hinst,
                        None,
                    )
                    .unwrap_or(HWND(std::ptr::null_mut()));
                    if !data.ui_font.0.is_null() {
                        SendMessageW(
                            data.hwnd_due,
                            WM_SETFONT,
                            WPARAM(data.ui_font.0 as usize),
                            LPARAM(1),
                        );
                    }
                    let w = wide(target);
                    let _ = SetWindowTextW(data.hwnd_due, PCWSTR(w.as_ptr()));
                }
                EditorKind::PomodoroConfig { break_mins, .. } => {
                    data.hwnd_due = CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        PCWSTR(wide("EDIT").as_ptr()),
                        PCWSTR(wide("").as_ptr()),
                        WINDOW_STYLE((WS_VISIBLE.0 | WS_CHILD.0 | ES_AUTOHSCROLL as u32) as u32),
                        br.left.round() as i32 + pad,
                        br.top.round() as i32 + (7.0 * s).round() as i32,
                        (br.right - br.left).round() as i32 - pad * 2,
                        (br.bottom - br.top).round() as i32 - (12.0 * s).round() as i32,
                        hwnd,
                        HMENU(ID_DUE as *mut _),
                        hinst,
                        None,
                    )
                    .unwrap_or(HWND(std::ptr::null_mut()));
                    if !data.ui_font.0.is_null() {
                        SendMessageW(
                            data.hwnd_due,
                            WM_SETFONT,
                            WPARAM(data.ui_font.0 as usize),
                            LPARAM(1),
                        );
                    }
                    let w = wide(&break_mins.to_string());
                    let _ = SetWindowTextW(data.hwnd_due, PCWSTR(w.as_ptr()));
                }
                EditorKind::NoteMeta { shortcuts_text, .. } => {
                    data.hwnd_due = CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        PCWSTR(wide("EDIT").as_ptr()),
                        PCWSTR(wide("").as_ptr()),
                        WINDOW_STYLE(
                            (WS_VISIBLE.0
                                | WS_CHILD.0
                                | ES_MULTILINE as u32
                                | ES_AUTOVSCROLL as u32
                                | ES_WANTRETURN as u32) as u32,
                        ),
                        br.left.round() as i32 + pad,
                        br.top.round() as i32 + (6.0 * s).round() as i32,
                        (br.right - br.left).round() as i32 - pad * 2,
                        ((br.bottom - br.top).round() as i32 - (12.0 * s).round() as i32).max(24),
                        hwnd,
                        HMENU(ID_DUE as *mut _),
                        hinst,
                        None,
                    )
                    .unwrap_or(HWND(std::ptr::null_mut()));
                    if !data.ui_font.0.is_null() {
                        SendMessageW(
                            data.hwnd_due,
                            WM_SETFONT,
                            WPARAM(data.ui_font.0 as usize),
                            LPARAM(1),
                        );
                    }
                    let w = wide(shortcuts_text);
                    let _ = SetWindowTextW(data.hwnd_due, PCWSTR(w.as_ptr()));
                }
                EditorKind::MinFolder { .. }
                | EditorKind::LeetCodeUser { .. }
                | EditorKind::Workspace { .. }
                | EditorKind::QuickSearch { .. } => {}
            }
            if focus_date_first && !data.hwnd_date.0.is_null() {
                let _ = SetFocus(data.hwnd_date);
            } else if focus_body_first && !data.hwnd_body.0.is_null() {
                let _ = SetFocus(data.hwnd_body);
                SendMessageW(data.hwnd_body, 0x00B1, WPARAM(0), LPARAM(-1));
            } else {
                let _ = SetFocus(data.hwnd_title);
                if data.is_inline() {
                    SendMessageW(data.hwnd_title, 0x00B1, WPARAM(0), LPARAM(-1));
                }
            }
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_MENUCHAR => return LRESULT((1 << 16) as isize),
        WM_ACTIVATE => {
            let active = (wparam.0 & 0xFFFF) as u32;
            if active == WA_INACTIVE {
                let data_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorData;
                if !data_ptr.is_null() {
                    let data = &mut *data_ptr;
                    if data.is_inline() && !data.submitted {
                        let mcal = if !data.hwnd_date.0.is_null() {
                            SendMessageW(data.hwnd_date, DTM_GETMONTHCAL, WPARAM(0), LPARAM(0)).0
                        } else {
                            0
                        };
                        if !data.dropdown_open && mcal == 0 {
                            data.submit_save(hwnd);
                            return LRESULT(0);
                        }
                    }
                }
            }
        }
        WM_NOTIFY => {
            let data_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorData;
            if !data_ptr.is_null() && lparam.0 != 0 {
                let data = &mut *data_ptr;
                let nm = &*(lparam.0 as *const NMHDR);
                if nm.idFrom == ID_DATE_PICK as usize {
                    if nm.code == DTN_DROPDOWN {
                        data.dropdown_open = true;
                    } else if nm.code == DTN_CLOSEUP {
                        data.dropdown_open = false;
                    }
                    if !data.hwnd_time.0.is_null() {
                        let mut st = SYSTEMTIME::default();
                        let res = SendMessageW(
                            data.hwnd_date,
                            DTM_GETSYSTEMTIME,
                            WPARAM(0),
                            LPARAM(&mut st as *mut SYSTEMTIME as isize),
                        );
                        let _ = EnableWindow(
                            data.hwnd_time,
                            BOOL(if res.0 == GDT_VALID.0 as isize { 1 } else { 0 }),
                        );
                    }
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLOREDIT => {
            let data_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorData;
            if !data_ptr.is_null() {
                let data = &*data_ptr;
                let hdc = HDC(wparam.0 as *mut _);
                let fg_ref = if data.is_note() {
                    rgb_to_colorref(data.selected_color.colors().1)
                } else {
                    COLORREF(0x001A1C19)
                };
                SetTextColor(hdc, fg_ref);
                let bg_ref = if data.is_note() {
                    rgb_to_colorref(data.selected_color.colors().0)
                } else {
                    COLORREF(0x00FFFFFF)
                };
                SetBkColor(hdc, bg_ref);
                return LRESULT(data.edit_bg_brush.0 as isize);
            }
        }
        WM_PAINT => {
            let data_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorData;
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !data_ptr.is_null() {
                let mut cr = RECT::default();
                let _ = GetClientRect(hwnd, &mut cr);
                (&mut *data_ptr).draw(hdc, cr);
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_COMMAND => {
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let ctrl_id = (wparam.0 & 0xFFFF) as i32;
            if ctrl_id == ID_TITLE && code == EN_CHANGE {
                let data_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorData;
                if !data_ptr.is_null() {
                    let data = &mut *data_ptr;
                    if data.is_quick_search() {
                        data.search_query = read_window_text(data.hwnd_title);
                        data.search_selected_idx = 0;
                        let _ = InvalidateRect(hwnd, None, BOOL(0));
                    }
                }
                return LRESULT(0);
            }
        }
        WM_MOUSEMOVE => {
            let data_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorData;
            if !data_ptr.is_null() {
                let data = &mut *data_ptr;
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let sw = data.hit_swatch(x, y);
                let st = data.hit_status(x, y);
                let pr = data.hit_preset(x, y);
                let hs = EditorData::rect_contains(data.save_rect(), x, y);
                let hc = !data.is_inline() && EditorData::rect_contains(data.cancel_rect(), x, y);
                let hsr = if data.is_quick_search() {
                    let entries = data.filtered_search_entries();
                    (0..entries.len()).find(|&idx| EditorData::rect_contains(data.search_row_rect(idx), x, y))
                } else {
                    None
                };
                if sw != data.hover_swatch
                    || st != data.hover_status
                    || pr != data.hover_preset
                    || hs != data.hover_save
                    || hc != data.hover_cancel
                    || hsr != data.hover_search_row
                {
                    data.hover_swatch = sw;
                    data.hover_status = st;
                    data.hover_preset = pr;
                    data.hover_save = hs;
                    data.hover_cancel = hc;
                    data.hover_search_row = hsr;
                    let _ = InvalidateRect(hwnd, None, BOOL(0));
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let data_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorData;
            if !data_ptr.is_null() {
                let data = &mut *data_ptr;
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                if data.is_quick_search() {
                    let count = data.filtered_search_entries().len();
                    for idx in 0..count {
                        if EditorData::rect_contains(data.search_row_rect(idx), x, y) {
                            data.search_selected_idx = idx;
                            data.submit_save(hwnd);
                            return LRESULT(0);
                        }
                    }
                }
                if let Some(idx) = data.hit_swatch(x, y) {
                    data.selected_color = NoteColor::all()[idx];
                    if data.is_note() {
                        if !data.edit_bg_brush.0.is_null() {
                            let _ = DeleteObject(data.edit_bg_brush);
                        }
                        data.edit_bg_brush =
                            CreateSolidBrush(rgb_to_colorref(data.selected_color.colors().0));
                        for child in [data.hwnd_title, data.hwnd_body, data.hwnd_tag] {
                            if !child.0.is_null() {
                                let _ = InvalidateRect(child, None, BOOL(1));
                            }
                        }
                    }
                    let _ = InvalidateRect(hwnd, None, BOOL(0));
                    return LRESULT(0);
                }
                if let Some(idx) = data.hit_status(x, y) {
                    data.selected_status = match idx {
                        0 => TaskStatus::NotStarted,
                        1 => TaskStatus::Started,
                        _ => TaskStatus::Completed,
                    };
                    let _ = InvalidateRect(hwnd, None, BOOL(0));
                    return LRESULT(0);
                }
                if let Some(idx) = data.hit_preset(x, y) {
                    let chosen = COUNTDOWN_PRESETS[idx];
                    data.selected_occasion = chosen.to_string();
                    if chosen != "Custom" && !data.hwnd_title.0.is_null() {
                        let w = wide(chosen);
                        let _ = SetWindowTextW(data.hwnd_title, PCWSTR(w.as_ptr()));
                    }
                    let _ = InvalidateRect(hwnd, None, BOOL(0));
                    return LRESULT(0);
                }
                if EditorData::rect_contains(data.save_rect(), x, y) {
                    data.submit_save(hwnd);
                    return LRESULT(0);
                }
                if !data.is_inline() && EditorData::rect_contains(data.cancel_rect(), x, y) {
                    data.submit_cancel(hwnd);
                    return LRESULT(0);
                }
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 {
                let data_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorData;
                if !data_ptr.is_null() {
                    (&mut *data_ptr).submit_cancel(hwnd);
                }
                return LRESULT(0);
            }
        }
        WM_CLOSE => {
            let data_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorData;
            if !data_ptr.is_null() {
                let data = &mut *data_ptr;
                data.submitted = true;
                if let Some(tx) = data.result_sender.take() {
                    let _ = tx.send(EditorResult::Closed);
                }
                data.notify_board();
            }
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        WM_DESTROY => {
            let data_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorData;
            if !data_ptr.is_null() {
                let data = Box::from_raw(data_ptr);
                if !data.ui_font.0.is_null() {
                    let _ = DeleteObject(data.ui_font);
                }
                if !data.title_font.0.is_null() {
                    let _ = DeleteObject(data.title_font);
                }
                if !data.edit_bg_brush.0.is_null() {
                    let _ = DeleteObject(data.edit_bg_brush);
                }
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            set_editor_hwnd(None);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn create_datetime_pickers(
    parent: HWND,
    hinst: HINSTANCE,
    data: &mut EditorData,
    init_ts: Option<i64>,
    allow_none: bool,
) {
    let dr = data.date_picker_rect();
    let tr = data.time_picker_rect();
    let date_style = if allow_none {
        WS_VISIBLE.0 | WS_CHILD.0 | WS_TABSTOP.0 | DTS_SHORTDATECENTURYFORMAT | DTS_SHOWNONE
    } else {
        WS_VISIBLE.0 | WS_CHILD.0 | WS_TABSTOP.0 | DTS_SHORTDATECENTURYFORMAT
    };
    data.hwnd_date = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        DATETIMEPICK_CLASSW,
        PCWSTR(wide("").as_ptr()),
        WINDOW_STYLE(date_style),
        dr.left.round() as i32,
        dr.top.round() as i32,
        (dr.right - dr.left).round() as i32,
        (dr.bottom - dr.top).round() as i32,
        parent,
        HMENU(ID_DATE_PICK as *mut _),
        hinst,
        None,
    )
    .unwrap_or(HWND(std::ptr::null_mut()));
    data.hwnd_time = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        DATETIMEPICK_CLASSW,
        PCWSTR(wide("").as_ptr()),
        WINDOW_STYLE(WS_VISIBLE.0 | WS_CHILD.0 | WS_TABSTOP.0 | DTS_TIMEFORMAT),
        tr.left.round() as i32,
        tr.top.round() as i32,
        (tr.right - tr.left).round() as i32,
        (tr.bottom - tr.top).round() as i32,
        parent,
        HMENU(ID_TIME_PICK as *mut _),
        hinst,
        None,
    )
    .unwrap_or(HWND(std::ptr::null_mut()));
    if !data.ui_font.0.is_null() {
        SendMessageW(
            data.hwnd_date,
            WM_SETFONT,
            WPARAM(data.ui_font.0 as usize),
            LPARAM(1),
        );
        SendMessageW(
            data.hwnd_time,
            WM_SETFONT,
            WPARAM(data.ui_font.0 as usize),
            LPARAM(1),
        );
    }
    if let Some(ts) = init_ts {
        let st = local_ts_to_systemtime(ts);
        SendMessageW(
            data.hwnd_date,
            DTM_SETSYSTEMTIME,
            WPARAM(GDT_VALID.0 as usize),
            LPARAM(&st as *const SYSTEMTIME as isize),
        );
        SendMessageW(
            data.hwnd_time,
            DTM_SETSYSTEMTIME,
            WPARAM(GDT_VALID.0 as usize),
            LPARAM(&st as *const SYSTEMTIME as isize),
        );
    } else if allow_none {
        let default_ts = Local::now().timestamp() + 3600;
        let st = local_ts_to_systemtime(default_ts);
        SendMessageW(
            data.hwnd_time,
            DTM_SETSYSTEMTIME,
            WPARAM(GDT_VALID.0 as usize),
            LPARAM(&st as *const SYSTEMTIME as isize),
        );
        SendMessageW(
            data.hwnd_date,
            DTM_SETSYSTEMTIME,
            WPARAM(GDT_NONE.0 as usize),
            LPARAM(0),
        );
        let _ = EnableWindow(data.hwnd_time, BOOL(0));
    }
}

pub fn create_editor_window(
    parent: Option<HWND>,
    kind: EditorKind,
    sender: std::sync::mpsc::Sender<EditorResult>,
) -> windows::core::Result<HWND> {
    create_editor_window_for_board(HWND(std::ptr::null_mut()), parent, kind, sender, None)
}

pub fn create_editor_window_for_board(
    board_hwnd: HWND,
    parent: Option<HWND>,
    kind: EditorKind,
    sender: std::sync::mpsc::Sender<EditorResult>,
    work_area_override: Option<RECT>,
) -> windows::core::Result<HWND> {
    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_DATE_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);

        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class_name = wide("DeskBoardEditor");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(editor_proc),
            hInstance: hinst,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            hbrBackground: HBRUSH(std::ptr::null_mut()),
            hCursor: LoadCursorW(HINSTANCE(std::ptr::null_mut()), IDC_ARROW)
                .unwrap_or(HCURSOR(std::ptr::null_mut())),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let title = match &kind {
            EditorKind::Note { .. } => "Edit Note",
            EditorKind::NoteMeta { .. } => "Edit Tag & Shortcuts",
            EditorKind::TaskInline { .. } | EditorKind::Task { .. } => "Edit Task",
            EditorKind::Photo { .. } => "Edit Photo",
            EditorKind::Folder { .. } => "Edit Folder / Link",
            EditorKind::NewLink { .. } => "Pin Web Link or App",
            EditorKind::MinFolder { id, .. } => {
                if id.is_some() {
                    "Rename Folder"
                } else {
                    "New Folder"
                }
            }
            EditorKind::Countdown { id, .. } => {
                if id.is_some() {
                    "Edit Countdown"
                } else {
                    "New Countdown"
                }
            }
            EditorKind::LeetCodeUser { .. } => "LeetCode Username",
            EditorKind::Workspace { id, .. } => {
                if id.is_some() {
                    "Rename Workspace"
                } else {
                    "New Workspace"
                }
            }
            EditorKind::PomodoroConfig { .. } => "Focus Timer Settings",
            EditorKind::QuickSearch { .. } => "Quick Search",
        };
        let selected_color = match &kind {
            EditorKind::Note { color, .. }
            | EditorKind::MinFolder { color, .. }
            | EditorKind::Countdown { color, .. } => *color,
            _ => NoteColor::Butter,
        };
        let selected_status = match &kind {
            EditorKind::Task { status, .. } => *status,
            _ => TaskStatus::NotStarted,
        };
        let selected_occasion = match &kind {
            EditorKind::Countdown { occasion, .. } => {
                occasion.clone().unwrap_or_else(|| "Custom".to_string())
            }
            _ => String::new(),
        };
        let dpi = {
            let d = if !board_hwnd.0.is_null() {
                GetDpiForWindow(board_hwnd)
            } else {
                0
            };
            let d = if d == 0 { GetDpiForSystem() } else { d };
            if d == 0 {
                96
            } else {
                d
            }
        };
        let mut data = Box::new(EditorData {
            kind,
            board_hwnd,
            selected_color,
            selected_status,
            selected_occasion,
            search_query: String::new(),
            search_selected_idx: 0,
            hover_search_row: None,
            dpi,
            client_w: 420.0,
            client_h: 260.0,
            submitted: false,
            dropdown_open: false,
            hwnd_title: HWND(std::ptr::null_mut()),
            hwnd_body: HWND(std::ptr::null_mut()),
            hwnd_due: HWND(std::ptr::null_mut()),
            hwnd_tag: HWND(std::ptr::null_mut()),
            hwnd_date: HWND(std::ptr::null_mut()),
            hwnd_time: HWND(std::ptr::null_mut()),
            ui_font: HFONT(std::ptr::null_mut()),
            title_font: HFONT(std::ptr::null_mut()),
            edit_bg_brush: HBRUSH(std::ptr::null_mut()),
            hover_swatch: None,
            hover_status: None,
            hover_preset: None,
            hover_save: false,
            hover_cancel: false,
            factory: None,
            dwrite: None,
            rt: None,
            fmt_header: None,
            fmt_label: None,
            fmt_btn: None,
            result_sender: Some(sender),
        });
        let (client_w, client_h) = data.dimensions();
        data.client_w = client_w as f32;
        data.client_h = client_h as f32;
        let wa = work_area_override.unwrap_or_else(crate::desktop::primary_work_area);
        let (ex_style, style, x, y, w, h) = match &data.kind {
            EditorKind::Note { .. } => {
                let (nx, ny, nw, nh) = data.note_bounds_screen();
                (
                    WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0),
                    WINDOW_STYLE((WS_POPUP.0 | WS_VISIBLE.0) as u32),
                    nx,
                    ny,
                    nw,
                    nh,
                )
            }
            EditorKind::TaskInline { anchor, .. } => {
                let w = (anchor.right - anchor.left).max(40);
                let h = (anchor.bottom - anchor.top).max(20);
                (
                    WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0),
                    WINDOW_STYLE((WS_POPUP.0 | WS_VISIBLE.0) as u32),
                    anchor.left,
                    anchor.top,
                    w,
                    h,
                )
            }
            EditorKind::Task { anchor, .. } => {
                let w = client_w.min((wa.right - wa.left).max(200));
                let h = client_h.min((wa.bottom - wa.top).max(120));
                let x = anchor.left.clamp(wa.left, (wa.right - w).max(wa.left));
                let y = anchor.top.clamp(wa.top, (wa.bottom - h).max(wa.top));
                (
                    WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0),
                    WINDOW_STYLE((WS_POPUP.0 | WS_VISIBLE.0) as u32),
                    x,
                    y,
                    w,
                    h,
                )
            }
            _ => {
                let ex_style = WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0);
                let style = WINDOW_STYLE(
                    (WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_VISIBLE.0) as u32,
                );
                let mut wr = RECT {
                    left: 0,
                    top: 0,
                    right: client_w,
                    bottom: client_h,
                };
                let _ = AdjustWindowRectExForDpi(&mut wr, style, BOOL(0), ex_style, dpi);
                let w = wr.right - wr.left;
                let h = wr.bottom - wr.top;
                let x = wa.left + (wa.right - wa.left - w) / 2;
                let y = wa.top + (wa.bottom - wa.top - h) / 2;
                (ex_style, style, x, y, w, h)
            }
        };
        let title_w = wide(title);
        let data_ptr = Box::into_raw(data);
        let hwnd = match CreateWindowExW(
            ex_style,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            style,
            x,
            y,
            w,
            h,
            parent.unwrap_or(HWND(std::ptr::null_mut())),
            HMENU(0 as *mut _),
            hinst,
            Some(data_ptr as *const _),
        ) {
            Ok(h) => h,
            Err(err) => {
                let _ = Box::from_raw(data_ptr);
                return Err(err);
            }
        };
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        set_editor_hwnd(Some(hwnd));
        Ok(hwnd)
    }
}
pub fn close_editor(hwnd: HWND) {
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}
pub fn focus_editor(hwnd: HWND) {
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
}
pub fn is_single_line_child(editor_hwnd: HWND, target_hwnd: HWND) -> bool {
    unsafe {
        if !IsWindow(editor_hwnd).as_bool() {
            return false;
        }
        let ptr = GetWindowLongPtrW(editor_hwnd, GWLP_USERDATA) as *mut EditorData;
        if ptr.is_null() {
            return false;
        }
        let d = &*ptr;
        if (d.is_task() || d.is_task_inline()) && target_hwnd == d.hwnd_title {
            return true;
        }
        (target_hwnd == d.hwnd_title && !d.is_note())
            || target_hwnd == d.hwnd_due
            || target_hwnd == d.hwnd_tag
    }
}
/// Handles inline keyboard shortcuts (Ctrl+Enter save, Escape cancel, Tab navigation).
/// Returns `true` if the key event was consumed and should not be dispatched further.
pub fn handle_key_shortcut(
    editor_hwnd: HWND,
    target_hwnd: HWND,
    vk: u16,
    ctrl_down: bool,
    shift_down: bool,
) -> bool {
    unsafe {
        if !IsWindow(editor_hwnd).as_bool() {
            return false;
        }
        let ptr = GetWindowLongPtrW(editor_hwnd, GWLP_USERDATA) as *mut EditorData;
        if ptr.is_null() {
            return false;
        }
        let d = &mut *ptr;
        if vk == VK_ESCAPE.0 {
            d.submit_cancel(editor_hwnd);
            return true;
        }
        if d.is_quick_search() {
            let count = d.filtered_search_entries().len();
            if vk == VK_DOWN.0 {
                if count > 0 {
                    d.search_selected_idx = (d.search_selected_idx + 1) % count;
                    let _ = InvalidateRect(editor_hwnd, None, BOOL(0));
                }
                return true;
            }
            if vk == VK_UP.0 {
                if count > 0 {
                    d.search_selected_idx = if d.search_selected_idx == 0 {
                        count - 1
                    } else {
                        d.search_selected_idx - 1
                    };
                    let _ = InvalidateRect(editor_hwnd, None, BOOL(0));
                }
                return true;
            }
            if vk == VK_RETURN.0 {
                d.submit_save(editor_hwnd);
                return true;
            }
        }
        if vk == VK_RETURN.0 {
            if ctrl_down {
                d.submit_save(editor_hwnd);
                return true;
            }
            if d.is_note() {
                if target_hwnd == d.hwnd_title {
                    if !d.hwnd_body.0.is_null() {
                        let _ = SetFocus(d.hwnd_body);
                        SendMessageW(d.hwnd_body, 0x00B1, WPARAM(0), LPARAM(-1));
                    } else {
                        d.submit_save(editor_hwnd);
                    }
                    return true;
                }
                return false;
            }
            if d.is_task_inline() {
                if !shift_down {
                    d.submit_save(editor_hwnd);
                    return true;
                }
                return false;
            }
            if is_single_line_child(editor_hwnd, target_hwnd) {
                d.submit_save(editor_hwnd);
                return true;
            }
        }
        if vk == VK_TAB.0 && d.is_true_inplace() {
            if d.is_note() {
                if target_hwnd == d.hwnd_title && !d.hwnd_body.0.is_null() {
                    let _ = SetFocus(d.hwnd_body);
                    SendMessageW(d.hwnd_body, 0x00B1, WPARAM(0), LPARAM(-1));
                    return true;
                } else if target_hwnd == d.hwnd_body && !d.hwnd_title.0.is_null() {
                    let _ = SetFocus(d.hwnd_title);
                    SendMessageW(d.hwnd_title, 0x00B1, WPARAM(0), LPARAM(-1));
                    return true;
                }
            } else if d.is_task_inline() {
                d.submit_save(editor_hwnd);
                return true;
            }
        }
        false
    }
}
pub fn submit_shortcut_save(editor_hwnd: HWND) {
    unsafe {
        if IsWindow(editor_hwnd).as_bool() {
            let ptr = GetWindowLongPtrW(editor_hwnd, GWLP_USERDATA) as *mut EditorData;
            if !ptr.is_null() {
                (&mut *ptr).submit_save(editor_hwnd);
            }
        }
    }
}
pub fn submit_shortcut_cancel(editor_hwnd: HWND) {
    unsafe {
        if IsWindow(editor_hwnd).as_bool() {
            let ptr = GetWindowLongPtrW(editor_hwnd, GWLP_USERDATA) as *mut EditorData;
            if !ptr.is_null() {
                (&mut *ptr).submit_cancel(editor_hwnd);
            }
        }
    }
}
