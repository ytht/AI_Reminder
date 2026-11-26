use crate::app::*;
use crate::gfx::{button, fill_round, line_rect, text, vertical_gradient};
use crate::popup;
use crate::reminders::{kind_text, time_example, time_hint, DAILY, TYPE_LABELS, WEEKLY};
use crate::settings;
use crate::tray;
use crate::util::*;
use std::ffi::c_void;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::{CB_SETMINVISIBLE, EM_LIMITTEXT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const ITEM_H: i32 = 56;
const GAP: i32 = 8;
const PAD: i32 = 24;

pub struct Layout {
    pub right: i32,
    pub form_top: i32,
    pub list: RECT,
    pub char_area: RECT,
    pub combo_type: RECT,
    pub edit_time: RECT,
    pub btn_del: RECT,
    pub btn_tray: RECT,
    pub edit_text: RECT,
    pub btn_add: RECT,
    pub combo_char: RECT,
    pub status: RECT,
    pub clock: RECT,
}

pub fn layout(w: i32, h: i32) -> Layout {
    let right = w - 320;
    // 表单区整体加高，容纳放大后的字体与更高的输入框
    let form_top = h - 200;
    Layout {
        right,
        form_top,
        list: rc(PAD, 112, right, form_top - 14),
        char_area: rc(w - 300, 78, w - 16, h - 80),
        combo_type: rc(PAD, form_top + 26, PAD + 140, form_top + 62),
        edit_time: rc(PAD + 152, form_top + 26, PAD + 342, form_top + 62),
        btn_del: rc(PAD + 354, form_top + 26, PAD + 462, form_top + 62),
        btn_tray: rc(PAD + 474, form_top + 26, right, form_top + 62),
        edit_text: rc(PAD, form_top + 92, PAD + 428, form_top + 128),
        btn_add: rc(PAD + 440, form_top + 92, right, form_top + 128),
        combo_char: rc(w - 280, h - 56, w - 24, h - 24),
        status: rc(PAD, form_top + 140, right, form_top + 168),
        clock: rc(w - 190, 18, w - PAD, 50),
    }
}

fn item_rect(l: &Layout, i: usize) -> RECT {
    let top = l.list.top + (i as i32) * (ITEM_H + GAP);
    rc(l.list.left, top, l.list.right, top + ITEM_H)
}

fn del_rect(r: &RECT) -> RECT {
    rc(r.right - 46, r.top + 10, r.right - 12, r.top + 46)
}

unsafe fn paint(a: &App, dst: HDC, w: i32, h: i32) {
    let l = layout(w, h);

    // 双缓冲，避免列表刷新时闪烁
    let mem = CreateCompatibleDC(dst);
    let bmp = CreateCompatibleBitmap(dst, w, h);
    let old_bmp = SelectObject(mem, bmp as HGDIOBJ);
    let hdc = mem;

    vertical_gradient(hdc, w, h, (250, 252, 255), (231, 238, 252));

    // 立绘背后的柔光底板
    fill_round(
        hdc,
        &rc(l.char_area.left - 8, 78, w - 8, h - 72),
        a.brushes.soft,
        40,
    );
    if let Some(img) = &a.img {
        let aw = l.char_area.right - l.char_area.left;
        let ah = l.char_area.bottom - l.char_area.top;
        let scale = (ah as f32 / img.h as f32).min(aw as f32 / img.w as f32);
        let dw = (img.w as f32 * scale) as i32;
        let dh = (img.h as f32 * scale) as i32;
        let dx = l.char_area.left + (aw - dw) / 2;
        let dy = l.char_area.top + (ah - dh);
        img.blend(hdc, dx, dy, dw, dh, 155);
    }

    // 顶部标题
    text(
        hdc,
        "AI 娘 · 定时提醒",
        &rc(PAD, 14, 500, 50),
        a.fonts.title,
        rgb(38, 54, 92),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    text(
        hdc,
        "到点弹窗提醒 · 关窗自动缩到任务栏",
        &rc(PAD, 50, 540, 78),
        a.fonts.small,
        rgb(126, 140, 168),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    let st = system_time();
    let clock = format!(
        "{:02}:{:02}:{:02}",
        st.wHour, st.wMinute, st.wSecond
    );
    text(
        hdc,
        &clock,
        &l.clock,
        a.fonts.h2,
        rgb(79, 124, 247),
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
    );
    text(
        hdc,
        &format!("共 {} 项提醒{}", a.store.items.len(), if a.paused { " · 已暂停" } else { "" }),
        &rc(l.clock.left - 80, 52, l.clock.right, 78),
        a.fonts.small,
        rgb(126, 140, 168),
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
    );

    text(
        hdc,
        "待办提醒",
        &rc(PAD, 82, 340, 112),
        a.fonts.h2,
        rgb(62, 78, 110),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    // 提醒列表
    let items = &a.store.items;
    if items.is_empty() {
        text(
            hdc,
            "还没有提醒，在下面添加一个吧 ~",
            &rc(PAD + 12, l.list.top + 24, l.list.right - 12, l.list.top + 60),
            a.fonts.body,
            rgb(150, 162, 184),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
    }
    let mut i = a.scroll;
    while i < items.len() {
        let r = item_rect(&l, i - a.scroll);
        if r.bottom > l.list.bottom {
            break;
        }
        let r = &r;
        let selected = a.selected == Some(i);
        let hot = a.hover == 100 + i as i32;
        if selected {
            fill_round(hdc, r, a.brushes.card_sel, 10);
            fill_round(
                hdc,
                &rc(r.left, r.top, r.left + 5, r.bottom),
                a.brushes.accent,
                3,
            );
        } else {
            fill_round(hdc, r, if hot { a.brushes.soft } else { a.brushes.card }, 10);
            fill_round(
                hdc,
                &rc(r.left, r.top + 6, r.left + 4, r.bottom - 6),
                if items[i].kind == DAILY || items[i].kind == WEEKLY {
                    a.brushes.accent
                } else {
                    a.brushes.orange
                },
                2,
            );
        }
        text(
            hdc,
            &items[i].text,
            &rc(r.left + 18, r.top + 3, r.right - 56, r.top + 30),
            a.fonts.body,
            rgb(44, 60, 92),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        let kind = kind_text(&items[i]);
        text(
            hdc,
            &format!("{}   ·   {}", kind, items[i].label),
            &rc(r.left + 18, r.top + 30, r.right - 56, r.top + 54),
            a.fonts.small,
            rgb(132, 146, 172),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        let dr = del_rect(r);
        if a.hover == 200 + i as i32 {
            fill_round(hdc, &dr, a.brushes.card_sel, 6);
        }
        text(
            hdc,
            "×",
            &dr,
            a.fonts.body,
            rgb(170, 182, 204),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        i += 1;
    }

    // 表单分割线
    line_rect(
        hdc,
        &rc(PAD, l.form_top - 8, l.right, l.form_top - 7),
        a.brushes.line,
    );
    text(
        hdc,
        "类型",
        &rc(PAD, l.form_top, PAD + 140, l.form_top + 24),
        a.fonts.small,
        rgb(96, 112, 142),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    text(
        hdc,
        time_hint(a.mode),
        &rc(PAD + 152, l.form_top, PAD + 342, l.form_top + 24),
        a.fonts.small,
        rgb(96, 112, 142),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    text(
        hdc,
        "提醒内容",
        &rc(PAD, l.form_top + 66, PAD + 220, l.form_top + 90),
        a.fonts.small,
        rgb(96, 112, 142),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    button(a, hdc, &l.btn_del, "删除选中", 0, a.hover == 1);
    button(a, hdc, &l.btn_tray, "隐藏到托盘", 0, a.hover == 2);
    button(a, hdc, &l.btn_add, "添加提醒", 1, a.hover == 0);
    text(
        hdc,
        &a.status,
        &l.status,
        a.fonts.small,
        rgb(120, 134, 162),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    BitBlt(dst, 0, 0, w, h, hdc, 0, 0, SRCCOPY);
    SelectObject(hdc, old_bmp);
    DeleteObject(bmp as HGDIOBJ);
    DeleteDC(hdc);
}

/// 按实际条目数撑开下拉列表，让所有选项一次全部可见。
/// 组合框创建时的高度是"展开后的总高度"，收起部分高度由字体决定，
/// 所以这里在设置字体、填充字符串之后再精确调整一次。
pub(crate) unsafe fn fit_combo(ctl: HWND, x: i32, y: i32, w: i32, rows: i32) {
    SendMessageW(ctl, CB_SETITEMHEIGHT, 0, 27);
    let item_h = SendMessageW(ctl, CB_GETITEMHEIGHT, 0, 0) as i32;
    let field_h = SendMessageW(ctl, CB_GETITEMHEIGHT, usize::MAX, 0) as i32;
    let total = field_h + item_h.max(20) * rows + 10;
    MoveWindow(ctl, x, y, w, total, 1);
    // Vista+ 的组合框支持直接指定最小可见行数，双保险
    SendMessageW(ctl, CB_SETMINVISIBLE, rows as usize, 0);
}

unsafe fn create_controls(a: &mut App, hwnd: HWND) {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    let l = layout(cr.right, cr.bottom);
    let edit_cls = wide("EDIT");
    let combo_cls = wide("COMBOBOX");
    let hinst = a.hinst;
    let font = a.fonts.body as usize;
    let combo_style = WS_CHILD
        | WS_VISIBLE
        | WS_TABSTOP
        | (CBS_DROPDOWNLIST as u32)
        | (CBS_HASSTRINGS as u32);

    let mk = |cls: *const u16,
              style: u32,
              x: i32,
              y: i32,
              w: i32,
              h: i32,
              id: i32,
              txt: &str| {
        let t = wide(txt);
        CreateWindowExW(
            0,
            cls,
            t.as_ptr(),
            style,
            x,
            y,
            w,
            h,
            hwnd,
            id as usize as *mut c_void,
            hinst,
            null(),
        )
    };

    let ct = mk(
        combo_cls.as_ptr(),
        combo_style,
        l.combo_type.left,
        l.combo_type.top,
        l.combo_type.right - l.combo_type.left,
        l.combo_type.bottom - l.combo_type.top + 120,
        ID_COMBO_TYPE,
        "",
    );
    for w in &a.type_labels {
        SendMessageW(ct, CB_ADDSTRING, 0, w.as_ptr() as isize);
    }
    SendMessageW(ct, WM_SETFONT, font, 1);
    fit_combo(ct, l.combo_type.left, l.combo_type.top,
              l.combo_type.right - l.combo_type.left, a.type_labels.len() as i32);
    SendMessageW(ct, CB_SETCURSEL, 0, 0);

    let et = mk(
        edit_cls.as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | (ES_AUTOHSCROLL as u32),
        l.edit_time.left,
        l.edit_time.top,
        l.edit_time.right - l.edit_time.left,
        l.edit_time.bottom - l.edit_time.top,
        ID_EDIT_TIME,
        &time_example(a.mode),
    );
    SendMessageW(et, EM_LIMITTEXT, 64, 0);
    SendMessageW(et, WM_SETFONT, font, 1);

    let ex = mk(
        edit_cls.as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | (ES_AUTOHSCROLL as u32),
        l.edit_text.left,
        l.edit_text.top,
        l.edit_text.right - l.edit_text.left,
        l.edit_text.bottom - l.edit_text.top,
        ID_EDIT_TEXT,
        "",
    );
    SendMessageW(ex, EM_LIMITTEXT, 200, 0);
    SendMessageW(ex, WM_SETFONT, font, 1);

    let cc = mk(
        combo_cls.as_ptr(),
        combo_style,
        l.combo_char.left,
        l.combo_char.top,
        l.combo_char.right - l.combo_char.left,
        l.combo_char.bottom - l.combo_char.top + 640,
        ID_COMBO_CHAR,
        "",
    );
    for &i in &a.visible {
        SendMessageW(cc, CB_ADDSTRING, 0, a.all_labels[i].as_ptr() as isize);
    }
    SendMessageW(cc, WM_SETFONT, font, 1);
    fit_combo(cc, l.combo_char.left, l.combo_char.top,
              l.combo_char.right - l.combo_char.left, a.visible.len().max(1) as i32);
    SendMessageW(cc, CB_SETCURSEL, a.visible_pos(a.char_index), 0);

    a.ctl = Controls {
        combo_type: ct,
        edit_time: et,
        edit_text: ex,
        combo_char: cc,
    };
    a.ready = true;
}

/// 设置保存后重建主窗口的立绘下拉菜单（只显示被勾选的立绘）。
pub fn sync_char_combo(a: &mut App) {
    let ctl = a.ctl.combo_char;
    if ctl.is_null() {
        return;
    }
    let mut cr: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetClientRect(a.hwnd, &mut cr);
        let l = layout(cr.right, cr.bottom);
        SendMessageW(ctl, CB_RESETCONTENT, 0, 0);
        for &i in &a.visible {
            SendMessageW(ctl, CB_ADDSTRING, 0, a.all_labels[i].as_ptr() as isize);
        }
        fit_combo(
            ctl,
            l.combo_char.left,
            l.combo_char.top,
            l.combo_char.right - l.combo_char.left,
            a.visible.len().max(1) as i32,
        );
        SendMessageW(ctl, CB_SETCURSEL, a.visible_pos(a.char_index), 0);
        InvalidateRect(a.hwnd, std::ptr::null(), 0);
    }
}

pub fn show_main(hwnd: HWND) {
    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

fn do_add(a: &mut App, hwnd: HWND) {
    let ts = get_text(a.ctl.edit_time);
    let tx = get_text(a.ctl.edit_text);
    match a.store.add_from_input(a.mode, &ts, &tx) {
        Ok(label) => {
            a.status = format!("已添加：{} · {}", label, tx.trim());
            set_text(a.ctl.edit_text, "");
            a.selected = None;
            a.scroll = 0;
        }
        Err(e) => a.status = format!("× {}", e),
    }
    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
}

fn do_delete(a: &mut App, hwnd: HWND) {
    if let Some(i) = a.selected {
        a.store.remove(i);
        a.selected = None;
        a.status = "已删除一条提醒".to_string();
        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
    } else {
        a.status = "先在列表里点选一条提醒，或点右侧的 ×".to_string();
        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
    }
}

fn handle_command(hwnd: HWND, id: u32) {
    match id {
        ID_SHOW => show_main(hwnd),
        ID_SETTINGS => settings::open(hwnd),
        ID_ABOUT => crate::about::open(hwnd),
        ID_QUICK => {
            let a = app();
            let _ = a.store.add_from_input(2, "1", "快捷提醒：1 分钟到啦");
            a.status = "已添加一条 1 分钟后的提醒".to_string();
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
        }
        ID_PAUSE => {
            let a = app();
            a.paused = !a.paused;
            a.status = if a.paused {
                "提醒已暂停，右键托盘可以恢复".to_string()
            } else {
                "提醒已恢复".to_string()
            };
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
        }
        ID_EXIT => unsafe {
            let (tray_added, popup) = {
                let a = app();
                a.store.save();
                (a.tray_added, a.popup)
            };
            if tray_added {
                tray::remove(hwnd);
            }
            if !popup.is_null() {
                DestroyWindow(popup);
            }
            DestroyWindow(hwnd);
        },
        _ => {}
    }
}

pub unsafe extern "system" fn main_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let a = app();
            a.hwnd = hwnd;
            create_controls(a, hwnd);
            tray::add(a);
            SetTimer(hwnd, TIMER_MAIN, 1000, None);
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut cr);
            paint(app(), hdc, cr.right, cr.bottom); // 双缓冲自绘
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let a = app();
            let hdc = wp as HDC; // 该消息的 wparam 是控件 DC
            SetBkColor(hdc, rgb(255, 255, 255));
            SetTextColor(hdc, rgb(44, 60, 92));
            a.brushes.white as isize
        }
        WM_COMMAND => {
            let code = ((wp >> 16) & 0xffff) as u32;
            let ctl = lp as HWND;
            // 菜单栏 / 加速键命令：高位为 0，且没有控件句柄
            if code == 0 && ctl.is_null() {
                handle_command(hwnd, (wp & 0xffff) as u32);
                return 0;
            }
            let a = app();
            if !a.ready {
                return 0; // 忽略控件创建期间的通知
            }
            if code == CBN_SELCHANGE && ctl == a.ctl.combo_type {
                a.mode = (SendMessageW(ctl, CB_GETCURSEL, 0, 0) as u32) as usize;
                set_text(a.ctl.edit_time, &time_example(a.mode));
                a.status = match a.mode {
                    0 => "每天重复：填 HH:MM，例如 09:30".to_string(),
                    1 => "指定日期时间：填 YYYY-MM-DD HH:MM".to_string(),
                    2 => "倒计时：填分钟数，例如 25".to_string(),
                    m => format!(
                        "{}：填 HH:MM，例如 09:30",
                        TYPE_LABELS.get(m).copied().unwrap_or("每周提醒")
                    ),
                };
                InvalidateRect(hwnd, std::ptr::null(), 0);
            } else if code == CBN_SELCHANGE && ctl == a.ctl.combo_char {
                let sel = SendMessageW(ctl, CB_GETCURSEL, 0, 0);
                if sel >= 0 {
                    if let Some(&idx) = a.visible.get(sel as usize) {
                        a.set_character(idx);
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = (mouse_x(lp), mouse_y(lp));
            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut cr);
            let l = layout(cr.right, cr.bottom);
            let a = app();
            let mut h = -1;
            if pt_in(&l.btn_add, x, y) {
                h = 0;
            } else if pt_in(&l.btn_del, x, y) {
                h = 1;
            } else if pt_in(&l.btn_tray, x, y) {
                h = 2;
            } else if pt_in(&l.list, x, y) {
                let row = (y - l.list.top) / (ITEM_H + GAP);
                let idx = a.scroll + row as usize;
                if idx < a.store.items.len() && row >= 0 {
                    let r = item_rect(&l, row as usize);
                    if y <= r.bottom && pt_in(&del_rect(&r), x, y) {
                        h = 200 + idx as i32;
                    } else if y <= r.bottom {
                        h = 100 + idx as i32;
                    }
                }
            }
            if a.hover != h {
                a.hover = h;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = (mouse_x(lp), mouse_y(lp));
            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut cr);
            let l = layout(cr.right, cr.bottom);
            let a = app();
            if pt_in(&l.btn_add, x, y) {
                do_add(a, hwnd);
            } else if pt_in(&l.btn_del, x, y) {
                do_delete(a, hwnd);
            } else if pt_in(&l.btn_tray, x, y) {
                ShowWindow(hwnd, SW_HIDE);
                tray::balloon(hwnd, "已最小化到托盘", "双击托盘图标可以重新打开哦");
            } else if pt_in(&l.list, x, y) {
                let row = (y - l.list.top) / (ITEM_H + GAP);
                let idx = a.scroll + row as usize;
                if idx < a.store.items.len() && row >= 0 {
                    let r = item_rect(&l, row as usize);
                    if y <= r.bottom {
                        if pt_in(&del_rect(&r), x, y) {
                            a.store.remove(idx);
                            a.selected = None;
                            a.status = "已删除一条提醒".to_string();
                        } else {
                            a.selected = Some(idx);
                            a.status = "已选中，点击「删除选中」或右侧 × 可删除".to_string();
                        }
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) & 0xffff) as i16 as i32;
            let a = app();
            if delta < 0 {
                a.scroll = (a.scroll + 1).min(a.store.items.len().saturating_sub(1));
            } else if delta > 0 {
                a.scroll = a.scroll.saturating_sub(1);
            }
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_TIMER => {
            if wp == TIMER_MAIN {
                let fired = {
                    let a = app();
                    if a.paused {
                        Vec::new()
                    } else {
                        a.store.tick(now())
                    }
                };
                if !fired.is_empty() {
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                    popup::enqueue(fired);
                }
                settings::maybe_rotate(app());
                InvalidateRect(hwnd, &layout_of_clock(hwnd), 0);
            }
            0
        }
        WM_TRAY => {
            let evt = (lp & 0xffff) as u32;
            if evt == WM_LBUTTONDBLCLK || evt == WM_LBUTTONUP {
                show_main(hwnd);
            } else if evt == WM_RBUTTONUP {
                let cmd = tray::popup_menu(app());
                if cmd != 0 {
                    handle_command(hwnd, cmd);
                }
            }
            0
        }
        WM_SHOW_APP => {
            show_main(hwnd);
            0
        }
        WM_CLOSE => {
            ShowWindow(hwnd, SW_HIDE);
            tray::balloon(hwnd, "已最小化到托盘", "双击托盘图标可以重新打开哦");
            0
        }
        WM_DESTROY => {
            let a = app();
            a.store.save();
            if a.tray_added {
                tray::remove(hwnd);
            }
            KillTimer(hwnd, TIMER_MAIN);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn layout_of_clock(hwnd: HWND) -> RECT {
    let mut cr: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(hwnd, &mut cr) };
    layout(cr.right, cr.bottom).clock
}
