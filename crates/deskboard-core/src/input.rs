use crate::model::ResizeEdge;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{
    mpsc::{channel, Sender},
    Mutex, OnceLock,
};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PostMessageW, PostThreadMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, WM_APP, WM_QUIT,
};
use windows::Win32::UI::WindowsAndMessaging::{HHOOK, WH_MOUSE_LL};

/// HHOOK contains *mut c_void which is not Send. Wrap it for cross-thread channel use.
struct SendableHook(HHOOK);
unsafe impl Send for SendableHook {}
unsafe impl Sync for SendableHook {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseKind {
    Move,
    LeftDown,
    LeftUp,
    RightDown,
    RightUp,
    DoubleClick,
    Wheel { delta: i16 },
}

#[derive(Debug, Clone, Copy)]
pub struct MouseEvent {
    pub kind: MouseKind,
    pub x: i32,
    pub y: i32,
    pub timestamp: u32,
}

static SENDER: OnceLock<Mutex<Option<Sender<MouseEvent>>>> = OnceLock::new();
static MAIN_HWND_RAW: AtomicIsize = AtomicIsize::new(0);
static INTERACTIVE_RECTS: OnceLock<Mutex<Vec<RECT>>> = OnceLock::new();
static SCROLLABLE_RECTS: OnceLock<Mutex<Vec<RECT>>> = OnceLock::new();
static CONSUMED_LEFT_DOWN: AtomicBool = AtomicBool::new(false);
static CONSUMED_RIGHT_DOWN: AtomicBool = AtomicBool::new(false);
static ACTIVE_INTERACTION: AtomicBool = AtomicBool::new(false);
static WAS_IN_INTERACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_IDLE_MOVE_TS: AtomicU32 = AtomicU32::new(0);

pub const WM_MOUSE_EVENT: u32 = WM_APP + 100;

pub fn set_active_interaction(active: bool) {
    ACTIVE_INTERACTION.store(active, Ordering::Relaxed);
}

fn get_interactive_rects() -> &'static Mutex<Vec<RECT>> {
    INTERACTIVE_RECTS.get_or_init(|| Mutex::new(Vec::new()))
}

fn get_scrollable_rects() -> &'static Mutex<Vec<RECT>> {
    SCROLLABLE_RECTS.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn set_interactive_rects(rects: Vec<RECT>) {
    if let Ok(mut g) = get_interactive_rects().lock() {
        *g = rects;
    }
}

pub fn set_scrollable_rects(rects: Vec<RECT>) {
    if let Ok(mut g) = get_scrollable_rects().lock() {
        *g = rects;
    }
}

fn point_in_interactive_rects(x: i32, y: i32) -> bool {
    if let Ok(g) = get_interactive_rects().try_lock() {
        return g
            .iter()
            .any(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom);
    }
    false
}

fn point_in_scrollable_rects(x: i32, y: i32) -> bool {
    if let Ok(g) = get_scrollable_rects().try_lock() {
        return g
            .iter()
            .any(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom);
    }
    false
}

fn get_sender() -> &'static Mutex<Option<Sender<MouseEvent>>> {
    SENDER.get_or_init(|| Mutex::new(None))
}

fn get_main_hwnd() -> Option<HWND> {
    let raw = MAIN_HWND_RAW.load(Ordering::Relaxed);
    if raw == 0 {
        None
    } else {
        Some(HWND(raw as *mut _))
    }
}

unsafe extern "system" fn low_level_proc(ncode: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let mut consume = false;
    if ncode >= 0 {
        #[repr(C)]
        struct Pt {
            x: i32,
            y: i32,
        }
        #[allow(non_snake_case)]
        #[repr(C)]
        struct MSLLHOOKSTRUCT {
            pt: Pt,
            mouseData: u32,
            flags: u32,
            time: u32,
            extra: usize,
        }
        let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        let kind = match wparam.0 as u32 {
            0x0200 => Some(MouseKind::Move),
            0x0201 => Some(MouseKind::LeftDown),
            0x0202 => Some(MouseKind::LeftUp),
            0x0204 => Some(MouseKind::RightDown),
            0x0205 => Some(MouseKind::RightUp),
            0x0203 => Some(MouseKind::DoubleClick),
            0x020A => Some(MouseKind::Wheel {
                delta: ((info.mouseData >> 16) & 0xFFFF) as i16,
            }),
            _ => None,
        };
        if let Some(k) = kind {
            let evt = MouseEvent {
                kind: k,
                x: info.pt.x,
                y: info.pt.y,
                timestamp: info.time,
            };
            match k {
                MouseKind::LeftDown | MouseKind::DoubleClick => {
                    if point_in_interactive_rects(info.pt.x, info.pt.y)
                        && crate::desktop::is_desktop_visible_at(info.pt.x, info.pt.y)
                    {
                        CONSUMED_LEFT_DOWN.store(true, Ordering::Relaxed);
                        consume = true;
                    }
                }
                MouseKind::LeftUp => {
                    if CONSUMED_LEFT_DOWN.swap(false, Ordering::Relaxed) {
                        consume = true;
                    }
                }
                MouseKind::RightDown => {
                    if point_in_interactive_rects(info.pt.x, info.pt.y)
                        && crate::desktop::is_desktop_visible_at(info.pt.x, info.pt.y)
                    {
                        CONSUMED_RIGHT_DOWN.store(true, Ordering::Relaxed);
                        consume = true;
                    }
                }
                MouseKind::RightUp => {
                    if CONSUMED_RIGHT_DOWN.swap(false, Ordering::Relaxed) {
                        consume = true;
                    }
                }
                MouseKind::Wheel { .. } => {
                    if point_in_scrollable_rects(info.pt.x, info.pt.y)
                        && crate::desktop::is_desktop_visible_at(info.pt.x, info.pt.y)
                    {
                        consume = true;
                    }
                }
                MouseKind::Move => {
                    if !ACTIVE_INTERACTION.load(Ordering::Relaxed) {
                        let in_rect = point_in_interactive_rects(info.pt.x, info.pt.y);
                        let was_in = WAS_IN_INTERACTIVE.swap(in_rect, Ordering::Relaxed);
                        if !in_rect && !was_in {
                            return CallNextHookEx(
                                HHOOK(std::ptr::null_mut()),
                                ncode,
                                wparam,
                                lparam,
                            );
                        }
                        if in_rect {
                            let prev_ts = LAST_IDLE_MOVE_TS.load(Ordering::Relaxed);
                            if info.time.wrapping_sub(prev_ts) < 16 {
                                return CallNextHookEx(
                                    HHOOK(std::ptr::null_mut()),
                                    ncode,
                                    wparam,
                                    lparam,
                                );
                            }
                            LAST_IDLE_MOVE_TS.store(info.time, Ordering::Relaxed);
                        }
                    }
                }
            }
            if let Ok(guard) = get_sender().try_lock() {
                if let Some(sender) = guard.as_ref() {
                    let _ = sender.send(evt);
                    if let Some(hwnd) = get_main_hwnd() {
                        if !hwnd.0.is_null() {
                            let _ = PostMessageW(hwnd, WM_MOUSE_EVENT, WPARAM(0), LPARAM(0));
                        }
                    }
                }
            }
        }
    }
    if consume {
        return LRESULT(1);
    }
    CallNextHookEx(HHOOK(std::ptr::null_mut()), ncode, wparam, lparam)
}

pub struct HookHandle {
    pub hook: HHOOK,
    pub thread_id: u32,
    pub thread: Option<std::thread::JoinHandle<()>>,
    pub receiver: std::sync::mpsc::Receiver<MouseEvent>,
}

impl Drop for HookHandle {
    fn drop(&mut self) {
        if !self.hook.0.is_null() {
            unsafe {
                let _ = UnhookWindowsHookEx(self.hook);
            }
            self.hook = HHOOK(std::ptr::null_mut());
        }
        if let Ok(mut g) = get_sender().lock() {
            *g = None;
        }
        MAIN_HWND_RAW.store(0, Ordering::Relaxed);
        ACTIVE_INTERACTION.store(false, Ordering::Relaxed);
        if self.thread_id != 0 {
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            self.thread_id = 0;
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

pub fn start_hook(main_hwnd: HWND) -> windows::core::Result<HookHandle> {
    let (tx, rx) = channel();
    {
        let mut g = get_sender().lock().unwrap();
        *g = Some(tx.clone());
    }
    MAIN_HWND_RAW.store(main_hwnd.0 as isize, Ordering::Relaxed);

    let (hook_tx, hook_rx) = channel::<(SendableHook, u32)>();
    let thread = std::thread::spawn(move || unsafe {
        let tid = GetCurrentThreadId();
        let hook = SetWindowsHookExW(
            WH_MOUSE_LL,
            Some(low_level_proc),
            HINSTANCE(std::ptr::null_mut()),
            0,
        );
        let send_val = match &hook {
            Ok(h) => *h,
            Err(_) => HHOOK(std::ptr::null_mut()),
        };
        let _ = hook_tx.send((SendableHook(send_val), tid));
        if hook.is_err() {
            return;
        }
        let mut msg = std::mem::zeroed();
        while GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0).as_bool() {}
        if let Ok(h) = hook {
            let _ = UnhookWindowsHookEx(h);
        }
    });

    let (hook, thread_id) = hook_rx
        .recv()
        .map(|(h, tid)| (h.0, tid))
        .unwrap_or((HHOOK(std::ptr::null_mut()), 0));
    if hook.0.is_null() {
        let _ = thread.join();
        return Err(windows::core::Error::from_win32());
    }
    Ok(HookHandle {
        hook,
        thread_id,
        thread: Some(thread),
        receiver: rx,
    })
}

pub fn stop_hook(handle: HookHandle) {
    drop(handle);
}

#[derive(Debug, Clone, PartialEq)]
pub enum Interaction {
    Idle,
    PressedNote {
        id: String,
        offset_x: f32,
        offset_y: f32,
        start_x: i32,
        start_y: i32,
    },
    DraggingNote {
        id: String,
        offset_x: f32,
        offset_y: f32,
    },
    ResizingNote {
        id: String,
        edge: ResizeEdge,
        start_note_x: f32,
        start_note_y: f32,
        start_w: f32,
        start_h: f32,
        start_x: i32,
        start_y: i32,
    },
    PressedPhoto {
        id: String,
        offset_x: f32,
        offset_y: f32,
        start_x: i32,
        start_y: i32,
    },
    DraggingPhoto {
        id: String,
        offset_x: f32,
        offset_y: f32,
    },
    ResizingPhoto {
        id: String,
        edge: ResizeEdge,
        start_item_x: f32,
        start_item_y: f32,
        start_w: f32,
        start_h: f32,
        start_x: i32,
        start_y: i32,
    },
    PressedFolder {
        id: String,
        offset_x: f32,
        offset_y: f32,
        start_x: i32,
        start_y: i32,
    },
    DraggingFolder {
        id: String,
        offset_x: f32,
        offset_y: f32,
    },
    ResizingFolder {
        id: String,
        edge: ResizeEdge,
        start_item_x: f32,
        start_item_y: f32,
        start_w: f32,
        start_h: f32,
        start_x: i32,
        start_y: i32,
    },
    PressedMinFolder {
        id: String,
        offset_x: f32,
        offset_y: f32,
        start_x: i32,
        start_y: i32,
    },
    DraggingMinFolder {
        id: String,
        offset_x: f32,
        offset_y: f32,
    },
}

impl Default for Interaction {
    fn default() -> Self {
        Interaction::Idle
    }
}

pub fn movement_threshold_exceeded(
    start_x: i32,
    start_y: i32,
    cur_x: i32,
    cur_y: i32,
    scale: f32,
) -> bool {
    let dx = (cur_x - start_x) as f32 / scale;
    let dy = (cur_y - start_y) as f32 / scale;
    dx.abs() > 4.0 || dy.abs() > 4.0
}
