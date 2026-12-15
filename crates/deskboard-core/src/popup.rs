use crate::model::{NoteColor, PhotoStyle, TaskStatus};
use std::borrow::Cow;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::mpsc::Sender;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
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
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, HBRUSH, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, LoadCursorW,
    PostMessageW, RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow,
    CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HCURSOR, HMENU, IDC_ARROW, SW_SHOW,
    WA_INACTIVE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_APP, WM_CREATE, WM_DESTROY,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP, WM_MENUCHAR, WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT,
    WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub const WM_POPUP_ACTION: u32 = WM_APP + 101;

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

#[derive(Debug, Clone)]
pub enum PopupTarget {
    Note {
        id: String,
        color: NoteColor,
        pinned: bool,
        archived: bool,
        minimized: bool,
        show_mark_done: bool,
        has_photo: bool,
    },
    Photo {
        id: String,
        pinned: bool,
        archived: bool,
        minimized: bool,
        frame_style: PhotoStyle,
    },
    Folder {
        id: String,
        pinned: bool,
        archived: bool,
        minimized: bool,
    },
    MinFolder {
        id: String,
        color: NoteColor,
        expanded: bool,
    },
    Task {
        id: String,
        status: TaskStatus,
        pinned: bool,
        archived: bool,
    },
    Countdown {
        id: String,
        color: NoteColor,
        pinned: bool,
        archived: bool,
        minimized: bool,
    },
    LeetCode {
        username: Option<String>,
        collapsed: bool,
        has_daily: bool,
    },
    Workspace {
        id: String,
        can_delete: bool,
    },
    /// Pro widget card (menu button). Pro-only; never constructed in Core.
    #[cfg(feature = "pro-ui")]
    Widget {
        id: String,
        title: String,
    },
    CountdownOverflow {
        items: Vec<(String, String)>,
    },
}

#[derive(Debug, Clone)]
pub enum PopupAction {
    SetNoteColor { id: String, color: NoteColor },
    EditNote { id: String },
    EditNoteMeta { id: String },
    AttachNotePhoto { id: String },
    RemoveNotePhoto { id: String },
    ToggleNotePin { id: String },
    ToggleNoteMarkDoneBtn { id: String },
    BringNoteFront { id: String },
    ResetNoteGeometry { id: String },
    MinimizeNote { id: String },
    ToggleNoteArchive { id: String },
    DeleteNote { id: String },
    EditPhoto { id: String },
    ReplacePhoto { id: String },
    SetPhotoStyle { id: String, style: PhotoStyle },
    TogglePhotoTilt { id: String },
    TogglePhotoPin { id: String },
    BringPhotoFront { id: String },
    MinimizePhoto { id: String },
    TogglePhotoArchive { id: String },
    DeletePhoto { id: String },
    OpenFolder { id: String },
    EditFolder { id: String },
    ToggleFolderPin { id: String },
    BringFolderFront { id: String },
    MinimizeFolder { id: String },
    ToggleFolderArchive { id: String },
    DeleteFolder { id: String },
    SetMinFolderColor { id: String, color: NoteColor },
    RenameMinFolder { id: String },
    ToggleMinFolderExpanded { id: String },
    RestoreMinFolderItems { id: String },
    DeleteMinFolder { id: String },
    EditTask { id: String },
    SetTaskStatus { id: String, status: TaskStatus },
    MoveTaskUp { id: String },
    MoveTaskDown { id: String },
    ToggleTaskPin { id: String },
    ToggleTaskArchive { id: String },
    DeleteTask { id: String },
    SetCountdownColor { id: String, color: NoteColor },
    EditCountdown { id: String },
    ToggleCountdownPin { id: String },
    BringCountdownFront { id: String },
    MinimizeCountdown { id: String },
    ToggleCountdownArchive { id: String },
    DeleteCountdown { id: String },
    SetLeetCodeUsername,
    RefreshLeetCode,
    ToggleLeetCodeCollapse,
    OpenLeetCodeDaily,
    OpenLeetCodeProfile,
    RenameWorkspace { id: String },
    NewWorkspace,
    DeleteWorkspace { id: String },
    /// Pro widget card actions (menu button). Pro-only.
    #[cfg(feature = "pro-ui")]
    ConfigureWidget { id: String },
    #[cfg(feature = "pro-ui")]
    DuplicateWidget { id: String },
    #[cfg(feature = "pro-ui")]
    DeleteWidget { id: String },
    /// Core-only informational row (shows the Core edition about box).
    AboutCore,
}

impl PopupAction {
    /// Non-intrusive Core edition footer row for Core item popups (T011).
    /// Pro builds never append this row (Pro has the full Settings Hub).
    pub(crate) fn core_info_row() -> Option<ActionRow> {
        if crate::render::PRO_HEADER_UI {
            return None;
        }
        Some(ActionRow {
            label: Cow::Borrowed("DeskBoard Core · MIT open-source"),
            danger: false,
            action: PopupAction::AboutCore,
        })
    }
}

#[derive(Clone)]
pub(crate) struct ActionRow {
    label: Cow<'static, str>,
    danger: bool,
    action: PopupAction,
}

struct PopupState {
    board_hwnd: HWND,
    target: PopupTarget,
    sender: Sender<PopupAction>,
    dpi: u32,
    hover_swatch: Option<usize>,
    hover_row: Option<usize>,
    factory: Option<ID2D1Factory>,
    dwrite: Option<IDWriteFactory>,
    rt: Option<ID2D1DCRenderTarget>,
    fmt_label: Option<IDWriteTextFormat>,
    fmt_row: Option<IDWriteTextFormat>,
}

impl PopupState {
    fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }
    fn action_rows(&self) -> Vec<ActionRow> {
        match &self.target {
            PopupTarget::Note {
                id,
                pinned,
                archived,
                minimized,
                show_mark_done,
                has_photo,
                ..
            } => {
                let mut rows = vec![
                    ActionRow {
                        label: Cow::Borrowed("Edit note"),
                        danger: false,
                        action: PopupAction::EditNote { id: id.clone() },
                    },
                    ActionRow {
                        label: Cow::Borrowed("Edit tag & shortcuts..."),
                        danger: false,
                        action: PopupAction::EditNoteMeta { id: id.clone() },
                    },
                    ActionRow {
                        label: Cow::Borrowed("Attach photo..."),
                        danger: false,
                        action: PopupAction::AttachNotePhoto { id: id.clone() },
                    },
                ];
                if *has_photo {
                    rows.push(ActionRow {
                        label: Cow::Borrowed("Remove photo"),
                        danger: false,
                        action: PopupAction::RemoveNotePhoto { id: id.clone() },
                    });
                }
                rows.push(ActionRow {
                    label: Cow::Borrowed(if *pinned {
                        "Unpin from board"
                    } else {
                        "Pin to board"
                    }),
                    danger: false,
                    action: PopupAction::ToggleNotePin { id: id.clone() },
                });
                rows.push(ActionRow {
                    label: Cow::Borrowed(if *show_mark_done {
                        "Hide 'Mark done' button"
                    } else {
                        "Show 'Mark done' button"
                    }),
                    danger: false,
                    action: PopupAction::ToggleNoteMarkDoneBtn { id: id.clone() },
                });
                rows.push(ActionRow {
                    label: Cow::Borrowed("Bring to front"),
                    danger: false,
                    action: PopupAction::BringNoteFront { id: id.clone() },
                });
                rows.push(ActionRow {
                    label: Cow::Borrowed("Reset size & tilt"),
                    danger: false,
                    action: PopupAction::ResetNoteGeometry { id: id.clone() },
                });
                if !*archived {
                    rows.push(ActionRow {
                        label: Cow::Borrowed(if *minimized {
                            "Restore from rack"
                        } else {
                            "Minimize to rack"
                        }),
                        danger: false,
                        action: PopupAction::MinimizeNote { id: id.clone() },
                    });
                }
                rows.push(ActionRow {
                    label: Cow::Borrowed(if *archived {
                        "Restore from archive"
                    } else {
                        "Archive note"
                    }),
                    danger: false,
                    action: PopupAction::ToggleNoteArchive { id: id.clone() },
                });
                rows.push(ActionRow {
                    label: Cow::Borrowed("Delete note"),
                    danger: true,
                    action: PopupAction::DeleteNote { id: id.clone() },
                });
                rows.extend(PopupAction::core_info_row());
                rows
            }
            PopupTarget::Photo {
                id,
                pinned,
                archived,
                minimized,
                frame_style,
            } => {
                let mut rows = vec![
                    ActionRow {
                        label: Cow::Borrowed("Edit title & details..."),
                        danger: false,
                        action: PopupAction::EditPhoto { id: id.clone() },
                    },
                    ActionRow {
                        label: Cow::Borrowed(if *frame_style == PhotoStyle::Card {
                            "• Card (title + date)"
                        } else {
                            "  Card (title + date)"
                        }),
                        danger: false,
                        action: PopupAction::SetPhotoStyle {
                            id: id.clone(),
                            style: PhotoStyle::Card,
                        },
                    },
                    ActionRow {
                        label: Cow::Borrowed(if *frame_style == PhotoStyle::Polaroid {
                            "• Polaroid frame"
                        } else {
                            "  Polaroid frame"
                        }),
                        danger: false,
                        action: PopupAction::SetPhotoStyle {
                            id: id.clone(),
                            style: PhotoStyle::Polaroid,
                        },
                    },
                    ActionRow {
                        label: Cow::Borrowed(if *frame_style == PhotoStyle::Classic {
                            "• Classic white frame"
                        } else {
                            "  Classic white frame"
                        }),
                        danger: false,
                        action: PopupAction::SetPhotoStyle {
                            id: id.clone(),
                            style: PhotoStyle::Classic,
                        },
                    },
                    ActionRow {
                        label: Cow::Borrowed(if *frame_style == PhotoStyle::Minimal {
                            "• Minimal frame"
                        } else {
                            "  Minimal frame"
                        }),
                        danger: false,
                        action: PopupAction::SetPhotoStyle {
                            id: id.clone(),
                            style: PhotoStyle::Minimal,
                        },
                    },
                    ActionRow {
                        label: Cow::Borrowed("Toggle tilt"),
                        danger: false,
                        action: PopupAction::TogglePhotoTilt { id: id.clone() },
                    },
                    ActionRow {
                        label: Cow::Borrowed("Replace photo..."),
                        danger: false,
                        action: PopupAction::ReplacePhoto { id: id.clone() },
                    },
                    ActionRow {
                        label: Cow::Borrowed(if *pinned {
                            "Unpin from board"
                        } else {
                            "Pin to board"
                        }),
                        danger: false,
                        action: PopupAction::TogglePhotoPin { id: id.clone() },
                    },
                    ActionRow {
                        label: Cow::Borrowed("Bring to front"),
                        danger: false,
                        action: PopupAction::BringPhotoFront { id: id.clone() },
                    },
                ];
                if !*archived {
                    rows.push(ActionRow {
                        label: Cow::Borrowed(if *minimized {
                            "Restore from rack"
                        } else {
                            "Minimize to rack"
                        }),
                        danger: false,
                        action: PopupAction::MinimizePhoto { id: id.clone() },
                    });
                }
                rows.push(ActionRow {
                    label: Cow::Borrowed(if *archived {
                        "Restore from archive"
                    } else {
                        "Archive photo"
                    }),
                    danger: false,
                    action: PopupAction::TogglePhotoArchive { id: id.clone() },
                });
                rows.push(ActionRow {
                    label: Cow::Borrowed("Delete photo"),
                    danger: true,
                    action: PopupAction::DeletePhoto { id: id.clone() },
                });
                rows.extend(PopupAction::core_info_row());
                rows
            }
            PopupTarget::Folder {
                id,
                pinned,
                archived,
                minimized,
            } => {
                let mut rows = vec![
                    ActionRow {
                        label: Cow::Borrowed("Open folder"),
                        danger: false,
                        action: PopupAction::OpenFolder { id: id.clone() },
                    },
                    ActionRow {
                        label: Cow::Borrowed("Edit name & label..."),
                        danger: false,
                        action: PopupAction::EditFolder { id: id.clone() },
                    },
                    ActionRow {
                        label: Cow::Borrowed(if *pinned {
                            "Unpin from board"
                        } else {
                            "Pin to board"
                        }),
                        danger: false,
                        action: PopupAction::ToggleFolderPin { id: id.clone() },
                    },
                    ActionRow {
                        label: Cow::Borrowed("Bring to front"),
                        danger: false,
                        action: PopupAction::BringFolderFront { id: id.clone() },
                    },
                ];
                if !*archived {
                    rows.push(ActionRow {
                        label: Cow::Borrowed(if *minimized {
                            "Restore from rack"
                        } else {
                            "Minimize to rack"
                        }),
                        danger: false,
                        action: PopupAction::MinimizeFolder { id: id.clone() },
                    });
                }
                rows.push(ActionRow {
                    label: Cow::Borrowed(if *archived {
                        "Restore from archive"
                    } else {
                        "Archive folder"
                    }),
                    danger: false,
                    action: PopupAction::ToggleFolderArchive { id: id.clone() },
                });
                rows.push(ActionRow {
                    label: Cow::Borrowed("Delete folder"),
                    danger: true,
                    action: PopupAction::DeleteFolder { id: id.clone() },
                });
                rows
            }
            PopupTarget::MinFolder { id, expanded, .. } => vec![
                ActionRow {
                    label: Cow::Borrowed("Rename & color..."),
                    danger: false,
                    action: PopupAction::RenameMinFolder { id: id.clone() },
                },
                ActionRow {
                    label: Cow::Borrowed(if *expanded {
                        "Collapse folder"
                    } else {
                        "Expand folder"
                    }),
                    danger: false,
                    action: PopupAction::ToggleMinFolderExpanded { id: id.clone() },
                },
                ActionRow {
                    label: Cow::Borrowed("Restore all items"),
                    danger: false,
                    action: PopupAction::RestoreMinFolderItems { id: id.clone() },
                },
                ActionRow {
                    label: Cow::Borrowed("Delete folder"),
                    danger: true,
                    action: PopupAction::DeleteMinFolder { id: id.clone() },
                },
            ],
            PopupTarget::Task {
                id,
                status,
                pinned,
                archived,
            } => {
                let mut rows = vec![
                ActionRow {
                    label: Cow::Borrowed("Edit task & calendar..."),
                    danger: false,
                    action: PopupAction::EditTask { id: id.clone() },
                },
                ActionRow {
                    label: Cow::Borrowed(if *status == TaskStatus::NotStarted {
                        "• Not Started"
                    } else {
                        "  Not Started"
                    }),
                    danger: false,
                    action: PopupAction::SetTaskStatus {
                        id: id.clone(),
                        status: TaskStatus::NotStarted,
                    },
                },
                ActionRow {
                    label: Cow::Borrowed(if *status == TaskStatus::Started {
                        "• Started"
                    } else {
                        "  Started"
                    }),
                    danger: false,
                    action: PopupAction::SetTaskStatus {
                        id: id.clone(),
                        status: TaskStatus::Started,
                    },
                },
                ActionRow {
                    label: Cow::Borrowed(if *status == TaskStatus::Completed {
                        "• Completed"
                    } else {
                        "  Completed"
                    }),
                    danger: false,
                    action: PopupAction::SetTaskStatus {
                        id: id.clone(),
                        status: TaskStatus::Completed,
                    },
                },
                ActionRow {
                    label: Cow::Borrowed("Move up"),
                    danger: false,
                    action: PopupAction::MoveTaskUp { id: id.clone() },
                },
                ActionRow {
                    label: Cow::Borrowed("Move down"),
                    danger: false,
                    action: PopupAction::MoveTaskDown { id: id.clone() },
                },
                ActionRow {
                    label: Cow::Borrowed(if *pinned {
                        "Unpin from top"
                    } else {
                        "Pin to top"
                    }),
                    danger: false,
                    action: PopupAction::ToggleTaskPin { id: id.clone() },
                },
                ActionRow {
                    label: Cow::Borrowed(if *archived {
                        "Restore from archive"
                    } else {
                        "Archive task"
                    }),
                    danger: false,
                    action: PopupAction::ToggleTaskArchive { id: id.clone() },
                },
                ActionRow {
                    label: Cow::Borrowed("Delete task"),
                    danger: true,
                    action: PopupAction::DeleteTask { id: id.clone() },
                },
                ];
                rows.extend(PopupAction::core_info_row());
                rows
            }
            PopupTarget::Countdown {
                id,
                pinned,
                archived,
                minimized,
                ..
            } => {
                let mut rows = vec![
                    ActionRow {
                        label: Cow::Borrowed("Edit title & date..."),
                        danger: false,
                        action: PopupAction::EditCountdown { id: id.clone() },
                    },
                    ActionRow {
                        label: Cow::Borrowed(if *pinned {
                            "Unpin from board"
                        } else {
                            "Pin to board"
                        }),
                        danger: false,
                        action: PopupAction::ToggleCountdownPin { id: id.clone() },
                    },
                    ActionRow {
                        label: Cow::Borrowed("Bring to front"),
                        danger: false,
                        action: PopupAction::BringCountdownFront { id: id.clone() },
                    },
                ];
                if !*archived {
                    rows.push(ActionRow {
                        label: Cow::Borrowed(if *minimized {
                            "Restore from rack"
                        } else {
                            "Minimize to rack"
                        }),
                        danger: false,
                        action: PopupAction::MinimizeCountdown { id: id.clone() },
                    });
                }
                rows.push(ActionRow {
                    label: Cow::Borrowed(if *archived {
                        "Restore from archive"
                    } else {
                        "Archive countdown"
                    }),
                    danger: false,
                    action: PopupAction::ToggleCountdownArchive { id: id.clone() },
                });
                rows.push(ActionRow {
                    label: Cow::Borrowed("Delete countdown"),
                    danger: true,
                    action: PopupAction::DeleteCountdown { id: id.clone() },
                });
                rows
            }
            PopupTarget::LeetCode {
                username,
                collapsed,
                has_daily,
            } => {
                let mut rows = vec![
                    ActionRow {
                        label: Cow::Borrowed(
                            if username.as_deref().map_or(true, |u| u.trim().is_empty()) {
                                "Set username..."
                            } else {
                                "Change username..."
                            },
                        ),
                        danger: false,
                        action: PopupAction::SetLeetCodeUsername,
                    },
                    ActionRow {
                        label: Cow::Borrowed("Refresh now"),
                        danger: false,
                        action: PopupAction::RefreshLeetCode,
                    },
                ];
                if *has_daily {
                    rows.push(ActionRow {
                        label: Cow::Borrowed("Open daily challenge"),
                        danger: false,
                        action: PopupAction::OpenLeetCodeDaily,
                    });
                }
                if username.as_deref().map_or(false, |u| !u.trim().is_empty()) {
                    rows.push(ActionRow {
                        label: Cow::Borrowed("Open LeetCode profile"),
                        danger: false,
                        action: PopupAction::OpenLeetCodeProfile,
                    });
                }
                rows.push(ActionRow {
                    label: Cow::Borrowed(if *collapsed {
                        "Expand widget"
                    } else {
                        "Collapse widget"
                    }),
                    danger: false,
                    action: PopupAction::ToggleLeetCodeCollapse,
                });
                rows
            }
            PopupTarget::Workspace { id, can_delete } => {
                let mut rows = vec![
                    ActionRow {
                        label: Cow::Borrowed("Rename workspace..."),
                        danger: false,
                        action: PopupAction::RenameWorkspace { id: id.clone() },
                    },
                    ActionRow {
                        label: Cow::Borrowed("New workspace..."),
                        danger: false,
                        action: PopupAction::NewWorkspace,
                    },
                ];
                if *can_delete {
                    rows.push(ActionRow {
                        label: Cow::Borrowed("Delete workspace"),
                        danger: true,
                        action: PopupAction::DeleteWorkspace { id: id.clone() },
                    });
                }
                rows
            }
            #[cfg(feature = "pro-ui")]
            PopupTarget::Widget { id, .. } => vec![
                ActionRow {
                    label: Cow::Borrowed("Configure widget..."),
                    danger: false,
                    action: PopupAction::ConfigureWidget { id: id.clone() },
                },
                ActionRow {
                    label: Cow::Borrowed("Duplicate widget"),
                    danger: false,
                    action: PopupAction::DuplicateWidget { id: id.clone() },
                },
                ActionRow {
                    label: Cow::Borrowed("Delete widget"),
                    danger: true,
                    action: PopupAction::DeleteWidget { id: id.clone() },
                },
            ],
            PopupTarget::CountdownOverflow { items } => items
                .iter()
                .map(|(id, title)| ActionRow {
                    label: Cow::Owned(format!("Edit: {title}")),
                    danger: false,
                    action: PopupAction::EditCountdown { id: id.clone() },
                })
                .collect(),
        }
    }
    fn has_color_swatches(&self) -> bool {
        matches!(
            self.target,
            PopupTarget::Note { .. }
                | PopupTarget::MinFolder { .. }
                | PopupTarget::Countdown { .. }
        )
    }
    fn dimensions(&self) -> (i32, i32) {
        let s = self.scale();
        let w = (224.0 * s).round() as i32;
        let rows = self.action_rows().len() as f32;
        let color_h = if self.has_color_swatches() { 64.0 } else { 8.0 };
        let h = ((color_h + rows * 30.0 + 18.0) * s).round() as i32;
        (w, h)
    }
    fn swatch_center(&self, idx: usize) -> (f32, f32, f32) {
        let s = self.scale();
        let r = 11.0 * s;
        let start_x = 28.0 * s;
        let step_x = 46.0 * s;
        let cy = 42.0 * s;
        (start_x + idx as f32 * step_x, cy, r)
    }
    fn row_rect(&self, idx: usize) -> D2D_RECT_F {
        let s = self.scale();
        let rows_top = if self.has_color_swatches() {
            66.0
        } else {
            10.0
        } * s;
        let extra_gap = if idx + 1 == self.action_rows().len() {
            6.0 * s
        } else {
            0.0
        };
        let top = rows_top + idx as f32 * 30.0 * s + extra_gap;
        D2D_RECT_F {
            left: 8.0 * s,
            top,
            right: 216.0 * s,
            bottom: top + 28.0 * s,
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
            if let (Some(dw), None) = (&self.dwrite, &self.fmt_row) {
                let fam = wide("Segoe UI");
                let loc = wide("en-us");
                if let Ok(lbl) = dw.CreateTextFormat(
                    PCWSTR(fam.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    11.0 * self.scale(),
                    PCWSTR(loc.as_ptr()),
                ) {
                    let _ = lbl.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    let _ = lbl.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    self.fmt_label = Some(lbl);
                }
                if let Ok(row) = dw.CreateTextFormat(
                    PCWSTR(fam.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    13.0 * self.scale(),
                    PCWSTR(loc.as_ptr()),
                ) {
                    let _ = row.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    let _ = row.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    self.fmt_row = Some(row);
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
    unsafe fn draw(&mut self, hdc: windows::Win32::Graphics::Gdi::HDC, client_rect: RECT) {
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
        rt.BeginDraw();
        rt.Clear(Some(&color_f(0xFFFFFF, 1.0)));

        if let Ok(border_brush) = (&*rt).CreateSolidColorBrush(&color_f(0xBFC9C1, 1.0), None) {
            let outer = D2D_RECT_F {
                left: 0.5,
                top: 0.5,
                right: w - 0.5,
                bottom: h - 0.5,
            };
            rt.DrawRectangle(&outer, &border_brush, 1.0, None);
        }

        let swatch_color = match self.target {
            PopupTarget::Note { color, .. }
            | PopupTarget::MinFolder { color, .. }
            | PopupTarget::Countdown { color, .. } => Some(color),
            _ => None,
        };
        if let Some(color) = swatch_color {
            if let (Some(dw), Some(fmt_lbl)) = (&self.dwrite, &self.fmt_label) {
                if let Ok(muted) = (&*rt).CreateSolidColorBrush(&color_f(0x404943, 1.0), None) {
                    let hdr = wide_slice("Color");
                    if let Ok(tl) = dw.CreateTextLayout(&hdr, fmt_lbl, 120.0 * s, 18.0 * s) {
                        rt.DrawTextLayout(
                            D2D_POINT_2F {
                                x: 14.0 * s,
                                y: 8.0 * s,
                            },
                            &tl,
                            &muted,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }
            }
            for (idx, c) in NoteColor::all().iter().enumerate() {
                let (bg_hex, _) = c.colors();
                let (cx, cy, r) = self.swatch_center(idx);
                let selected = color == *c;
                let hovered = self.hover_swatch == Some(idx);
                if selected || hovered {
                    let ring_hex = if selected { 0x054F33 } else { 0x8AA094 };
                    if let Ok(ring) = (&*rt).CreateSolidColorBrush(&color_f(ring_hex, 1.0), None) {
                        let e = D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: cx, y: cy },
                            radiusX: r + 3.5 * s,
                            radiusY: r + 3.5 * s,
                        };
                        rt.DrawEllipse(&e, &ring, if selected { 2.0 * s } else { 1.2 * s }, None);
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
            if let Ok(div) = (&*rt).CreateSolidColorBrush(&color_f(0xE3E8E3, 1.0), None) {
                rt.DrawLine(
                    D2D_POINT_2F {
                        x: 10.0 * s,
                        y: 61.0 * s,
                    },
                    D2D_POINT_2F {
                        x: w - 10.0 * s,
                        y: 61.0 * s,
                    },
                    &div,
                    1.0,
                    None,
                );
            }
        }

        let rows = self.action_rows();
        let row_count = rows.len();
        for (idx, row) in rows.iter().enumerate() {
            let rr_rect = self.row_rect(idx);
            if idx + 1 == row_count && row_count > 1 {
                if let Ok(div) = (&*rt).CreateSolidColorBrush(&color_f(0xE3E8E3, 1.0), None) {
                    rt.DrawLine(
                        D2D_POINT_2F {
                            x: 10.0 * s,
                            y: rr_rect.top - 3.5 * s,
                        },
                        D2D_POINT_2F {
                            x: w - 10.0 * s,
                            y: rr_rect.top - 3.5 * s,
                        },
                        &div,
                        1.0,
                        None,
                    );
                }
            }
            if self.hover_row == Some(idx) {
                let hover_hex = if row.danger { 0xFEE4E2 } else { 0xEEF3EE };
                if let Ok(hb) = (&*rt).CreateSolidColorBrush(&color_f(hover_hex, 1.0), None) {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: rr_rect,
                        radiusX: 6.0 * s,
                        radiusY: 6.0 * s,
                    };
                    rt.FillRoundedRectangle(&rr, &hb);
                }
            }
            if let (Some(dw), Some(fmt_row)) = (&self.dwrite, &self.fmt_row) {
                let txt_hex = if row.danger { 0xB42318 } else { 0x191C1A };
                if let Ok(tb) = (&*rt).CreateSolidColorBrush(&color_f(txt_hex, 1.0), None) {
                    let slice = wide_slice(&row.label);
                    if let Ok(tl) = dw.CreateTextLayout(
                        &slice,
                        fmt_row,
                        (rr_rect.right - rr_rect.left - 18.0 * s).max(20.0),
                        rr_rect.bottom - rr_rect.top,
                    ) {
                        rt.DrawTextLayout(
                            D2D_POINT_2F {
                                x: rr_rect.left + 10.0 * s,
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
        if rt.EndDraw(None, None).is_err() {
            self.rt = None;
        }
    }
    fn hit_swatch(&self, x: f32, y: f32) -> Option<usize> {
        if !self.has_color_swatches() {
            return None;
        }
        for idx in 0..NoteColor::all().len() {
            let (cx, cy, r) = self.swatch_center(idx);
            let hit_r = r + 4.0 * self.scale();
            let dx = x - cx;
            let dy = y - cy;
            if dx * dx + dy * dy <= hit_r * hit_r {
                return Some(idx);
            }
        }
        None
    }
    fn hit_row(&self, x: f32, y: f32) -> Option<usize> {
        let rows = self.action_rows();
        for idx in 0..rows.len() {
            let r = self.row_rect(idx);
            if x >= r.left && x < r.right && y >= r.top && y < r.bottom {
                return Some(idx);
            }
        }
        None
    }
}

unsafe extern "system" fn popup_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let cs = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_MENUCHAR => return LRESULT((1 << 16) as isize),
        WM_NCHITTEST => return LRESULT(1), // HTCLIENT
        WM_PAINT => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PopupState;
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !ptr.is_null() {
                let mut cr = RECT::default();
                let _ = GetClientRect(hwnd, &mut cr);
                (&mut *ptr).draw(hdc, cr);
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PopupState;
            if !ptr.is_null() {
                let state = &mut *ptr;
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let sw = state.hit_swatch(x, y);
                let rw = if sw.is_none() {
                    state.hit_row(x, y)
                } else {
                    None
                };
                if sw != state.hover_swatch || rw != state.hover_row {
                    state.hover_swatch = sw;
                    state.hover_row = rw;
                    let _ = InvalidateRect(hwnd, None, BOOL(0));
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PopupState;
            if !ptr.is_null() {
                let state = &mut *ptr;
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                if let Some(idx) = state.hit_swatch(x, y) {
                    let chosen = NoteColor::all()[idx];
                    match &mut state.target {
                        PopupTarget::Note { id, color, .. } => {
                            *color = chosen;
                            let _ = state.sender.send(PopupAction::SetNoteColor {
                                id: id.clone(),
                                color: chosen,
                            });
                            let _ = PostMessageW(
                                state.board_hwnd,
                                WM_POPUP_ACTION,
                                WPARAM(0),
                                LPARAM(0),
                            );
                            let _ = InvalidateRect(hwnd, None, BOOL(0));
                        }
                        PopupTarget::MinFolder { id, color, .. } => {
                            *color = chosen;
                            let _ = state.sender.send(PopupAction::SetMinFolderColor {
                                id: id.clone(),
                                color: chosen,
                            });
                            let _ = PostMessageW(
                                state.board_hwnd,
                                WM_POPUP_ACTION,
                                WPARAM(0),
                                LPARAM(0),
                            );
                            let _ = InvalidateRect(hwnd, None, BOOL(0));
                        }
                        PopupTarget::Countdown { id, color, .. } => {
                            *color = chosen;
                            let _ = state.sender.send(PopupAction::SetCountdownColor {
                                id: id.clone(),
                                color: chosen,
                            });
                            let _ = PostMessageW(
                                state.board_hwnd,
                                WM_POPUP_ACTION,
                                WPARAM(0),
                                LPARAM(0),
                            );
                            let _ = InvalidateRect(hwnd, None, BOOL(0));
                        }
                        _ => {}
                    }
                    return LRESULT(0);
                }
                if let Some(idx) = state.hit_row(x, y) {
                    let rows = state.action_rows();
                    if let Some(row) = rows.get(idx) {
                        let _ = state.sender.send(row.action.clone());
                        let _ =
                            PostMessageW(state.board_hwnd, WM_POPUP_ACTION, WPARAM(0), LPARAM(0));
                        let _ = DestroyWindow(hwnd);
                    }
                }
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 {
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
        }
        WM_DESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PopupState;
            if !ptr.is_null() {
                let _ = Box::from_raw(ptr);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub fn show_options_popup(
    board_hwnd: HWND,
    anchor: POINT,
    work_area: RECT,
    target: PopupTarget,
    sender: Sender<PopupAction>,
) -> windows::core::Result<HWND> {
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let cls = wide("DeskBoardOptionsPopup");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(popup_wndproc),
            hInstance: hinst,
            lpszClassName: PCWSTR(cls.as_ptr()),
            hbrBackground: HBRUSH(std::ptr::null_mut()),
            hCursor: LoadCursorW(HINSTANCE(std::ptr::null_mut()), IDC_ARROW)
                .unwrap_or(HCURSOR(std::ptr::null_mut())),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let dpi = {
            let d = GetDpiForWindow(board_hwnd);
            if d == 0 {
                96
            } else {
                d
            }
        };
        let state = Box::new(PopupState {
            board_hwnd,
            target,
            sender,
            dpi,
            hover_swatch: None,
            hover_row: None,
            factory: None,
            dwrite: None,
            rt: None,
            fmt_label: None,
            fmt_row: None,
        });
        let (w, h) = state.dimensions();
        let x = anchor
            .x
            .clamp(work_area.left, (work_area.right - w).max(work_area.left));
        let y = anchor
            .y
            .clamp(work_area.top, (work_area.bottom - h).max(work_area.top));
        let ptr = Box::into_raw(state);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0),
            PCWSTR(cls.as_ptr()),
            PCWSTR(wide("Options").as_ptr()),
            WINDOW_STYLE(WS_POPUP.0),
            x,
            y,
            w,
            h,
            HWND(std::ptr::null_mut()),
            HMENU(std::ptr::null_mut()),
            hinst,
            Some(ptr as *const _),
        )?;
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        Ok(hwnd)
    }
}
