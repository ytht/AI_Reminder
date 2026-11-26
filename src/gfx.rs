// 共享的 GDI 绘制小工具：圆角块、文字、按钮、渐变
use crate::app::App;
use crate::util::{rc, rgb, wide};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;

pub unsafe fn fill_round(hdc: HDC, r: &RECT, brush: HBRUSH, radius: i32) {
    let ob = SelectObject(hdc, brush as HGDIOBJ);
    let op = SelectObject(hdc, GetStockObject(NULL_PEN) as HGDIOBJ);
    RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(hdc, ob);
    SelectObject(hdc, op);
}

pub unsafe fn text(hdc: HDC, s: &str, r: &RECT, font: HFONT, color: u32, flags: u32) {
    let w = wide(s);
    let old = SelectObject(hdc, font as HGDIOBJ);
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, color);
    let mut rr = *r;
    DrawTextW(hdc, w.as_ptr(), -1, &mut rr, flags);
    SelectObject(hdc, old);
}

pub unsafe fn line_rect(hdc: HDC, r: &RECT, brush: HBRUSH) {
    let rr = rc(r.left, r.top, r.right, r.bottom);
    FillRect(hdc, &rr, brush);
}

/// kind: 0 次要按钮，1 主按钮，2 危险/删除按钮
pub unsafe fn button(a: &App, hdc: HDC, r: &RECT, label: &str, kind: u8, hot: bool) {
    let (fill, fg) = match kind {
        1 => (
            if hot { a.brushes.accent_hover } else { a.brushes.accent },
            rgb(255, 255, 255),
        ),
        2 => (
            if hot { a.brushes.orange } else { a.brushes.soft },
            rgb(196, 96, 62),
        ),
        _ => (
            if hot { a.brushes.card_sel } else { a.brushes.soft },
            rgb(62, 78, 110),
        ),
    };
    if kind != 1 {
        fill_round(hdc, r, a.brushes.line, 8);
        let inner = rc(r.left + 1, r.top + 1, r.right - 1, r.bottom - 1);
        fill_round(hdc, &inner, fill, 7);
    } else {
        fill_round(hdc, r, fill, 8);
    }
    text(
        hdc,
        label,
        r,
        a.fonts.btn,
        fg,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
}

pub unsafe fn vertical_gradient(
    hdc: HDC,
    w: i32,
    h: i32,
    top: (u8, u8, u8),
    bottom: (u8, u8, u8),
) {
    for y in (0..h).step_by(2) {
        let t = y as f32 / h.max(1) as f32;
        let c = (
            (top.0 as f32 + (bottom.0 as f32 - top.0 as f32) * t) as u8,
            (top.1 as f32 + (bottom.1 as f32 - top.1 as f32) * t) as u8,
            (top.2 as f32 + (bottom.2 as f32 - top.2 as f32) * t) as u8,
        );
        let br = CreateSolidBrush(rgb(c.0, c.1, c.2));
        let r = rc(0, y, w, (y + 2).min(h));
        FillRect(hdc, &r, br);
        DeleteObject(br as HGDIOBJ);
    }
}
