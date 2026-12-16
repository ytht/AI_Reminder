#![windows_subsystem = "windows"]

mod about;
mod app;
mod autostart;
mod gfx;
mod image;
mod popup;
mod reminders;
mod settings;
mod tray;
mod ui;
mod util;

use app::{init_app, App, WM_SHOW_APP};
mod version;
use util::{null, rgb, wide};
use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, InvalidateRect};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn main() {
    unsafe {
        SetProcessDPIAware();
        let hinst = GetModuleHandleW(std::ptr::null());
        let cls = wide("AIReminderMain");

        // 单实例：已有实例在运行时，唤起它并退出
        let existing = FindWindowW(cls.as_ptr(), std::ptr::null());
        if !existing.is_null() {
            // 带超时，避免旧实例卡死时把新实例也一起挂住
            let mut result: usize = 0;
            SendMessageTimeoutW(existing, WM_SHOW_APP, 0, 0, SMTO_ABORTIFHUNG, 500, &mut result);
            return;
        }

        let icon = image::make_tray_icon();
        let mut wc = WNDCLASSW::default();
        wc.style = CS_HREDRAW | CS_VREDRAW;
        wc.lpfnWndProc = Some(ui::main_proc);
        wc.hInstance = hinst;
        wc.hIcon = icon;
        wc.hCursor = LoadCursorW(null(), IDC_ARROW);
        wc.hbrBackground = CreateSolidBrush(rgb(250, 252, 255));
        wc.lpszClassName = cls.as_ptr();
        if RegisterClassW(&wc) == 0 {
            return;
        }
        popup::register(hinst);
        settings::register(hinst);
        about::register(hinst);

        let chars = image::load_characters();
        init_app(App::new(hinst, chars, icon));

        let title = wide("AI 娘 · 定时提醒");
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);

        // 主窗口菜单栏：设置、关于
        let hmenu = CreateMenu();
        let mi_settings = wide("设置(&S)");
        let mi_about = wide("关于(&A)");
        AppendMenuW(hmenu, MF_STRING, app::ID_SETTINGS as usize, mi_settings.as_ptr());
        AppendMenuW(hmenu, MF_STRING, app::ID_ABOUT as usize, mi_about.as_ptr());

        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            cls.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN,
            (sw - 960) / 2,
            (sh - 700) / 2,
            960,
            700,
            null(),
            hmenu,
            hinst,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        app::app().hwnd = hwnd;
        // 窗口完全创建后再固定默认立绘，避免控件初始化阶段的选择漂移
        let def_pos = {
            let a = app::app();
            a.set_character(a.settings.default_idx);
            a.visible_pos(a.settings.default_idx)
        };
        let combo = GetDlgItem(hwnd, app::ID_COMBO_CHAR);
        SendMessageW(combo, CB_SETCURSEL, def_pos, 0);
        let popup_hwnd = popup::create(hinst);
        app::app().popup = popup_hwnd;

        ShowWindow(hwnd, SW_SHOW);
        InvalidateRect(hwnd, std::ptr::null(), 0);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
