use std::cell::RefCell;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};
use windows::core::{implement, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    BOOL, COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINTL, RECT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, UpdateWindow, HBITMAP,
    HBRUSH, PAINTSTRUCT,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, IWICBitmap, IWICImagingFactory,
    WICBitmapIgnoreAlpha,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoTaskMemFree, IDataObject, CLSCTX_ALL, CLSCTX_INPROC_SERVER,
    DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop, CF_BITMAP,
    CF_HDROP, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{
    DragQueryFileW, FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, HDROP,
    SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW, GetClassNameW, GetClientRect,
    GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, LoadCursorW, PostMessageW,
    RegisterClassW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow, CS_HREDRAW, CS_VREDRAW,
    GUITHREADINFO, GUI_INMOVESIZE, HCURSOR, HMENU, HWND_TOPMOST, IDC_ARROW, LWA_ALPHA,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_ERASEBKGND,
    WM_NCHITTEST, WM_PAINT, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub const WM_DRAGDROP_EVENT: u32 = WM_APP + 102;
const EVENT_OBJECT_CREATE: u32 = 0x8000;
const EVENT_OBJECT_DESTROY: u32 = 0x8001;
const EVENT_OBJECT_SHOW: u32 = 0x8002;
const EVENT_OBJECT_HIDE: u32 = 0x8003;
const OBJID_WINDOW: i32 = 0;
const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;

#[derive(Debug, Clone)]
pub enum DropEvent {
    ExternalDragStarted,
    ShellDragStarted,
    DragEnded,
    DragMove { x: i32, y: i32 },
    DragLeave,
    DropFiles { x: i32, y: i32, paths: Vec<String> },
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn is_supported_image_path(path: &str) -> bool {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    matches!(
        ext.as_deref(),
        Some("png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp" | "ico" | "tif" | "tiff")
    )
}

pub fn is_supported_drop_path(path: &str) -> bool {
    is_supported_image_path(path) || Path::new(path).is_dir()
}

#[derive(Debug, Clone)]
pub enum ClipboardPayload {
    Files(Vec<String>),
    ImagePath(String),
    Text(String),
}

pub fn read_clipboard_payload(
    owner: HWND,
    clipboard_dir: &Path,
) -> Option<ClipboardPayload> {
    unsafe {
        if OpenClipboard(owner).is_err() {
            return None;
        }
        let result = (|| -> Option<ClipboardPayload> {
            if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() {
                if let Ok(handle) = GetClipboardData(CF_HDROP.0 as u32) {
                    let hdrop = HDROP(handle.0);
                    if !hdrop.0.is_null() {
                        let count = DragQueryFileW(hdrop, 0xFFFFFFFF, None);
                        let mut files = Vec::new();
                        for i in 0..count {
                            let len = DragQueryFileW(hdrop, i, None);
                            if len > 0 {
                                let buf_len = (len as usize).saturating_add(1);
                                let mut buf = vec![0u16; buf_len];
                                let copied = DragQueryFileW(hdrop, i, Some(&mut buf));
                                if copied > 0 {
                                    let s = String::from_utf16_lossy(&buf[..copied as usize]);
                                    if is_supported_drop_path(&s) {
                                        files.push(s);
                                    }
                                }
                            }
                        }
                        if !files.is_empty() {
                            return Some(ClipboardPayload::Files(files));
                        }
                    }
                }
            }
            if IsClipboardFormatAvailable(CF_BITMAP.0 as u32).is_ok() {
                if let Ok(handle) = GetClipboardData(CF_BITMAP.0 as u32) {
                    let hbmp = HBITMAP(handle.0);
                    if !hbmp.0.is_null() {
                        if let Some(saved) = save_hbitmap_to_png(hbmp, clipboard_dir) {
                            return Some(ClipboardPayload::ImagePath(saved));
                        }
                    }
                }
            }
            if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
                if let Ok(handle) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
                    let hmem = windows::Win32::Foundation::HGLOBAL(handle.0);
                    let ptr = GlobalLock(hmem) as *const u16;
                    if !ptr.is_null() {
                        let mut len = 0usize;
                        while len < 65536 && *ptr.add(len) != 0 {
                            len += 1;
                        }
                        let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
                        let _ = GlobalUnlock(hmem);
                        if !text.trim().is_empty() {
                            return Some(ClipboardPayload::Text(text));
                        }
                    }
                }
            }
            None
        })();
        let _ = CloseClipboard();
        result
    }
}

unsafe fn save_hbitmap_to_png(hbmp: HBITMAP, dir: &Path) -> Option<String> {
    if std::fs::create_dir_all(dir).is_err() {
        return None;
    }
    let wic: IWICImagingFactory =
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let wic_bmp: IWICBitmap = wic
        .CreateBitmapFromHBITMAP(
            hbmp,
            windows::Win32::Graphics::Gdi::HPALETTE(std::ptr::null_mut()),
            WICBitmapIgnoreAlpha,
        )
        .ok()?;
    let filename = format!("clip_{}.png", chrono::Local::now().timestamp_millis());
    let out_path = dir.join(filename);
    let out_str = out_path.to_string_lossy().to_string();
    let stream = wic.CreateStream().ok()?;
    let wpath = wide(&out_str);
    stream
        .InitializeFromFilename(PCWSTR(wpath.as_ptr()), 0x40000000)
        .ok()?;
    let encoder = wic
        .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
        .ok()?;
    encoder
        .Initialize(&stream, windows::Win32::Graphics::Imaging::WICBitmapEncoderNoCache)
        .ok()?;
    let mut frame = None;
    let mut props = None;
    encoder.CreateNewFrame(&mut frame, &mut props).ok()?;
    let frame = frame?;
    frame.Initialize(None).ok()?;
    let (mut w, mut h) = (0u32, 0u32);
    wic_bmp.GetSize(&mut w, &mut h).ok()?;
    frame.SetSize(w, h).ok()?;
    frame.WriteSource(&wic_bmp, std::ptr::null()).ok()?;
    frame.Commit().ok()?;
    encoder.Commit().ok()?;
    Some(out_str)
}

pub fn pick_folder(owner: HWND) -> Option<String> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let opts = dialog.GetOptions().ok()?;
        dialog
            .SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .ok()?;
        let title = wide("Select a Folder to Pin");
        let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));
        dialog.Show(owner).ok()?;
        let item = dialog.GetResult().ok()?;
        let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let out = pw.to_string().ok();
        CoTaskMemFree(Some(pw.0 as *const _));
        out.filter(|s| !s.is_empty())
    }
}

pub fn pick_image_file(owner: HWND) -> Option<String> {
    unsafe {
        let mut buf = [0u16; 2048];
        let filter: Vec<u16> = "Image Files\0*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp;*.ico;*.tif;*.tiff\0All Files\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title = wide("Select a Photo");
        let mut ofn = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: owner,
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: PWSTR(buf.as_mut_ptr()),
            nMaxFile: buf.len() as u32,
            lpstrTitle: PCWSTR(title.as_ptr()),
            Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
            ..Default::default()
        };
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let path = String::from_utf16_lossy(&buf[..end]);
            if !path.is_empty() {
                return Some(path);
            }
        }
        None
    }
}

unsafe fn extract_image_paths(data_obj: &IDataObject) -> Vec<String> {
    let fmt = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let mut medium = match data_obj.GetData(&fmt) {
        Ok(m) => m,
        Err(_) => return Vec::new(),
    };
    let mut result = Vec::new();
    if medium.tymed == TYMED_HGLOBAL.0 as u32 {
        let hdrop = HDROP(medium.u.hGlobal.0);
        if !hdrop.0.is_null() {
            let count = DragQueryFileW(hdrop, 0xFFFFFFFF, None);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, None);
                if len > 0 {
                    let buf_len = (len as usize).saturating_add(1);
                    let mut buf = vec![0u16; buf_len];
                    let copied = DragQueryFileW(hdrop, i, Some(&mut buf));
                    if copied > 0 {
                        let s = String::from_utf16_lossy(&buf[..copied as usize]);
                        if is_supported_drop_path(&s) {
                            result.push(s);
                        }
                    }
                }
            }
        }
    }
    ReleaseStgMedium(&mut medium);
    result
}

#[implement(IDropTarget)]
struct BoardDropTarget {
    board_hwnd: HWND,
    overlay_hwnd: HWND,
    sibling_hwnd: HWND,
    tx: Sender<DropEvent>,
    has_images: RefCell<bool>,
    last_move_pt: RefCell<Option<(i32, i32)>>,
}

impl IDropTarget_Impl for BoardDropTarget_Impl {
    fn DragEnter(
        &self,
        pdataobj: Option<&IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        unsafe {
            let has_img = pdataobj
                .map(|obj| !extract_image_paths(obj).is_empty())
                .unwrap_or(false);
            *self.has_images.borrow_mut() = has_img;
            *self.last_move_pt.borrow_mut() = Some((pt.x, pt.y));
            #[cfg(debug_assertions)]
            crate::debug_trace(&format!(
                "[DEBUG-DRAG] DragEnter has_img={} pt=({}, {})",
                has_img, pt.x, pt.y
            ));
            if has_img {
                if !pdweffect.is_null() {
                    *pdweffect = DROPEFFECT_COPY;
                }
                let _ = self.tx.send(DropEvent::DragMove { x: pt.x, y: pt.y });
                let _ = PostMessageW(self.board_hwnd, WM_DRAGDROP_EVENT, WPARAM(0), LPARAM(0));
            } else {
                if !pdweffect.is_null() {
                    *pdweffect = DROPEFFECT_NONE;
                }
                if !self.overlay_hwnd.0.is_null() {
                    let _ = ShowWindow(self.overlay_hwnd, SW_HIDE);
                }
                if !self.sibling_hwnd.0.is_null() {
                    let _ = ShowWindow(self.sibling_hwnd, SW_HIDE);
                }
                let _ = self.tx.send(DropEvent::DragLeave);
                let _ = PostMessageW(self.board_hwnd, WM_DRAGDROP_EVENT, WPARAM(0), LPARAM(0));
            }
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        unsafe {
            if *self.has_images.borrow() {
                if !pdweffect.is_null() {
                    *pdweffect = DROPEFFECT_COPY;
                }
                let mut prev = self.last_move_pt.borrow_mut();
                if *prev != Some((pt.x, pt.y)) {
                    *prev = Some((pt.x, pt.y));
                    let _ = self.tx.send(DropEvent::DragMove { x: pt.x, y: pt.y });
                    let _ = PostMessageW(self.board_hwnd, WM_DRAGDROP_EVENT, WPARAM(0), LPARAM(0));
                }
            } else if !pdweffect.is_null() {
                *pdweffect = DROPEFFECT_NONE;
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        unsafe {
            *self.has_images.borrow_mut() = false;
            *self.last_move_pt.borrow_mut() = None;
            let _ = self.tx.send(DropEvent::DragLeave);
            let _ = PostMessageW(self.board_hwnd, WM_DRAGDROP_EVENT, WPARAM(0), LPARAM(0));
        }
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: Option<&IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        unsafe {
            *self.has_images.borrow_mut() = false;
            *self.last_move_pt.borrow_mut() = None;
            let paths = pdataobj
                .map(|obj| extract_image_paths(obj))
                .unwrap_or_default();
            if !paths.is_empty() {
                if !pdweffect.is_null() {
                    *pdweffect = DROPEFFECT_COPY;
                }
                let _ = self.tx.send(DropEvent::DropFiles {
                    x: pt.x,
                    y: pt.y,
                    paths,
                });
            } else if !pdweffect.is_null() {
                *pdweffect = DROPEFFECT_NONE;
            }
            if !self.overlay_hwnd.0.is_null() {
                let _ = ShowWindow(self.overlay_hwnd, SW_HIDE);
            }
            if !self.sibling_hwnd.0.is_null() {
                let _ = ShowWindow(self.sibling_hwnd, SW_HIDE);
            }
            let _ = PostMessageW(self.board_hwnd, WM_DRAGDROP_EVENT, WPARAM(0), LPARAM(0));
        }
        Ok(())
    }
}

static DROP_EVENT_TX: OnceLock<Mutex<Option<Sender<DropEvent>>>> = OnceLock::new();
static BOARD_HWND_FOR_HOOK: AtomicIsize = AtomicIsize::new(0);

fn drop_sender_lock() -> &'static Mutex<Option<Sender<DropEvent>>> {
    DROP_EVENT_TX.get_or_init(|| Mutex::new(None))
}

unsafe fn window_class_name(hwnd: HWND) -> String {
    if hwnd.0.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 256];
    let len = GetClassNameW(hwnd, &mut buf);
    if len > 0 {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        String::new()
    }
}

pub fn should_activate_external_drag_overlay() -> bool {
    unsafe {
        let drag_img_exists = FindWindowW(PCWSTR(wide("SysDragImage").as_ptr()), PCWSTR::null())
            .map(|h| !h.0.is_null())
            .unwrap_or(false);
        if !drag_img_exists {
            return false;
        }
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return true;
        }
        let fg_cls = window_class_name(fg);
        let is_shell = matches!(
            fg_cls.as_str(),
            "Progman"
                | "WorkerW"
                | "SHELLDLL_DefView"
                | "SysListView32"
                | "DeskBoardWallpaper"
                | "DeskBoardOptionsPopup"
                | "DeskBoardEditor"
        );
        if is_shell {
            return false;
        }
        let tid = GetWindowThreadProcessId(fg, None);
        let mut gti = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(tid, &mut gti).is_ok() && (gti.flags.0 & GUI_INMOVESIZE.0) != 0 {
            return false;
        }
        true
    }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if id_object != OBJID_WINDOW || hwnd.0.is_null() {
        return;
    }
    let cls = window_class_name(hwnd);
    if cls != "SysDragImage" {
        return;
    }
    let board_raw = BOARD_HWND_FOR_HOOK.load(Ordering::Relaxed);
    if board_raw == 0 {
        return;
    }
    let board_hwnd = HWND(board_raw as *mut _);
    let evt = if event == EVENT_OBJECT_CREATE || event == EVENT_OBJECT_SHOW {
        let fg = GetForegroundWindow();
        let fg_cls = window_class_name(fg);
        let is_shell = matches!(
            fg_cls.as_str(),
            "Progman"
                | "WorkerW"
                | "SHELLDLL_DefView"
                | "SysListView32"
                | "CabinetWClass"
                | "ExplorerWClass"
        );
        #[cfg(debug_assertions)]
        crate::debug_trace(&format!(
            "[DEBUG-DRAG] SysDragImage event={:#x} fg_cls={} is_shell={}",
            event, fg_cls, is_shell
        ));
        if is_shell {
            DropEvent::ShellDragStarted
        } else {
            DropEvent::ExternalDragStarted
        }
    } else if event == EVENT_OBJECT_DESTROY || event == EVENT_OBJECT_HIDE {
        DropEvent::DragEnded
    } else {
        return;
    };
    if let Ok(guard) = drop_sender_lock().lock() {
        if let Some(tx) = guard.as_ref() {
            let _ = tx.send(evt);
            let _ = PostMessageW(board_hwnd, WM_DRAGDROP_EVENT, WPARAM(0), LPARAM(0));
        }
    }
}

unsafe extern "system" fn overlay_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_NCHITTEST => return LRESULT(1), // HTCLIENT
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.0.is_null() {
                let mut cr = RECT::default();
                let _ = GetClientRect(hwnd, &mut cr);
                let brush = CreateSolidBrush(COLORREF(0x00334F05));
                if !brush.0.is_null() {
                    let _ = FillRect(hdc, &cr, brush);
                    let _ = DeleteObject(brush);
                }
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn pill_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_NCHITTEST => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.0.is_null() {
                let mut cr = RECT::default();
                let _ = GetClientRect(hwnd, &mut cr);
                let dpi = GetDpiForWindow(hwnd);
                let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
                draw_drop_pill(hdc, cr, scale);
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn draw_drop_pill(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    client_rect: RECT,
    s: f32,
) {
    let w = (client_rect.right - client_rect.left) as f32;
    let h = (client_rect.bottom - client_rect.top) as f32;
    if w <= 2.0 || h <= 2.0 {
        return;
    }
    let Ok(factory) = D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
    else {
        return;
    };
    let Ok(dwrite) = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) else {
        return;
    };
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
    let Ok(rt): Result<ID2D1DCRenderTarget, _> = factory.CreateDCRenderTarget(&props) else {
        return;
    };
    if rt.BindDC(hdc, &client_rect).is_err() {
        return;
    }
    rt.BeginDraw();
    rt.Clear(Some(&D2D1_COLOR_F {
        r: 0.02,
        g: 0.31,
        b: 0.20,
        a: 1.0,
    }));
    if let Ok(border) = (&*rt).CreateSolidColorBrush(
        &D2D1_COLOR_F {
            r: 0.82,
            g: 0.90,
            b: 0.85,
            a: 1.0,
        },
        None,
    ) {
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: 1.0,
                top: 1.0,
                right: w - 1.0,
                bottom: h - 1.0,
            },
            radiusX: 10.0 * s,
            radiusY: 10.0 * s,
        };
        rt.DrawRoundedRectangle(&rr, &border, 1.5 * s, None);
    }
    let fam = wide("Segoe UI");
    let loc = wide("en-us");
    if let Ok(fmt) = dwrite.CreateTextFormat(
        PCWSTR(fam.as_ptr()),
        None,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_STRETCH_NORMAL,
        13.0 * s,
        PCWSTR(loc.as_ptr()),
    ) {
        let _ = fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
        let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        let txt: Vec<u16> = "Drop photo or folder here to pin on DeskBoard"
            .encode_utf16()
            .collect();
        if let Ok(tl) = dwrite.CreateTextLayout(&txt, &fmt, w, h) {
            if let Ok(white) = (&*rt).CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                },
                None,
            ) {
                rt.DrawTextLayout(
                    D2D_POINT_2F { x: 0.0, y: 0.0 },
                    &tl,
                    &white,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                );
            }
        }
    }
    let _ = rt.EndDraw(None, None);
}

pub struct DragDropManager {
    overlay_hwnd: HWND,
    pill_hwnd: HWND,
    win_hook: HWINEVENTHOOK,
    overlay_target: Option<IDropTarget>,
    pill_target: Option<IDropTarget>,
}

impl DragDropManager {
    pub fn init(board_hwnd: HWND, tx: Sender<DropEvent>) -> Option<Self> {
        unsafe {
            let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            let overlay_cls = wide("DeskBoardDropOverlay");
            let wc_o = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(overlay_wndproc),
                hInstance: hinst,
                lpszClassName: PCWSTR(overlay_cls.as_ptr()),
                hbrBackground: HBRUSH(std::ptr::null_mut()),
                hCursor: LoadCursorW(HINSTANCE(std::ptr::null_mut()), IDC_ARROW)
                    .unwrap_or(HCURSOR(std::ptr::null_mut())),
                ..Default::default()
            };
            RegisterClassW(&wc_o);
            let overlay_hwnd = CreateWindowExW(
                // Do NOT set WS_EX_NOACTIVATE on RegisterDragDrop windows:
                // Windows OLE DoDragDrop can skip WS_EX_NOACTIVATE targets.
                WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0),
                PCWSTR(overlay_cls.as_ptr()),
                PCWSTR(wide("DeskBoardDropOverlay").as_ptr()),
                WINDOW_STYLE(WS_POPUP.0),
                0,
                0,
                100,
                100,
                HWND(std::ptr::null_mut()),
                HMENU(std::ptr::null_mut()),
                hinst,
                None,
            )
            .ok()?;
            let _ = SetLayeredWindowAttributes(overlay_hwnd, COLORREF(0), 24, LWA_ALPHA);

            let pill_cls = wide("DeskBoardDropPill");
            let wc_p = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(pill_wndproc),
                hInstance: hinst,
                lpszClassName: PCWSTR(pill_cls.as_ptr()),
                hbrBackground: HBRUSH(std::ptr::null_mut()),
                hCursor: LoadCursorW(HINSTANCE(std::ptr::null_mut()), IDC_ARROW)
                    .unwrap_or(HCURSOR(std::ptr::null_mut())),
                ..Default::default()
            };
            RegisterClassW(&wc_p);
            let pill_hwnd = match CreateWindowExW(
                WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0),
                PCWSTR(pill_cls.as_ptr()),
                PCWSTR(wide("DeskBoardDropPill").as_ptr()),
                WINDOW_STYLE(WS_POPUP.0),
                0,
                0,
                380,
                52,
                HWND(std::ptr::null_mut()),
                HMENU(std::ptr::null_mut()),
                hinst,
                None,
            ) {
                Ok(h) => h,
                Err(_) => {
                    let _ = DestroyWindow(overlay_hwnd);
                    return None;
                }
            };

            let overlay_target: IDropTarget = BoardDropTarget {
                board_hwnd,
                overlay_hwnd,
                sibling_hwnd: pill_hwnd,
                tx: tx.clone(),
                has_images: RefCell::new(false),
                last_move_pt: RefCell::new(None),
            }
            .into();
            if let Err(err) = RegisterDragDrop(overlay_hwnd, &overlay_target) {
                #[cfg(debug_assertions)]
                crate::debug_trace(&format!(
                    "[DEBUG-DRAG] RegisterDragDrop(overlay) failed: {err:?}"
                ));
                let _ = err;
            }

            let pill_target: IDropTarget = BoardDropTarget {
                board_hwnd,
                overlay_hwnd: pill_hwnd,
                sibling_hwnd: overlay_hwnd,
                tx: tx.clone(),
                has_images: RefCell::new(false),
                last_move_pt: RefCell::new(None),
            }
            .into();
            if let Err(err) = RegisterDragDrop(pill_hwnd, &pill_target) {
                #[cfg(debug_assertions)]
                crate::debug_trace(&format!(
                    "[DEBUG-DRAG] RegisterDragDrop(pill) failed: {err:?}"
                ));
                let _ = err;
            }

            if let Ok(mut g) = drop_sender_lock().lock() {
                *g = Some(tx);
            }
            BOARD_HWND_FOR_HOOK.store(board_hwnd.0 as isize, Ordering::Relaxed);
            let win_hook = SetWinEventHook(
                EVENT_OBJECT_CREATE,
                EVENT_OBJECT_HIDE,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );

            Some(Self {
                overlay_hwnd,
                pill_hwnd,
                win_hook,
                overlay_target: Some(overlay_target),
                pill_target: Some(pill_target),
            })
        }
    }

    pub fn show_full_overlay(&self, rect: RECT) {
        unsafe {
            let _ = SetWindowPos(
                self.overlay_hwnd,
                HWND_TOPMOST,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = UpdateWindow(self.overlay_hwnd);
        }
    }

    pub fn show_pill_dock(&self, work_area: RECT) {
        unsafe {
            let dpi = GetDpiForWindow(self.pill_hwnd);
            let s = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
            let w = (380.0 * s).round() as i32;
            let h = (52.0 * s).round() as i32;
            let x = work_area.left + (work_area.right - work_area.left - w) / 2;
            let y = work_area.top + (16.0 * s).round() as i32;
            let _ = SetWindowPos(
                self.pill_hwnd,
                HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = UpdateWindow(self.pill_hwnd);
        }
    }

    pub fn hide_all(&self) {
        unsafe {
            let _ = ShowWindow(self.overlay_hwnd, SW_HIDE);
            let _ = ShowWindow(self.pill_hwnd, SW_HIDE);
        }
    }
}

impl Drop for DragDropManager {
    fn drop(&mut self) {
        unsafe {
            if !self.win_hook.0.is_null() {
                let _ = UnhookWinEvent(self.win_hook);
                self.win_hook = HWINEVENTHOOK(std::ptr::null_mut());
            }
            BOARD_HWND_FOR_HOOK.store(0, Ordering::Relaxed);
            if let Ok(mut g) = drop_sender_lock().lock() {
                *g = None;
            }
            if !self.overlay_hwnd.0.is_null() {
                let _ = RevokeDragDrop(self.overlay_hwnd);
                let _ = DestroyWindow(self.overlay_hwnd);
                self.overlay_hwnd = HWND(std::ptr::null_mut());
            }
            if !self.pill_hwnd.0.is_null() {
                let _ = RevokeDragDrop(self.pill_hwnd);
                let _ = DestroyWindow(self.pill_hwnd);
                self.pill_hwnd = HWND(std::ptr::null_mut());
            }
            self.overlay_target = None;
            self.pill_target = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{is_supported_image_path, BoardDropTarget};
    use std::cell::RefCell;
    use std::sync::mpsc::channel;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Ole::{
        IDropTarget, OleInitialize, OleUninitialize, RegisterDragDrop, RevokeDragDrop,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WS_EX_LAYERED,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };

    #[test]
    fn recognizes_supported_image_extensions() {
        assert!(is_supported_image_path("photo.PNG"));
        assert!(is_supported_image_path("C:\\Users\\a\\pic.jpeg"));
        assert!(is_supported_image_path("C:\\Users\\a\\shot.webp"));
        assert!(!is_supported_image_path("notes.txt"));
        assert!(!is_supported_image_path("archive.zip"));
    }

    #[test]
    fn ole_register_drag_drop_succeeds_on_layered_overlay_window() {
        unsafe {
            let _ = OleInitialize(None);
            let hinst: windows::Win32::Foundation::HINSTANCE =
                GetModuleHandleW(None).unwrap_or_default().into();
            let cls = super::wide("STATIC");
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(cls.as_ptr()),
                WINDOW_STYLE(WS_POPUP.0),
                0,
                0,
                100,
                100,
                HWND(std::ptr::null_mut()),
                windows::Win32::UI::WindowsAndMessaging::HMENU(std::ptr::null_mut()),
                hinst,
                None,
            )
            .expect("create overlay test hwnd");
            let (tx, _rx) = channel();
            let target: IDropTarget = BoardDropTarget {
                board_hwnd: hwnd,
                overlay_hwnd: hwnd,
                sibling_hwnd: HWND(std::ptr::null_mut()),
                tx,
                has_images: RefCell::new(false),
                last_move_pt: RefCell::new(None),
            }
            .into();
            RegisterDragDrop(hwnd, &target).expect("RegisterDragDrop must succeed");
            let _ = RevokeDragDrop(hwnd);
            let _ = DestroyWindow(hwnd);
            OleUninitialize();
        }
    }
}
