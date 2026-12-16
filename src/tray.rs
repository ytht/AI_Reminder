use crate::app::{App, ID_EXIT, ID_PAUSE, ID_QUICK, ID_SETTINGS, ID_SHOW, WM_TRAY};
use crate::util::wide;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();

/// Explorer 重启后系统广播的 "TaskbarCreated" 消息 ID，用于重新添加托盘图标。
pub fn taskbar_created_msg() -> u32 {
    *TASKBAR_CREATED.get_or_init(|| unsafe {
        RegisterWindowMessageW(wide("TaskbarCreated").as_ptr())
    })
}

fn base(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut n = NOTIFYICONDATAW::default();
    n.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = 1;
    n
}

pub fn add(app: &mut App) {
    let mut n = base(app.hwnd);
    n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    n.uCallbackMessage = WM_TRAY;
    n.hIcon = app.icon;
    let tip = wide("AI 娘 · 定时提醒");
    let len = tip.len().min(n.szTip.len());
    n.szTip[..len].copy_from_slice(&tip[..len]);
    let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &n) };
    app.tray_added = ok != 0;
}

pub fn remove(hwnd: HWND) {
    let n = base(hwnd);
    unsafe { Shell_NotifyIconW(NIM_DELETE, &n) };
}

pub fn balloon(hwnd: HWND, title: &str, text: &str) {
    let mut n = base(hwnd);
    n.uFlags = NIF_INFO;
    n.dwInfoFlags = NIIF_INFO;
    let t = wide(title);
    let s = wide(text);
    let ln = t.len().min(n.szInfoTitle.len());
    n.szInfoTitle[..ln].copy_from_slice(&t[..ln]);
    let ln = s.len().min(n.szInfo.len());
    n.szInfo[..ln].copy_from_slice(&s[..ln]);
    n.Anonymous.uTimeout = 5000;
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &n) };
}

/// 弹出托盘右键菜单，返回被点击的命令 ID。
pub fn popup_menu(app: &App) -> u32 {
    unsafe {
        let h = CreatePopupMenu();
        let items: [(u32, usize, &str); 5] = [
            (MF_STRING, ID_SHOW as usize, "显示主界面"),
            (MF_STRING, ID_SETTINGS as usize, "设置…"),
            (MF_STRING, ID_QUICK as usize, "1 分钟后提醒我"),
            (
                MF_STRING | if app.paused { MF_CHECKED } else { 0 },
                ID_PAUSE as usize,
                "暂停提醒（勾选后不弹窗）",
            ),
            (MF_STRING, ID_EXIT as usize, "退出"),
        ];
        for (flags, id, text) in items {
            if id == ID_EXIT as usize {
                let sep = [0u16];
                AppendMenuW(h, MF_SEPARATOR, 0, sep.as_ptr());
            }
            let w = wide(text);
            AppendMenuW(h, flags, id, w.as_ptr());
        }
        let mut pt: POINT = std::mem::zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(app.hwnd);
        // TPM_RETURNCMD：直接拿到被点菜单项的 ID；不加这个标志时只会返回 TRUE/FALSE
        let cmd = TrackPopupMenu(
            h,
            TPM_LEFTALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            app.hwnd,
            std::ptr::null(),
        );
        DestroyMenu(h);
        // 托盘菜单的经典配套：让菜单失焦后能立刻响应下一次右键
        PostMessageW(app.hwnd, WM_NULL, 0, 0);
        cmd as u32
    }
}
