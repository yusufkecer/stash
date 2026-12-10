//! Windows only shows toast notifications from an app identity (AUMID) it knows about.
//! The installer registers one through its Start menu shortcut, but a portable `stash.exe`
//! run straight from a folder has none, so Windows silently drops every reminder toast.
//! Registering the identity under the current user's registry key fixes that without an
//! installer or admin rights (the approach Microsoft documents for unpackaged apps).

use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;
#[cfg(windows)]
use std::sync::OnceLock;

/// The Stash logo on disk for toasts, set once it has been written.
#[cfg(windows)]
static ICON_PATH: OnceLock<PathBuf> = OnceLock::new();

/// The identity registered at start-up (key and values), to check again before a toast.
#[cfg(windows)]
static IDENTITY: OnceLock<(String, Vec<(&'static str, String)>)> = OnceLock::new();

/// The Stash logo for a toast's top-left image, once it is on disk.
#[cfg(windows)]
pub fn notification_icon() -> Option<&'static Path> {
    ICON_PATH.get().map(PathBuf::as_path)
}

#[cfg(windows)]
pub fn register_notification_identity(identifier: &str, display_name: &str, data_dir: &Path) {
    const ICON_PNG: &[u8] = include_bytes!("../icons/128x128.png");

    let icon_path = data_dir.join("notification-icon.png");
    // Written again when a new version brings another logo
    let up_to_date = std::fs::read(&icon_path).is_ok_and(|bytes| bytes == ICON_PNG);
    if up_to_date || std::fs::write(&icon_path, ICON_PNG).is_ok() {
        let _ = ICON_PATH.set(icon_path.clone());
    }

    // Written straight through the registry API, and only when a value differs: no reg.exe
    // processes at every start. The uninstaller removes the key again.
    let key = format!(r"Software\Classes\AppUserModelId\{identifier}");
    let values = vec![
        ("DisplayName", display_name.to_string()),
        ("IconUri", icon_path.to_string_lossy().to_string()),
    ];
    let identity = IDENTITY.get_or_init(|| (key, values));
    write_identity(identity);
}

/// Writes the identity registered at start-up again if it is gone or changed: uninstalling
/// one copy of Stash removes the key that a portable copy still running relies on.
#[cfg(windows)]
pub fn refresh_notification_identity() {
    if let Some(identity) = IDENTITY.get() {
        write_identity(identity);
    }
}

#[cfg(windows)]
fn write_identity((key, values): &(String, Vec<(&'static str, String)>)) {
    for (name, value) in values {
        set_user_string(key, name, value);
    }
}

/// Sets a text value of the key `subkey` under HKEY_CURRENT_USER (created if missing), unless it
/// already holds exactly `value`.
#[cfg(windows)]
fn set_user_string(subkey: &str, name: &str, value: &str) {
    use windows_sys::Win32::System::Registry::{
        RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
    };
    let wide = |text: &str| text.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (subkey, name, value) = (wide(subkey), wide(name), wide(value));
    let bytes = (value.len() * 2) as u32;
    // SAFETY: NUL-terminated UTF-16 strings, and a buffer whose size in bytes is passed
    // along (a longer stored value fails to fit and is simply written again)
    unsafe {
        let mut current = vec![0u16; value.len()];
        let mut size = bytes;
        let read = RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            current.as_mut_ptr().cast(),
            &mut size,
        );
        if read == 0 && size == bytes && current == value {
            return;
        }
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            value.as_ptr().cast(),
            bytes,
        );
    }
}

#[cfg(not(windows))]
pub fn register_notification_identity(_identifier: &str, _display_name: &str, _data_dir: &Path) {}
