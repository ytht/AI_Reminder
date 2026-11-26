// 开机自启动：HKCU\Software\Microsoft\Windows\CurrentVersion\Run
use crate::util::wide;
use windows_sys::Win32::System::Registry::*;

const RUN_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "AI娘提醒";

fn exe_command() -> String {
    let p = std::env::current_exe().unwrap_or_default();
    format!("\"{}\"", p.to_string_lossy())
}

/// 注册表里的值是否指向当前 exe（换位置后旧值视为未启用）。
pub fn is_enabled() -> bool {
    let path = wide(RUN_PATH);
    let name = wide(VALUE_NAME);
    let mut hk: HKEY = std::ptr::null_mut();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_QUERY_VALUE, &mut hk) } != 0 {
        return false;
    }
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let mut ty = REG_SZ;
    let ret = unsafe {
        RegQueryValueExW(
            hk,
            name.as_ptr(),
            std::ptr::null(),
            &mut ty,
            buf.as_mut_ptr() as *mut u8,
            &mut len,
        )
    };
    unsafe { RegCloseKey(hk) };
    if ret != 0 {
        return false;
    }
    let s = String::from_utf16_lossy(&buf[..(len as usize / 2).min(buf.len())]);
    s.trim_end_matches('\0') == exe_command()
}

pub fn set_enabled(on: bool) {
    let path = wide(RUN_PATH);
    let name = wide(VALUE_NAME);
    let mut hk: HKEY = std::ptr::null_mut();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_SET_VALUE, &mut hk) } != 0 {
        return;
    }
    if on {
        let cmd = wide(&exe_command());
        unsafe {
            RegSetValueExW(
                hk,
                name.as_ptr(),
                0,
                REG_SZ,
                cmd.as_ptr() as *const u8,
                (cmd.len() * 2) as u32,
            )
        };
    } else {
        unsafe { RegDeleteValueW(hk, name.as_ptr()) };
    }
    unsafe { RegCloseKey(hk) };
}
