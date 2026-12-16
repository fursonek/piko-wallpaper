//! Start-with-Windows registration (per-user `Run` key; no admin rights needed).

#[cfg(windows)]
pub fn apply(enabled: bool) {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
        RegOpenKeyExW, RegSetValueExW,
    };
    use windows::core::{HSTRING, w};

    // A development engine running next to an installed one (see CONTRIBUTING.md) must not
    // point the user's autostart entry at itself, or delete it.
    if std::env::var_os("PIKO_SOCKET_NAME").is_some() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let command = HSTRING::from(format!("\"{}\"", exe.display()));
    unsafe {
        let mut key = HKEY::default();
        let opened = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            None,
            KEY_SET_VALUE,
            &mut key,
        );
        if opened.is_err() {
            tracing::warn!("cannot open the Run registry key: {opened:?}");
            return;
        }
        let result = if enabled {
            // The value is a NUL-terminated UTF-16 string, passed as bytes.
            let wide: Vec<u16> = command.iter().copied().chain([0]).collect();
            let bytes = std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2);
            RegSetValueExW(key, w!("PikoWallpaper"), None, REG_SZ, Some(bytes))
        } else {
            // A missing value is fine: autostart is already off.
            let _ = RegDeleteValueW(key, w!("PikoWallpaper"));
            windows::Win32::Foundation::ERROR_SUCCESS
        };
        if result.is_err() {
            tracing::warn!("cannot update autostart: {result:?}");
        }
        let _ = RegCloseKey(key);
    }
}

#[cfg(not(windows))]
pub fn apply(_enabled: bool) {}
