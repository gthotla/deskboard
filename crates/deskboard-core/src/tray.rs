use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::*;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub const WM_TRAYICON: u32 = WM_APP + 10;
pub const ID_TRAY_ICON: u32 = 1;
pub const IDM_ADD_NOTE: u32 = 1001;
pub const IDM_ADD_TASK: u32 = 1002;
pub const IDM_RELOAD: u32 = 1003;
pub const IDM_OPEN_FOLDER: u32 = 1004;
pub const IDM_DETACH_QUIT: u32 = 1005;
pub const IDM_TOGGLE_ARCHIVED: u32 = 1006;
pub const IDM_ADD_SHORTCUTS: u32 = 1007;
pub const IDM_ADD_FOLDER: u32 = 1008;
pub const IDM_ADD_COUNTDOWN: u32 = 1009;
pub const IDM_TOGGLE_STARTUP: u32 = 1010;
pub const IDM_ADD_LINK: u32 = 1011;
pub const IDM_PASTE_CLIPBOARD: u32 = 1012;
pub const IDM_QUICK_SEARCH: u32 = 1013;
pub const IDM_UNDO: u32 = 1014;
pub const IDM_REDO: u32 = 1015;
pub const IDM_TIDY_BOARD: u32 = 1016;
pub const IDM_SORT_TASKS: u32 = 1017;
pub const IDM_THEME_SAGE: u32 = 1018;
pub const IDM_THEME_DARK: u32 = 1019;
pub const IDM_THEME_WARM: u32 = 1020;
pub const IDM_OPACITY_100: u32 = 1021;
pub const IDM_OPACITY_85: u32 = 1022;
pub const IDM_OPACITY_70: u32 = 1023;
pub const IDM_OPACITY_50: u32 = 1024;
pub const IDM_TOGGLE_SNAP: u32 = 1025;
pub const IDM_TOGGLE_PAUSE: u32 = 1026;
pub const IDM_EXPORT_MD: u32 = 1027;
pub const IDM_POMODORO_TOGGLE: u32 = 1028;
pub const IDM_POMODORO_RESET: u32 = 1029;
pub const IDM_POMODORO_CONFIG: u32 = 1030;
/// Pro-only Settings & Widget Gallery Hub entry (emitted only with `pro-ui`).
#[cfg(feature = "pro-ui")]
pub const IDM_SETTINGS: u32 = 1031;
/// Core-only informational entry (no handler; grayed out).
pub const IDM_ABOUT_CORE: u32 = 1032;
pub const IDM_MONITOR_PRIMARY: u32 = 1100;
pub const IDM_MONITOR_BASE: u32 = 1101;

pub struct TrayState {
    pub hwnd: HWND,
    pub nid: NOTIFYICONDATAW,
    pub added: bool,
}
impl TrayState {
    pub fn new(hwnd: HWND) -> Self {
        let mut nid = NOTIFYICONDATAW::default();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = ID_TRAY_ICON;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAYICON;
        unsafe {
            nid.hIcon = LoadIconW(
                windows::Win32::Foundation::HINSTANCE(std::ptr::null_mut()),
                IDI_APPLICATION,
            )
            .unwrap_or_default();
            let tip = wide("DeskBoard");
            let len = tip.len().min(nid.szTip.len());
            for i in 0..len.saturating_sub(1) {
                nid.szTip[i] = tip[i];
            }
        }
        Self {
            hwnd,
            nid,
            added: false,
        }
    }
    pub fn add(&mut self) -> bool {
        unsafe {
            let ok = Shell_NotifyIconW(NIM_ADD, &self.nid);
            self.added = ok.as_bool();
            self.added
        }
    }
    pub fn remove(&mut self) {
        if self.added {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.nid);
            }
            self.added = false;
        }
    }
    pub fn show_menu(
        &self,
        hwnd: HWND,
        show_archived: bool,
        start_with_windows: bool,
        theme: crate::model::BoardTheme,
        opacity: f32,
        snap_to_grid: bool,
        paused: bool,
        can_undo: bool,
        can_redo: bool,
        target_monitor: Option<&str>,
        monitors: &[crate::desktop::MonitorEntry],
    ) {
        unsafe {
            let Ok(hmenu) = CreatePopupMenu() else {
                return;
            };
            let add_item = |m: HMENU, flags: MENU_ITEM_FLAGS, id: u32, label: &str| {
                let _ = AppendMenuW(m, flags, id as usize, PCWSTR(wide(label).as_ptr()));
            };
            add_item(hmenu, MF_STRING, IDM_ADD_NOTE, "Add note");
            add_item(hmenu, MF_STRING, IDM_ADD_TASK, "Add task");
            if crate::render::PRO_HEADER_UI {
                add_item(hmenu, MF_STRING, IDM_ADD_LINK, "Add web link / app...");
                add_item(hmenu, MF_STRING, IDM_ADD_FOLDER, "Add folder shortcut...");
                add_item(hmenu, MF_STRING, IDM_ADD_SHORTCUTS, "Add shortcuts card");
                add_item(hmenu, MF_STRING, IDM_ADD_COUNTDOWN, "Add countdown widget...");
            }
            add_item(
                hmenu,
                MF_STRING,
                IDM_PASTE_CLIPBOARD,
                "Paste from clipboard (Ctrl+Alt+V)",
            );
            if crate::render::PRO_HEADER_UI {
                add_item(
                    hmenu,
                    MF_STRING,
                    IDM_QUICK_SEARCH,
                    "Quick search (Ctrl+Alt+K)",
                );
                #[cfg(feature = "pro-ui")]
                add_item(
                    hmenu,
                    MF_STRING,
                    IDM_SETTINGS,
                    "Settings & Widget Gallery...",
                );
            }
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            add_item(
                hmenu,
                if can_undo {
                    MF_STRING
                } else {
                    MF_STRING | MF_GRAYED
                },
                IDM_UNDO,
                "Undo",
            );
            add_item(
                hmenu,
                if can_redo {
                    MF_STRING
                } else {
                    MF_STRING | MF_GRAYED
                },
                IDM_REDO,
                "Redo",
            );
            add_item(hmenu, MF_STRING, IDM_TIDY_BOARD, "Tidy pinboard");
            add_item(hmenu, MF_STRING, IDM_SORT_TASKS, "Sort tasks by priority");
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());

            if crate::render::PRO_HEADER_UI {
                if let Ok(happear) = CreatePopupMenu() {
                for (t, id, lbl) in [
                    (crate::model::BoardTheme::Sage, IDM_THEME_SAGE, "Theme: Sage Light"),
                    (crate::model::BoardTheme::Dark, IDM_THEME_DARK, "Theme: Studio Dark"),
                    (crate::model::BoardTheme::Warm, IDM_THEME_WARM, "Theme: Warm Paper"),
                ] {
                    let f = if theme == t {
                        MF_STRING | MF_CHECKED
                    } else {
                        MF_STRING
                    };
                    add_item(happear, f, id, lbl);
                }
                let _ = AppendMenuW(happear, MF_SEPARATOR, 0, PCWSTR::null());
                for (val, id, lbl) in [
                    (0.96f32, IDM_OPACITY_100, "Opacity: Solid (96%)"),
                    (0.85f32, IDM_OPACITY_85, "Opacity: Translucent (85%)"),
                    (0.70f32, IDM_OPACITY_70, "Opacity: Glass (70%)"),
                    (0.50f32, IDM_OPACITY_50, "Opacity: Subtle (50%)"),
                ] {
                    let f = if (opacity - val).abs() < 0.06 {
                        MF_STRING | MF_CHECKED
                    } else {
                        MF_STRING
                    };
                    add_item(happear, f, id, lbl);
                }
                let _ = AppendMenuW(happear, MF_SEPARATOR, 0, PCWSTR::null());
                add_item(
                    happear,
                    if snap_to_grid {
                        MF_STRING | MF_CHECKED
                    } else {
                        MF_STRING
                    },
                    IDM_TOGGLE_SNAP,
                    "Snap cards to 20px grid",
                );
                let _ = AppendMenuW(
                    hmenu,
                    MF_POPUP,
                    happear.0 as usize,
                    PCWSTR(wide("Appearance & Grid").as_ptr()),
                );
            }
            }

            if crate::render::PRO_HEADER_UI {
                if let Ok(hpomo) = CreatePopupMenu() {
                add_item(hpomo, MF_STRING, IDM_POMODORO_TOGGLE, "Start / Pause Focus Timer");
                add_item(hpomo, MF_STRING, IDM_POMODORO_RESET, "Reset Focus Timer");
                add_item(hpomo, MF_STRING, IDM_POMODORO_CONFIG, "Timer Settings...");
                let _ = AppendMenuW(
                    hmenu,
                    MF_POPUP,
                    hpomo.0 as usize,
                    PCWSTR(wide("Focus Timer (Pomodoro)").as_ptr()),
                );
            }
            }

            if crate::render::PRO_HEADER_UI {
                if !monitors.is_empty() {
                if let Ok(hmon) = CreatePopupMenu() {
                    add_item(
                        hmon,
                        if target_monitor.is_none() {
                            MF_STRING | MF_CHECKED
                        } else {
                            MF_STRING
                        },
                        IDM_MONITOR_PRIMARY,
                        "Primary Monitor (Default)",
                    );
                    for (idx, m) in monitors.iter().enumerate() {
                        let checked = target_monitor
                            .map_or(false, |tm| tm.eq_ignore_ascii_case(&m.name));
                        let lbl = if m.is_primary {
                            format!("{} (Primary)", m.name)
                        } else {
                            m.name.clone()
                        };
                        add_item(
                            hmon,
                            if checked {
                                MF_STRING | MF_CHECKED
                            } else {
                                MF_STRING
                            },
                            IDM_MONITOR_BASE + idx as u32,
                            &lbl,
                        );
                    }
                    let _ = AppendMenuW(
                        hmenu,
                        MF_POPUP,
                        hmon.0 as usize,
                        PCWSTR(wide("Display Monitor").as_ptr()),
                    );
                }
                }
            }

            add_item(
                hmenu,
                if paused {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                },
                IDM_TOGGLE_PAUSE,
                "Pause / Hide board",
            );
            add_item(
                hmenu,
                if show_archived {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                },
                IDM_TOGGLE_ARCHIVED,
                "Show archived notes",
            );
            add_item(
                hmenu,
                if start_with_windows {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                },
                IDM_TOGGLE_STARTUP,
                "Start with Windows",
            );
            add_item(hmenu, MF_STRING, IDM_EXPORT_MD, "Export board to Markdown");
            add_item(hmenu, MF_STRING, IDM_RELOAD, "Reload");
            add_item(hmenu, MF_STRING, IDM_OPEN_FOLDER, "Open data folder");
            if !crate::render::PRO_HEADER_UI {
                add_item(
                    hmenu,
                    MF_STRING | MF_GRAYED,
                    IDM_ABOUT_CORE,
                    "About DeskBoard Core (MIT open-source)",
                );
            }
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            add_item(hmenu, MF_STRING, IDM_DETACH_QUIT, "Detach and quit");

            let _ = SetForegroundWindow(hwnd);
            let mut pt = windows::Win32::Foundation::POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = TrackPopupMenu(hmenu, TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, None);
            let _ = PostMessageW(hwnd, WM_NULL, windows::Win32::Foundation::WPARAM(0), windows::Win32::Foundation::LPARAM(0));
            let _ = DestroyMenu(hmenu);
        }
    }
}
impl Drop for TrayState {
    fn drop(&mut self) {
        self.remove();
    }
}
