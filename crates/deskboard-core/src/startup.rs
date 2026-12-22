use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_SZ,
};

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "DeskBoard";

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn format_run_command(exe_path: &Path) -> String {
    format!("\"{}\"", exe_path.display())
}

pub fn is_startup_enabled() -> bool {
    unsafe {
        let subkey = wide(RUN_SUBKEY);
        let mut hkey = HKEY::default();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        );
        if status.is_err() {
            return false;
        }
        let val_name = wide(VALUE_NAME);
        let mut data_type = 0u32;
        let mut data_len = 0u32;
        let query = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            Some(&mut data_type as *mut u32 as *mut _),
            None,
            Some(&mut data_len),
        );
        let _ = RegCloseKey(hkey);
        query.is_ok() && data_len > 2
    }
}

pub fn set_startup_enabled_for_exe(enabled: bool, exe_path: &Path) -> Result<(), String> {
    unsafe {
        let subkey = wide(RUN_SUBKEY);
        let mut hkey = HKEY::default();
        RegCreateKeyW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            &mut hkey,
        )
        .ok()
        .map_err(|e| format!("RegCreateKeyW failed: {e}"))?;

        let val_name = wide(VALUE_NAME);
        let result = if enabled {
            let cmd = format_run_command(exe_path);
            let cmd_w = wide(&cmd);
            let bytes = std::slice::from_raw_parts(
                cmd_w.as_ptr() as *const u8,
                cmd_w.len() * std::mem::size_of::<u16>(),
            );
            RegSetValueExW(
                hkey,
                PCWSTR(val_name.as_ptr()),
                0,
                REG_SZ,
                Some(bytes),
            )
            .ok()
            .map_err(|e| format!("RegSetValueExW failed: {e}"))
        } else {
            let del = RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr()));
            // ERROR_FILE_NOT_FOUND (2) is fine when disabling an already-absent key
            if del.0 == 0 || del.0 == 2 {
                Ok(())
            } else {
                Err(format!("RegDeleteValueW failed: {:?}", del))
            }
        };

        let _ = RegCloseKey(hkey);
        result
    }
}

pub fn sync_startup_registration(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
    set_startup_enabled_for_exe(enabled, &exe)
}

/// Show a warning in front of other windows and wait for the user.
pub fn show_warning(text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::MB_OK;
    message_box(text, MB_OK);
}

fn message_box(
    text: &str,
    buttons: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE,
) -> windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_RESULT {
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONWARNING, MB_SETFOREGROUND,
    };
    let (text, caption) = (wide(text), wide("DeskBoard"));
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(caption.as_ptr()),
            buttons | MB_ICONWARNING | MB_SETFOREGROUND,
        )
    }
}

/// Claim the single running instance, telling the user if there already is one.
pub fn claim_instance_or_warn() -> bool {
    let claimed = crate::desktop::claim_single_instance();
    if !claimed {
        show_warning(
            "DeskBoard is already running.\n\nTo switch between Core and Pro, first quit the \
             running one from its icon in the system tray.",
        );
    }
    claimed
}

/// Open the board at launch. If it cannot be opened safely, offer to retry;
/// `None` means the user gave up and the app must exit without saving.
pub fn open_board_or_ask(path: &Path) -> Option<crate::model::Board> {
    use windows::Win32::UI::WindowsAndMessaging::{IDRETRY, MB_RETRYCANCEL};
    loop {
        match crate::persistence::open_board(path) {
            Ok(opened) => {
                if let Some(notice) = opened.notice {
                    show_warning(&notice);
                }
                return Some(opened.board);
            }
            Err(why) => {
                let text = format!(
                    "DeskBoard cannot open your saved board:\n{}\n\n{why}\n\nAnother program \
                     may be using it. Your file has not been changed.",
                    path.display()
                );
                if message_box(&text, MB_RETRYCANCEL) != IDRETRY {
                    return None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn formats_quoted_startup_command() {
        let p = PathBuf::from(r"C:\Program Files\DeskBoard\deskboard.exe");
        assert_eq!(
            format_run_command(&p),
            r#""C:\Program Files\DeskBoard\deskboard.exe""#
        );
    }
}
