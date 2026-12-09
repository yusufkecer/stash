//! Windows only shows toast notifications from an app identity (AUMID) it knows about.
//! The installer registers one through its Start menu shortcut, but a portable `stash.exe`
//! run straight from a folder has none, so Windows silently drops every reminder toast.
//! Registering the identity under the current user's registry key fixes that without an
//! installer or admin rights (the approach Microsoft documents for unpackaged apps).

use std::path::Path;

#[cfg(windows)]
pub fn register_notification_identity(identifier: &str, display_name: &str, data_dir: &Path) {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const ICON_PNG: &[u8] = include_bytes!("../icons/128x128.png");

    let icon_path = data_dir.join("notification-icon.png");
    if !icon_path.exists() {
        let _ = std::fs::write(&icon_path, ICON_PNG);
    }

    let key = format!(r"HKCU\Software\Classes\AppUserModelId\{identifier}");
    let icon = icon_path.to_string_lossy().to_string();
    for (name, value) in [("DisplayName", display_name), ("IconUri", icon.as_str())] {
        let _ = std::process::Command::new("reg")
            .args([
                "add",
                key.as_str(),
                "/v",
                name,
                "/t",
                "REG_SZ",
                "/d",
                value,
                "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
}

#[cfg(not(windows))]
pub fn register_notification_identity(_identifier: &str, _display_name: &str, _data_dir: &Path) {}
