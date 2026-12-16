// 设置窗口：筛选下拉菜单里的立绘、设定默认立绘、自动轮换方式与间隔。
// 设置保存在 exe 同目录的 settings.dat（纯文本，无第三方依赖）。
use crate::app::{app, App};
use crate::autostart;
use crate::gfx::{button, fill_round, line_rect, text, vertical_gradient};
use crate::image::Character;
use crate::ui::{self, fit_combo};
use crate::util::{exe_dir, mouse_x, mouse_y, now, null, next_random, pt_in, rc, rgb, sanitize, wide};
use std::ffi::c_void;
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const INTERVALS: [i32; 5] = [1, 5, 15, 30, 60];

const SW: i32 = 560;
const SH: i32 = 800;
const PAD: i32 = 24;
const ROW_H: i32 = 32;
const ID_COMBO_DEFAULT: i32 = 301;
const ID_COMBO_INTERVAL: i32 = 302;

// ---------------------------------------------------------------- 持久化

#[derive(Clone)]
pub struct Settings {
    /// 与 App::chars 等长：是否出现在立绘下拉菜单里
    pub enabled: Vec<bool>,
    /// 启动时默认显示的立绘（chars 索引）
    pub default_idx: usize,
    pub rotate: bool,
    /// 0 = 顺序轮换，1 = 随机轮换
    pub mode: u8,
    pub minutes: i32,
    /// 提醒是否处于暂停状态（持久化，重启后保持）
    pub paused: bool,
}

impl Settings {
    pub fn load(chars: &[Character]) -> Self {
        let n = chars.len();
        let mut out = Self {
            enabled: vec![true; n],
            default_idx: chars
                .iter()
                .position(|c| c.display == "混元")
                .unwrap_or(0),
            rotate: false,
            mode: 0,
            minutes: 5,
            paused: false,
        };
        if n == 0 {
            return out;
        }
        let Ok(s) = std::fs::read_to_string(exe_dir().join("settings.dat")) else {
            return out;
        };
        let mut lines = s.lines();
        if lines.next().map(str::trim) != Some("AISET1") {
            return out;
        }
        for line in lines {
            let Some((k, v)) = line.split_once('\t') else {
                continue;
            };
            match k {
                "enabled" => {
                    let names: Vec<&str> = v.split('|').filter(|x| !x.is_empty()).collect();
                    let mut e = vec![false; n];
                    for name in names {
                        if let Some(i) = chars.iter().position(|c| c.display == name) {
                            e[i] = true;
                        }
                    }
                    if e.iter().any(|&x| x) {
                        out.enabled = e;
                    }
                }
                "default" => {
                    if let Some(i) = chars.iter().position(|c| c.display == v) {
                        out.default_idx = i;
                    }
                }
                "rotate" => out.rotate = v.trim() == "1",
                "mode" => out.mode = v.trim().parse::<u8>().unwrap_or(0).min(1),
                "minutes" => out.minutes = v.trim().parse::<i32>().unwrap_or(5).clamp(1, 1440),
                "paused" => out.paused = v.trim() == "1",
                _ => {}
            }
        }
        // 至少保留一个，且默认立绘必须可见
        if !out.enabled.iter().any(|&x| x) || !out.enabled[out.default_idx] {
            out.enabled[out.default_idx] = true;
        }
        out
    }

    pub fn save(&self, chars: &[Character]) {
        let mut names = Vec::new();
        for (i, c) in chars.iter().enumerate() {
            if self.enabled.get(i).copied().unwrap_or(false) {
                names.push(sanitize(&c.display));
            }
        }
        let default = chars
            .get(self.default_idx)
            .map(|c| sanitize(&c.display))
            .unwrap_or_default();
        let out = format!(
            "AISET1\nenabled\t{}\ndefault\t{}\nrotate\t{}\nmode\t{}\nminutes\t{}\npaused\t{}\n",
            names.join("|"),
            default,
            if self.rotate { 1 } else { 0 },
            self.mode,
            self.minutes,
            if self.paused { 1 } else { 0 }
        );
        let path = exe_dir().join("settings.dat");
        let tmp = path.with_extension("dat.tmp");
        if std::fs::write(&tmp, out).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

// ---------------------------------------------------------------- 窗口状态

pub struct Dialog {
    pub hwnd: HWND,
    pub parent: HWND,
    pub names: Vec<String>,
    pub enabled: Vec<bool>,
    pub default_idx: usize,
    pub rotate: bool,
    pub mode: u8,
    pub interval_idx: usize,
    pub autostart: bool,
    pub hover: i32,
    pub combo_default: HWND,
    pub combo_interval: HWND,
    /// 组合框字符串必须长期存活，这里只增不减，避免控件持有悬垂指针
    pub default_labels: Vec<Vec<u16>>,
    pub interval_labels: Vec<Vec<u16>>,
    /// 组合框索引 -> chars 索引
    pub default_indices: Vec<usize>,
}

fn list_rect() -> RECT {
    rc(PAD, 92, 520, 452)
}
fn n_rows(n: usize) -> usize {
    (n + 1) / 2
}
fn cell_rect(i: usize, n: usize) -> RECT {
    let rows = n_rows(n).max(1);
    let col = i / rows;
    let row = i % rows;
    let l = list_rect();
    let cw = (l.right - l.left) / 2;
    let x = l.left + col as i32 * cw;
    let y = l.top + row as i32 * ROW_H;
    rc(x, y, x + cw, y + ROW_H)
}
fn btn_save() -> RECT {
    rc(320, 690, 424, 724)
}
fn btn_cancel() -> RECT {
    rc(436, 690, 520, 724)
}
fn chk_autostart() -> RECT {
    rc(24, 638, 360, 672)
}
fn btn_all() -> RECT {
    rc(390, 52, 444, 80)
}
fn btn_only() -> RECT {
    rc(448, 52, 520, 80)
}
fn chk_rotate() -> RECT {
    rc(24, 512, 300, 546)
}
fn opt_order() -> RECT {
    rc(140, 550, 250, 582)
}
fn opt_random() -> RECT {
    rc(260, 550, 370, 582)
}
fn combo_default_r() -> RECT {
    rc(160, 468, 380, 504)
}
fn combo_interval_r() -> RECT {
    rc(140, 590, 290, 626)
}

// ---------------------------------------------------------------- 绘制

unsafe fn draw_check(hdc: HDC, r: &RECT, on: bool, a: &App) {
    let sq = rc(r.left + 6, r.top + 4, r.left + 28, r.top + 26);
    fill_round(hdc, &sq, if on { a.brushes.accent } else { a.brushes.line }, 5);
    fill_round(
        hdc,
        &rc(sq.left + 1, sq.top + 1, sq.right - 1, sq.bottom - 1),
        if on { a.brushes.accent } else { a.brushes.card },
        4,
    );
    if on {
        text(
            hdc,
            "√",
            &sq,
            a.fonts.btn,
            rgb(255, 255, 255),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
}

unsafe fn draw_radio(hdc: HDC, r: &RECT, on: bool, a: &App) {
    let c = rc(r.left + 4, r.top + 5, r.left + 26, r.top + 27);
    fill_round(hdc, &c, if on { a.brushes.accent } else { a.brushes.line }, 11);
    fill_round(
        hdc,
        &rc(c.left + 4, c.top + 4, c.right - 4, c.bottom - 4),
        a.brushes.card,
        7,
    );
    if on {
        fill_round(
            hdc,
            &rc(c.left + 7, c.top + 7, c.right - 7, c.bottom - 7),
            a.brushes.accent,
            5,
        );
    }
}

unsafe fn paint(a: &App, dst: HDC, w: i32, h: i32) {
    let mem = CreateCompatibleDC(dst);
    let bmp = CreateCompatibleBitmap(dst, w, h);
    let old_bmp = SelectObject(mem, bmp as HGDIOBJ);
    let hdc = mem;
    let Some(d) = a.dlg.as_ref() else {
        BitBlt(dst, 0, 0, w, h, hdc, 0, 0, SRCCOPY);
        SelectObject(hdc, old_bmp);
        DeleteObject(bmp as HGDIOBJ);
        DeleteDC(hdc);
        return;
    };

    vertical_gradient(hdc, w, h, (250, 252, 255), (231, 238, 252));
    text(
        hdc,
        "设置",
        &rc(PAD, 14, 300, 50),
        a.fonts.title,
        rgb(38, 54, 92),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    text(
        hdc,
        "勾选要显示的立绘（可多选，至少留一个）",
        &rc(PAD, 52, 382, 80),
        a.fonts.small,
        rgb(126, 140, 168),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    button(a, hdc, &btn_all(), "全选", 0, d.hover == 2);
    button(a, hdc, &btn_only(), "仅默认", 0, d.hover == 3);

    let lr = list_rect();
    fill_round(hdc, &rc(lr.left - 6, lr.top - 6, lr.right + 6, lr.bottom + 6), a.brushes.card, 10);
    for (i, name) in d.names.iter().enumerate() {
        let c = cell_rect(i, d.names.len());
        if d.hover == 100 + i as i32 {
            fill_round(hdc, &rc(c.left + 2, c.top + 1, c.right - 2, c.bottom - 1), a.brushes.soft, 6);
        }
        draw_check(hdc, &c, d.enabled.get(i).copied().unwrap_or(false), a);
        text(
            hdc,
            name,
            &rc(c.left + 36, c.top, c.right - 4, c.bottom),
            a.fonts.body,
            rgb(44, 60, 92),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }

    line_rect(hdc, &rc(PAD, 462, 520, 463), a.brushes.line);
    text(
        hdc,
        "默认立绘",
        &rc(PAD, 470, 150, 500),
        a.fonts.small,
        rgb(96, 112, 142),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    if d.hover == 4 {
        fill_round(hdc, &chk_rotate(), a.brushes.soft, 8);
    }
    text(
        hdc,
        "自动定期轮换显示",
        &rc(56, 512, 300, 546),
        a.fonts.body,
        rgb(44, 60, 92),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_check(hdc, &chk_rotate(), d.rotate, a);
    text(
        hdc,
        "轮换方式",
        &rc(PAD, 550, 130, 582),
        a.fonts.small,
        rgb(96, 112, 142),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    if d.hover == 5 {
        fill_round(hdc, &opt_order(), a.brushes.soft, 8);
    }
    if d.hover == 6 {
        fill_round(hdc, &opt_random(), a.brushes.soft, 8);
    }
    draw_radio(hdc, &opt_order(), d.mode == 0, a);
    text(
        hdc,
        "顺序轮换",
        &rc(opt_order().left + 32, opt_order().top, opt_order().right, opt_order().bottom),
        a.fonts.body,
        rgb(44, 60, 92),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_radio(hdc, &opt_random(), d.mode == 1, a);
    text(
        hdc,
        "随机轮换",
        &rc(opt_random().left + 32, opt_random().top, opt_random().right, opt_random().bottom),
        a.fonts.body,
        rgb(44, 60, 92),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    text(
        hdc,
        "轮换间隔",
        &rc(PAD, 590, 130, 626),
        a.fonts.small,
        rgb(96, 112, 142),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    text(
        hdc,
        "设置保存在\nsettings.dat\n\n自动轮换会\n按间隔更换\n主界面立绘。",
        &rc(400, 470, 520, 630),
        a.fonts.small,
        rgb(126, 140, 168),
        DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX,
    );

    if d.hover == 8 {
        fill_round(hdc, &chk_autostart(), a.brushes.soft, 8);
    }
    line_rect(hdc, &rc(PAD, 634, 520, 635), a.brushes.line);
    text(
        hdc,
        "开机自动启动",
        &rc(56, 638, 360, 672),
        a.fonts.body,
        rgb(44, 60, 92),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_check(hdc, &chk_autostart(), d.autostart, a);

    button(a, hdc, &btn_save(), "保存", 1, d.hover == 0);
    button(a, hdc, &btn_cancel(), "取消", 0, d.hover == 1);

    BitBlt(dst, 0, 0, w, h, hdc, 0, 0, SRCCOPY);
    SelectObject(hdc, old_bmp);
    DeleteObject(bmp as HGDIOBJ);
    DeleteDC(hdc);
}

// ---------------------------------------------------------------- 组合框

/// 立绘勾选变化后，重建"默认立绘"下拉，只列出已勾选的项。
pub fn rebuild_default_combo(a: &mut App) {
    let names: Vec<String> = a.chars.iter().map(|c| c.display.clone()).collect();
    let Some(d) = a.dlg.as_mut() else { return };
    let ctl = d.combo_default;
    if ctl.is_null() {
        return;
    }
    unsafe {
        SendMessageW(ctl, CB_RESETCONTENT, 0, 0);
        let mut indices = Vec::new();
        let mut labels = Vec::new();
        for (i, name) in names.iter().enumerate() {
            if d.enabled.get(i).copied().unwrap_or(false) {
                let w = wide(name);
                SendMessageW(ctl, CB_ADDSTRING, 0, w.as_ptr() as isize);
                labels.push(w);
                indices.push(i);
            }
        }
        // 字符串只增不减，保证控件引用的缓冲区始终有效
        d.default_labels.extend(labels);
        d.default_indices = indices;
        let pos = d
            .default_indices
            .iter()
            .position(|&x| x == d.default_idx)
            .unwrap_or(0);
        SendMessageW(ctl, CB_SETCURSEL, pos, 0);
        let r = combo_default_r();
        fit_combo(ctl, r.left, r.top, r.right - r.left, d.default_indices.len().max(1) as i32);
    }
}

// ---------------------------------------------------------------- 打开 / 关闭 / 保存

pub fn register(hinst: HINSTANCE) {
    let cls = wide("AIReminderSettings");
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
    {
        let a = app();
        if let Some(d) = a.dlg.as_ref() {
            if unsafe { IsWindow(d.hwnd) } != 0 {
                unsafe { SetForegroundWindow(d.hwnd) };
                return;
            }
        }
    }
    let (names, enabled, default_idx, rotate, mode, interval_idx, autostart) = {
        let a = app();
        let names: Vec<String> = a.chars.iter().map(|c| c.display.clone()).collect();
        let idx = INTERVALS
            .iter()
            .position(|&m| m >= a.settings.minutes)
            .unwrap_or(INTERVALS.len() - 1);
        (
            names,
            a.settings.enabled.clone(),
            a.settings.default_idx,
            a.settings.rotate,
            a.settings.mode,
            idx,
            autostart::is_enabled(),
        )
    };
    {
        let a = app();
        a.dlg = Some(Dialog {
            hwnd: null(),
            parent,
            names,
            enabled,
            default_idx,
            rotate,
            mode,
            interval_idx,
            autostart,
            hover: -1,
            combo_default: null(),
            combo_interval: null(),
            default_labels: Vec::new(),
            interval_labels: Vec::new(),
            default_indices: Vec::new(),
        });
    }
    let hinst = app().hinst;
    let cls = wide("AIReminderSettings");
    let title = wide("设置");
    let (cx, cy) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_APPWINDOW,
            cls.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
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
        app().dlg = None;
        return;
    }
    {
        let a = app();
        a.dlg.as_mut().unwrap().hwnd = hwnd;
    }
    unsafe {
        EnableWindow(parent, 0);
        ShowWindow(hwnd, SW_SHOW);
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

/// 把设置窗口里的编辑结果写回 App。
fn apply_settings(a: &mut App) {
    let autostart = a.dlg.as_ref().map(|d| d.autostart).unwrap_or(false);
    autostart::set_enabled(autostart);
    let (mut enabled, default_idx, rotate, mode, minutes, default_changed) = {
        let d = a.dlg.as_ref().unwrap();
        let def = unsafe { SendMessageW(d.combo_default, CB_GETCURSEL, 0, 0) };
        let default_idx = if def >= 0 {
            d.default_indices
                .get(def as usize)
                .copied()
                .unwrap_or(d.default_idx)
        } else {
            d.default_idx
        };
        let it = unsafe { SendMessageW(d.combo_interval, CB_GETCURSEL, 0, 0) };
        let interval_idx = if it >= 0 {
            (it as usize).min(INTERVALS.len() - 1)
        } else {
            d.interval_idx
        };
        (
            d.enabled.clone(),
            default_idx,
            d.rotate,
            d.mode,
            INTERVALS[interval_idx],
            default_idx != d.default_idx,
        )
    };
    // 默认立绘必须可见；chars 为空（无立绘资源）时安全跳过，避免越界 panic
    if !enabled.get(default_idx).copied().unwrap_or(false) {
        if let Some(e) = enabled.get_mut(default_idx) {
            *e = true;
        }
    }
    let s = Settings {
        enabled,
        default_idx,
        rotate,
        mode,
        minutes,
        paused: a.paused,
    };
    s.save(&a.chars);
    a.settings = s;
    a.rebuild_visible();
    // 用户在本次设置里改了默认立绘就立刻生效；否则保留手动选中的立绘
    if default_changed || !a.settings.enabled.get(a.char_index).copied().unwrap_or(false) {
        a.set_character(a.settings.default_idx);
    }
    a.last_rotate = now();
    ui::sync_char_combo(a);
    a.status = "设置已保存，立绘下拉菜单已更新".to_string();
    unsafe { InvalidateRect(a.hwnd, std::ptr::null(), 0) };
}

pub fn close(apply: bool) {
    let (hwnd, parent) = {
        let a = app();
        let Some(d) = a.dlg.as_ref() else { return };
        (d.hwnd, d.parent)
    };
    if apply {
        apply_settings(app());
    }
    unsafe {
        EnableWindow(parent, 1);
        DestroyWindow(hwnd);
    }
    // DestroyWindow 已同步派发 WM_DESTROY，此处再兜底清理状态
    app().dlg = None;
    let a = app();
    // 主窗口可能隐藏到托盘，只有可见时才需要把前台焦点还回去
    if unsafe { IsWindowVisible(a.hwnd) } != 0 {
        unsafe { SetForegroundWindow(a.hwnd) };
    }
}

// ---------------------------------------------------------------- 立绘轮换

/// 每秒由主窗口定时器调用：到点就换下一张立绘。
pub fn maybe_rotate(a: &mut App) {
    if !a.settings.rotate || a.visible.len() < 2 {
        return;
    }
    let t = now();
    // 系统时间被调早时重置计时基准，避免长时间无法轮换
    if t < a.last_rotate {
        a.last_rotate = t;
        return;
    }
    if t - a.last_rotate < a.settings.minutes as i64 * 60 {
        return;
    }
    a.last_rotate = t;
    let list = a.visible.clone();
    let cur = a.char_index;
    let next = if a.settings.mode == 1 {
        let mut pick = cur;
        for _ in 0..8 {
            let idx = list[(next_random(&mut a.rng) as usize) % list.len()];
            if idx != cur {
                pick = idx;
                break;
            }
        }
        if pick == cur {
            let pos = list.iter().position(|&x| x == cur).unwrap_or(0);
            list[(pos + 1) % list.len()]
        } else {
            pick
        }
    } else {
        let pos = list.iter().position(|&x| x == cur).unwrap_or(0);
        list[(pos + 1) % list.len()]
    };
    a.set_character(next);
    let pos = a.visible_pos(next);
    unsafe {
        SendMessageW(a.ctl.combo_char, CB_SETCURSEL, pos, 0);
        InvalidateRect(a.hwnd, std::ptr::null(), 0);
        if a.popup_open && !a.popup.is_null() {
            InvalidateRect(a.popup, std::ptr::null(), 0);
        }
    }
}

// ---------------------------------------------------------------- 交互

enum Act {
    None,
    Save,
    Cancel,
    Toggle(usize),
    Rotate,
    Mode(u8),
    All,
    OnlyDefault,
    Autostart,
}

unsafe fn hit_action(x: i32, y: i32, d: &Dialog) -> Act {
    if pt_in(&btn_save(), x, y) {
        return Act::Save;
    }
    if pt_in(&btn_cancel(), x, y) {
        return Act::Cancel;
    }
    if pt_in(&btn_all(), x, y) {
        return Act::All;
    }
    if pt_in(&btn_only(), x, y) {
        return Act::OnlyDefault;
    }
    if pt_in(&chk_autostart(), x, y) {
        return Act::Autostart;
    }
    if pt_in(&chk_rotate(), x, y) {
        return Act::Rotate;
    }
    if pt_in(&opt_order(), x, y) {
        return Act::Mode(0);
    }
    if pt_in(&opt_random(), x, y) {
        return Act::Mode(1);
    }
    if pt_in(&list_rect(), x, y) {
        for i in 0..d.names.len() {
            if pt_in(&cell_rect(i, d.names.len()), x, y) {
                return Act::Toggle(i);
            }
        }
    }
    Act::None
}

unsafe fn hover_at(x: i32, y: i32, d: &Dialog) -> i32 {
    if pt_in(&btn_save(), x, y) {
        return 0;
    }
    if pt_in(&btn_cancel(), x, y) {
        return 1;
    }
    if pt_in(&btn_all(), x, y) {
        return 2;
    }
    if pt_in(&btn_only(), x, y) {
        return 3;
    }
    if pt_in(&chk_autostart(), x, y) {
        return 8;
    }
    if pt_in(&chk_rotate(), x, y) {
        return 4;
    }
    if pt_in(&opt_order(), x, y) {
        return 5;
    }
    if pt_in(&opt_random(), x, y) {
        return 6;
    }
    if pt_in(&list_rect(), x, y) {
        for i in 0..d.names.len() {
            if pt_in(&cell_rect(i, d.names.len()), x, y) {
                return 100 + i as i32;
            }
        }
    }
    -1
}

fn toggle_item(i: usize) {
    let a = app();
    {
        let d = a.dlg.as_mut().unwrap();
        if i < d.enabled.len() {
            d.enabled[i] = !d.enabled[i];
            if !d.enabled.iter().any(|&x| x) {
                d.enabled[i] = true; // 至少保留一个
            }
        }
    }
    rebuild_default_combo(a);
    unsafe { InvalidateRect(a.dlg.as_ref().unwrap().hwnd, std::ptr::null(), 0) };
}

fn set_all(on: bool) {
    let a = app();
    {
        let d = a.dlg.as_mut().unwrap();
        if on {
            for e in &mut d.enabled {
                *e = true;
            }
        } else {
            // 保留下拉框当前选中的立绘，而不是打开设置窗口时的旧默认值
            let sel = unsafe { SendMessageW(d.combo_default, CB_GETCURSEL, 0, 0) };
            let def = if sel >= 0 {
                d.default_indices
                    .get(sel as usize)
                    .copied()
                    .unwrap_or(d.default_idx)
            } else {
                d.default_idx
            };
            if def < d.enabled.len() {
                d.default_idx = def;
                for e in &mut d.enabled {
                    *e = false;
                }
                d.enabled[def] = true;
            }
        }
    }
    rebuild_default_combo(a);
    unsafe { InvalidateRect(a.dlg.as_ref().unwrap().hwnd, std::ptr::null(), 0) };
}

pub unsafe extern "system" fn proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let a = app();
            let hinst = a.hinst;
            let font = a.fonts.body as usize;
            let cls = wide("COMBOBOX");
            let empty = wide("");
            let style = WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | (CBS_DROPDOWNLIST as u32)
                | (CBS_HASSTRINGS as u32);
            let dr = combo_default_r();
            let ir = combo_interval_r();
            let cd = CreateWindowExW(
                0,
                cls.as_ptr(),
                empty.as_ptr(),
                style,
                dr.left,
                dr.top,
                dr.right - dr.left,
                dr.bottom - dr.top,
                hwnd,
                ID_COMBO_DEFAULT as usize as *mut c_void,
                hinst,
                null(),
            );
            let ci = CreateWindowExW(
                0,
                cls.as_ptr(),
                empty.as_ptr(),
                style,
                ir.left,
                ir.top,
                ir.right - ir.left,
                ir.bottom - ir.top,
                hwnd,
                ID_COMBO_INTERVAL as usize as *mut c_void,
                hinst,
                null(),
            );
            {
                let d = a.dlg.as_mut().unwrap();
                d.combo_default = cd;
                d.combo_interval = ci;
                for s in ["每 1 分钟", "每 5 分钟", "每 15 分钟", "每 30 分钟", "每 60 分钟"] {
                    let w = wide(s);
                    SendMessageW(ci, CB_ADDSTRING, 0, w.as_ptr() as isize);
                    d.interval_labels.push(w);
                }
                SendMessageW(ci, CB_SETCURSEL, d.interval_idx, 0);
            }
            SendMessageW(cd, WM_SETFONT, font, 1);
            SendMessageW(ci, WM_SETFONT, font, 1);
            fit_combo(ci, ir.left, ir.top, ir.right - ir.left, INTERVALS.len() as i32);
            rebuild_default_combo(a);
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut cr);
            paint(app(), hdc, cr.right, cr.bottom);
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let a = app();
            let hdc = wp as HDC;
            SetBkColor(hdc, rgb(255, 255, 255));
            SetTextColor(hdc, rgb(44, 60, 92));
            a.brushes.card as isize
        }
        WM_MOUSEMOVE => {
            let (x, y) = (mouse_x(lp), mouse_y(lp));
            let a = app();
            let d = a.dlg.as_mut().unwrap();
            let h = hover_at(x, y, d);
            if d.hover != h {
                d.hover = h;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = (mouse_x(lp), mouse_y(lp));
            let act = {
                let a = app();
                hit_action(x, y, a.dlg.as_ref().unwrap())
            };
            match act {
                Act::None => {}
                Act::Save => close(true),
                Act::Cancel => close(false),
                Act::Toggle(i) => toggle_item(i),
                Act::All => set_all(true),
                Act::OnlyDefault => set_all(false),
                Act::Autostart => {
                    let a = app();
                    let d = a.dlg.as_mut().unwrap();
                    d.autostart = !d.autostart;
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                Act::Rotate => {
                    let a = app();
                    let d = a.dlg.as_mut().unwrap();
                    d.rotate = !d.rotate;
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                Act::Mode(m) => {
                    let a = app();
                    let d = a.dlg.as_mut().unwrap();
                    d.mode = m;
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
            0
        }
        WM_CLOSE => {
            close(false);
            0
        }
        WM_DESTROY => 0,
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
