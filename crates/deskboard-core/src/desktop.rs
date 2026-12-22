use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    GetLastError, SetLastError, BOOL, COLORREF, HWND, LPARAM, POINT, RECT, WIN32_ERROR, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, ScreenToClient, HDC, HMONITOR,
    MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetClassNameW, GetSystemMetrics, GetWindow, SendMessageTimeoutW,
    SystemParametersInfoW, GW_CHILD, GW_HWNDNEXT, SMTO_NORMAL, SM_CXSCREEN, SM_CYSCREEN,
    SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

pub struct DesktopAttachment {
    pub host: HWND,
    pub board_hwnd: HWND,
    pub attached: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellHost {
    ClassicWorkerW(HWND),
    Progman24H2 {
        progman: HWND,
        shell_view: HWND,
        workerw: Option<HWND>,
    },
}

impl ShellHost {
    pub fn parent_hwnd(&self) -> HWND {
        match *self {
            ShellHost::ClassicWorkerW(hwnd) => hwnd,
            ShellHost::Progman24H2 { progman, .. } => progman,
        }
    }
}

#[derive(Clone, Copy)]
struct ShellWindow {
    is_workerw: bool,
    has_desktop_view: bool,
}

fn classic_wallpaper_host_index(windows: &[ShellWindow]) -> Option<usize> {
    let icon_host = windows
        .iter()
        .position(|window| window.is_workerw && window.has_desktop_view)?;

    windows
        .iter()
        .enumerate()
        .skip(icon_host + 1)
        .find_map(|(index, window)| {
            (window.is_workerw && !window.has_desktop_view).then_some(index)
        })
}

fn child_style_for_attachment(style: u32) -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{WS_CHILD, WS_POPUP};
    (style & !WS_POPUP.0) | WS_CHILD.0
}

fn ex_style_for_attachment(ex_style: u32, layered: bool) -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };
    let mut updated = ex_style | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0;
    if layered {
        updated |= WS_EX_LAYERED.0;
    } else {
        updated &= !WS_EX_LAYERED.0;
    }
    updated
}

pub fn work_area_in_host_client(host: HWND) -> (i32, i32, i32, i32) {
    work_area_in_host_client_for(host, None)
}

pub fn work_area_in_host_client_for(host: HWND, target_monitor: Option<&str>) -> (i32, i32, i32, i32) {
    let wa = work_area_for_monitor(target_monitor);
    let w = wa.right - wa.left;
    let h = wa.bottom - wa.top;
    let mut pt = POINT {
        x: wa.left,
        y: wa.top,
    };
    unsafe {
        if !host.0.is_null() {
            let _ = ScreenToClient(host, &mut pt);
        }
    }
    (pt.x, pt.y, w, h)
}

#[derive(Debug, Clone)]
pub struct MonitorEntry {
    pub name: String,
    pub work_area: RECT,
    pub is_primary: bool,
    pub dpi: u32,
}

pub fn enumerate_monitors() -> Vec<MonitorEntry> {
    unsafe {
        let mut list: Vec<MonitorEntry> = Vec::new();
        unsafe extern "system" fn mon_proc(
            hmon: HMONITOR,
            _hdc: HDC,
            _lprect: *mut RECT,
            lparam: LPARAM,
        ) -> BOOL {
            let list = &mut *(lparam.0 as *mut Vec<MonitorEntry>);
            let mut mi = MONITORINFOEXW::default();
            mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(hmon, &mut mi as *mut _ as *mut MONITORINFO).as_bool() {
                let end = mi
                    .szDevice
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(mi.szDevice.len());
                let name = String::from_utf16_lossy(&mi.szDevice[..end]);
                let mut dpi_x = 96u32;
                let mut dpi_y = 96u32;
                let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
                list.push(MonitorEntry {
                    name,
                    work_area: mi.monitorInfo.rcWork,
                    is_primary: (mi.monitorInfo.dwFlags & 1) != 0, // MONITORINFOF_PRIMARY
                    dpi: if dpi_x == 0 { 96 } else { dpi_x },
                });
            }
            BOOL(1)
        }
        let _ = EnumDisplayMonitors(
            HDC(null_mut()),
            None,
            Some(mon_proc),
            LPARAM(&mut list as *mut _ as isize),
        );
        list
    }
}

pub fn work_area_for_monitor(target: Option<&str>) -> RECT {
    if let Some(name) = target {
        if let Some(found) = enumerate_monitors()
            .into_iter()
            .find(|m| m.name.eq_ignore_ascii_case(name))
        {
            if found.work_area.right > found.work_area.left
                && found.work_area.bottom > found.work_area.top
            {
                return found.work_area;
            }
        }
    }
    primary_work_area()
}

pub fn dpi_for_monitor(target: Option<&str>) -> u32 {
    let mons = enumerate_monitors();
    if let Some(name) = target {
        if let Some(found) = mons.iter().find(|m| m.name.eq_ignore_ascii_case(name)) {
            return found.dpi;
        }
    }
    mons.into_iter()
        .find(|m| m.is_primary)
        .map(|m| m.dpi)
        .unwrap_or(96)
}

impl DesktopAttachment {
    pub fn is_attached(&self) -> bool {
        self.attached
    }
}

pub fn init_dpi_awareness() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn poke_progman() {
    unsafe {
        let w = wide("Progman");
        if let Ok(progman) = FindWindowW(PCWSTR(w.as_ptr()), PCWSTR::null()) {
            if progman.0.is_null() {
                return;
            }
            let mut result = 0usize;
            // Windows 10 and Windows 11 24H2+ both respond to 0x052C (0x0D, 0x01)
            // to ensure the desktop WorkerW layer is spawned/raised.
            let _ = SendMessageTimeoutW(
                progman,
                0x052C,
                WPARAM(0x0D),
                LPARAM(0x01),
                SMTO_NORMAL,
                1000,
                Some(&mut result),
            );
        }
    }
}

pub fn find_shell_host() -> Option<ShellHost> {
    poke_progman();
    for _ in 0..3 {
        if let Some(h) = find_workerw_classic() {
            #[cfg(debug_assertions)]
            crate::debug_trace(&format!(
                "[DEBUG-BOARD-TRACE] selected classic WorkerW host hwnd={}",
                h.0 as usize
            ));
            return Some(ShellHost::ClassicWorkerW(h));
        }
        if let Some(host) = find_progman_24h2() {
            #[cfg(debug_assertions)]
            if let ShellHost::Progman24H2 {
                progman,
                shell_view,
                workerw,
            } = host
            {
                crate::debug_trace(&format!(
                    "[DEBUG-BOARD-TRACE] selected Progman24H2 host hwnd={} shell_view={} workerw={:?}",
                    progman.0 as usize,
                    shell_view.0 as usize,
                    workerw.map(|w| w.0 as usize)
                ));
            }
            return Some(host);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        poke_progman();
    }
    let host = find_workerw_classic()
        .map(ShellHost::ClassicWorkerW)
        .or_else(find_progman_24h2);
    #[cfg(debug_assertions)]
    if host.is_none() {
        crate::debug_trace("[DEBUG-BOARD-TRACE] no shell host found");
    }
    host
}

fn find_workerw_classic() -> Option<HWND> {
    unsafe {
        struct EnumeratedWindow {
            hwnd: HWND,
            description: ShellWindow,
        }

        let mut windows: Vec<EnumeratedWindow> = Vec::new();
        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let windows = &mut *(lparam.0 as *mut Vec<EnumeratedWindow>);
            let mut buf = [0u16; 256];
            let len = GetClassNameW(hwnd, &mut buf);
            let is_workerw = len > 0 && String::from_utf16_lossy(&buf[..len as usize]) == "WorkerW";
            let mut has_desktop_view = false;
            if is_workerw {
                let mut child = match GetWindow(hwnd, GW_CHILD) {
                    Ok(h) => h,
                    Err(_) => HWND(null_mut()),
                };
                while !child.0.is_null() {
                    let mut cbuf = [0u16; 256];
                    let clen = GetClassNameW(child, &mut cbuf);
                    let cname = if clen > 0 {
                        String::from_utf16_lossy(&cbuf[..clen as usize])
                    } else {
                        String::new()
                    };
                    if cname == "SHELLDLL_DefView" {
                        has_desktop_view = true;
                        break;
                    }
                    child = match GetWindow(child, GW_HWNDNEXT) {
                        Ok(h) => h,
                        Err(_) => HWND(null_mut()),
                    };
                }
            }
            windows.push(EnumeratedWindow {
                hwnd,
                description: ShellWindow {
                    is_workerw,
                    has_desktop_view,
                },
            });
            BOOL(1)
        }
        use windows::Win32::UI::WindowsAndMessaging::EnumWindows;
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut windows as *mut _ as isize));
        let descriptions: Vec<_> = windows.iter().map(|window| window.description).collect();
        classic_wallpaper_host_index(&descriptions)
            .and_then(|index| windows.get(index).map(|w| w.hwnd))
    }
}

fn find_progman_24h2() -> Option<ShellHost> {
    unsafe {
        let w = wide("Progman");
        let progman = match FindWindowW(PCWSTR(w.as_ptr()), PCWSTR::null()) {
            Ok(h) => h,
            Err(_) => return None,
        };
        if progman.0.is_null() {
            return None;
        }
        let mut shell_view: Option<HWND> = None;
        let mut workerw: Option<HWND> = None;
        let mut child = match GetWindow(progman, GW_CHILD) {
            Ok(h) => h,
            Err(_) => HWND(null_mut()),
        };
        while !child.0.is_null() {
            let mut buf = [0u16; 256];
            let len = GetClassNameW(child, &mut buf);
            let name = if len > 0 {
                String::from_utf16_lossy(&buf[..len as usize])
            } else {
                String::new()
            };
            if name == "SHELLDLL_DefView" && shell_view.is_none() {
                shell_view = Some(child);
            } else if name == "WorkerW" && workerw.is_none() {
                workerw = Some(child);
            }
            child = match GetWindow(child, GW_HWNDNEXT) {
                Ok(h) => h,
                Err(_) => HWND(null_mut()),
            };
        }
        shell_view.map(|sv| ShellHost::Progman24H2 {
            progman,
            shell_view: sv,
            workerw,
        })
    }
}

pub fn primary_work_area() -> RECT {
    unsafe {
        let mut rect = RECT::default();
        let ok = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut rect as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if ok.is_ok() && rect.right > rect.left && rect.bottom > rect.top {
            return rect;
        }
        let hmon = MonitorFromWindow(
            HWND(null_mut()),
            windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTOPRIMARY,
        );
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            return mi.rcWork;
        }
        let w = GetSystemMetrics(SM_CXSCREEN);
        let h = GetSystemMetrics(SM_CYSCREEN);
        RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        }
    }
}

pub fn attach_board_to_host(board_hwnd: HWND, host: ShellHost) -> windows::core::Result<()> {
    attach_board_to_host_on_monitor(board_hwnd, host, None)
}

pub fn attach_board_to_host_on_monitor(
    board_hwnd: HWND,
    host: ShellHost,
    target_monitor: Option<&str>,
) -> windows::core::Result<()> {
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongW, SetLayeredWindowAttributes, SetParent, SetWindowLongW, SetWindowPos,
            GWL_EXSTYLE, GWL_STYLE, HWND_TOP, LWA_ALPHA, SWP_FRAMECHANGED, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
        };
        let parent_hwnd = host.parent_hwnd();
        let use_layered = matches!(host, ShellHost::Progman24H2 { .. });

        let style = GetWindowLongW(board_hwnd, GWL_STYLE) as u32;
        SetLastError(WIN32_ERROR(0));
        let previous_style = SetWindowLongW(
            board_hwnd,
            GWL_STYLE,
            child_style_for_attachment(style) as i32,
        );
        if previous_style == 0 && GetLastError().0 != 0 {
            return Err(windows::core::Error::from_win32());
        }

        let ex_style = GetWindowLongW(board_hwnd, GWL_EXSTYLE) as u32;
        SetLastError(WIN32_ERROR(0));
        let prev_ex = SetWindowLongW(
            board_hwnd,
            GWL_EXSTYLE,
            ex_style_for_attachment(ex_style, use_layered) as i32,
        );
        if prev_ex == 0 && GetLastError().0 != 0 {
            return Err(windows::core::Error::from_win32());
        }

        let prev = match SetParent(board_hwnd, parent_hwnd) {
            Ok(h) => h,
            Err(_) => {
                let last = windows::Win32::Foundation::GetLastError();
                if last.0 != 0 {
                    return Err(windows::core::Error::from_win32());
                }
                HWND(null_mut())
            }
        };
        if prev.0.is_null() {
            let last = windows::Win32::Foundation::GetLastError();
            if last.0 != 0 {
                return Err(windows::core::Error::from_win32());
            }
        }

        if use_layered {
            // Windows 11 24H2+ Progman uses WS_EX_NOREDIRECTIONBITMAP; child layers
            // must be WS_EX_LAYERED with LWA_ALPHA so DWM composites them properly.
            SetLayeredWindowAttributes(board_hwnd, COLORREF(0), 255, LWA_ALPHA)?;
        }

        let (x, y, w, h) = work_area_in_host_client_for(parent_hwnd, target_monitor);
        let z_insert_after = match host {
            ShellHost::ClassicWorkerW(_) => HWND_TOP,
            ShellHost::Progman24H2 { shell_view, .. } => shell_view,
        };
        SetWindowPos(
            board_hwnd,
            z_insert_after,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
        )?;
        if let ShellHost::Progman24H2 { progman, .. } = host {
            // Keep all WorkerW wallpaper layers strictly behind board_hwnd (important on Win11 Virtual Desktop switches).
            let mut cur = GetWindow(progman, GW_CHILD).unwrap_or(HWND(null_mut()));
            let mut to_push_back = Vec::new();
            let mut seen_board = false;
            while !cur.0.is_null() {
                if cur == board_hwnd {
                    seen_board = true;
                } else if !seen_board {
                    let mut buf = [0u16; 64];
                    let len = GetClassNameW(cur, &mut buf);
                    if len > 0 && String::from_utf16_lossy(&buf[..len as usize]) == "WorkerW" {
                        to_push_back.push(cur);
                    }
                }
                cur = GetWindow(cur, GW_HWNDNEXT).unwrap_or(HWND(null_mut()));
            }
            let mut after = board_hwnd;
            for ww in to_push_back {
                let _ = SetWindowPos(
                    ww,
                    after,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                after = ww;
            }
        }
        #[cfg(debug_assertions)]
        crate::debug_trace(&format!(
            "[DEBUG-BOARD-TRACE] attached board={} host={} layered={} bounds={}x{} at {},{}",
            board_hwnd.0 as usize, parent_hwnd.0 as usize, use_layered, w, h, x, y
        ));
        Ok(())
    }
}

/// Checks whether `board_hwnd` is still properly parented, visible, sized, and ordered
/// relative to the desktop host (e.g. after switching Windows Virtual Desktops).
/// Returns `Some(host_hwnd)` on valid/repaired attachment, or `None` if no shell host is available.
pub fn verify_and_repair_attachment(board_hwnd: HWND, current_host: Option<HWND>) -> Option<HWND> {
    verify_and_repair_attachment_on_monitor(board_hwnd, current_host, None)
}

pub fn verify_and_repair_attachment_on_monitor(
    board_hwnd: HWND,
    current_host: Option<HWND>,
    target_monitor: Option<&str>,
) -> Option<HWND> {
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{
            GetClientRect, GetParent, GetWindowLongW, IsWindow, IsWindowVisible, GWL_EXSTYLE,
            WS_EX_LAYERED,
        };
        if board_hwnd.0.is_null() || !IsWindow(board_hwnd).as_bool() {
            return None;
        }
        let detected = find_workerw_classic()
            .map(ShellHost::ClassicWorkerW)
            .or_else(find_progman_24h2)
            .or_else(find_shell_host)?;

        let expected_parent = detected.parent_hwnd();
        let actual_parent = GetParent(board_hwnd).unwrap_or(HWND(null_mut()));
        let visible = IsWindowVisible(board_hwnd).as_bool();
        let mut needs_repair =
            !visible || actual_parent != expected_parent || current_host != Some(expected_parent);

        if !needs_repair {
            let mut cr = RECT::default();
            if GetClientRect(board_hwnd, &mut cr).is_ok() {
                let (_, _, ew, eh) = work_area_in_host_client_for(expected_parent, target_monitor);
                if (cr.right - cr.left) != ew || (cr.bottom - cr.top) != eh {
                    needs_repair = true;
                }
            }
        }

        if !needs_repair {
            match detected {
                ShellHost::Progman24H2 {
                    progman,
                    shell_view,
                    ..
                } => {
                    let ex = GetWindowLongW(board_hwnd, GWL_EXSTYLE) as u32;
                    if (ex & WS_EX_LAYERED.0) == 0 {
                        needs_repair = true;
                    } else {
                        let mut cur = GetWindow(progman, GW_CHILD).unwrap_or(HWND(null_mut()));
                        let mut seen_shell = false;
                        let mut seen_board = false;
                        while !cur.0.is_null() {
                            if cur == shell_view {
                                seen_shell = true;
                            } else if cur == board_hwnd {
                                if !seen_shell {
                                    needs_repair = true;
                                    break;
                                }
                                seen_board = true;
                            } else if !seen_board {
                                let mut buf = [0u16; 64];
                                let len = GetClassNameW(cur, &mut buf);
                                if len > 0
                                    && String::from_utf16_lossy(&buf[..len as usize]) == "WorkerW"
                                {
                                    needs_repair = true;
                                    break;
                                }
                            }
                            cur = GetWindow(cur, GW_HWNDNEXT).unwrap_or(HWND(null_mut()));
                        }
                        if !seen_board || !seen_shell {
                            needs_repair = true;
                        }
                    }
                }
                ShellHost::ClassicWorkerW(ww) => {
                    let top_child = GetWindow(ww, GW_CHILD).unwrap_or(HWND(null_mut()));
                    if top_child != board_hwnd {
                        needs_repair = true;
                    }
                }
            }
        }

        if needs_repair {
            if attach_board_to_host_on_monitor(board_hwnd, detected, target_monitor).is_ok() {
                return Some(expected_parent);
            }
            return None;
        }
        Some(expected_parent)
    }
}

pub fn detach_board(board_hwnd: HWND) {
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongW, IsWindow, SetParent, SetWindowLongW, ShowWindow, GWL_EXSTYLE, SW_HIDE,
            WS_EX_LAYERED,
        };
        if board_hwnd.0.is_null() {
            return;
        }
        if !IsWindow(board_hwnd).as_bool() {
            return;
        }
        // Idempotent: safe to call repeatedly; remove parent if attached
        let _ = ShowWindow(board_hwnd, SW_HIDE);
        let _ = SetParent(board_hwnd, HWND(null_mut()));
        let ex = GetWindowLongW(board_hwnd, GWL_EXSTYLE) as u32;
        if ex & WS_EX_LAYERED.0 != 0 {
            let _ = SetWindowLongW(board_hwnd, GWL_EXSTYLE, (ex & !WS_EX_LAYERED.0) as i32);
        }
    }
}

/// Single-instance mutex name shared by Core and Pro (installer contract).
pub const SINGLE_INSTANCE_MUTEX_NAME: &str = r"Local\DeskBoardRunningMutex";

/// Registered shutdown message: the Inno Setup installer broadcasts this so
/// a wallpaper-attached instance detaches cleanly before upgrade/uninstall.
pub fn shutdown_message_id() -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW;
    unsafe {
        let mut buf: Vec<u16> = std::ffi::OsStr::new("WM_DESKBOARD_SHUTDOWN")
            .encode_wide()
            .chain(Some(0))
            .collect();
        RegisterWindowMessageW(PCWSTR(buf.as_mut_ptr()))
    }
}

/// Claim the single-instance mutex shared by Core and Pro. Returns `false` if
/// another instance is running. The handle is deliberately never closed:
/// Windows releases it when the process exits.
pub fn claim_single_instance() -> bool {
    claim_mutex(SINGLE_INSTANCE_MUTEX_NAME)
}

fn claim_mutex(name: &str) -> bool {
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    let name: Vec<u16> = std::ffi::OsStr::new(name)
        .encode_wide()
        .chain(Some(0))
        .collect();
    unsafe {
        let created = CreateMutexW(None, false, PCWSTR(name.as_ptr()));
        // Read before anything else can change the thread's last error.
        let last_error = GetLastError();
        created.is_ok() && last_error != ERROR_ALREADY_EXISTS
    }
}

/// Broadcast the graceful-shutdown message to a running instance.
pub fn signal_running_instance_shutdown() -> bool {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, HWND_BROADCAST};
    let id = shutdown_message_id();
    if id == 0 {
        return false;
    }
    unsafe { PostMessageW(HWND_BROADCAST, id, WPARAM(0), LPARAM(0)).is_ok() }
}

pub fn is_desktop_visible_at(pt_x: i32, pt_y: i32) -> bool {
    unsafe {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowRect, WindowFromPoint,
        };
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return true;
        }
        let mut buf = [0u16; 256];
        let len = GetClassNameW(fg, &mut buf);
        let fg_name = if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        };
        let shell_classes = [
            "Progman",
            "WorkerW",
            "SHELLDLL_DefView",
            "SysListView32",
            "DeskBoardWallpaper",
            "DeskBoardResizeCursor",
            "DeskBoardQuickSearch",
        ];
        if shell_classes.contains(&fg_name.as_str()) || fg_name.is_empty() {
            return true;
        }
        let pt = POINT { x: pt_x, y: pt_y };
        let hit = WindowFromPoint(pt);
        let mut r = RECT::default();
        if GetWindowRect(fg, &mut r).is_ok() {
            if pt_x >= r.left && pt_x < r.right && pt_y >= r.top && pt_y < r.bottom {
                let mut hbuf = [0u16; 256];
                let hlen = if !hit.0.is_null() {
                    GetClassNameW(hit, &mut hbuf)
                } else {
                    0
                };
                let hit_name = if hlen > 0 {
                    String::from_utf16_lossy(&hbuf[..hlen as usize])
                } else {
                    String::new()
                };
                if shell_classes.contains(&hit_name.as_str()) {
                    return true;
                }
                return false;
            }
        }

        true
    }
}

#[cfg(test)]
mod tests {
    use super::{
        child_style_for_attachment, claim_mutex, classic_wallpaper_host_index, ex_style_for_attachment,
        ShellWindow,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
    };

    #[test]
    fn selects_workerw_after_the_desktop_view_host() {
        let windows = [
            ShellWindow {
                is_workerw: true,
                has_desktop_view: true,
            },
            ShellWindow {
                is_workerw: false,
                has_desktop_view: false,
            },
            ShellWindow {
                is_workerw: true,
                has_desktop_view: false,
            },
        ];

        assert_eq!(classic_wallpaper_host_index(&windows), Some(2));
    }

    #[test]
    fn does_not_select_the_workerw_that_hosts_desktop_icons() {
        let windows = [ShellWindow {
            is_workerw: true,
            has_desktop_view: true,
        }];

        assert_eq!(classic_wallpaper_host_index(&windows), None);
    }

    #[test]
    fn converts_popup_style_to_child_while_preserving_visibility() {
        assert_eq!(
            child_style_for_attachment(WS_POPUP.0 | WS_VISIBLE.0),
            WS_CHILD.0 | WS_VISIBLE.0
        );
    }

    #[test]
    fn sets_layered_and_noactivate_ex_styles_for_24h2_attachment() {
        let ex = ex_style_for_attachment(WS_EX_TOOLWINDOW.0, true);
        assert_ne!(ex & WS_EX_LAYERED.0, 0);
        assert_ne!(ex & WS_EX_NOACTIVATE.0, 0);
        assert_ne!(ex & WS_EX_TOOLWINDOW.0, 0);

        let non_layered = ex_style_for_attachment(WS_EX_TOOLWINDOW.0 | WS_EX_LAYERED.0, false);
        assert_eq!(non_layered & WS_EX_LAYERED.0, 0);
        assert_ne!(non_layered & WS_EX_NOACTIVATE.0, 0);
    }

    #[test]
    fn second_instance_is_refused() {
        let name = format!(r"Local\DeskBoardTestMutex-{}", std::process::id());
        assert!(claim_mutex(&name));
        assert!(!claim_mutex(&name));
    }
}
