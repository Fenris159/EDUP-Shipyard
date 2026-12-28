use std::{
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows_sys::Win32::System::Registry::*;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn value(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut buf = vec![0u16; 32768];
    let mut size = (buf.len() * 2) as u32;
    let result = unsafe {
        RegGetValueW(
            root,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (result == 0 && size > 2).then(|| String::from_utf16_lossy(&buf[..size as usize / 2 - 1]))
}

pub fn uninstall_locations() -> Vec<PathBuf> {
    let mut locations = Vec::new();
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for prefix in [r"SOFTWARE", r"SOFTWARE\WOW6432Node"] {
            let path = format!(r"{prefix}\Microsoft\Windows\CurrentVersion\Uninstall");
            let mut key = null_mut();
            unsafe {
                if RegOpenKeyExW(root, wide(&path).as_ptr(), 0, KEY_READ, &mut key) != 0 {
                    continue;
                }
                for i in 0.. {
                    let mut buf = [0u16; 256];
                    let mut size = buf.len() as u32;
                    if RegEnumKeyExW(
                        key,
                        i,
                        buf.as_mut_ptr(),
                        &mut size,
                        null(),
                        null_mut(),
                        null_mut(),
                        null_mut(),
                    ) != 0
                    {
                        break;
                    }
                    let sub = String::from_utf16_lossy(&buf[..size as usize]);
                    let Some(name) =
                        value(key, &sub, "DisplayName").map(|s| s.to_ascii_lowercase())
                    else {
                        continue;
                    };
                    if !sub.starts_with("Steam App ")
                        && (name.contains("elite dangerous") || name.contains("frontier"))
                        && let Some(path) = value(key, &sub, "InstallLocation")
                    {
                        locations.push(path.into());
                    }
                }
                RegCloseKey(key);
            }
        }
    }
    locations
}

pub fn protocol(scheme: &str, register: bool) -> bool {
    let key = format!(r"Software\Classes\{scheme}");
    if !register {
        return matches!(
            unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&key).as_ptr()) },
            0 | 2 | 3
        );
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let set = |key: &str, name: &str, text: &str| {
        let data = wide(text);
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            ) == 0
        }
    };
    set(&key, "", "URL:EDUP Shipyard")
        && set(&key, "URL Protocol", "")
        && set(
            &format!(r"{key}\shell\open\command"),
            "",
            &format!(r#""{}" "%1""#, exe.display()),
        )
}
