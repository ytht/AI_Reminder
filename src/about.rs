// 关于窗口：显示版本号与基本信息
use crate::app::app;
use crate::gfx::{button, text, vertical_gradient};
use crate::util::{mouse_x, mouse_y, null, pt_in, rc, rgb, wide};
use crate::version::VERSION;
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const SW: i32 = 420;
const SH: i32 = 344;
const PAD: i32 = 24;

fn btn_close() -> RECT {
    rc(160, 240, 260, 274)
}

fn paint(a: &crate::app::App, dst: HDC, w: i32, h: i32) {
    unsafe {
        let mem = CreateCompatibleDC(dst);
        let bmp = CreateCompatibleBitmap(dst, w, h);
        let old = SelectObject(mem, bmp as HGDIOBJ);
        let hdc = mem;

        vertical_gradient(hdc, w, h, (250, 252, 255), (231, 238, 252));

        text(
            hdc,
            "AI 娘 · 定时提醒",
            &rc(PAD, 44, SW - PAD, 84),
            a.fonts.title,
            rgb(38, 54, 92),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        let ver = format!("版本 v{}", VERSION);
        text(
            hdc,
            &ver,
            &rc(PAD, 88, SW - PAD, 122),
            a.fonts.h2,
            rgb(79, 124, 247),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        line_rect_alias(hdc, &rc(PAD, 132, SW - PAD, 133), a.brushes.line);
        text(
            hdc,
            "一个轻量的桌面定时提醒工具。\n纯 Rust + Win32 编写，立绘内嵌，单文件运行。\n\n提醒、设置与数据都保存在程序同目录。",
            &rc(PAD, 146, SW - PAD, 232),
            a.fonts.small,
            rgb(96, 112, 142),
            DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX,
        );
        button(a, hdc, &btn_close(), "关闭", 1, a.about_hover);

        BitBlt(dst, 0, 0, w, h, hdc, 0, 0, SRCCOPY);
        SelectObject(hdc, old);
        DeleteObject(bmp as HGDIOBJ);
        DeleteDC(hdc);
    }
}

// 避免与 gfx::line_rect 命名重复的小封装
unsafe fn line_rect_alias(hdc: HDC, r: &RECT, brush: HBRUSH) {
    FillRect(hdc, r, brush);
}

pub fn register(hinst: HINSTANCE) {
    let cls = wide("AIReminderAbout");
    let mut wc = WNDCLASSW::default();
    wc.style = CS_HREDRAW | CS_VREDRAW;
    wc.lpfnWndProc = Some(proc);
    wc.hInstance = hinst;
    wc.hCursor = unsafe { LoadCursorW(null(), IDC_ARROW) };
    wc.hbrBackground = unsafe { CreateSolidBrush(rgb(250, 252, 255)) };
    wc.lpszClassName = cls.as_ptr();
    unsafe { RegisterClassW(&wc) };
}

pub fn open(parent: HWND) {
    let cls = wide("AIReminderAbout");
    let existing = unsafe { FindWindowW(cls.as_ptr(), std::ptr::null()) };
    if !existing.is_null() {
        unsafe { SetForegroundWindow(existing) };
        return;
    }
    let hinst = app().hinst;
    let cls = wide("AIReminderAbout");
    let title = wide("关于");
    let (cx, cy) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_APPWINDOW,
            cls.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
            (cx - SW) / 2,
            (cy - SH) / 2,
            SW,
            SH,
            parent,
            null(),
            hinst,
            null(),
        )
    };
    if hwnd.is_null() {
        return;
    }
    {
        let a = app();
        a.about_hwnd = hwnd;
        a.about_parent = parent;
        a.about_hover = false;
    }
    unsafe {
        EnableWindow(parent, 0);
        ShowWindow(hwnd, SW_SHOW);
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

fn close() {
    let (hwnd, parent) = {
        let a = app();
        (a.about_hwnd, a.about_parent)
    };
    if !parent.is_null() {
        unsafe { EnableWindow(parent, 1) };
    }
    if !hwnd.is_null() {
        unsafe { DestroyWindow(hwnd) };
    }
    let a = app();
    a.about_hwnd = null();
    a.about_parent = null();
    a.about_hover = false;
    if !a.hwnd.is_null() {
        unsafe { SetForegroundWindow(a.hwnd) };
    }
}

pub unsafe extern "system" fn proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut cr);
            paint(app(), hdc, cr.right, cr.bottom);
            EndPaint(hwnd, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEMOVE => {
            let (x, y) = (mouse_x(lp), mouse_y(lp));
            let hot = pt_in(&btn_close(), x, y);
            if app().about_hover != hot {
                app().about_hover = hot;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = (mouse_x(lp), mouse_y(lp));
            if pt_in(&btn_close(), x, y) {
                close();
            }
            0
        }
        WM_CLOSE => {
            close();
            0
        }
        WM_DESTROY => 0,
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
