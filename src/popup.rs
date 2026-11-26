// 定时到点的半透明置顶弹窗
use crate::app::{app, App, TIMER_FADE};
use crate::gfx::{button, fill_round, text};
use crate::tray;
use crate::util::{mouse_x, mouse_y, null, pt_in, rc, rgb, wide};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const PW: i32 = 430;
pub const PH: i32 = 250;
const TRANSPARENT_KEY: u32 = rgb(255, 0, 255);

fn btn_ok() -> RECT {
    rc(160, 194, 262, 230)
}
fn btn_later() -> RECT {
    rc(272, 194, 416, 230)
}
fn btn_close() -> RECT {
    rc(396, 10, 420, 36)
}

pub fn register(hinst: windows_sys::Win32::Foundation::HINSTANCE) {
    let cls = wide("AIReminderPopup");
    let mut wc = WNDCLASSW::default();
    wc.style = CS_HREDRAW | CS_VREDRAW;
    wc.lpfnWndProc = Some(popup_proc);
    wc.hInstance = hinst;
    wc.hCursor = unsafe { LoadCursorW(null(), IDC_ARROW) };
    wc.lpszClassName = cls.as_ptr();
    unsafe { RegisterClassW(&wc) };
}

pub fn create(hinst: windows_sys::Win32::Foundation::HINSTANCE) -> HWND {
    let cls = wide("AIReminderPopup");
    let title = wide("提醒");
    unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            PW,
            PH,
            null(),
            null(),
            hinst,
            null(),
        )
    }
}

unsafe fn draw(a: &App, hdc: HDC) {
    FillRect(hdc, &rc(0, 0, PW, PH), a.brushes.magenta);
    fill_round(hdc, &rc(1, 1, PW - 1, PH - 1), a.brushes.white, 18);
    fill_round(hdc, &rc(10, 8, PW - 10, 14), a.brushes.accent, 3);

    if let Some(img) = &a.img {
        let ih = 194;
        let iw = (img.w * ih / img.h).min(140);
        img.blend(hdc, 12, 32, iw, ih, 205);
    }

    text(
        hdc,
        "提醒时间到啦",
        &rc(150, 26, 414, 60),
        a.fonts.h2,
        rgb(48, 64, 98),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    let msg = wide(&a.popup_text);
    let old = SelectObject(hdc, a.fonts.body as HGDIOBJ);
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, rgb(72, 88, 116));
    let mut area = rc(150, 66, 414, 184);
    DrawTextW(
        hdc,
        msg.as_ptr(),
        -1,
        &mut area,
        DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS,
    );
    SelectObject(hdc, old);

    button(a, hdc, &btn_ok(), "知道了", 1, a.popup_hover == 1);
    button(a, hdc, &btn_later(), "5 分钟后再提醒", 0, a.popup_hover == 2);
    text(
        hdc,
        "×",
        &btn_close(),
        a.fonts.h2,
        rgb(150, 162, 184),
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
}

pub fn pump() {
    pump_with(app());
}

fn pump_with(a: &mut App) {
    if a.popup_open || a.popup.is_null() {
        return;
    }
    let Some(msg) = a.queue.pop_front() else { return };
    a.popup_text = msg.clone();
    a.popup_alpha = 0;
    a.popup_open = true;
    let hwnd = a.popup;
    let main = a.hwnd;
    unsafe {
        // 弹窗固定显示在屏幕正中间
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let x = (sw - PW) / 2;
        let y = (sh - PH) / 2;
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, PW, PH, SWP_NOACTIVATE);
        SetLayeredWindowAttributes(hwnd, TRANSPARENT_KEY, 0, LWA_ALPHA | LWA_COLORKEY);
        ShowWindow(hwnd, SW_SHOW);
        InvalidateRect(hwnd, std::ptr::null(), 1);
        SetTimer(hwnd, TIMER_FADE, 25, None);
        MessageBeep(MB_ICONASTERISK);
        tray::balloon(main, "定时提醒", &msg);
    }
}

pub fn enqueue(texts: Vec<String>) {
    if texts.is_empty() {
        return;
    }
    let a = app();
    for t in texts {
        a.queue.push_back(t);
    }
    pump_with(a);
}

fn close(snooze: bool) {
    let text = {
        let a = app();
        let t = a.popup_text.clone();
        if snooze {
            a.store.snooze(&t, 5);
        }
        unsafe {
            KillTimer(a.popup, TIMER_FADE);
            ShowWindow(a.popup, SW_HIDE);
            InvalidateRect(a.hwnd, std::ptr::null(), 1);
        }
        a.popup_open = false;
        a.popup_hover = -1;
        t
    };
    let _ = text;
    pump();
}

pub unsafe extern "system" fn popup_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            draw(app(), hdc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_TIMER => {
            if wp == TIMER_FADE {
                let a = app();
                a.popup_alpha = (a.popup_alpha as i32 + 24).min(238) as u8;
                let alpha = a.popup_alpha;
                SetLayeredWindowAttributes(hwnd, TRANSPARENT_KEY, alpha, LWA_ALPHA | LWA_COLORKEY);
                if alpha >= 238 {
                    KillTimer(hwnd, TIMER_FADE);
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = (mouse_x(lp), mouse_y(lp));
            let h = if pt_in(&btn_ok(), x, y) {
                1
            } else if pt_in(&btn_later(), x, y) {
                2
            } else {
                -1
            };
            let a = app();
            if a.popup_hover != h {
                a.popup_hover = h;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = (mouse_x(lp), mouse_y(lp));
            if pt_in(&btn_later(), x, y) {
                close(true);
            } else if pt_in(&btn_ok(), x, y) || pt_in(&btn_close(), x, y) {
                close(false);
            }
            0
        }
        WM_CLOSE => {
            close(false);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
