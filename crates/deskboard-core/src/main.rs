#![allow(unused)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod desktop;
mod dragdrop;
mod editor;
mod input;
mod leetcode;
mod model;
mod persistence;
mod popup;
mod render;
mod startup;
mod tray;

use desktop::{
    attach_board_to_host_on_monitor, detach_board, find_shell_host, init_dpi_awareness,
};
use dragdrop::{ClipboardPayload, DragDropManager, DropEvent, WM_DRAGDROP_EVENT};
use editor::{EditorKind, EditorResult, SearchEntry, SearchTarget};
use input::{start_hook, Interaction, MouseEvent, MouseKind};
use model::{Board, BoardHistory, BoardTheme, NoteColor, ResizeEdge, TaskStatus};
use persistence::SaveState;
use popup::{PopupAction, PopupTarget, WM_POPUP_ACTION};
use render::{
    hit_test_archives_scrolled, hit_test_header, hit_test_pin_with, hit_test_task_scrolled,
    BoardView, DropHighlight, Hit, Layout, PomodoroDisplay, RenderState, Renderer,
};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use tray::{TrayState, WM_TRAYICON};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    BOOL, COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, EndPaint, InvalidateRect, ScreenToClient, HBRUSH, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetDoubleClickTime, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
    MOD_ALT, MOD_CONTROL, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_RETURN, VK_SHIFT,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, DispatchMessageW as _,
    FindWindowW, GetClientRect, GetCursorPos, GetMessageW, GetWindowLongW,
    GetWindowRect, IsWindow, KillTimer, LoadCursorW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SetCursor, SetForegroundWindow, SetLayeredWindowAttributes, SetTimer,
    SetWindowLongW, SetWindowPos, ShowWindow, TranslateMessage, UnhookWindowsHookEx,
    BS_DEFPUSHBUTTON, CS_HREDRAW, CS_VREDRAW, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE,
    GWL_EXSTYLE, HCURSOR, HHOOK, HMENU, HWND_TOP, HWND_TOPMOST, IDC_ARROW, IDC_SIZENESW,
    IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, LWA_ALPHA, MSG, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, SW_SHOWNORMAL,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ERASEBKGND, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDBLCLK,
    WM_MENUCHAR, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE, WM_SHOWWINDOW, WM_SIZE,
    WM_TIMER, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_OVERLAPPED, WS_POPUP, WS_SYSMENU, WS_VISIBLE, WS_VSCROLL,
};

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

static mut APP_PTR: *mut AppState = std::ptr::null_mut();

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

static CURRENT_RESIZE_EDGE_CODE: AtomicU8 = AtomicU8::new(0);

fn resize_edge_to_code(edge: Option<ResizeEdge>) -> u8 {
    match edge {
        None => 0,
        Some(ResizeEdge::Left) => 1,
        Some(ResizeEdge::Right) => 2,
        Some(ResizeEdge::Top) => 3,
        Some(ResizeEdge::Bottom) => 4,
        Some(ResizeEdge::TopLeft) => 5,
        Some(ResizeEdge::TopRight) => 6,
        Some(ResizeEdge::BottomLeft) => 7,
        Some(ResizeEdge::BottomRight) => 8,
    }
}

fn code_to_cursor_id(code: u8) -> PCWSTR {
    match code {
        1 | 2 => IDC_SIZEWE,
        3 | 4 => IDC_SIZENS,
        5 | 8 => IDC_SIZENWSE,
        6 | 7 => IDC_SIZENESW,
        _ => IDC_ARROW,
    }
}

fn compute_resized_rect(
    edge: ResizeEdge,
    start_item_x: f32,
    start_item_y: f32,
    start_w: f32,
    start_h: f32,
    dx: f32,
    dy: f32,
    min_w: f32,
    min_h: f32,
    max_w: f32,
    max_h: f32,
) -> (f32, f32, f32, f32) {
    let (mut nx, mut ny, mut nw, mut nh) = (start_item_x, start_item_y, start_w, start_h);
    match edge {
        ResizeEdge::Right | ResizeEdge::TopRight | ResizeEdge::BottomRight => {
            nw = (start_w + dx).clamp(min_w, max_w);
        }
        ResizeEdge::Left | ResizeEdge::TopLeft | ResizeEdge::BottomLeft => {
            let right_edge = start_item_x + start_w;
            nw = (start_w - dx).clamp(min_w, max_w);
            nx = right_edge - nw;
        }
        _ => {}
    }
    match edge {
        ResizeEdge::Bottom | ResizeEdge::BottomLeft | ResizeEdge::BottomRight => {
            nh = (start_h + dy).clamp(min_h, max_h);
        }
        ResizeEdge::Top | ResizeEdge::TopLeft | ResizeEdge::TopRight => {
            let bottom_edge = start_item_y + start_h;
            nh = (start_h - dy).clamp(min_h, max_h);
            ny = bottom_edge - nh;
        }
        _ => {}
    }
    (nx, ny, nw, nh)
}

const GRID_SNAP_STEP: f32 = 20.0;

fn snap_coord(v: f32, snap: bool) -> f32 {
    if snap && v.is_finite() {
        (v / GRID_SNAP_STEP).round() * GRID_SNAP_STEP
    } else {
        v
    }
}

#[allow(clippy::too_many_arguments)]
fn clamp_resized_to_bounds(
    mut nx: f32,
    mut ny: f32,
    mut nw: f32,
    mut nh: f32,
    min_w: f32,
    min_h: f32,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
) -> (f32, f32, f32, f32) {
    let avail_w = (max_x - min_x).max(min_w);
    let avail_h = (max_y - min_y).max(min_h);
    if nx < min_x {
        nw = (nw - (min_x - nx)).clamp(min_w, avail_w);
        nx = min_x;
    }
    if nx + nw > max_x {
        nw = (max_x - nx).clamp(min_w, avail_w);
        if nx + nw > max_x {
            nx = model::safe_clamp(max_x - nw, min_x, max_x - min_w);
        }
    }
    if ny < min_y {
        nh = (nh - (min_y - ny)).clamp(min_h, avail_h);
        ny = min_y;
    }
    if ny + nh > max_y {
        nh = (max_y - ny).clamp(min_h, avail_h);
        if ny + nh > max_y {
            ny = model::safe_clamp(max_y - nh, min_y, max_y - min_h);
        }
    }
    (nx, ny, nw, nh)
}

struct AppState {
    board: Board,
    history: BoardHistory,
    board_hwnd: HWND,
    cursor_hwnd: Option<HWND>,
    host_hwnd: Option<HWND>,
    attached: bool,
    renderer: Option<Renderer>,
    dpi: u32,
    tray: Option<TrayState>,
    hook: Option<input::HookHandle>,
    save_state: SaveState,
    board_path: PathBuf,
    interaction: Interaction,
    editor_hwnd: Option<HWND>,
    editor_rx: Option<Receiver<EditorResult>>,
    editor_tx: Option<Sender<EditorResult>>,
    show_archived: bool,
    view: BoardView,
    popup_hwnd: Option<HWND>,
    popup_rx: Option<Receiver<PopupAction>>,
    popup_tx: Option<Sender<PopupAction>>,
    drop_mgr: Option<DragDropManager>,
    drop_rx: Option<Receiver<DropEvent>>,
    drop_highlight: Option<DropHighlight>,
    external_drag_active: bool,
    drop_overlay_shown: bool,
    drop_watchdog_timer_id: usize,
    taskbar_created_msg: u32,
    date_timer_id: usize,
    save_timer_id: usize,
    countdown_timer_id: usize,
    host_watchdog_timer_id: usize,
    pomodoro_timer_id: usize,
    reattach_pending: bool,
    note_scrolls: HashMap<String, f32>,
    task_scroll: f32,
    archive_task_scroll: f32,
    archive_card_scroll: f32,
    active_tag_filter: Option<String>,
    hovered_resize: Option<(String, ResizeEdge)>,
    last_left_down: Option<(u32, i32, i32)>,
    editing_note_id: Option<String>,
    editing_task_id: Option<String>,
    leetcode_rx: Option<Receiver<leetcode::LeetCodeFetchEvent>>,
    leetcode_loading: bool,
    leetcode_timer_id: usize,
    pomodoro_running: bool,
    pomodoro_is_break: bool,
    pomodoro_remaining_secs: u32,
    paused: bool,
    snap_guides: Option<(f32, f32)>,
}
impl AppState {
    fn new(board: Board, path: PathBuf) -> Self {
        let pomo_secs = board.pomodoro_work_mins.clamp(1, 180) * 60;
        Self {
            board,
            history: BoardHistory::default(),
            board_hwnd: HWND(std::ptr::null_mut()),
            cursor_hwnd: None,
            host_hwnd: None,
            attached: false,
            renderer: None,
            dpi: 96,
            tray: None,
            hook: None,
            save_state: SaveState::default(),
            board_path: path,
            interaction: Interaction::Idle,
            editor_hwnd: None,
            editor_rx: None,
            editor_tx: None,
            show_archived: false,
            view: BoardView::Active,
            popup_hwnd: None,
            popup_rx: None,
            popup_tx: None,
            drop_mgr: None,
            drop_rx: None,
            drop_highlight: None,
            external_drag_active: false,
            drop_overlay_shown: false,
            drop_watchdog_timer_id: 100,
            taskbar_created_msg: 0,
            date_timer_id: 1,
            save_timer_id: 2,
            countdown_timer_id: 5,
            host_watchdog_timer_id: 98,
            pomodoro_timer_id: 102,
            reattach_pending: false,
            note_scrolls: HashMap::new(),
            task_scroll: 0.0,
            archive_task_scroll: 0.0,
            archive_card_scroll: 0.0,
            active_tag_filter: None,
            hovered_resize: None,
            last_left_down: None,
            editing_note_id: None,
            editing_task_id: None,
            leetcode_rx: None,
            leetcode_loading: false,
            leetcode_timer_id: 101,
            pomodoro_running: false,
            pomodoro_is_break: false,
            pomodoro_remaining_secs: pomo_secs,
            paused: false,
            snap_guides: None,
        }
    }
    fn set_interaction(&mut self, next: Interaction) {
        self.interaction = next;
        input::set_active_interaction(self.interaction != Interaction::Idle);
    }
    fn push_undo(&mut self) {
        self.history.push_snapshot(&self.board);
    }
    fn undo_board(&mut self) {
        if self.history.undo(&mut self.board) {
            self.after_history_restore();
        }
    }
    fn redo_board(&mut self) {
        if self.history.redo(&mut self.board) {
            self.after_history_restore();
        }
    }
    fn after_history_restore(&mut self) {
        self.set_interaction(Interaction::Idle);
        self.snap_guides = None;
        self.drop_highlight = None;
        self.hovered_resize = None;
        if let Some(tag) = &self.active_tag_filter {
            if !self
                .board
                .all_tags()
                .iter()
                .any(|t| t.eq_ignore_ascii_case(tag))
            {
                self.active_tag_filter = None;
            }
        }
        if let Some(r) = &mut self.renderer {
            r.prune_image_cache(&self.board);
        }
        self.invalidate();
        self.schedule_save();
    }
    fn target_work_area(&self) -> RECT {
        desktop::work_area_for_monitor(self.board.target_monitor.as_deref())
    }
    fn pomodoro_display(&self) -> PomodoroDisplay {
        PomodoroDisplay {
            running: self.pomodoro_running,
            is_break: self.pomodoro_is_break,
            remaining_secs: self.pomodoro_remaining_secs,
            sessions_done: self.board.pomodoro_sessions_done,
        }
    }
    fn sync_pomodoro_timer(&self) {
        if self.board_hwnd.0.is_null() {
            return;
        }
        unsafe {
            if self.pomodoro_running {
                SetTimer(self.board_hwnd, self.pomodoro_timer_id, 1000, None);
            } else {
                let _ = KillTimer(self.board_hwnd, self.pomodoro_timer_id);
            }
        }
    }
    fn toggle_pomodoro(&mut self) {
        self.pomodoro_running = !self.pomodoro_running;
        self.sync_pomodoro_timer();
        self.invalidate();
    }
    fn reset_pomodoro(&mut self) {
        self.pomodoro_running = false;
        self.pomodoro_is_break = false;
        self.pomodoro_remaining_secs = self.board.pomodoro_work_mins.clamp(1, 180) * 60;
        self.sync_pomodoro_timer();
        self.invalidate();
    }
    fn tick_pomodoro(&mut self) {
        if !self.pomodoro_running {
            return;
        }
        if self.pomodoro_remaining_secs > 1 {
            self.pomodoro_remaining_secs -= 1;
        } else {
            self.pomodoro_running = false;
            if !self.pomodoro_is_break {
                self.board.pomodoro_sessions_done =
                    self.board.pomodoro_sessions_done.saturating_add(1);
                self.pomodoro_is_break = true;
                self.pomodoro_remaining_secs = self.board.pomodoro_break_mins.clamp(1, 60) * 60;
                self.schedule_save();
            } else {
                self.pomodoro_is_break = false;
                self.pomodoro_remaining_secs = self.board.pomodoro_work_mins.clamp(1, 180) * 60;
            }
            self.sync_pomodoro_timer();
        }
        if !self.board_hwnd.0.is_null() {
            unsafe {
                let _ = InvalidateRect(self.board_hwnd, None, BOOL(0));
            }
        }
    }
    fn sync_resize_cursor(&self, edge: Option<ResizeEdge>, sx: i32, sy: i32) {
        let code = resize_edge_to_code(edge);
        CURRENT_RESIZE_EDGE_CODE.store(code, Ordering::Relaxed);
        let Some(chwnd) = self.cursor_hwnd else {
            return;
        };
        unsafe {
            if !IsWindow(chwnd).as_bool() {
                return;
            }
            if edge.is_some() {
                let _ = SetWindowPos(
                    chwnd,
                    HWND_TOPMOST,
                    sx - 4,
                    sy - 4,
                    9,
                    9,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                if let Ok(cur) = LoadCursorW(HINSTANCE(std::ptr::null_mut()), code_to_cursor_id(code)) {
                    let _ = SetCursor(cur);
                }
            } else {
                let _ = ShowWindow(chwnd, SW_HIDE);
            }
        }
    }
    fn schedule_save(&mut self) {
        let now = now_ms();
        self.save_state.schedule(now, 500);
        unsafe {
            SetTimer(self.board_hwnd, self.save_timer_id, 550, None);
        }
    }
    fn do_save(&mut self) {
        if let Err(e) = persistence::save_board(&self.board_path, &self.board) {
            eprintln!("save failed: {}", e);
            // Keep the change pending and try again shortly.
            self.save_state.schedule(now_ms(), 0);
            unsafe {
                SetTimer(self.board_hwnd, self.save_timer_id, 5_000, None);
            }
            return;
        }
        self.save_state.mark_saved();
        unsafe {
            KillTimer(self.board_hwnd, self.save_timer_id);
        }
    }
    fn client_rect_to_screen(
        &self,
        cr: windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F,
    ) -> RECT {
        let mut tl = POINT {
            x: cr.left.floor() as i32,
            y: cr.top.floor() as i32,
        };
        let mut br = POINT {
            x: cr.right.ceil() as i32,
            y: cr.bottom.ceil() as i32,
        };
        unsafe {
            let _ = ClientToScreen(self.board_hwnd, &mut tl);
            let _ = ClientToScreen(self.board_hwnd, &mut br);
        }
        RECT {
            left: tl.x,
            top: tl.y,
            right: br.x,
            bottom: br.y,
        }
    }
    fn sync_interactive_rects(&self) {
        if self.board_hwnd.0.is_null() || (!self.attached && !self.reattach_pending) {
            input::set_interactive_rects(Vec::new());
            input::set_scrollable_rects(Vec::new());
            return;
        }
        let mut rect = RECT::default();
        unsafe {
            if GetClientRect(self.board_hwnd, &mut rect).is_err() {
                return;
            }
        }
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w <= 0 || h <= 0 {
            return;
        }
        let layout = Layout::new(w, h, self.dpi);
        let client_rects = render::collect_interactive_rects_ex(
            &layout,
            &self.board,
            self.view,
            self.show_archived,
            self.task_scroll,
            self.archive_task_scroll,
            self.archive_card_scroll,
            self.active_tag_filter.as_deref(),
            self.paused,
        );
        let screen_rects: Vec<RECT> = client_rects
            .into_iter()
            .map(|cr| self.client_rect_to_screen(cr))
            .collect();
        input::set_interactive_rects(screen_rects);

        let scroll_rects = if self.paused {
            Vec::new()
        } else {
            render::collect_scrollable_area_rects(
                &layout,
                &self.board,
                self.view,
                self.show_archived,
                self.active_tag_filter.as_deref(),
            )
            .into_iter()
            .map(|cr| self.client_rect_to_screen(cr))
            .collect()
        };
        input::set_scrollable_rects(scroll_rects);
    }
    fn has_live_timers(&self) -> bool {
        if self.paused || self.view != BoardView::Active {
            return false;
        }
        let now = chrono::Local::now().timestamp();
        let has_countdown = self
            .board
            .countdowns
            .iter()
            .any(|c| !c.archived && !c.minimized && (c.target_ts - now).abs() < 86_400);
        let has_task_due = self.board.tasks.iter().any(|t| {
            (!t.archived || self.show_archived)
                && !t.done
                && t.due_ts.is_some_and(|ts| (ts - now).abs() < 86_400)
        });
        has_countdown || has_task_due
    }
    fn sync_countdown_timer(&self) {
        if self.board_hwnd.0.is_null() {
            return;
        }
        unsafe {
            if self.has_live_timers() {
                SetTimer(self.board_hwnd, self.countdown_timer_id, 1000, None);
            } else {
                let _ = KillTimer(self.board_hwnd, self.countdown_timer_id);
            }
        }
    }
    fn invalidate(&self) {
        self.sync_interactive_rects();
        self.sync_countdown_timer();
        if !self.board_hwnd.0.is_null() {
            unsafe {
                let _ = InvalidateRect(self.board_hwnd, None, BOOL(0));
            }
        }
    }
    fn try_attach(&mut self) -> bool {
        if let Some(host) = find_shell_host() {
            if !self.board_hwnd.0.is_null() {
                match attach_board_to_host_on_monitor(
                    self.board_hwnd,
                    host,
                    self.board.target_monitor.as_deref(),
                ) {
                    Ok(()) => {
                        self.host_hwnd = Some(host.parent_hwnd());
                        self.attached = true;
                        let new_dpi = desktop::dpi_for_monitor(self.board.target_monitor.as_deref());
                        if new_dpi != 0 && new_dpi != self.dpi {
                            self.dpi = new_dpi;
                            let mut cr = RECT::default();
                            unsafe {
                                let _ = GetClientRect(self.board_hwnd, &mut cr);
                            }
                            if let Some(r) = &mut self.renderer {
                                r.resize(cr.right - cr.left, cr.bottom - cr.top, new_dpi);
                            }
                        }
                        self.invalidate();
                        return true;
                    }
                    Err(error) => {
                        #[cfg(debug_assertions)]
                        crate::debug_trace(&format!(
                            "[DEBUG-BOARD-TRACE] attachment failed: {error:?}"
                        ));
                    }
                }
            }
        }
        false
    }
    fn repair_host_attachment(&mut self) {
        if self.board_hwnd.0.is_null() {
            return;
        }
        let prev = self.host_hwnd;
        if let Some(new_host) = desktop::verify_and_repair_attachment_on_monitor(
            self.board_hwnd,
            prev,
            self.board.target_monitor.as_deref(),
        ) {
            self.host_hwnd = Some(new_host);
            self.attached = true;
            if prev != Some(new_host) {
                self.invalidate();
            } else {
                self.sync_interactive_rects();
            }
        }
    }
    fn detach(&mut self) {
        if !self.board_hwnd.0.is_null() {
            detach_board(self.board_hwnd);
        }
        self.attached = false;
        self.sync_interactive_rects();
    }
    fn handle_mouse(&mut self, evt: MouseEvent) {
        if self.board_hwnd.0.is_null() || self.paused {
            return;
        }
        if !self.attached && !self.reattach_pending {
            return;
        }
        let wa = self.target_work_area();
        let active_interaction = self.interaction != Interaction::Idle;
        if !active_interaction
            && (evt.x < wa.left || evt.x >= wa.right || evt.y < wa.top || evt.y >= wa.bottom)
        {
            self.sync_resize_cursor(None, evt.x, evt.y);
            return;
        }
        let desktop_visible = desktop::is_desktop_visible_at(evt.x, evt.y);
        if self.view == BoardView::Active && evt.kind == MouseKind::Move && desktop_visible {
            let lbutton_down =
                unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
            if !self.external_drag_active
                && self.interaction == Interaction::Idle
                && lbutton_down
                && dragdrop::should_activate_external_drag_overlay()
            {
                self.external_drag_active = true;
                unsafe {
                    SetTimer(self.board_hwnd, self.drop_watchdog_timer_id, 150, None);
                }
            }
            if self.external_drag_active && !self.drop_overlay_shown {
                let pb_screen = self.pinboard_screen_rect().unwrap_or(wa);
                if let Some(dm) = &self.drop_mgr {
                    dm.show_full_overlay(pb_screen);
                    dm.show_pill_dock(wa);
                    self.drop_overlay_shown = true;
                }
            }
        }
        if self.external_drag_active && evt.kind == MouseKind::LeftUp {
            self.end_drag_overlay();
        }
        if !active_interaction && !desktop_visible {
            self.sync_resize_cursor(None, evt.x, evt.y);
            return;
        }
        let mut rect = RECT::default();
        unsafe {
            let _ = GetClientRect(self.board_hwnd, &mut rect);
        }
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w <= 0 || h <= 0 {
            return;
        }
        let layout = Layout::new(w, h, self.dpi);
        let scale = layout.scale;
        let mut pt = POINT { x: evt.x, y: evt.y };
        unsafe {
            let _ = ScreenToClient(self.board_hwnd, &mut pt);
        }
        let cx = pt.x as f32;
        let cy = pt.y as f32;

        if evt.kind == MouseKind::RightDown {
            if let Some(h_hit) = hit_test_header(&layout, &self.board, cx, cy) {
                match h_hit {
                    Hit::HeaderCountdown(id) | Hit::HeaderCountdownClose(id) => {
                        self.open_countdown_options_popup(&id, POINT { x: evt.x, y: evt.y });
                        return;
                    }
                    Hit::HeaderWorkspaceTab(ws_id) => {
                        self.open_workspace_popup(&ws_id, POINT { x: evt.x, y: evt.y });
                        return;
                    }
                    Hit::HeaderPomodoro => {
                        self.reset_pomodoro();
                        return;
                    }
                    _ => {}
                }
            }
            if self.view == BoardView::Active {
                match hit_test_pin_with(
                    &layout,
                    &self.board,
                    cx,
                    cy,
                    self.show_archived,
                    &self.note_scrolls,
                    self.active_tag_filter.as_deref(),
                ) {
                    Some(
                        Hit::NoteBody(id)
                        | Hit::NoteChecklistItem(id, _)
                        | Hit::NoteResize(id, _)
                        | Hit::NoteMenu(id)
                        | Hit::NotePinToggle(id)
                        | Hit::NoteMarkDone(id)
                        | Hit::NoteMinimize(id)
                        | Hit::NoteArchive(id)
                        | Hit::NoteClose(id)
                        | Hit::MinimizedRestoreNote(id),
                    ) => {
                        self.open_note_options_popup(&id, POINT { x: evt.x, y: evt.y });
                        return;
                    }
                    Some(
                        Hit::PhotoBody(id)
                        | Hit::PhotoResize(id, _)
                        | Hit::PhotoMenu(id)
                        | Hit::PhotoPinToggle(id)
                        | Hit::PhotoMinimize(id)
                        | Hit::PhotoArchive(id)
                        | Hit::PhotoClose(id)
                        | Hit::MinimizedRestorePhoto(id),
                    ) => {
                        self.open_photo_options_popup(&id, POINT { x: evt.x, y: evt.y });
                        return;
                    }
                    Some(
                        Hit::FolderBody(id)
                        | Hit::FolderResize(id, _)
                        | Hit::FolderMenu(id)
                        | Hit::FolderPinToggle(id)
                        | Hit::FolderMinimize(id)
                        | Hit::FolderArchive(id)
                        | Hit::FolderClose(id)
                        | Hit::FolderOpen(id)
                        | Hit::MinimizedRestoreFolder(id),
                    ) => {
                        self.open_folder_options_popup(&id, POINT { x: evt.x, y: evt.y });
                        return;
                    }
                    Some(Hit::MinimizedRestoreCountdown(id)) => {
                        self.open_countdown_options_popup(&id, POINT { x: evt.x, y: evt.y });
                        return;
                    }
                    Some(Hit::MinFolderToggle(id))
                    | Some(Hit::MinFolderMenu(id))
                    | Some(Hit::MinFolderBody(id)) => {
                        self.open_min_folder_options_popup(&id, POINT { x: evt.x, y: evt.y });
                        return;
                    }
                    Some(
                        Hit::LeetCodeToggleCollapse
                        | Hit::LeetCodeRefresh
                        | Hit::LeetCodeMenu
                        | Hit::LeetCodeSetUser
                        | Hit::LeetCodeDailyLink
                        | Hit::LeetCodeCard,
                    ) => {
                        self.open_leetcode_options_popup(POINT { x: evt.x, y: evt.y });
                        return;
                    }
                    _ => {}
                }
                if let Some(
                    Hit::TaskRow(id)
                    | Hit::TaskClock(id)
                    | Hit::TaskStatusToggle(id)
                    | Hit::TaskCheckbox(id)
                    | Hit::TaskPinToggle(id)
                    | Hit::TaskArchive(id),
                ) = hit_test_task_scrolled(
                    &layout,
                    &self.board,
                    cx,
                    cy,
                    self.show_archived,
                    self.task_scroll,
                ) {
                    self.open_task_options_popup(&id, POINT { x: evt.x, y: evt.y });
                    return;
                }
            }
        }

        if let MouseKind::Wheel { delta } = evt.kind {
            if self.interaction == Interaction::Idle {
                let step = -(delta as f32 / 120.0) * 36.0 * scale;
                if self.view == BoardView::Archives {
                    let t_col = layout.archive_tasks_column_rect();
                    if cx >= t_col.left && cx <= t_col.right && cy >= t_col.top && cy <= t_col.bottom
                    {
                        let (_, max_s) = layout.archive_task_rows_scrolled(&self.board, 0.0);
                        if max_s > 1.0 {
                            self.archive_task_scroll = (self.archive_task_scroll + step).clamp(0.0, max_s);
                            self.invalidate();
                        }
                        return;
                    }
                    let n_col = layout.archive_notes_column_rect();
                    if cx >= n_col.left && cx <= n_col.right && cy >= n_col.top && cy <= n_col.bottom
                    {
                        let total_cards = self.board.notes.iter().filter(|n| n.archived).count()
                            + self.board.photos.iter().filter(|p| p.archived).count()
                            + self.board.folders.iter().filter(|f| f.archived).count()
                            + self.board.countdowns.iter().filter(|c| c.archived).count();
                        let max_s = layout.archive_cards_max_scroll(total_cards);
                        if max_s > 1.0 {
                            self.archive_card_scroll = (self.archive_card_scroll + step).clamp(0.0, max_s);
                            self.invalidate();
                        }
                        return;
                    }
                } else {
                    let t_col = layout.task_column_rect();
                    if cx >= t_col.left && cx <= t_col.right && cy >= t_col.top && cy <= t_col.bottom
                    {
                        let (_, max_s) =
                            layout.task_row_rects_scrolled(&self.board, self.show_archived, 0.0);
                        if max_s > 1.0 {
                            self.task_scroll = (self.task_scroll + step).clamp(0.0, max_s);
                            self.invalidate();
                        }
                        return;
                    }
                    match hit_test_pin_with(
                        &layout,
                        &self.board,
                        cx,
                        cy,
                        self.show_archived,
                        &self.note_scrolls,
                        self.active_tag_filter.as_deref(),
                    ) {
                        Some(
                            Hit::NoteBody(id)
                            | Hit::NoteChecklistItem(id, _)
                            | Hit::NoteResize(id, _)
                            | Hit::NoteMenu(id)
                            | Hit::NotePinToggle(id)
                            | Hit::NoteMarkDone(id)
                            | Hit::NoteMinimize(id)
                            | Hit::NoteArchive(id)
                            | Hit::NoteClose(id),
                        ) => {
                            if let Some(note) = self.board.notes.iter().find(|n| n.id == id) {
                                let max_s = layout.note_max_scroll(note);
                                if max_s > 1.0 {
                                    let cur = self.note_scrolls.get(&id).copied().unwrap_or(0.0);
                                    let next = (cur + step).clamp(0.0, max_s);
                                    self.note_scrolls.insert(id, next);
                                    unsafe {
                                        let _ = InvalidateRect(self.board_hwnd, None, BOOL(0));
                                    }
                                }
                            }
                            return;
                        }
                        _ => {}
                    }
                }
            }
        }

        let current = self.interaction.clone();
        match current {
            Interaction::Idle => match evt.kind {
                MouseKind::LeftDown => {
                    let dbl_ms = unsafe { GetDoubleClickTime() };
                    let is_dbl = self.last_left_down.map_or(false, |(t, px, py)| {
                        evt.timestamp.wrapping_sub(t) <= dbl_ms
                            && (evt.x - px).abs() <= 5
                            && (evt.y - py).abs() <= 5
                    });

                    if let Some(h_hit) = hit_test_header(&layout, &self.board, cx, cy) {
                        self.last_left_down = None;
                        match h_hit {
                            Hit::HeaderAddNote => {
                                self.push_undo();
                                self.view = BoardView::Active;
                                self.active_tag_filter = None;
                                let id = self.board.add_note("New note".to_string(), None);
                                self.invalidate();
                                self.schedule_save();
                                self.open_note_editor(&id);
                            }
                            Hit::HeaderAddTask => {
                                self.push_undo();
                                self.view = BoardView::Active;
                                let id = self.board.add_task("New task".to_string());
                                self.invalidate();
                                self.schedule_save();
                                self.open_task_editor(&id, false);
                            }
                            Hit::HeaderAddPhoto => {
                                self.view = BoardView::Active;
                                self.active_tag_filter = None;
                                self.add_photo_via_picker(None);
                            }
                            Hit::HeaderAddFolder => {
                                self.view = BoardView::Active;
                                self.active_tag_filter = None;
                                self.add_folder_via_picker(None);
                            }
                            Hit::HeaderAddCountdown => {
                                self.view = BoardView::Active;
                                self.open_countdown_editor(None);
                            }
                            Hit::HeaderPomodoro => {
                                self.toggle_pomodoro();
                            }
                            Hit::HeaderSearch => {
                                self.open_quick_search();
                            }
                            Hit::HeaderToggleArchives => {
                                self.close_options_popup();
                                self.view = match self.view {
                                    BoardView::Active => BoardView::Archives,
                                    BoardView::Archives => BoardView::Active,
                                };
                                self.invalidate();
                            }
                            Hit::HeaderCountdown(id) => {
                                self.open_countdown_editor(Some(&id));
                            }
                            Hit::HeaderCountdownClose(id) => {
                                self.push_undo();
                                self.board.delete_countdown(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::HeaderCountdownOverflow => {
                                self.open_countdown_overflow_popup(POINT {
                                    x: evt.x - 160,
                                    y: evt.y + 12,
                                });
                            }
                            Hit::HeaderWorkspaceTab(ws_id) => {
                                if self.board.switch_workspace(&ws_id) {
                                    self.task_scroll = 0.0;
                                    self.archive_task_scroll = 0.0;
                                    self.archive_card_scroll = 0.0;
                                    self.note_scrolls.clear();
                                    self.active_tag_filter = None;
                                    self.view = BoardView::Active;
                                    self.invalidate();
                                    self.schedule_save();
                                }
                            }
                            Hit::HeaderAddWorkspace => {
                                self.open_workspace_editor(None);
                            }
                            _ => {}
                        }
                        return;
                    }

                    if self.view == BoardView::Archives {
                        if let Some(hit) = hit_test_archives_scrolled(
                            &layout,
                            &self.board,
                            cx,
                            cy,
                            self.archive_task_scroll,
                            self.archive_card_scroll,
                        ) {
                            match hit {
                                Hit::ArchiveCompletedTasks => {
                                    self.push_undo();
                                    if self.board.archive_completed_tasks() > 0 {
                                        self.invalidate();
                                        self.schedule_save();
                                    }
                                }
                                Hit::TaskRestore(id) => {
                                    self.push_undo();
                                    if let Some(t) =
                                        self.board.tasks.iter_mut().find(|t| t.id == id)
                                    {
                                        if t.archived {
                                            t.archived = false;
                                        } else {
                                            t.set_status(TaskStatus::NotStarted);
                                        }
                                        self.invalidate();
                                        self.schedule_save();
                                    }
                                }
                                Hit::TaskClose(id) => {
                                    self.push_undo();
                                    self.board.delete_task(&id);
                                    self.invalidate();
                                    self.schedule_save();
                                }
                                Hit::NoteArchive(id) => {
                                    self.push_undo();
                                    self.board.set_archived(&id, false);
                                    self.invalidate();
                                    self.schedule_save();
                                }
                                Hit::NoteClose(id) => {
                                    self.push_undo();
                                    self.board.delete_note(&id);
                                    if let Some(r) = &mut self.renderer {
                                        r.prune_image_cache(&self.board);
                                    }
                                    self.invalidate();
                                    self.schedule_save();
                                }
                                Hit::PhotoArchive(id) => {
                                    self.push_undo();
                                    self.board.set_photo_archived(&id, false);
                                    self.invalidate();
                                    self.schedule_save();
                                }
                                Hit::PhotoClose(id) => {
                                    self.push_undo();
                                    self.board.delete_photo(&id);
                                    if let Some(r) = &mut self.renderer {
                                        r.prune_image_cache(&self.board);
                                    }
                                    self.invalidate();
                                    self.schedule_save();
                                }
                                Hit::FolderArchive(id) => {
                                    self.push_undo();
                                    self.board.set_folder_archived(&id, false);
                                    self.invalidate();
                                    self.schedule_save();
                                }
                                Hit::FolderClose(id) => {
                                    self.push_undo();
                                    self.board.delete_folder(&id);
                                    self.invalidate();
                                    self.schedule_save();
                                }
                                Hit::HeaderCountdownArchive(id) => {
                                    self.push_undo();
                                    self.board.set_countdown_archived(&id, false);
                                    self.invalidate();
                                    self.schedule_save();
                                }
                                Hit::HeaderCountdownClose(id) => {
                                    self.push_undo();
                                    self.board.delete_countdown(&id);
                                    self.invalidate();
                                    self.schedule_save();
                                }
                                _ => {}
                            }
                        }
                        return;
                    }

                    if let Some(hit) = hit_test_pin_with(
                        &layout,
                        &self.board,
                        cx,
                        cy,
                        self.show_archived,
                        &self.note_scrolls,
                        self.active_tag_filter.as_deref(),
                    ) {
                        match hit {
                            Hit::PinTagFilter(tag) => {
                                self.active_tag_filter = tag;
                                self.invalidate();
                            }
                            Hit::NoteChecklistItem(id, line_idx) => {
                                self.push_undo();
                                if self.board.toggle_note_checklist_line(&id, line_idx) {
                                    self.invalidate();
                                    self.schedule_save();
                                }
                            }
                            Hit::NoteClose(id) | Hit::MinimizedCloseNote(id) => {
                                self.push_undo();
                                self.board.delete_note(&id);
                                if let Some(r) = &mut self.renderer {
                                    r.prune_image_cache(&self.board);
                                }
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::NoteArchive(id) => {
                                self.push_undo();
                                self.board.toggle_archived(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::NoteMinimize(id) | Hit::MinimizedRestoreNote(id) => {
                                self.push_undo();
                                self.board.toggle_minimized(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::NotePinToggle(id) => {
                                self.push_undo();
                                self.board.toggle_pinned(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::NoteMarkDone(id) => {
                                self.push_undo();
                                self.board.toggle_note_done(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::NoteMenu(id) => {
                                self.board.bump_z(&id);
                                self.invalidate();
                                self.open_note_options_popup(
                                    &id,
                                    POINT {
                                        x: evt.x - 180,
                                        y: evt.y + 14,
                                    },
                                );
                            }
                            Hit::NoteResize(id, edge) => {
                                self.last_left_down = None;
                                if let Some(n) = self.board.notes.iter().find(|n| n.id == id).cloned()
                                {
                                    self.push_undo();
                                    self.hovered_resize = Some((id.clone(), edge));
                                    self.sync_resize_cursor(Some(edge), evt.x, evt.y);
                                    self.set_interaction(Interaction::ResizingNote {
                                        id,
                                        edge,
                                        start_note_x: n.x,
                                        start_note_y: n.y,
                                        start_w: n.w,
                                        start_h: n.h,
                                        start_x: evt.x,
                                        start_y: evt.y,
                                    });
                                }
                            }
                            Hit::NoteBody(id) => {
                                self.board.bump_z(&id);
                                if is_dbl {
                                    self.last_left_down = None;
                                    self.set_interaction(Interaction::Idle);
                                    self.invalidate();
                                    let focus_body = self
                                        .board
                                        .notes
                                        .iter()
                                        .find(|n| n.id == id)
                                        .map(|n| cy >= layout.note_body_viewport(n).top)
                                        .unwrap_or(false);
                                    self.open_note_editor_at(&id, focus_body);
                                    return;
                                }
                                self.last_left_down = Some((evt.timestamp, evt.x, evt.y));
                                if let Some(n) = self.board.notes.iter().find(|n| n.id == id) {
                                    let offset_x = cx - n.x * scale;
                                    let offset_y = cy - n.y * scale;
                                    self.set_interaction(Interaction::PressedNote {
                                        id: id.clone(),
                                        offset_x,
                                        offset_y,
                                        start_x: evt.x,
                                        start_y: evt.y,
                                    });
                                    self.invalidate();
                                    self.schedule_save();
                                }
                            }
                            Hit::PhotoClose(id) | Hit::MinimizedClosePhoto(id) => {
                                self.push_undo();
                                self.board.delete_photo(&id);
                                if let Some(r) = &mut self.renderer {
                                    r.prune_image_cache(&self.board);
                                }
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::PhotoArchive(id) => {
                                self.push_undo();
                                self.board.toggle_photo_archived(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::PhotoMinimize(id) | Hit::MinimizedRestorePhoto(id) => {
                                self.push_undo();
                                self.board.toggle_photo_minimized(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::PhotoMenu(id) => {
                                self.board.bump_photo_z(&id);
                                self.invalidate();
                                self.open_photo_options_popup(
                                    &id,
                                    POINT {
                                        x: evt.x - 180,
                                        y: evt.y + 14,
                                    },
                                );
                            }
                            Hit::PhotoResize(id, edge) => {
                                self.last_left_down = None;
                                if let Some(p) =
                                    self.board.photos.iter().find(|p| p.id == id).cloned()
                                {
                                    self.push_undo();
                                    self.hovered_resize = Some((id.clone(), edge));
                                    self.sync_resize_cursor(Some(edge), evt.x, evt.y);
                                    self.set_interaction(Interaction::ResizingPhoto {
                                        id,
                                        edge,
                                        start_item_x: p.x,
                                        start_item_y: p.y,
                                        start_w: p.w,
                                        start_h: p.h,
                                        start_x: evt.x,
                                        start_y: evt.y,
                                    });
                                }
                            }
                            Hit::PhotoPinToggle(id) => {
                                self.push_undo();
                                self.board.toggle_photo_pinned(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::PhotoBody(id) => {
                                self.board.bump_photo_z(&id);
                                if is_dbl {
                                    self.last_left_down = None;
                                    self.set_interaction(Interaction::Idle);
                                    self.invalidate();
                                    self.open_photo_editor(&id);
                                    return;
                                }
                                self.last_left_down = Some((evt.timestamp, evt.x, evt.y));
                                if let Some(p) = self.board.photos.iter().find(|p| p.id == id) {
                                    let offset_x = cx - p.x * scale;
                                    let offset_y = cy - p.y * scale;
                                    self.set_interaction(Interaction::PressedPhoto {
                                        id: id.clone(),
                                        offset_x,
                                        offset_y,
                                        start_x: evt.x,
                                        start_y: evt.y,
                                    });
                                    self.invalidate();
                                    self.schedule_save();
                                }
                            }
                            Hit::FolderClose(id) | Hit::MinimizedCloseFolder(id) => {
                                self.push_undo();
                                self.board.delete_folder(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::FolderArchive(id) => {
                                self.push_undo();
                                self.board.toggle_folder_archived(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::FolderMinimize(id) | Hit::MinimizedRestoreFolder(id) => {
                                self.push_undo();
                                self.board.toggle_folder_minimized(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::FolderMenu(id) => {
                                self.board.bump_folder_z(&id);
                                self.invalidate();
                                self.open_folder_options_popup(
                                    &id,
                                    POINT {
                                        x: evt.x - 180,
                                        y: evt.y + 14,
                                    },
                                );
                            }
                            Hit::FolderPinToggle(id) => {
                                self.push_undo();
                                self.board.toggle_folder_pinned(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::MinRackAddFolder => {
                                self.open_min_folder_editor(None);
                            }
                            Hit::MinFolderToggle(id) => {
                                self.push_undo();
                                self.board.toggle_min_folder_expanded(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::MinFolderMenu(id) => {
                                self.open_min_folder_options_popup(
                                    &id,
                                    POINT {
                                        x: evt.x - 180,
                                        y: evt.y + 14,
                                    },
                                );
                            }
                            Hit::MinFolderBody(id) => {
                                let rl = layout.build_rack_layout(&self.board);
                                if let Some(b) = rl
                                    .blocks
                                    .iter()
                                    .find(|b| b.folder_id.as_deref() == Some(id.as_str()))
                                {
                                    self.set_interaction(Interaction::PressedMinFolder {
                                        id: id.clone(),
                                        offset_x: cx - b.rect.left,
                                        offset_y: cy - b.rect.top,
                                        start_x: evt.x,
                                        start_y: evt.y,
                                    });
                                }
                            }
                            Hit::FolderOpen(id) => {
                                self.open_folder_path(&id);
                            }
                            Hit::LeetCodeToggleCollapse => {
                                self.last_left_down = None;
                                self.board.leetcode_collapsed = !self.board.leetcode_collapsed;
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::LeetCodeRefresh => {
                                self.last_left_down = None;
                                self.trigger_leetcode_fetch(true);
                            }
                            Hit::LeetCodeMenu => {
                                self.last_left_down = None;
                                self.open_leetcode_options_popup(POINT {
                                    x: evt.x - 180,
                                    y: evt.y + 14,
                                });
                            }
                            Hit::LeetCodeSetUser => {
                                self.last_left_down = None;
                                self.open_leetcode_username_editor();
                            }
                            Hit::LeetCodeDailyLink => {
                                self.last_left_down = None;
                                self.open_leetcode_daily();
                            }
                            Hit::FolderResize(id, edge) => {
                                self.last_left_down = None;
                                if let Some(f) =
                                    self.board.folders.iter().find(|f| f.id == id).cloned()
                                {
                                    self.push_undo();
                                    self.hovered_resize = Some((id.clone(), edge));
                                    self.sync_resize_cursor(Some(edge), evt.x, evt.y);
                                    self.set_interaction(Interaction::ResizingFolder {
                                        id,
                                        edge,
                                        start_item_x: f.x,
                                        start_item_y: f.y,
                                        start_w: f.w,
                                        start_h: f.h,
                                        start_x: evt.x,
                                        start_y: evt.y,
                                    });
                                }
                            }
                            Hit::FolderBody(id) => {
                                self.board.bump_folder_z(&id);
                                if is_dbl {
                                    self.last_left_down = None;
                                    self.set_interaction(Interaction::Idle);
                                    self.invalidate();
                                    self.open_folder_path(&id);
                                    return;
                                }
                                self.last_left_down = Some((evt.timestamp, evt.x, evt.y));
                                if let Some(f) = self.board.folders.iter().find(|f| f.id == id) {
                                    let offset_x = cx - f.x * scale;
                                    let offset_y = cy - f.y * scale;
                                    self.set_interaction(Interaction::PressedFolder {
                                        id: id.clone(),
                                        offset_x,
                                        offset_y,
                                        start_x: evt.x,
                                        start_y: evt.y,
                                    });
                                    self.invalidate();
                                    self.schedule_save();
                                }
                            }
                            Hit::MinimizedCloseCountdown(id) => {
                                self.push_undo();
                                self.board.delete_countdown(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::MinimizedRestoreCountdown(id) => {
                                self.push_undo();
                                self.board.toggle_countdown_minimized(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            _ => {}
                        }
                    } else if let Some(hit) = hit_test_task_scrolled(
                        &layout,
                        &self.board,
                        cx,
                        cy,
                        self.show_archived,
                        self.task_scroll,
                    ) {
                        match hit {
                            Hit::TaskCheckbox(id) => {
                                self.push_undo();
                                self.board.toggle_task(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::TaskClock(id) => {
                                self.open_task_editor(&id, true);
                            }
                            Hit::TaskStatusToggle(id) => {
                                self.push_undo();
                                self.board.cycle_task_status(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::TaskPinToggle(id) => {
                                self.push_undo();
                                self.board.toggle_task_pinned(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::TaskArchive(id) => {
                                self.push_undo();
                                self.board.toggle_task_archived(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::TaskClose(id) => {
                                self.push_undo();
                                self.board.delete_task(&id);
                                self.invalidate();
                                self.schedule_save();
                            }
                            Hit::TaskRow(id) => {
                                if is_dbl {
                                    self.last_left_down = None;
                                    self.open_task_editor(&id, false);
                                    return;
                                }
                                self.last_left_down = Some((evt.timestamp, evt.x, evt.y));
                            }
                            _ => {
                                self.last_left_down = None;
                            }
                        }
                    } else {
                        self.last_left_down = None;
                    }
                }
                MouseKind::Move if self.view == BoardView::Active => {
                    let next_hover = match hit_test_pin_with(
                        &layout,
                        &self.board,
                        cx,
                        cy,
                        self.show_archived,
                        &self.note_scrolls,
                        self.active_tag_filter.as_deref(),
                    ) {
                        Some(Hit::NoteResize(id, edge))
                        | Some(Hit::PhotoResize(id, edge))
                        | Some(Hit::FolderResize(id, edge)) => Some((id, edge)),
                        _ => None,
                    };
                    self.hovered_resize = next_hover;
                    self.sync_resize_cursor(
                        self.hovered_resize.as_ref().map(|(_, e)| *e),
                        evt.x,
                        evt.y,
                    );
                }
                _ => {}
            },
            Interaction::PressedNote {
                id,
                offset_x,
                offset_y,
                start_x,
                start_y,
            } => match evt.kind {
                MouseKind::Move => {
                    if input::movement_threshold_exceeded(start_x, start_y, evt.x, evt.y, scale) {
                        self.push_undo();
                        self.set_interaction(Interaction::DraggingNote {
                            id: id.clone(),
                            offset_x,
                            offset_y,
                        });
                    }
                }
                MouseKind::LeftUp => {
                    self.set_interaction(Interaction::Idle);
                    self.invalidate();
                }
                _ => {}
            },
            Interaction::DraggingNote {
                id,
                offset_x,
                offset_y,
            } => match evt.kind {
                MouseKind::Move => {
                    let shift_down =
                        unsafe { (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
                    let snap = self.board.snap_to_grid || shift_down;
                    let new_x = snap_coord((cx - offset_x) / scale, snap);
                    let new_y = snap_coord((cy - offset_y) / scale, snap);
                    let pb = layout.pinboard_rect();
                    let note = self.board.notes.iter().find(|n| n.id == id).cloned();
                    if let Some(n) = note {
                        let min_x = pb.left / scale;
                        let min_y = pb.top / scale;
                        let max_x = pb.right / scale;
                        let max_y = pb.bottom / scale;
                        let cx2 = model::safe_clamp(new_x, min_x, max_x - n.w);
                        let cy2 = model::safe_clamp(new_y, min_y, max_y - n.h);
                        self.snap_guides = if snap { Some((cx2, cy2)) } else { None };
                        self.board.move_note(&id, cx2, cy2, None);
                    }
                    self.drop_highlight =
                        match render::hit_test_rack_drop(&layout, &self.board, cx, cy) {
                            Some(Some(fid)) => Some(DropHighlight::MinFolder(fid)),
                            Some(None) => Some(DropHighlight::Rack),
                            None => None,
                        };
                    self.invalidate();
                }
                MouseKind::LeftUp => {
                    if let Some(target_folder) =
                        render::hit_test_rack_drop(&layout, &self.board, cx, cy)
                    {
                        let pb = layout.pinboard_rect();
                        let safe_x = pb.left / scale + 28.0;
                        let safe_y = pb.top / scale + 28.0;
                        self.board.move_note(&id, safe_x, safe_y, None);
                        self.board.minimize_note_to_folder(&id, target_folder);
                    }
                    self.snap_guides = None;
                    self.drop_highlight = None;
                    self.set_interaction(Interaction::Idle);
                    self.schedule_save();
                    self.invalidate();
                }
                _ => {}
            },
            Interaction::ResizingNote {
                id,
                edge,
                start_note_x,
                start_note_y,
                start_w,
                start_h,
                start_x,
                start_y,
            } => match evt.kind {
                MouseKind::Move => {
                    let dx = (evt.x - start_x) as f32 / scale;
                    let dy = (evt.y - start_y) as f32 / scale;
                    let (nx, ny, nw, nh) = compute_resized_rect(
                        edge,
                        start_note_x,
                        start_note_y,
                        start_w,
                        start_h,
                        dx,
                        dy,
                        180.0,
                        110.0,
                        760.0,
                        620.0,
                    );
                    let pb = layout.pinboard_rect();
                    let (nx, ny, nw, nh) = clamp_resized_to_bounds(
                        nx,
                        ny,
                        nw,
                        nh,
                        180.0,
                        110.0,
                        pb.left / scale,
                        pb.top / scale,
                        pb.right / scale,
                        pb.bottom / scale,
                    );
                    self.board.set_note_rect(&id, nx, ny, nw, nh);
                    self.hovered_resize = Some((id, edge));
                    self.sync_resize_cursor(Some(edge), evt.x, evt.y);
                    self.invalidate();
                }
                MouseKind::LeftUp => {
                    self.set_interaction(Interaction::Idle);
                    self.hovered_resize = None;
                    self.sync_resize_cursor(None, evt.x, evt.y);
                    self.schedule_save();
                    self.invalidate();
                }
                _ => {}
            },
            Interaction::PressedPhoto {
                id,
                offset_x,
                offset_y,
                start_x,
                start_y,
            } => match evt.kind {
                MouseKind::Move => {
                    if input::movement_threshold_exceeded(start_x, start_y, evt.x, evt.y, scale) {
                        self.push_undo();
                        self.set_interaction(Interaction::DraggingPhoto {
                            id: id.clone(),
                            offset_x,
                            offset_y,
                        });
                    }
                }
                MouseKind::LeftUp => {
                    self.set_interaction(Interaction::Idle);
                    self.invalidate();
                }
                _ => {}
            },
            Interaction::DraggingPhoto {
                id,
                offset_x,
                offset_y,
            } => match evt.kind {
                MouseKind::Move => {
                    let shift_down =
                        unsafe { (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
                    let snap = self.board.snap_to_grid || shift_down;
                    let new_x = snap_coord((cx - offset_x) / scale, snap);
                    let new_y = snap_coord((cy - offset_y) / scale, snap);
                    let pb = layout.pinboard_rect();
                    let photo = self.board.photos.iter().find(|p| p.id == id).cloned();
                    if let Some(p) = photo {
                        let min_x = pb.left / scale;
                        let min_y = pb.top / scale;
                        let max_x = pb.right / scale;
                        let max_y = pb.bottom / scale;
                        let cx2 = model::safe_clamp(new_x, min_x, max_x - p.w);
                        let cy2 = model::safe_clamp(new_y, min_y, max_y - p.h);
                        self.snap_guides = if snap { Some((cx2, cy2)) } else { None };
                        self.board.move_photo(&id, cx2, cy2);
                    }
                    self.drop_highlight =
                        match render::hit_test_rack_drop(&layout, &self.board, cx, cy) {
                            Some(Some(fid)) => Some(DropHighlight::MinFolder(fid)),
                            Some(None) => Some(DropHighlight::Rack),
                            None => None,
                        };
                    self.invalidate();
                }
                MouseKind::LeftUp => {
                    if let Some(target_folder) =
                        render::hit_test_rack_drop(&layout, &self.board, cx, cy)
                    {
                        let pb = layout.pinboard_rect();
                        let safe_x = pb.left / scale + 28.0;
                        let safe_y = pb.top / scale + 28.0;
                        self.board.move_photo(&id, safe_x, safe_y);
                        self.board.minimize_photo_to_folder(&id, target_folder);
                    }
                    self.snap_guides = None;
                    self.drop_highlight = None;
                    self.set_interaction(Interaction::Idle);
                    self.schedule_save();
                    self.invalidate();
                }
                _ => {}
            },
            Interaction::ResizingPhoto {
                id,
                edge,
                start_item_x,
                start_item_y,
                start_w,
                start_h,
                start_x,
                start_y,
            } => match evt.kind {
                MouseKind::Move => {
                    let dx = (evt.x - start_x) as f32 / scale;
                    let dy = (evt.y - start_y) as f32 / scale;
                    let (nx, ny, nw, nh) = compute_resized_rect(
                        edge,
                        start_item_x,
                        start_item_y,
                        start_w,
                        start_h,
                        dx,
                        dy,
                        140.0,
                        120.0,
                        1200.0,
                        1000.0,
                    );
                    let pb = layout.pinboard_rect();
                    let (nx, ny, nw, nh) = clamp_resized_to_bounds(
                        nx,
                        ny,
                        nw,
                        nh,
                        140.0,
                        120.0,
                        pb.left / scale,
                        pb.top / scale,
                        pb.right / scale,
                        pb.bottom / scale,
                    );
                    self.board.set_photo_rect(&id, nx, ny, nw, nh);
                    self.hovered_resize = Some((id, edge));
                    self.sync_resize_cursor(Some(edge), evt.x, evt.y);
                    self.invalidate();
                }
                MouseKind::LeftUp => {
                    self.set_interaction(Interaction::Idle);
                    self.hovered_resize = None;
                    self.sync_resize_cursor(None, evt.x, evt.y);
                    self.schedule_save();
                    self.invalidate();
                }
                _ => {}
            },
            Interaction::PressedFolder {
                id,
                offset_x,
                offset_y,
                start_x,
                start_y,
            } => match evt.kind {
                MouseKind::Move => {
                    if input::movement_threshold_exceeded(start_x, start_y, evt.x, evt.y, scale) {
                        self.push_undo();
                        self.set_interaction(Interaction::DraggingFolder {
                            id: id.clone(),
                            offset_x,
                            offset_y,
                        });
                    }
                }
                MouseKind::LeftUp => {
                    self.set_interaction(Interaction::Idle);
                    self.invalidate();
                }
                _ => {}
            },
            Interaction::DraggingFolder {
                id,
                offset_x,
                offset_y,
            } => match evt.kind {
                MouseKind::Move => {
                    let shift_down =
                        unsafe { (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
                    let snap = self.board.snap_to_grid || shift_down;
                    let new_x = snap_coord((cx - offset_x) / scale, snap);
                    let new_y = snap_coord((cy - offset_y) / scale, snap);
                    let pb = layout.pinboard_rect();
                    let folder = self.board.folders.iter().find(|f| f.id == id).cloned();
                    if let Some(f) = folder {
                        let min_x = pb.left / scale;
                        let min_y = pb.top / scale;
                        let max_x = pb.right / scale;
                        let max_y = pb.bottom / scale;
                        let cx2 = model::safe_clamp(new_x, min_x, max_x - f.w);
                        let cy2 = model::safe_clamp(new_y, min_y, max_y - f.h);
                        self.snap_guides = if snap { Some((cx2, cy2)) } else { None };
                        self.board.move_folder(&id, cx2, cy2);
                    }
                    self.drop_highlight =
                        match render::hit_test_rack_drop(&layout, &self.board, cx, cy) {
                            Some(Some(fid)) => Some(DropHighlight::MinFolder(fid)),
                            Some(None) => Some(DropHighlight::Rack),
                            None => None,
                        };
                    self.invalidate();
                }
                MouseKind::LeftUp => {
                    if let Some(target_folder) =
                        render::hit_test_rack_drop(&layout, &self.board, cx, cy)
                    {
                        let pb = layout.pinboard_rect();
                        let safe_x = pb.left / scale + 28.0;
                        let safe_y = pb.top / scale + 28.0;
                        self.board.move_folder(&id, safe_x, safe_y);
                        self.board.minimize_folder_to_folder(&id, target_folder);
                    }
                    self.snap_guides = None;
                    self.drop_highlight = None;
                    self.set_interaction(Interaction::Idle);
                    self.schedule_save();
                    self.invalidate();
                }
                _ => {}
            },
            Interaction::ResizingFolder {
                id,
                edge,
                start_item_x,
                start_item_y,
                start_w,
                start_h,
                start_x,
                start_y,
            } => match evt.kind {
                MouseKind::Move => {
                    let dx = (evt.x - start_x) as f32 / scale;
                    let dy = (evt.y - start_y) as f32 / scale;
                    let (nx, ny, nw, nh) = compute_resized_rect(
                        edge,
                        start_item_x,
                        start_item_y,
                        start_w,
                        start_h,
                        dx,
                        dy,
                        200.0,
                        64.0,
                        900.0,
                        420.0,
                    );
                    let pb = layout.pinboard_rect();
                    let (nx, ny, nw, nh) = clamp_resized_to_bounds(
                        nx,
                        ny,
                        nw,
                        nh,
                        200.0,
                        64.0,
                        pb.left / scale,
                        pb.top / scale,
                        pb.right / scale,
                        pb.bottom / scale,
                    );
                    self.board.set_folder_rect(&id, nx, ny, nw, nh);
                    self.hovered_resize = Some((id, edge));
                    self.sync_resize_cursor(Some(edge), evt.x, evt.y);
                    self.invalidate();
                }
                MouseKind::LeftUp => {
                    self.set_interaction(Interaction::Idle);
                    self.hovered_resize = None;
                    self.sync_resize_cursor(None, evt.x, evt.y);
                    self.schedule_save();
                    self.invalidate();
                }
                _ => {}
            },
            Interaction::PressedMinFolder {
                id,
                offset_x,
                offset_y,
                start_x,
                start_y,
            } => match evt.kind {
                MouseKind::Move => {
                    if input::movement_threshold_exceeded(start_x, start_y, evt.x, evt.y, scale) {
                        self.push_undo();
                        self.set_interaction(Interaction::DraggingMinFolder {
                            id: id.clone(),
                            offset_x,
                            offset_y,
                        });
                    }
                }
                MouseKind::LeftUp => {
                    self.board.toggle_min_folder_expanded(&id);
                    self.set_interaction(Interaction::Idle);
                    self.invalidate();
                    self.schedule_save();
                }
                _ => {}
            },
            Interaction::DraggingMinFolder {
                id,
                offset_x,
                offset_y,
            } => match evt.kind {
                MouseKind::Move => {
                    let rl = layout.build_rack_layout(&self.board);
                    if let Some(block) = rl
                        .blocks
                        .iter()
                        .find(|b| b.folder_id.as_deref() == Some(id.as_str()))
                    {
                        let bw = (block.rect.right - block.rect.left) / scale;
                        let bh = (block.rect.bottom - block.rect.top) / scale;
                        let pb = layout.pinboard_rect();
                        let min_x = pb.left / scale;
                        let min_y = pb.top / scale;
                        let max_x = (pb.right / scale - bw).max(min_x);
                        let max_y = (pb.bottom / scale - bh).max(min_y);
                        let new_x = model::safe_clamp((cx - offset_x) / scale, min_x, max_x);
                        let new_y = model::safe_clamp((cy - offset_y) / scale, min_y, max_y);
                        self.board.move_min_folder(&id, new_x, new_y);
                        self.invalidate();
                    }
                }
                MouseKind::LeftUp => {
                    self.set_interaction(Interaction::Idle);
                    self.schedule_save();
                    self.invalidate();
                }
                _ => {}
            },
        }
    }
    fn close_options_popup(&mut self) {
        if let Some(hwnd) = self.popup_hwnd.take() {
            unsafe {
                if IsWindow(hwnd).as_bool() {
                    let _ = DestroyWindow(hwnd);
                }
            }
        }
        self.popup_rx = None;
        self.popup_tx = None;
    }
    fn open_note_options_popup(&mut self, id: &str, anchor: POINT) {
        self.close_options_popup();
        let Some(note) = self.board.notes.iter().find(|n| n.id == id).cloned() else {
            return;
        };
        let (tx, rx) = channel();
        let target = PopupTarget::Note {
            id: note.id,
            color: note.color,
            pinned: note.pinned,
            archived: note.archived,
            minimized: note.minimized,
            show_mark_done: note.show_mark_done,
            has_photo: note.image_path.is_some(),
        };
        if let Ok(hwnd) = popup::show_options_popup(
            self.board_hwnd,
            anchor,
            self.target_work_area(),
            target,
            tx.clone(),
        ) {
            self.popup_hwnd = Some(hwnd);
            self.popup_tx = Some(tx);
            self.popup_rx = Some(rx);
        }
    }
    fn open_photo_options_popup(&mut self, id: &str, anchor: POINT) {
        self.close_options_popup();
        let Some(photo) = self.board.photos.iter().find(|p| p.id == id).cloned() else {
            return;
        };
        let (tx, rx) = channel();
        let target = PopupTarget::Photo {
            id: photo.id,
            pinned: photo.pinned,
            archived: photo.archived,
            minimized: photo.minimized,
            frame_style: photo.frame_style,
        };
        if let Ok(hwnd) = popup::show_options_popup(
            self.board_hwnd,
            anchor,
            self.target_work_area(),
            target,
            tx.clone(),
        ) {
            self.popup_hwnd = Some(hwnd);
            self.popup_tx = Some(tx);
            self.popup_rx = Some(rx);
        }
    }
    fn open_folder_options_popup(&mut self, id: &str, anchor: POINT) {
        self.close_options_popup();
        let Some(folder) = self.board.folders.iter().find(|f| f.id == id).cloned() else {
            return;
        };
        let (tx, rx) = channel();
        let target = PopupTarget::Folder {
            id: folder.id,
            pinned: folder.pinned,
            archived: folder.archived,
            minimized: folder.minimized,
        };
        if let Ok(hwnd) = popup::show_options_popup(
            self.board_hwnd,
            anchor,
            self.target_work_area(),
            target,
            tx.clone(),
        ) {
            self.popup_hwnd = Some(hwnd);
            self.popup_tx = Some(tx);
            self.popup_rx = Some(rx);
        }
    }
    fn open_min_folder_options_popup(&mut self, id: &str, anchor: POINT) {
        self.close_options_popup();
        let Some(mf) = self.board.min_folders.iter().find(|m| m.id == id).cloned() else {
            return;
        };
        let (tx, rx) = channel();
        let target = PopupTarget::MinFolder {
            id: mf.id,
            color: mf.color,
            expanded: mf.expanded,
        };
        if let Ok(hwnd) = popup::show_options_popup(
            self.board_hwnd,
            anchor,
            self.target_work_area(),
            target,
            tx.clone(),
        ) {
            self.popup_hwnd = Some(hwnd);
            self.popup_tx = Some(tx);
            self.popup_rx = Some(rx);
        }
    }
    fn open_task_options_popup(&mut self, id: &str, anchor: POINT) {
        self.close_options_popup();
        let Some(task) = self.board.tasks.iter().find(|t| t.id == id).cloned() else {
            return;
        };
        let (tx, rx) = channel();
        let target = PopupTarget::Task {
            id: task.id.clone(),
            status: task.effective_status(),
            pinned: task.pinned,
            archived: task.archived,
        };
        if let Ok(hwnd) = popup::show_options_popup(
            self.board_hwnd,
            anchor,
            self.target_work_area(),
            target,
            tx.clone(),
        ) {
            self.popup_hwnd = Some(hwnd);
            self.popup_tx = Some(tx);
            self.popup_rx = Some(rx);
        }
    }
    fn open_leetcode_options_popup(&mut self, anchor: POINT) {
        self.close_options_popup();
        let (tx, rx) = channel();
        let target = PopupTarget::LeetCode {
            username: self.board.leetcode_username.clone(),
            collapsed: self.board.leetcode_collapsed,
            has_daily: self
                .board
                .leetcode_cache
                .as_ref()
                .and_then(|c| c.daily.as_ref())
                .is_some(),
        };
        if let Ok(hwnd) = popup::show_options_popup(
            self.board_hwnd,
            anchor,
            self.target_work_area(),
            target,
            tx.clone(),
        ) {
            self.popup_hwnd = Some(hwnd);
            self.popup_tx = Some(tx);
            self.popup_rx = Some(rx);
        }
    }
    fn open_workspace_popup(&mut self, id: &str, anchor: POINT) {
        self.close_options_popup();
        let (tx, rx) = channel();
        let target = PopupTarget::Workspace {
            id: id.to_string(),
            can_delete: self.board.workspace_tabs().len() > 1,
        };
        if let Ok(hwnd) = popup::show_options_popup(
            self.board_hwnd,
            anchor,
            self.target_work_area(),
            target,
            tx.clone(),
        ) {
            self.popup_hwnd = Some(hwnd);
            self.popup_tx = Some(tx);
            self.popup_rx = Some(rx);
        }
    }
    fn open_countdown_overflow_popup(&mut self, anchor: POINT) {
        self.close_options_popup();
        let items: Vec<(String, String)> = self
            .board
            .countdowns
            .iter()
            .filter(|c| !c.archived && !c.minimized)
            .map(|c| (c.id.clone(), c.title.clone()))
            .collect();
        if items.is_empty() {
            return;
        }
        let (tx, rx) = channel();
        let target = PopupTarget::CountdownOverflow { items };
        if let Ok(hwnd) = popup::show_options_popup(
            self.board_hwnd,
            anchor,
            self.target_work_area(),
            target,
            tx.clone(),
        ) {
            self.popup_hwnd = Some(hwnd);
            self.popup_tx = Some(tx);
            self.popup_rx = Some(rx);
        }
    }
    fn open_leetcode_username_editor(&mut self) {
        if let Some(existing) = self.editor_hwnd {
            if unsafe { IsWindow(existing).as_bool() } {
                editor::focus_editor(existing);
                return;
            }
        }
        let (tx, rx) = channel();
        self.editor_tx = Some(tx.clone());
        self.editor_rx = Some(rx);
        let kind = EditorKind::LeetCodeUser {
            username: self.board.leetcode_username.clone().unwrap_or_default(),
        };
        if let Ok(hwnd) = editor::create_editor_window_for_board(
            self.board_hwnd,
            None,
            kind,
            tx,
            Some(self.target_work_area()),
        ) {
            self.editor_hwnd = Some(hwnd);
        }
    }
    fn open_url(&self, url: &str) {
        unsafe {
            let w = wide(url);
            let _ = ShellExecuteW(
                HWND(std::ptr::null_mut()),
                PCWSTR(wide("open").as_ptr()),
                PCWSTR(w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }
    fn open_leetcode_daily(&self) {
        if let Some(daily) = self
            .board
            .leetcode_cache
            .as_ref()
            .and_then(|c| c.daily.as_ref())
        {
            self.open_url(&daily.full_url());
        } else {
            self.open_url("https://leetcode.com/problemset/");
        }
    }
    fn trigger_leetcode_fetch(&mut self, force: bool) {
        if self.leetcode_loading || self.board_hwnd.0.is_null() {
            return;
        }
        let username = leetcode::normalize_username(
            self.board.leetcode_username.as_deref().unwrap_or(""),
        );
        if !force {
            let now_ts = chrono::Local::now().timestamp();
            let is_fresh = self
                .board
                .leetcode_cache
                .as_ref()
                .map_or(false, |c| !c.is_stale(now_ts, &username));
            if is_fresh {
                return;
            }
        }
        let (tx, rx) = channel();
        self.leetcode_rx = Some(rx);
        self.leetcode_loading = true;
        self.invalidate();
        leetcode::spawn_fetch(username, self.board_hwnd, tx);
    }
    fn poll_leetcode(&mut self) {
        let events: Vec<leetcode::LeetCodeFetchEvent> = if let Some(rx) = &self.leetcode_rx {
            rx.try_iter().collect()
        } else {
            Vec::new()
        };
        if events.is_empty() {
            return;
        }
        let cur_user = leetcode::normalize_username(
            self.board.leetcode_username.as_deref().unwrap_or(""),
        );
        let mut updated = false;
        for evt in events {
            self.leetcode_loading = false;
            if evt.request_username != cur_user {
                continue;
            }
            if let Some(snap) = evt.snapshot {
                self.board.leetcode_cache = Some(snap);
                self.schedule_save();
                updated = true;
            } else if let Some(err) = evt.error {
                if let Some(cache) = &mut self.board.leetcode_cache {
                    if cache.username.trim().eq_ignore_ascii_case(&cur_user) || cur_user.is_empty()
                    {
                        cache.last_error = Some(err);
                    } else {
                        self.board.leetcode_cache = Some(leetcode::LeetCodeSnapshot {
                            username: cur_user.clone(),
                            last_error: Some(err),
                            ..Default::default()
                        });
                    }
                } else {
                    self.board.leetcode_cache = Some(leetcode::LeetCodeSnapshot {
                        username: cur_user.clone(),
                        last_error: Some(err),
                        ..Default::default()
                    });
                }
                updated = true;
            }
        }
        if updated || !self.leetcode_loading {
            self.invalidate();
        }
    }
    fn open_countdown_options_popup(&mut self, id: &str, anchor: POINT) {
        self.close_options_popup();
        let Some(cd) = self.board.countdowns.iter().find(|c| c.id == id).cloned() else {
            return;
        };
        let (tx, rx) = channel();
        let target = PopupTarget::Countdown {
            id: cd.id,
            color: cd.color,
            pinned: cd.pinned,
            archived: cd.archived,
            minimized: cd.minimized,
        };
        if let Ok(hwnd) = popup::show_options_popup(
            self.board_hwnd,
            anchor,
            self.target_work_area(),
            target,
            tx.clone(),
        ) {
            self.popup_hwnd = Some(hwnd);
            self.popup_tx = Some(tx);
            self.popup_rx = Some(rx);
        }
    }
    fn poll_popup(&mut self) {
        let actions: Vec<PopupAction> = if let Some(rx) = &self.popup_rx {
            rx.try_iter().collect()
        } else {
            Vec::new()
        };
        for act in actions {
            match act {
                PopupAction::SetNoteColor { id, color } => {
                    self.push_undo();
                    self.board.change_note_color(&id, color);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::EditNote { id } => {
                    self.open_note_editor(&id);
                }
                PopupAction::EditNoteMeta { id } => {
                    self.open_note_meta_editor(&id);
                }
                PopupAction::AttachNotePhoto { id } => {
                    if let Some(path) = dragdrop::pick_image_file(HWND(std::ptr::null_mut())) {
                        self.push_undo();
                        if let Some(r) = &mut self.renderer {
                            r.invalidate_image(&path);
                        }
                        self.board.set_note_image(&id, Some(path));
                        self.invalidate();
                        self.schedule_save();
                    }
                }
                PopupAction::RemoveNotePhoto { id } => {
                    self.push_undo();
                    self.board.set_note_image(&id, None);
                    if let Some(r) = &mut self.renderer {
                        r.prune_image_cache(&self.board);
                    }
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::ToggleNotePin { id } => {
                    self.push_undo();
                    self.board.toggle_pinned(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::ToggleNoteMarkDoneBtn { id } => {
                    self.push_undo();
                    self.board.toggle_note_mark_done_button(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::BringNoteFront { id } => {
                    self.board.bump_z(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::ResetNoteGeometry { id } => {
                    self.push_undo();
                    self.board.reset_note_geometry(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::MinimizeNote { id } => {
                    self.push_undo();
                    self.board.toggle_minimized(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::ToggleNoteArchive { id } => {
                    self.push_undo();
                    self.board.toggle_archived(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::DeleteNote { id } => {
                    self.push_undo();
                    self.board.delete_note(&id);
                    if let Some(r) = &mut self.renderer {
                        r.prune_image_cache(&self.board);
                    }
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::EditPhoto { id } => {
                    self.open_photo_editor(&id);
                }
                PopupAction::ReplacePhoto { id } => {
                    if let Some(path) = dragdrop::pick_image_file(HWND(std::ptr::null_mut())) {
                        self.push_undo();
                        if let Some(r) = &mut self.renderer {
                            r.invalidate_image(&path);
                        }
                        if let Some(p) = self.board.photos.iter_mut().find(|p| p.id == id) {
                            p.path = path;
                            self.invalidate();
                            self.schedule_save();
                        }
                    }
                }
                PopupAction::SetPhotoStyle { id, style } => {
                    self.push_undo();
                    self.board.set_photo_style(&id, style);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::TogglePhotoTilt { id } => {
                    self.push_undo();
                    self.board.toggle_photo_tilt(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::TogglePhotoPin { id } => {
                    self.push_undo();
                    self.board.toggle_photo_pinned(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::BringPhotoFront { id } => {
                    self.board.bump_photo_z(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::MinimizePhoto { id } => {
                    self.push_undo();
                    self.board.toggle_photo_minimized(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::TogglePhotoArchive { id } => {
                    self.push_undo();
                    self.board.toggle_photo_archived(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::DeletePhoto { id } => {
                    self.push_undo();
                    self.board.delete_photo(&id);
                    if let Some(r) = &mut self.renderer {
                        r.prune_image_cache(&self.board);
                    }
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::OpenFolder { id } => {
                    self.open_folder_path(&id);
                }
                PopupAction::EditFolder { id } => {
                    self.open_folder_editor(&id);
                }
                PopupAction::ToggleFolderPin { id } => {
                    self.push_undo();
                    self.board.toggle_folder_pinned(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::BringFolderFront { id } => {
                    self.board.bump_folder_z(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::MinimizeFolder { id } => {
                    self.push_undo();
                    self.board.toggle_folder_minimized(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::ToggleFolderArchive { id } => {
                    self.push_undo();
                    self.board.toggle_folder_archived(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::DeleteFolder { id } => {
                    self.push_undo();
                    self.board.delete_folder(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::SetMinFolderColor { id, color } => {
                    self.push_undo();
                    if let Some(mf) = self.board.min_folders.iter_mut().find(|m| m.id == id) {
                        mf.color = color;
                        self.invalidate();
                        self.schedule_save();
                    }
                }
                PopupAction::RenameMinFolder { id } => {
                    self.open_min_folder_editor(Some(&id));
                }
                PopupAction::ToggleMinFolderExpanded { id } => {
                    self.push_undo();
                    self.board.toggle_min_folder_expanded(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::RestoreMinFolderItems { id } => {
                    self.push_undo();
                    self.board.restore_min_folder_items(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::DeleteMinFolder { id } => {
                    self.push_undo();
                    self.board.delete_min_folder(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::EditTask { id } => {
                    self.open_task_editor(&id, false);
                }
                PopupAction::SetTaskStatus { id, status } => {
                    self.push_undo();
                    self.board.set_task_status(&id, status);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::MoveTaskUp { id } => {
                    self.push_undo();
                    if self.board.move_task_relative(&id, -1) {
                        self.invalidate();
                        self.schedule_save();
                    }
                }
                PopupAction::MoveTaskDown { id } => {
                    self.push_undo();
                    if self.board.move_task_relative(&id, 1) {
                        self.invalidate();
                        self.schedule_save();
                    }
                }
                PopupAction::ToggleTaskPin { id } => {
                    self.push_undo();
                    self.board.toggle_task_pinned(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::ToggleTaskArchive { id } => {
                    self.push_undo();
                    self.board.toggle_task_archived(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::DeleteTask { id } => {
                    self.push_undo();
                    self.board.delete_task(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::SetCountdownColor { id, color } => {
                    self.push_undo();
                    self.board.change_countdown_color(&id, color);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::EditCountdown { id } => {
                    self.open_countdown_editor(Some(&id));
                }
                PopupAction::ToggleCountdownPin { id } => {
                    self.push_undo();
                    self.board.toggle_countdown_pinned(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::BringCountdownFront { id } => {
                    self.board.bump_countdown_z(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::MinimizeCountdown { id } => {
                    self.push_undo();
                    self.board.toggle_countdown_minimized(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::ToggleCountdownArchive { id } => {
                    self.push_undo();
                    self.board.toggle_countdown_archived(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::DeleteCountdown { id } => {
                    self.push_undo();
                    self.board.delete_countdown(&id);
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::SetLeetCodeUsername => {
                    self.open_leetcode_username_editor();
                }
                PopupAction::RefreshLeetCode => {
                    self.trigger_leetcode_fetch(true);
                }
                PopupAction::ToggleLeetCodeCollapse => {
                    self.board.leetcode_collapsed = !self.board.leetcode_collapsed;
                    self.invalidate();
                    self.schedule_save();
                }
                PopupAction::OpenLeetCodeDaily => {
                    self.open_leetcode_daily();
                }
                PopupAction::OpenLeetCodeProfile => {
                    if let Some(u) = self
                        .board
                        .leetcode_username
                        .as_deref()
                        .map(str::trim)
                        .filter(|u| !u.is_empty())
                    {
                        self.open_url(&format!("https://leetcode.com/u/{}/", u));
                    }
                }
                PopupAction::RenameWorkspace { id } => {
                    self.open_workspace_editor(Some(&id));
                }
                PopupAction::NewWorkspace => {
                    self.open_workspace_editor(None);
                }
                PopupAction::DeleteWorkspace { id } => {
                    self.push_undo();
                    if self.board.delete_workspace(&id) {
                        self.task_scroll = 0.0;
                        self.archive_task_scroll = 0.0;
                        self.archive_card_scroll = 0.0;
                        self.note_scrolls.clear();
                        self.active_tag_filter = None;
                        self.invalidate();
                        self.schedule_save();
                    }
                }
                PopupAction::AboutCore => {
                    self.show_core_about();
                }
                // Pro-only widget actions (cfg `pro-ui`): unreachable in the
                // Core binary (widget cards never hit-test without `pro-ui`);
                // handled by `apps/deskboard-pro`.
                #[cfg(feature = "pro-ui")]
                PopupAction::ConfigureWidget { .. }
                | PopupAction::DuplicateWidget { .. }
                | PopupAction::DeleteWidget { .. } => {}
            }
        }
    }
    fn add_photo_via_picker(&mut self, pos: Option<(f32, f32)>) {
        if let Some(path) = dragdrop::pick_image_file(HWND(std::ptr::null_mut())) {
            self.push_undo();
            if let Some(r) = &mut self.renderer {
                r.invalidate_image(&path);
            }
            self.board.add_photo(path, pos);
            self.invalidate();
            self.schedule_save();
        }
    }
    fn add_folder_via_picker(&mut self, pos: Option<(f32, f32)>) {
        if let Some(path) = dragdrop::pick_folder(HWND(std::ptr::null_mut())) {
            self.push_undo();
            self.board.add_folder(path, pos);
            self.invalidate();
            self.schedule_save();
        }
    }
    fn show_core_about(&self) {
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};
        let text = wide(
            "DeskBoard Core\r\nMIT open-source edition\r\n\r\nNotes, checklists, tasks, photos and Archives.\r\n\r\nUnlock folders, workspaces, themes, Pomodoro and live widgets with DeskBoard Pro.",
        );
        let caption = wide("About DeskBoard Core");
        unsafe {
            MessageBoxW(
                self.board_hwnd,
                PCWSTR(text.as_ptr()),
                PCWSTR(caption.as_ptr()),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }
    fn open_folder_path(&self, id: &str) {
        if let Some(folder) = self.board.folders.iter().find(|f| f.id == id) {
            unsafe {
                let w = wide(&folder.path);
                let _ = ShellExecuteW(
                    HWND(std::ptr::null_mut()),
                    PCWSTR(wide("open").as_ptr()),
                    PCWSTR(w.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                );
            }
        }
    }
    fn pinboard_screen_rect(&self) -> Option<RECT> {
        let mut rect = RECT::default();
        unsafe {
            if GetClientRect(self.board_hwnd, &mut rect).is_err() {
                return None;
            }
        }
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w <= 0 || h <= 0 {
            return None;
        }
        let layout = Layout::new(w, h, self.dpi);
        let pb = layout.pinboard_rect();
        let mut tl = POINT {
            x: pb.left.floor() as i32,
            y: pb.top.floor() as i32,
        };
        let mut br = POINT {
            x: pb.right.ceil() as i32,
            y: pb.bottom.ceil() as i32,
        };
        unsafe {
            let _ = ClientToScreen(self.board_hwnd, &mut tl);
            let _ = ClientToScreen(self.board_hwnd, &mut br);
        }
        Some(RECT {
            left: tl.x,
            top: tl.y,
            right: br.x,
            bottom: br.y,
        })
    }
    fn end_drag_overlay(&mut self) {
        self.external_drag_active = false;
        self.drop_overlay_shown = false;
        if self.drop_highlight.take().is_some() {
            self.invalidate();
        }
        if let Some(dm) = &self.drop_mgr {
            dm.hide_all();
        }
        unsafe {
            let _ = KillTimer(self.board_hwnd, self.drop_watchdog_timer_id);
        }
    }
    fn poll_dragdrop(&mut self) {
        let events: Vec<DropEvent> = if let Some(rx) = &self.drop_rx {
            rx.try_iter().collect()
        } else {
            Vec::new()
        };
        for evt in events {
            match evt {
                DropEvent::ExternalDragStarted => {
                    if self.view == BoardView::Active {
                        self.external_drag_active = true;
                        unsafe {
                            SetTimer(self.board_hwnd, self.drop_watchdog_timer_id, 150, None);
                        }
                    }
                }
                DropEvent::ShellDragStarted => {
                    if self.view == BoardView::Active && !self.paused {
                        let wa = self.target_work_area();
                        let pb_screen = self.pinboard_screen_rect().unwrap_or(wa);
                        if let Some(dm) = &self.drop_mgr {
                            dm.show_full_overlay(pb_screen);
                            dm.show_pill_dock(wa);
                        }
                        self.drop_overlay_shown = true;
                        unsafe {
                            SetTimer(self.board_hwnd, self.drop_watchdog_timer_id, 150, None);
                        }
                    }
                }
                DropEvent::DragEnded | DropEvent::DragLeave => {
                    if matches!(evt, DropEvent::DragEnded) {
                        self.end_drag_overlay();
                    } else if self.drop_highlight.take().is_some() {
                        self.invalidate();
                    }
                }
                DropEvent::DragMove { x, y } => {
                    let mut rect = RECT::default();
                    unsafe {
                        let _ = GetClientRect(self.board_hwnd, &mut rect);
                    }
                    let w = rect.right - rect.left;
                    let h = rect.bottom - rect.top;
                    if w > 0 && h > 0 {
                        let layout = Layout::new(w, h, self.dpi);
                        let mut pt = POINT { x, y };
                        unsafe {
                            let _ = ScreenToClient(self.board_hwnd, &mut pt);
                        }
                        let new_hl = match hit_test_pin_with(
                            &layout,
                            &self.board,
                            pt.x as f32,
                            pt.y as f32,
                            self.show_archived,
                            &self.note_scrolls,
                            self.active_tag_filter.as_deref(),
                        ) {
                            Some(
                                Hit::NoteBody(id)
                                | Hit::NoteResize(id, _)
                                | Hit::NoteMenu(id)
                                | Hit::NotePinToggle(id)
                                | Hit::NoteMarkDone(id)
                                | Hit::NoteMinimize(id)
                                | Hit::NoteArchive(id)
                                | Hit::NoteClose(id),
                            ) => Some(DropHighlight::Note(id)),
                            Some(
                                Hit::PhotoBody(id)
                                | Hit::PhotoResize(id, _)
                                | Hit::PhotoMenu(id)
                                | Hit::PhotoPinToggle(id)
                                | Hit::PhotoMinimize(id)
                                | Hit::PhotoArchive(id)
                                | Hit::PhotoClose(id),
                            ) => Some(DropHighlight::Photo(id)),
                            _ => Some(DropHighlight::Board),
                        };
                        if self.drop_highlight != new_hl {
                            self.drop_highlight = new_hl;
                            self.invalidate();
                        }
                    }
                }
                DropEvent::DropFiles { x, y, paths } => {
                    self.end_drag_overlay();
                    if paths.is_empty() {
                        continue;
                    }
                    let mut rect = RECT::default();
                    unsafe {
                        let _ = GetClientRect(self.board_hwnd, &mut rect);
                    }
                    let w = rect.right - rect.left;
                    let h = rect.bottom - rect.top;
                    if w <= 0 || h <= 0 {
                        continue;
                    }
                    let layout = Layout::new(w, h, self.dpi);
                    let scale = layout.scale;
                    let mut pt = POINT { x, y };
                    unsafe {
                        let _ = ScreenToClient(self.board_hwnd, &mut pt);
                    }
                    let cx = pt.x as f32;
                    let cy = pt.y as f32;

                    self.push_undo();
                    let mut handled_first = false;
                    if !std::path::Path::new(&paths[0]).is_dir() {
                        match hit_test_pin_with(
                            &layout,
                            &self.board,
                            cx,
                            cy,
                            self.show_archived,
                            &self.note_scrolls,
                            self.active_tag_filter.as_deref(),
                        ) {
                            Some(
                                Hit::NoteBody(id)
                                | Hit::NoteResize(id, _)
                                | Hit::NoteMenu(id)
                                | Hit::NotePinToggle(id)
                                | Hit::NoteMarkDone(id)
                                | Hit::NoteMinimize(id)
                                | Hit::NoteArchive(id)
                                | Hit::NoteClose(id),
                            ) => {
                                if let Some(r) = &mut self.renderer {
                                    r.invalidate_image(&paths[0]);
                                }
                                self.board.set_note_image(&id, Some(paths[0].clone()));
                                handled_first = true;
                            }
                            Some(
                                Hit::PhotoBody(id)
                                | Hit::PhotoResize(id, _)
                                | Hit::PhotoMenu(id)
                                | Hit::PhotoPinToggle(id)
                                | Hit::PhotoMinimize(id)
                                | Hit::PhotoArchive(id)
                                | Hit::PhotoClose(id),
                            ) => {
                                if let Some(r) = &mut self.renderer {
                                    r.invalidate_image(&paths[0]);
                                }
                                if let Some(p) = self.board.photos.iter_mut().find(|p| p.id == id) {
                                    p.path = paths[0].clone();
                                }
                                handled_first = true;
                            }
                            _ => {}
                        }
                    }

                    let pb = layout.pinboard_rect();
                    let start_idx = if handled_first { 1 } else { 0 };
                    for (offset_i, path) in paths.into_iter().skip(start_idx).enumerate() {
                        let is_dir = std::path::Path::new(&path).is_dir();
                        let pos =
                            if cx >= pb.left && cx <= pb.right && cy >= pb.top && cy <= pb.bottom {
                                let min_x = pb.left / scale;
                                let min_y = pb.top / scale;
                                let max_x = (pb.right / scale - 240.0).max(min_x);
                                let max_y = (pb.bottom / scale - 200.0).max(min_y);
                                let px = (cx / scale - 120.0 + offset_i as f32 * 24.0)
                                    .clamp(min_x, max_x);
                                let py = (cy / scale - 100.0 + offset_i as f32 * 24.0)
                                    .clamp(min_y, max_y);
                                Some((px, py))
                            } else {
                                None
                            };
                        if is_dir {
                            self.board.add_folder(path, pos);
                        } else {
                            if let Some(r) = &mut self.renderer {
                                r.invalidate_image(&path);
                            }
                            self.board.add_photo(path, pos);
                        }
                    }
                    self.invalidate();
                    self.schedule_save();
                }
            }
        }
    }
    fn note_inline_rects_screen(&self, note: &model::Note) -> (RECT, RECT) {
        let mut cr = RECT::default();
        unsafe {
            let _ = GetClientRect(self.board_hwnd, &mut cr);
        }
        let w = (cr.right - cr.left).max(800);
        let h = (cr.bottom - cr.top).max(600);
        let layout = Layout::new(w, h, self.dpi);
        let tr = self.client_rect_to_screen(layout.note_title_rect(note));
        let br = self.client_rect_to_screen(layout.note_body_viewport(note));
        (tr, br)
    }
    fn task_screen_rect(&self, id: &str) -> RECT {
        let mut cr = RECT::default();
        unsafe {
            let _ = GetClientRect(self.board_hwnd, &mut cr);
        }
        let w = (cr.right - cr.left).max(800);
        let h = (cr.bottom - cr.top).max(600);
        let layout = Layout::new(w, h, self.dpi);
        let (rows, _) =
            layout.task_row_rects_scrolled(&self.board, self.show_archived, self.task_scroll);
        if let Some((_, r)) = rows.into_iter().find(|(tid, _)| tid == id) {
            return self.client_rect_to_screen(r);
        }
        let fallback = layout.task_row_rect(0);
        self.client_rect_to_screen(fallback)
    }
    fn task_text_screen_rect(&self, id: &str) -> RECT {
        let mut cr = RECT::default();
        unsafe {
            let _ = GetClientRect(self.board_hwnd, &mut cr);
        }
        let w = (cr.right - cr.left).max(800);
        let h = (cr.bottom - cr.top).max(600);
        let layout = Layout::new(w, h, self.dpi);
        let (rows, _) =
            layout.task_row_rects_scrolled(&self.board, self.show_archived, self.task_scroll);
        if let Some((_, r)) = rows.into_iter().find(|(tid, _)| tid == id) {
            return self.client_rect_to_screen(layout.task_text_rect(r));
        }
        let fallback = layout.task_row_rect(0);
        self.client_rect_to_screen(layout.task_text_rect(fallback))
    }
    fn open_note_editor(&mut self, id: &str) {
        self.open_note_editor_at(id, false);
    }
    fn open_note_editor_at(&mut self, id: &str, focus_body: bool) {
        if let Some(existing) = self.editor_hwnd {
            if unsafe { IsWindow(existing).as_bool() } {
                editor::focus_editor(existing);
                return;
            }
        }
        if let Some(note) = self.board.notes.iter().find(|n| n.id == id).cloned() {
            let (title_rect, body_rect) = self.note_inline_rects_screen(&note);
            let (tx, rx) = channel();
            self.editor_tx = Some(tx.clone());
            self.editor_rx = Some(rx);
            let kind = EditorKind::Note {
                id: note.id.clone(),
                title: note.title.clone(),
                body: note.body.clone(),
                tag: note.tag.clone(),
                color: note.color,
                title_rect,
                body_rect,
                focus_body,
            };
            if let Ok(hwnd) = editor::create_editor_window_for_board(
                self.board_hwnd,
                None,
                kind,
                tx,
                Some(self.target_work_area()),
            ) {
                self.editor_hwnd = Some(hwnd);
                self.editing_note_id = Some(note.id);
                self.invalidate();
            }
        }
    }
    fn open_note_meta_editor(&mut self, id: &str) {
        if let Some(existing) = self.editor_hwnd {
            if unsafe { IsWindow(existing).as_bool() } {
                editor::focus_editor(existing);
                return;
            }
        }
        if let Some(note) = self.board.notes.iter().find(|n| n.id == id).cloned() {
            let (tx, rx) = channel();
            self.editor_tx = Some(tx.clone());
            self.editor_rx = Some(rx);
            let shortcuts_text = note
                .shortcuts
                .iter()
                .map(|s| format!("{} | {}", s.keys, s.label))
                .collect::<Vec<_>>()
                .join("\n");
            let kind = EditorKind::NoteMeta {
                id: note.id,
                tag: note.tag,
                shortcuts_text,
            };
            if let Ok(hwnd) = editor::create_editor_window_for_board(
                self.board_hwnd,
                None,
                kind,
                tx,
                Some(self.target_work_area()),
            ) {
                self.editor_hwnd = Some(hwnd);
            }
        }
    }
    fn open_task_editor(&mut self, id: &str, focus_due: bool) {
        if let Some(existing) = self.editor_hwnd {
            if unsafe { IsWindow(existing).as_bool() } {
                editor::focus_editor(existing);
                return;
            }
        }
        if let Some(task) = self.board.tasks.iter().find(|t| t.id == id).cloned() {
            let (tx, rx) = channel();
            self.editor_tx = Some(tx.clone());
            self.editor_rx = Some(rx);
            if focus_due {
                let anchor = self.task_screen_rect(&task.id);
                let kind = EditorKind::Task {
                    id: task.id.clone(),
                    text: task.text.clone(),
                    due: task.due.clone(),
                    due_ts: task.due_ts,
                    status: task.effective_status(),
                    anchor,
                    focus_due: true,
                };
                if let Ok(hwnd) = editor::create_editor_window_for_board(
                    self.board_hwnd,
                    None,
                    kind,
                    tx,
                    Some(self.target_work_area()),
                ) {
                    self.editor_hwnd = Some(hwnd);
                }
            } else {
                let anchor = self.task_text_screen_rect(&task.id);
                let kind = EditorKind::TaskInline {
                    id: task.id.clone(),
                    text: task.text.clone(),
                    anchor,
                };
                if let Ok(hwnd) = editor::create_editor_window_for_board(
                    self.board_hwnd,
                    None,
                    kind,
                    tx,
                    Some(self.target_work_area()),
                ) {
                    self.editor_hwnd = Some(hwnd);
                    self.editing_task_id = Some(task.id);
                    self.invalidate();
                }
            }
        }
    }
    fn open_countdown_editor(&mut self, id: Option<&str>) {
        if let Some(existing) = self.editor_hwnd {
            if unsafe { IsWindow(existing).as_bool() } {
                editor::focus_editor(existing);
                return;
            }
        }
        let (cid, title, occasion, target_ts, color) = if let Some(target_id) = id {
            if let Some(cd) = self.board.countdowns.iter().find(|c| c.id == target_id) {
                (
                    Some(cd.id.clone()),
                    cd.title.clone(),
                    cd.occasion.clone(),
                    cd.target_ts,
                    cd.color,
                )
            } else {
                return;
            }
        } else {
            let colors = NoteColor::all();
            let c = colors[(self.board.countdowns.len() + 3) % colors.len()];
            let default_ts = chrono::Local::now().timestamp() + 7 * 86_400;
            (
                None,
                "GATE Exam".to_string(),
                Some("GATE Exam".to_string()),
                default_ts,
                c,
            )
        };
        let (tx, rx) = channel();
        self.editor_tx = Some(tx.clone());
        self.editor_rx = Some(rx);
        let kind = EditorKind::Countdown {
            id: cid,
            title,
            occasion,
            target_ts,
            color,
        };
        if let Ok(hwnd) = editor::create_editor_window_for_board(
            self.board_hwnd,
            None,
            kind,
            tx,
            Some(self.target_work_area()),
        ) {
            self.editor_hwnd = Some(hwnd);
        }
    }
    fn open_photo_editor(&mut self, id: &str) {
        if let Some(existing) = self.editor_hwnd {
            if unsafe { IsWindow(existing).as_bool() } {
                editor::focus_editor(existing);
                return;
            }
        }
        if let Some(photo) = self.board.photos.iter().find(|p| p.id == id).cloned() {
            let (tx, rx) = channel();
            self.editor_tx = Some(tx.clone());
            self.editor_rx = Some(rx);
            let kind = EditorKind::Photo {
                id: photo.id.clone(),
                caption: photo.caption.clone(),
                subtitle: photo.subtitle.clone(),
            };
            if let Ok(hwnd) = editor::create_editor_window_for_board(
                self.board_hwnd,
                None,
                kind,
                tx,
                Some(self.target_work_area()),
            ) {
                self.editor_hwnd = Some(hwnd);
            }
        }
    }
    fn open_folder_editor(&mut self, id: &str) {
        if let Some(existing) = self.editor_hwnd {
            if unsafe { IsWindow(existing).as_bool() } {
                editor::focus_editor(existing);
                return;
            }
        }
        if let Some(folder) = self.board.folders.iter().find(|f| f.id == id).cloned() {
            let (tx, rx) = channel();
            self.editor_tx = Some(tx.clone());
            self.editor_rx = Some(rx);
            let kind = EditorKind::Folder {
                id: folder.id.clone(),
                title: folder.title.clone(),
                subtitle: folder.subtitle.clone(),
            };
            if let Ok(hwnd) = editor::create_editor_window_for_board(
                self.board_hwnd,
                None,
                kind,
                tx,
                Some(self.target_work_area()),
            ) {
                self.editor_hwnd = Some(hwnd);
            }
        }
    }
    fn open_new_link_editor(&mut self) {
        if let Some(existing) = self.editor_hwnd {
            if unsafe { IsWindow(existing).as_bool() } {
                editor::focus_editor(existing);
                return;
            }
        }
        let (tx, rx) = channel();
        self.editor_tx = Some(tx.clone());
        self.editor_rx = Some(rx);
        let kind = EditorKind::NewLink {
            title: String::new(),
            target: "https://".to_string(),
        };
        if let Ok(hwnd) = editor::create_editor_window_for_board(
            self.board_hwnd,
            None,
            kind,
            tx,
            Some(self.target_work_area()),
        ) {
            self.editor_hwnd = Some(hwnd);
        }
    }
    fn open_min_folder_editor(&mut self, id: Option<&str>) {
        if let Some(existing) = self.editor_hwnd {
            if unsafe { IsWindow(existing).as_bool() } {
                editor::focus_editor(existing);
                return;
            }
        }
        let (fid, name, color) = if let Some(target_id) = id {
            if let Some(mf) = self.board.min_folders.iter().find(|m| m.id == target_id) {
                (Some(mf.id.clone()), mf.name.clone(), mf.color)
            } else {
                return;
            }
        } else {
            let colors = NoteColor::all();
            let c = colors[self.board.min_folders.len() % colors.len()];
            (None, "New Folder".to_string(), c)
        };
        let (tx, rx) = channel();
        self.editor_tx = Some(tx.clone());
        self.editor_rx = Some(rx);
        let kind = EditorKind::MinFolder {
            id: fid,
            name,
            color,
        };
        if let Ok(hwnd) = editor::create_editor_window_for_board(
            self.board_hwnd,
            None,
            kind,
            tx,
            Some(self.target_work_area()),
        ) {
            self.editor_hwnd = Some(hwnd);
        }
    }
    fn open_workspace_editor(&mut self, id: Option<&str>) {
        if let Some(existing) = self.editor_hwnd {
            if unsafe { IsWindow(existing).as_bool() } {
                editor::focus_editor(existing);
                return;
            }
        }
        let name = if let Some(ws_id) = id {
            self.board
                .workspace_tabs()
                .into_iter()
                .find(|(tid, _, _)| tid == ws_id)
                .map(|(_, n, _)| n)
                .unwrap_or_else(|| "Workspace".to_string())
        } else {
            format!("Board {}", self.board.workspace_tabs().len() + 1)
        };
        let (tx, rx) = channel();
        self.editor_tx = Some(tx.clone());
        self.editor_rx = Some(rx);
        let kind = EditorKind::Workspace {
            id: id.map(str::to_string),
            name,
        };
        if let Ok(hwnd) = editor::create_editor_window_for_board(
            self.board_hwnd,
            None,
            kind,
            tx,
            Some(self.target_work_area()),
        ) {
            self.editor_hwnd = Some(hwnd);
        }
    }
    fn open_pomodoro_config_editor(&mut self) {
        if let Some(existing) = self.editor_hwnd {
            if unsafe { IsWindow(existing).as_bool() } {
                editor::focus_editor(existing);
                return;
            }
        }
        let (tx, rx) = channel();
        self.editor_tx = Some(tx.clone());
        self.editor_rx = Some(rx);
        let kind = EditorKind::PomodoroConfig {
            work_mins: self.board.pomodoro_work_mins,
            break_mins: self.board.pomodoro_break_mins,
        };
        if let Ok(hwnd) = editor::create_editor_window_for_board(
            self.board_hwnd,
            None,
            kind,
            tx,
            Some(self.target_work_area()),
        ) {
            self.editor_hwnd = Some(hwnd);
        }
    }
    fn build_search_entries(&self) -> Vec<SearchEntry> {
        let mut entries = Vec::new();
        for t in &self.board.tasks {
            entries.push(SearchEntry {
                kind_label: if t.done {
                    "Task (Done)".to_string()
                } else if t.archived {
                    "Task (Archived)".to_string()
                } else {
                    "Task".to_string()
                },
                title: t.text.clone(),
                detail: t.due.clone().unwrap_or_default(),
                target: SearchTarget::Task(t.id.clone()),
            });
        }
        for n in &self.board.notes {
            let preview = n.body.lines().next().unwrap_or("").to_string();
            let detail = match (&n.tag, preview.is_empty()) {
                (Some(tag), false) => format!("#{tag} — {preview}"),
                (Some(tag), true) => format!("#{tag}"),
                (None, _) => preview,
            };
            entries.push(SearchEntry {
                kind_label: if n.archived {
                    "Note (Archived)".to_string()
                } else {
                    "Note".to_string()
                },
                title: n.title.clone(),
                detail,
                target: SearchTarget::Note(n.id.clone()),
            });
        }
        for p in &self.board.photos {
            entries.push(SearchEntry {
                kind_label: "Photo".to_string(),
                title: p.caption.clone(),
                detail: p.subtitle.clone(),
                target: SearchTarget::Photo(p.id.clone()),
            });
        }
        for f in &self.board.folders {
            entries.push(SearchEntry {
                kind_label: if f.is_url() {
                    "Bookmark".to_string()
                } else {
                    "Folder".to_string()
                },
                title: f.title.clone(),
                detail: f.path.clone(),
                target: SearchTarget::Folder(f.id.clone()),
            });
        }
        for c in &self.board.countdowns {
            entries.push(SearchEntry {
                kind_label: "Countdown".to_string(),
                title: c.title.clone(),
                detail: c.occasion.clone().unwrap_or_default(),
                target: SearchTarget::Countdown(c.id.clone()),
            });
        }
        for (id, name, active) in self.board.workspace_tabs() {
            if !active {
                entries.push(SearchEntry {
                    kind_label: "Workspace".to_string(),
                    title: name,
                    detail: "Switch workspace tab".to_string(),
                    target: SearchTarget::Workspace(id),
                });
            }
        }
        entries
    }
    fn open_quick_search(&mut self) {
        if let Some(existing) = self.editor_hwnd {
            if unsafe { IsWindow(existing).as_bool() } {
                editor::focus_editor(existing);
                return;
            }
        }
        let entries = self.build_search_entries();
        let (tx, rx) = channel();
        self.editor_tx = Some(tx.clone());
        self.editor_rx = Some(rx);
        let kind = EditorKind::QuickSearch { entries };
        if let Ok(hwnd) = editor::create_editor_window_for_board(
            self.board_hwnd,
            None,
            kind,
            tx,
            Some(self.target_work_area()),
        ) {
            self.editor_hwnd = Some(hwnd);
        }
    }
    fn apply_search_target(&mut self, target: SearchTarget) {
        match target {
            SearchTarget::Task(id) => {
                self.view = BoardView::Active;
                self.board.set_task_archived(&id, false);
                self.invalidate();
                self.open_task_editor(&id, false);
            }
            SearchTarget::Note(id) => {
                self.view = BoardView::Active;
                self.active_tag_filter = None;
                self.board.set_archived(&id, false);
                self.board.set_minimized(&id, false);
                self.board.bump_z(&id);
                self.invalidate();
                self.open_note_editor(&id);
            }
            SearchTarget::Photo(id) => {
                self.view = BoardView::Active;
                self.active_tag_filter = None;
                self.board.set_photo_archived(&id, false);
                self.board.set_photo_minimized(&id, false);
                self.board.bump_photo_z(&id);
                self.invalidate();
            }
            SearchTarget::Folder(id) => {
                self.view = BoardView::Active;
                self.active_tag_filter = None;
                self.board.set_folder_archived(&id, false);
                self.board.set_folder_minimized(&id, false);
                self.board.bump_folder_z(&id);
                self.invalidate();
            }
            SearchTarget::Countdown(id) => {
                self.view = BoardView::Active;
                self.board.set_countdown_archived(&id, false);
                self.board.set_countdown_minimized(&id, false);
                self.invalidate();
                self.open_countdown_editor(Some(&id));
            }
            SearchTarget::Workspace(ws_id) => {
                if self.board.switch_workspace(&ws_id) {
                    self.task_scroll = 0.0;
                    self.archive_task_scroll = 0.0;
                    self.archive_card_scroll = 0.0;
                    self.note_scrolls.clear();
                    self.active_tag_filter = None;
                    self.view = BoardView::Active;
                    self.invalidate();
                    self.schedule_save();
                }
            }
        }
    }
    fn paste_from_clipboard(&mut self) {
        let clip_dir = self
            .board_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("clipboard");
        let Some(payload) = dragdrop::read_clipboard_payload(self.board_hwnd, &clip_dir) else {
            return;
        };
        self.push_undo();
        self.view = BoardView::Active;
        self.active_tag_filter = None;
        match payload {
            ClipboardPayload::Files(paths) => {
                for (i, path) in paths.into_iter().enumerate() {
                    let pos = Some((360.0 + i as f32 * 24.0, 140.0 + i as f32 * 24.0));
                    if std::path::Path::new(&path).is_dir() {
                        self.board.add_folder(path, pos);
                    } else {
                        if let Some(r) = &mut self.renderer {
                            r.invalidate_image(&path);
                        }
                        self.board.add_photo(path, pos);
                    }
                }
            }
            ClipboardPayload::ImagePath(path) => {
                if let Some(r) = &mut self.renderer {
                    r.invalidate_image(&path);
                }
                self.board.add_photo(path, None);
            }
            ClipboardPayload::Text(text) => {
                let t = text.trim();
                if t.starts_with("http://") || t.starts_with("https://") {
                    self.board.add_folder(t.to_string(), None);
                } else {
                    let nid = self.board.add_note("Clipboard Note".to_string(), None);
                    if let Some(n) = self.board.notes.iter_mut().find(|n| n.id == nid) {
                        n.body = t.to_string();
                    }
                }
            }
        }
        self.invalidate();
        self.schedule_save();
    }
    fn export_markdown_file(&self) {
        let md_path = self.board_path.with_file_name("deskboard-export.md");
        if let Err(err) = persistence::export_markdown(&md_path, &self.board) {
            eprintln!("markdown export failed: {err}");
        } else {
            self.open_url(&md_path.to_string_lossy());
        }
    }
    fn tidy_pinboard(&mut self) {
        let mut rect = RECT::default();
        unsafe {
            let _ = GetClientRect(self.board_hwnd, &mut rect);
        }
        let w = (rect.right - rect.left).max(800);
        let h = (rect.bottom - rect.top).max(600);
        let layout = Layout::new(w, h, self.dpi);
        let s = layout.scale;
        let pb = layout.pinboard_rect();
        self.push_undo();
        if self.board.tidy_pinboard(
            pb.left / s,
            pb.top / s,
            pb.right / s,
            pb.bottom / s,
        ) {
            self.invalidate();
            self.schedule_save();
        }
    }
    fn switch_monitor(&mut self, target: Option<String>) {
        self.board.target_monitor = target;
        self.schedule_save();
        if self.attached {
            self.try_attach();
            let host = self.host_hwnd.unwrap_or(HWND(std::ptr::null_mut()));
            let (x, y, w, h) =
                desktop::work_area_in_host_client_for(host, self.board.target_monitor.as_deref());
            unsafe {
                let _ = SetWindowPos(
                    self.board_hwnd,
                    HWND(std::ptr::null_mut()),
                    x,
                    y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
            if let Some(r) = &mut self.renderer {
                r.resize(w, h, self.dpi);
            }
            self.invalidate();
        }
    }
    fn reload_board_from_disk(&mut self) {
        let opened = match persistence::open_board(&self.board_path) {
            Ok(opened) => opened,
            Err(why) => {
                startup::show_warning(&format!(
                    "The board could not be reloaded, so nothing was changed.\n\n{why}"
                ));
                return;
            }
        };
        self.close_options_popup();
        if let Some(ehwnd) = self.editor_hwnd.take() {
            unsafe {
                if IsWindow(ehwnd).as_bool() {
                    let _ = DestroyWindow(ehwnd);
                }
            }
        }
        self.editor_rx = None;
        self.editor_tx = None;
        self.editing_note_id = None;
        self.editing_task_id = None;
        self.set_interaction(Interaction::Idle);
        self.hovered_resize = None;
        self.drop_highlight = None;
        self.snap_guides = None;
        self.active_tag_filter = None;
        self.task_scroll = 0.0;
        self.archive_task_scroll = 0.0;
        self.archive_card_scroll = 0.0;
        self.note_scrolls.clear();
        self.board = opened.board;
        self.history = BoardHistory::default();
        self.pomodoro_running = false;
        self.pomodoro_is_break = false;
        self.pomodoro_remaining_secs = self.board.pomodoro_work_mins.clamp(1, 180) * 60;
        self.sync_pomodoro_timer();
        if let Some(r) = &mut self.renderer {
            r.prune_image_cache(&self.board);
        }
        let _ = startup::sync_startup_registration(self.board.start_with_windows);
        self.switch_monitor(self.board.target_monitor.clone());
        self.trigger_leetcode_fetch(false);
        self.invalidate();
        if let Some(notice) = opened.notice {
            startup::show_warning(&notice);
        }
    }
    fn poll_editor(&mut self) {
        let mut pending = None;
        let mut quick_target: Option<SearchTarget> = None;
        if let Some(rx) = &self.editor_rx {
            if let Ok(res) = rx.try_recv() {
                let mut need_redraw = self.editing_note_id.take().is_some()
                    || self.editing_task_id.take().is_some();
                match res {
                    EditorResult::SaveNote {
                        id,
                        title,
                        body,
                        tag,
                        color,
                    } => {
                        self.push_undo();
                        if let Some(n) = self.board.notes.iter_mut().find(|n| n.id == id) {
                            n.title = title;
                            n.body = body;
                            n.tag = tag;
                            n.color = color;
                            need_redraw = true;
                            self.schedule_save();
                        }
                    }
                    EditorResult::SaveNoteMeta {
                        id,
                        tag,
                        shortcuts_text,
                    } => {
                        self.push_undo();
                        if let Some(n) = self.board.notes.iter_mut().find(|n| n.id == id) {
                            n.tag = tag;
                            n.shortcuts = shortcuts_text
                                .lines()
                                .filter_map(|line| {
                                    let t = line.trim();
                                    if t.is_empty() {
                                        return None;
                                    }
                                    if let Some((k, l)) = t.split_once('|') {
                                        Some(model::ShortcutEntry {
                                            keys: k.trim().to_string(),
                                            label: l.trim().to_string(),
                                        })
                                    } else {
                                        Some(model::ShortcutEntry {
                                            keys: t.to_string(),
                                            label: String::new(),
                                        })
                                    }
                                })
                                .collect();
                            need_redraw = true;
                            self.schedule_save();
                        }
                    }
                    EditorResult::SaveTaskInline { id, text } => {
                        if let Some(t) = self.board.tasks.iter_mut().find(|t| t.id == id) {
                            let clean = if text.trim().is_empty() {
                                t.text.clone()
                            } else {
                                text.trim().to_string()
                            };
                            if t.text != clean {
                                self.history.push_snapshot(&self.board);
                                if let Some(t2) = self.board.tasks.iter_mut().find(|x| x.id == id) {
                                    t2.text = clean;
                                }
                                self.schedule_save();
                            }
                            need_redraw = true;
                        }
                    }
                    EditorResult::SaveTask {
                        id,
                        text,
                        due,
                        due_ts,
                        status,
                    } => {
                        self.push_undo();
                        if self
                            .board
                            .update_task_details(&id, text, due, due_ts, status)
                        {
                            need_redraw = true;
                            self.schedule_save();
                        }
                    }
                    EditorResult::SavePhoto {
                        id,
                        caption,
                        subtitle,
                    } => {
                        self.push_undo();
                        if let Some(p) = self.board.photos.iter_mut().find(|p| p.id == id) {
                            p.caption = caption;
                            p.subtitle = subtitle;
                            need_redraw = true;
                            self.schedule_save();
                        }
                    }
                    EditorResult::SaveFolder {
                        id,
                        title,
                        subtitle,
                    } => {
                        self.push_undo();
                        if let Some(f) = self.board.folders.iter_mut().find(|f| f.id == id) {
                            f.title = title;
                            f.subtitle = subtitle;
                            need_redraw = true;
                            self.schedule_save();
                        }
                    }
                    EditorResult::SaveNewLink { title, target } => {
                        let clean_target = target.trim().to_string();
                        if !clean_target.is_empty() {
                            self.push_undo();
                            self.view = BoardView::Active;
                            self.active_tag_filter = None;
                            let fid = self.board.add_folder(clean_target, None);
                            if !title.trim().is_empty() {
                                if let Some(f) = self.board.folders.iter_mut().find(|f| f.id == fid) {
                                    f.title = title.trim().to_string();
                                }
                            }
                            need_redraw = true;
                            self.schedule_save();
                        }
                    }
                    EditorResult::SaveMinFolder { id, name, color } => {
                        self.push_undo();
                        let clean = if name.trim().is_empty() {
                            "Folder".to_string()
                        } else {
                            name.trim().to_string()
                        };
                        match id {
                            Some(fid) => {
                                self.board.rename_min_folder(&fid, clean, color);
                            }
                            None => {
                                self.board.add_min_folder(clean, color);
                            }
                        }
                        need_redraw = true;
                        self.schedule_save();
                    }
                    EditorResult::SaveCountdown {
                        id,
                        title,
                        occasion,
                        target_ts,
                        color,
                    } => {
                        self.push_undo();
                        let clean = if title.trim().is_empty() {
                            "Countdown".to_string()
                        } else {
                            title.trim().to_string()
                        };
                        match id {
                            Some(cid) => {
                                self.board
                                    .update_countdown(&cid, clean, occasion, target_ts, color);
                            }
                            None => {
                                self.board
                                    .add_countdown(clean, occasion, target_ts, color, None);
                            }
                        }
                        need_redraw = true;
                        self.schedule_save();
                    }
                    EditorResult::SaveLeetCodeUser { username } => {
                        let clean = leetcode::normalize_username(&username);
                        self.board.leetcode_username = if clean.is_empty() {
                            None
                        } else {
                            Some(clean)
                        };
                        self.board.leetcode_cache = None;
                        need_redraw = true;
                        self.schedule_save();
                        self.trigger_leetcode_fetch(true);
                    }
                    EditorResult::SaveWorkspace { id, name } => {
                        self.push_undo();
                        let clean = if name.trim().is_empty() {
                            "Workspace".to_string()
                        } else {
                            name.trim().to_string()
                        };
                        match id {
                            Some(ws_id) => {
                                self.board.rename_workspace(&ws_id, clean);
                            }
                            None => {
                                self.board.add_workspace(clean);
                                self.task_scroll = 0.0;
                                self.archive_task_scroll = 0.0;
                                self.archive_card_scroll = 0.0;
                                self.note_scrolls.clear();
                                self.active_tag_filter = None;
                                self.view = BoardView::Active;
                            }
                        }
                        need_redraw = true;
                        self.schedule_save();
                    }
                    EditorResult::SavePomodoroConfig {
                        work_mins,
                        break_mins,
                    } => {
                        self.board.pomodoro_work_mins = work_mins.clamp(1, 180);
                        self.board.pomodoro_break_mins = break_mins.clamp(1, 60);
                        if !self.pomodoro_running {
                            self.pomodoro_is_break = false;
                            self.pomodoro_remaining_secs = self.board.pomodoro_work_mins * 60;
                        }
                        need_redraw = true;
                        self.schedule_save();
                    }
                    EditorResult::QuickSearchSelect(target) => {
                        quick_target = Some(target);
                    }
                    EditorResult::Cancel | EditorResult::Closed => {}
                }
                pending = Some(need_redraw);
            } else if let Some(hwnd) = self.editor_hwnd {
                if unsafe { !IsWindow(hwnd).as_bool() } {
                    pending = Some(
                        self.editing_note_id.take().is_some()
                            || self.editing_task_id.take().is_some(),
                    );
                }
            }
        }
        if let Some(need_redraw) = pending {
            self.editor_hwnd = None;
            self.editor_rx = None;
            self.editor_tx = None;
            if let Some(target) = quick_target {
                self.apply_search_target(target);
            } else if need_redraw {
                self.invalidate();
            }
        }
    }
    fn handle_tray_command(&mut self, cmd: u32) {
        match cmd {
            tray::IDM_ADD_NOTE => {
                self.push_undo();
                self.view = BoardView::Active;
                self.active_tag_filter = None;
                let id = self.board.add_note("New note".to_string(), None);
                self.invalidate();
                self.schedule_save();
                self.open_note_editor(&id);
            }
            tray::IDM_ADD_TASK => {
                self.push_undo();
                self.view = BoardView::Active;
                let id = self.board.add_task("New task".to_string());
                self.invalidate();
                self.schedule_save();
                self.open_task_editor(&id, false);
            }
            tray::IDM_ADD_LINK => {
                self.open_new_link_editor();
            }
            tray::IDM_ADD_FOLDER => {
                self.view = BoardView::Active;
                self.active_tag_filter = None;
                self.add_folder_via_picker(None);
            }
            tray::IDM_ADD_SHORTCUTS => {
                self.push_undo();
                self.view = BoardView::Active;
                self.active_tag_filter = None;
                self.board.add_shortcuts_note(None);
                self.invalidate();
                self.schedule_save();
            }
            tray::IDM_ADD_COUNTDOWN => {
                self.view = BoardView::Active;
                self.open_countdown_editor(None);
            }
            tray::IDM_PASTE_CLIPBOARD => {
                self.paste_from_clipboard();
            }
            tray::IDM_QUICK_SEARCH => {
                self.open_quick_search();
            }
            tray::IDM_UNDO => {
                self.undo_board();
            }
            tray::IDM_REDO => {
                self.redo_board();
            }
            tray::IDM_TIDY_BOARD => {
                self.tidy_pinboard();
            }
            tray::IDM_SORT_TASKS => {
                self.push_undo();
                self.board.sort_tasks_by_priority();
                self.invalidate();
                self.schedule_save();
            }
            tray::IDM_THEME_SAGE => {
                self.board.theme = BoardTheme::Sage;
                self.invalidate();
                self.schedule_save();
            }
            tray::IDM_THEME_DARK => {
                self.board.theme = BoardTheme::Dark;
                self.invalidate();
                self.schedule_save();
            }
            tray::IDM_THEME_WARM => {
                self.board.theme = BoardTheme::Warm;
                self.invalidate();
                self.schedule_save();
            }
            tray::IDM_OPACITY_100 => {
                self.board.board_opacity = 1.0;
                self.invalidate();
                self.schedule_save();
            }
            tray::IDM_OPACITY_85 => {
                self.board.board_opacity = 0.85;
                self.invalidate();
                self.schedule_save();
            }
            tray::IDM_OPACITY_70 => {
                self.board.board_opacity = 0.70;
                self.invalidate();
                self.schedule_save();
            }
            tray::IDM_OPACITY_50 => {
                self.board.board_opacity = 0.50;
                self.invalidate();
                self.schedule_save();
            }
            tray::IDM_TOGGLE_SNAP => {
                self.board.snap_to_grid = !self.board.snap_to_grid;
                self.invalidate();
                self.schedule_save();
            }
            tray::IDM_TOGGLE_PAUSE => {
                self.paused = !self.paused;
                self.set_interaction(Interaction::Idle);
                self.invalidate();
            }
            tray::IDM_EXPORT_MD => {
                self.export_markdown_file();
            }
            tray::IDM_POMODORO_TOGGLE => {
                self.toggle_pomodoro();
            }
            tray::IDM_POMODORO_RESET => {
                self.reset_pomodoro();
            }
            tray::IDM_POMODORO_CONFIG => {
                self.open_pomodoro_config_editor();
            }
            tray::IDM_MONITOR_PRIMARY => {
                self.switch_monitor(None);
            }
            id if id >= tray::IDM_MONITOR_BASE => {
                let idx = (id - tray::IDM_MONITOR_BASE) as usize;
                let mons = desktop::enumerate_monitors();
                if let Some(m) = mons.get(idx) {
                    self.switch_monitor(Some(m.name.clone()));
                }
            }
            tray::IDM_TOGGLE_ARCHIVED => {
                self.close_options_popup();
                self.view = match self.view {
                    BoardView::Active => BoardView::Archives,
                    BoardView::Archives => BoardView::Active,
                };
                self.invalidate();
            }
            tray::IDM_TOGGLE_STARTUP => {
                let next = !self.board.start_with_windows;
                if let Err(err) = startup::sync_startup_registration(next) {
                    eprintln!("startup toggle failed: {err}");
                } else {
                    self.board.start_with_windows = next;
                    self.schedule_save();
                }
            }
            tray::IDM_RELOAD => {
                self.reload_board_from_disk();
            }
            tray::IDM_OPEN_FOLDER => {
                if let Some(parent) = self.board_path.parent() {
                    unsafe {
                        let w = wide(parent.to_string_lossy().to_string().as_str());
                        let _ = ShellExecuteW(
                            HWND(std::ptr::null_mut()),
                            PCWSTR(wide("open").as_ptr()),
                            PCWSTR(w.as_ptr()),
                            PCWSTR::null(),
                            PCWSTR::null(),
                            SW_SHOWNORMAL,
                        );
                    }
                }
            }
            tray::IDM_DETACH_QUIT => {
                self.do_save();
                self.detach();
                unsafe {
                    PostQuitMessage(0);
                }
            }
            _ => {}
        }
    }
}

fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}
fn current_date_string() -> String {
    let now = chrono::Local::now();
    now.format("%A, %b %e").to_string()
}
fn millis_until_midnight() -> u32 {
    let now = chrono::Local::now();
    let Some(tomorrow) = (now + chrono::Duration::days(1))
        .date_naive()
        .and_hms_opt(0, 0, 0)
    else {
        return 60_000;
    };
    let Some(tomorrow_dt) = tomorrow
        .and_local_timezone(chrono::Local)
        .earliest()
        .or_else(|| tomorrow.and_local_timezone(chrono::Local).latest())
    else {
        return 60_000;
    };
    let dur = tomorrow_dt.signed_duration_since(now);
    let ms = dur.num_milliseconds();
    if ms < 0 {
        60_000
    } else if ms > 86_400_000 {
        86_400_000
    } else {
        ms as u32
    }
}

unsafe extern "system" fn board_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let app = if APP_PTR.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    } else {
        &mut *APP_PTR
    };
    match msg {
        WM_CREATE => return LRESULT(0),
        WM_ERASEBKGND => return LRESULT(1),
        WM_MENUCHAR => return LRESULT((1 << 16) as isize),
        WM_PAINT => {
            #[cfg(debug_assertions)]
            crate::debug_trace(&format!(
                "[DEBUG-BOARD-TRACE] WM_PAINT hwnd={} renderer_ready={}",
                hwnd.0 as usize,
                app.renderer.is_some()
            ));
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut client_rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut client_rect);
            let date = current_date_string();
            let pomo = app.pomodoro_display();
            if let Some(renderer) = &mut app.renderer {
                renderer.recreate_if_needed();
                let state = RenderState {
                    date_str: &date,
                    view: app.view,
                    show_archived: app.show_archived,
                    drop_highlight: app.drop_highlight.as_ref(),
                    note_scrolls: &app.note_scrolls,
                    hovered_resize: app.hovered_resize.as_ref(),
                    editing_note_id: app.editing_note_id.as_deref(),
                    editing_task_id: app.editing_task_id.as_deref(),
                    leetcode_loading: app.leetcode_loading,
                    task_scroll: app.task_scroll,
                    archive_task_scroll: app.archive_task_scroll,
                    archive_card_scroll: app.archive_card_scroll,
                    active_tag_filter: app.active_tag_filter.as_deref(),
                    pomodoro: &pomo,
                    paused: app.paused,
                    snap_guides: app.snap_guides,
                };
                if let Err(e) = renderer.draw(hdc, client_rect, &app.board, &state) {
                    eprintln!("renderer draw failed: {:?}", e);
                    #[cfg(debug_assertions)]
                    crate::debug_trace(&format!("[DEBUG-BOARD-TRACE] draw failed: {e:?}"));
                }
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_SIZE => {
            let w = (lparam.0 & 0xFFFF) as i32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as i32;
            if let Some(r) = &mut app.renderer {
                r.resize(w, h, app.dpi);
            }
            let _ = InvalidateRect(hwnd, None, BOOL(0));
            return LRESULT(0);
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            app.dpi = new_dpi;
            let rect = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                HWND(std::ptr::null_mut()),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            if let Some(r) = &mut app.renderer {
                r.resize(rect.right - rect.left, rect.bottom - rect.top, new_dpi);
            }
            app.invalidate();
            return LRESULT(0);
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
            let new_dpi = unsafe { GetDpiForWindow(hwnd) };
            if new_dpi != 0 {
                app.dpi = new_dpi;
            }
            if app.attached {
                app.repair_host_attachment();
                let host = app.host_hwnd.unwrap_or(HWND(std::ptr::null_mut()));
                let (x, y, w, h) = desktop::work_area_in_host_client_for(
                    host,
                    app.board.target_monitor.as_deref(),
                );
                let _ = SetWindowPos(
                    hwnd,
                    HWND(std::ptr::null_mut()),
                    x,
                    y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
                if let Some(r) = &mut app.renderer {
                    r.resize(w, h, app.dpi);
                }
                app.invalidate();
            }
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        WM_SHOWWINDOW => {
            if wparam.0 == 0 && app.attached {
                unsafe {
                    SetTimer(hwnd, app.host_watchdog_timer_id, 50, None);
                }
            }
        }
        WM_CLOSE => return LRESULT(0),
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u32;
            app.handle_tray_command(id);
            return LRESULT(0);
        }
        WM_TRAYICON => {
            let evt = (lparam.0 & 0xFFFF) as u32;
            if evt == WM_RBUTTONUP as u32 {
                if let Some(tray) = &app.tray {
                    let monitors = desktop::enumerate_monitors();
                    tray.show_menu(
                        hwnd,
                        app.view == BoardView::Archives,
                        app.board.start_with_windows,
                        app.board.theme,
                        app.board.board_opacity,
                        app.board.snap_to_grid,
                        app.paused,
                        app.history.can_undo(),
                        app.history.can_redo(),
                        app.board.target_monitor.as_deref(),
                        &monitors,
                    );
                }
            } else if evt == WM_LBUTTONDBLCLK as u32 {
                app.handle_tray_command(tray::IDM_ADD_NOTE);
            }
            return LRESULT(0);
        }
        WM_HOTKEY => {
            let id = wparam.0 as i32;
            match id {
                1 => {
                    app.handle_tray_command(tray::IDM_ADD_NOTE);
                }
                2 => {
                    app.paste_from_clipboard();
                }
                3 => {
                    app.open_quick_search();
                }
                4 => {
                    app.undo_board();
                }
                _ => {}
            }
            return LRESULT(0);
        }
        WM_TIMER => {
            let id = wparam.0 as usize;
            if id == app.save_timer_id {
                if app.save_state.should_save(now_ms()) {
                    app.do_save();
                }
            } else if id == app.date_timer_id {
                let _ = InvalidateRect(hwnd, None, BOOL(0));
                unsafe {
                    KillTimer(hwnd, app.date_timer_id);
                }
                let ms = millis_until_midnight() + 1000;
                unsafe {
                    SetTimer(hwnd, app.date_timer_id, ms, None);
                }
            } else if id == app.drop_watchdog_timer_id {
                unsafe {
                    let lbutton_down = (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0;
                    let sys_drag =
                        FindWindowW(PCWSTR(wide("SysDragImage").as_ptr()), PCWSTR::null())
                            .map(|h| !h.0.is_null())
                            .unwrap_or(false);
                    if !lbutton_down && !sys_drag {
                        app.end_drag_overlay();
                    }
                }
            } else if id == app.countdown_timer_id {
                if app.has_live_timers() {
                    let _ = InvalidateRect(hwnd, None, BOOL(0));
                } else {
                    unsafe {
                        let _ = KillTimer(hwnd, app.countdown_timer_id);
                    }
                }
            } else if id == app.pomodoro_timer_id {
                app.tick_pomodoro();
            } else if id == app.host_watchdog_timer_id {
                if !app.reattach_pending {
                    app.repair_host_attachment();
                }
                unsafe {
                    let _ = KillTimer(hwnd, app.host_watchdog_timer_id);
                }
            } else if id == app.leetcode_timer_id {
                app.trigger_leetcode_fetch(false);
            } else if id == 99 {
                if app.try_attach() {
                    unsafe {
                        let _ = KillTimer(hwnd, 99);
                    }
                    app.reattach_pending = false;
                    if let Some(tray) = &mut app.tray {
                        tray.add();
                    }
                }
            }
            return LRESULT(0);
        }
        WM_DESTROY => return LRESULT(0),
        _ => {
            if msg == app.taskbar_created_msg && app.taskbar_created_msg != 0 {
                app.reattach_pending = true;
                app.attached = false;
                if let Some(tray) = &mut app.tray {
                    tray.add();
                }
                if !app.try_attach() {
                    unsafe {
                        SetTimer(hwnd, 99, 1000, None);
                    }
                } else if let Some(tray) = &mut app.tray {
                    tray.add();
                }
                return LRESULT(0);
            }
            if msg == WM_APP + 100 {
                let evts: Vec<_> = if let Some(hook) = &app.hook {
                    hook.receiver.try_iter().collect()
                } else {
                    vec![]
                };
                for evt in evts {
                    app.handle_mouse(evt);
                }
                app.poll_editor();
                app.poll_popup();
                app.poll_dragdrop();
                return LRESULT(0);
            }
            if msg == editor::WM_EDITOR_EVENT {
                app.poll_editor();
                return LRESULT(0);
            }
            if msg == WM_POPUP_ACTION {
                app.poll_popup();
                return LRESULT(0);
            }
            if msg == WM_DRAGDROP_EVENT {
                app.poll_dragdrop();
                return LRESULT(0);
            }
            if msg == leetcode::WM_LEETCODE_EVENT {
                app.poll_leetcode();
                return LRESULT(0);
            }
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn resize_cursor_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SETCURSOR => {
            let code = CURRENT_RESIZE_EDGE_CODE.load(Ordering::Relaxed);
            if let Ok(cur) = LoadCursorW(HINSTANCE(std::ptr::null_mut()), code_to_cursor_id(code)) {
                let _ = SetCursor(cur);
            }
            return LRESULT(1);
        }
        WM_ERASEBKGND => return LRESULT(1),
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn create_resize_cursor_window() -> Option<HWND> {
    unsafe {
        let class_name = wide("DeskBoardResizeCursor");
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(resize_cursor_wndproc),
            hInstance: hinst,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            hbrBackground: HBRUSH(std::ptr::null_mut()),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_LAYERED.0),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(wide("").as_ptr()),
            WINDOW_STYLE(WS_POPUP.0),
            0,
            0,
            9,
            9,
            HWND(std::ptr::null_mut()),
            HMENU(0 as *mut _),
            hinst,
            None,
        )
        .ok()?;
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA);
        Some(hwnd)
    }
}

fn create_board_window(target_monitor: Option<&str>) -> windows::core::Result<HWND> {
    unsafe {
        let class_name = wide("DeskBoardWallpaper");
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(board_wndproc),
            hInstance: hinst,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            hbrBackground: HBRUSH(std::ptr::null_mut()),
            hCursor: LoadCursorW(HINSTANCE(std::ptr::null_mut()), IDC_ARROW)
                .unwrap_or(HCURSOR(std::ptr::null_mut())),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let wa = desktop::work_area_for_monitor(target_monitor);
        let w = wa.right - wa.left;
        let h = wa.bottom - wa.top;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(wide("DeskBoard").as_ptr()),
            WINDOW_STYLE(WS_POPUP.0),
            wa.left,
            wa.top,
            w,
            h,
            HWND(std::ptr::null_mut()),
            HMENU(0 as *mut _),
            hinst,
            None,
        )?;
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongW(hwnd, GWL_EXSTYLE, (ex | WS_EX_TOOLWINDOW.0) as i32);
        Ok(hwnd)
    }
}

fn main() -> windows::core::Result<()> {
    // Core and Pro share board.json, so only one of them may run at a time.
    if !startup::claim_instance_or_warn() {
        return Ok(());
    }
    #[cfg(debug_assertions)]
    if let Err(error) = std::fs::write(debug_trace_path(), b"") {
        eprintln!("[DEBUG-BOARD-TRACE] log initialization failed: {error}");
    }
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        unsafe {
            if !APP_PTR.is_null() {
                let app = &mut *APP_PTR;
                app.detach();
            }
        }
        prev_hook(info);
    }));
    init_dpi_awareness();
    unsafe {
        let _ = OleInitialize(None);
    }
    let board_path = persistence::board_path();
    let Some(board) = startup::open_board_or_ask(&board_path) else {
        unsafe {
            OleUninitialize();
        }
        return Ok(());
    };
    // Core attaches to the primary monitor (no Pro monitor selector UI).
    let initial_monitor: Option<String> = None;
    let mut app_state = Box::new(AppState::new(board, board_path.clone()));
    let taskbar_wide = wide("TaskbarCreated");
    let taskbar_msg = unsafe { RegisterWindowMessageW(PCWSTR(taskbar_wide.as_ptr())) };
    app_state.taskbar_created_msg = taskbar_msg;
    let hwnd = create_board_window(initial_monitor.as_deref())?;
    app_state.board_hwnd = hwnd;
    app_state.cursor_hwnd = create_resize_cursor_window();
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi != 0 {
        app_state.dpi = dpi;
    }
    unsafe {
        APP_PTR = Box::into_raw(app_state);
        let app = &mut *APP_PTR;
        let mut rect = RECT::default();
        let _ = GetClientRect(hwnd, &mut rect);
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        #[cfg(debug_assertions)]
        crate::debug_trace(&format!(
            "[DEBUG-BOARD-TRACE] board client={}x{} dpi={}",
            w, h, app.dpi
        ));
        match Renderer::new(hwnd, app.dpi) {
            Ok(mut r) => {
                r.resize(w, h, app.dpi);
                app.renderer = Some(r);
                #[cfg(debug_assertions)]
                crate::debug_trace("[DEBUG-BOARD-TRACE] renderer initialized");
            }
            Err(e) => {
                eprintln!("renderer init failed: {:?}", e);
            }
        }
        if !app.try_attach() {
            eprintln!("initial attach failed, will retry");
            app.reattach_pending = true;
            SetTimer(hwnd, 99, 1000, None);
        }
        let mut tray = TrayState::new(hwnd);
        tray.add();
        app.tray = Some(tray);
        if let Err(err) = startup::sync_startup_registration(app.board.start_with_windows) {
            eprintln!("startup registration sync failed: {err}");
        }
        if RegisterHotKey(hwnd, 1, MOD_CONTROL | MOD_ALT, 0x4E).is_err() {
            eprintln!("RegisterHotKey(Ctrl+Alt+N) failed");
        }
        if RegisterHotKey(hwnd, 2, MOD_CONTROL | MOD_ALT, 0x56).is_err() {
            eprintln!("RegisterHotKey(Ctrl+Alt+V) failed");
        }
        if RegisterHotKey(hwnd, 3, MOD_CONTROL | MOD_ALT, 0x4B).is_err() {
            eprintln!("RegisterHotKey(Ctrl+Alt+K) failed");
        }
        if RegisterHotKey(hwnd, 4, MOD_CONTROL | MOD_ALT, 0x5A).is_err() {
            eprintln!("RegisterHotKey(Ctrl+Alt+Z) failed");
        }
        match start_hook(hwnd) {
            Ok(h) => {
                app.hook = Some(h);
            }
            Err(e) => {
                eprintln!("hook failed: {:?}", e);
            }
        }
        let (drop_tx, drop_rx) = channel();
        if let Some(dm) = DragDropManager::init(hwnd, drop_tx) {
            app.drop_mgr = Some(dm);
            app.drop_rx = Some(drop_rx);
        }
        let ms = millis_until_midnight().max(60_000);
        SetTimer(hwnd, app.date_timer_id, ms, None);
        SetTimer(hwnd, app.leetcode_timer_id, 15 * 60 * 1000, None);
        app.sync_countdown_timer();
        app.trigger_leetcode_fetch(false);
        let _ = InvalidateRect(hwnd, None, BOOL(0));
    }
    unsafe {
        let mut msg = MSG::default();
        loop {
            let ret = GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0);
            if ret.0 == 0 {
                break;
            }
            if ret.0 == -1 {
                break;
            }
            if !APP_PTR.is_null() {
                let app = &mut *APP_PTR;
                if msg.message == WM_KEYDOWN {
                    if let Some(ehwnd) = app.editor_hwnd {
                        if IsWindow(ehwnd).as_bool()
                            && (msg.hwnd == ehwnd
                                || windows::Win32::UI::WindowsAndMessaging::IsChild(
                                    ehwnd, msg.hwnd,
                                )
                                .as_bool())
                        {
                            let vk = msg.wParam.0 as u16;
                            let ctrl_down =
                                (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                            let shift_down =
                                (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                            if editor::handle_key_shortcut(
                                ehwnd,
                                msg.hwnd,
                                vk,
                                ctrl_down,
                                shift_down,
                            ) {
                                app.poll_editor();
                                continue;
                            }
                        }
                    }
                }
                app.poll_editor();
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !APP_PTR.is_null() {
            let mut app = Box::from_raw(APP_PTR);
            APP_PTR = std::ptr::null_mut();
            // Shutdown ordering: stop hook, remove tray, UnregisterHotKey, detach, DestroyWindow, save pending
            // Close editor & popup windows and dragdrop before detach
            app.close_options_popup();
            app.drop_mgr = None;
            app.drop_rx = None;
            if let Some(chwnd) = app.cursor_hwnd.take() {
                unsafe {
                    if IsWindow(chwnd).as_bool() {
                        let _ = DestroyWindow(chwnd);
                    }
                }
            }
            if let Some(ehwnd) = app.editor_hwnd {
                unsafe {
                    if IsWindow(ehwnd).as_bool() {
                        let _ = DestroyWindow(ehwnd);
                    }
                }
                app.editor_hwnd = None;
            }
            if let Some(mut hook) = app.hook.take() {
                if !hook.hook.0.is_null() {
                    let _ = UnhookWindowsHookEx(hook.hook);
                    hook.hook = HHOOK(std::ptr::null_mut());
                }
                // Drop will clear sender and handle thread cleanup idempotently
            }
            if let Some(mut tray) = app.tray.take() {
                tray.remove();
            }
            let _ = UnregisterHotKey(hwnd, 1);
            let _ = UnregisterHotKey(hwnd, 2);
            let _ = UnregisterHotKey(hwnd, 3);
            let _ = UnregisterHotKey(hwnd, 4);
            detach_board(hwnd);
            let _ = DestroyWindow(hwnd);
            if app.save_state.is_pending() {
                if let Err(e) = persistence::save_board(&app.board_path, &app.board) {
                    startup::show_warning(&format!(
                        "Your latest changes could not be saved.\n\n{e}"
                    ));
                }
            }
        }
        OleUninitialize();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_style_resize_preserves_opposite_edges_and_clamps() {
        // Resizing Left edge moves x while keeping x + w == 600.0
        let (x, y, w, h) = compute_resized_rect(
            ResizeEdge::Left,
            300.0,
            200.0,
            300.0,
            200.0,
            40.0,
            25.0,
            180.0,
            110.0,
            760.0,
            620.0,
        );
        assert_eq!(x, 340.0);
        assert_eq!(w, 260.0);
        assert_eq!(x + w, 600.0);
        assert_eq!(y, 200.0);
        assert_eq!(h, 200.0);

        // Resizing TopLeft beyond min clamps both width/height and preserves bottom-right corner
        let (x2, y2, w2, h2) = compute_resized_rect(
            ResizeEdge::TopLeft,
            300.0,
            200.0,
            300.0,
            200.0,
            250.0,
            250.0,
            180.0,
            110.0,
            760.0,
            620.0,
        );
        assert_eq!(w2, 180.0);
        assert_eq!(h2, 110.0);
        assert_eq!(x2 + w2, 600.0);
        assert_eq!(y2 + h2, 400.0);
    }

    #[test]
    fn snap_and_resize_bounds_clamp() {
        assert_eq!(snap_coord(29.0, true), 20.0);
        assert_eq!(snap_coord(31.0, true), 40.0);
        assert_eq!(snap_coord(31.0, false), 31.0);
        let (x, y, w, h) =
            clamp_resized_to_bounds(260.0, 90.0, 400.0, 300.0, 180.0, 110.0, 300.0, 100.0, 900.0, 700.0);
        assert!(x >= 300.0);
        assert!(y >= 100.0);
        assert!(x + w <= 900.0);
        assert!(y + h <= 700.0);
    }
}
