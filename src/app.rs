use crate::image::{Character, GdiImage};
use crate::reminders::{Store, TYPE_LABELS};
use crate::settings::{Dialog, Settings};
use crate::util::{now, rgb, seed_rng, wide};
use std::collections::VecDeque;
use windows_sys::Win32::Foundation::{HWND, HINSTANCE};
use windows_sys::Win32::Graphics::Gdi::{CreateFontW, CreateSolidBrush, HBRUSH, HBITMAP, HFONT};
use windows_sys::Win32::UI::WindowsAndMessaging::{HICON, WM_APP};

pub const WM_TRAY: u32 = WM_APP + 1;
pub const WM_SHOW_APP: u32 = WM_APP + 2;
pub const ID_SHOW: u32 = 1001;
pub const ID_QUICK: u32 = 1002;
pub const ID_PAUSE: u32 = 1003;
pub const ID_EXIT: u32 = 1004;
pub const ID_SETTINGS: u32 = 1005;
pub const ID_ABOUT: u32 = 1006;
pub const TIMER_MAIN: usize = 1;
pub const TIMER_FADE: usize = 2;

pub const ID_COMBO_TYPE: i32 = 201;
pub const ID_EDIT_TIME: i32 = 202;
pub const ID_EDIT_TEXT: i32 = 203;
pub const ID_COMBO_CHAR: i32 = 204;

pub fn make_font(size: i32, bold: bool) -> HFONT {
    let face = wide("Microsoft YaHei UI");
    unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            if bold { 700 } else { 400 },
            0,
            0,
            0,
            1,  // DEFAULT_CHARSET
            0,
            0,
            5, // CLEARTYPE_QUALITY，小字号更清晰
            0,
            face.as_ptr(),
        )
    }
}

pub struct Fonts {
    pub title: HFONT,
    pub h2: HFONT,
    pub body: HFONT,
    pub small: HFONT,
    pub btn: HFONT,
}

pub struct Brushes {
    pub card: HBRUSH,
    pub card_sel: HBRUSH,
    pub accent: HBRUSH,
    pub accent_hover: HBRUSH,
    pub line: HBRUSH,
    pub soft: HBRUSH,
    pub magenta: HBRUSH,
    pub orange: HBRUSH,
}

pub struct Controls {
    pub combo_type: HWND,
    pub edit_time: HWND,
    pub edit_text: HWND,
    pub combo_char: HWND,
}

/// 主窗口静态背景缓存（渐变 + 柔光底板 + 立绘），避免每秒时钟重绘时重复绘制。
pub struct BgCache {
    pub bmp: HBITMAP,
    pub w: i32,
    pub h: i32,
    pub char_index: usize,
}

pub struct App {
    pub hinst: HINSTANCE,
    pub hwnd: HWND,
    pub popup: HWND,
    pub fonts: Fonts,
    pub brushes: Brushes,
    pub bg_cache: Option<BgCache>,
    pub ctl: Controls,
    /// 组合框项的宽字符串必须长期存活，避免控件持有悬垂指针
    pub type_labels: Vec<Vec<u16>>,
    /// 每位立绘一份，构建后永不释放
    pub all_labels: Vec<Vec<u16>>,
    pub ready: bool,
    pub chars: Vec<Character>,
    /// 下拉菜单里显示的 chars 索引，按音序
    pub visible: Vec<usize>,
    pub char_index: usize,
    pub img: Option<GdiImage>,
    pub settings: Settings,
    pub dlg: Option<Dialog>,
    /// 关于窗口状态
    pub about_hwnd: HWND,
    pub about_parent: HWND,
    pub about_hover: bool,
    /// 关于窗口里的 GitHub 链接是否处于悬停状态
    pub about_link_hover: bool,
    pub last_rotate: i64,
    pub rng: u64,
    pub icon: HICON,
    pub tray_added: bool,
    pub store: Store,
    pub selected: Option<usize>,
    pub scroll: usize,
    pub hover: i32,
    pub mode: usize,
    pub status: String,
    pub paused: bool,
    pub queue: VecDeque<String>,
    pub popup_text: String,
    pub popup_alpha: u8,
    pub popup_open: bool,
    pub popup_hover: i32,
}

impl App {
    pub fn new(hinst: HINSTANCE, chars: Vec<Character>, icon: HICON) -> Self {
        let fonts = Fonts {
            // 主标题保持不变；其余正文字号整体放大一档
            title: make_font(22, true),
            h2: make_font(18, true),
            body: make_font(17, false),
            small: make_font(15, false),
            btn: make_font(16, true),
        };
        let brushes = Brushes {
            card: unsafe { CreateSolidBrush(rgb(255, 255, 255)) },
            card_sel: unsafe { CreateSolidBrush(rgb(232, 240, 255)) },
            accent: unsafe { CreateSolidBrush(rgb(79, 124, 247)) },
            accent_hover: unsafe { CreateSolidBrush(rgb(96, 140, 255)) },
            line: unsafe { CreateSolidBrush(rgb(222, 230, 244)) },
            soft: unsafe { CreateSolidBrush(rgb(244, 247, 254)) },
            magenta: unsafe { CreateSolidBrush(rgb(255, 0, 255)) },
            orange: unsafe { CreateSolidBrush(rgb(247, 158, 79)) },
        };
        let settings = Settings::load(&chars);
        let default_idx = settings.default_idx.min(chars.len().saturating_sub(1));
        let img = chars.get(default_idx).and_then(GdiImage::new);
        let type_labels: Vec<Vec<u16>> = TYPE_LABELS.iter().map(|s| wide(s)).collect();
        let all_labels: Vec<Vec<u16>> = chars.iter().map(|c| wide(&c.display)).collect();
        let mut a = Self {
            hinst,
            hwnd: std::ptr::null_mut(),
            popup: std::ptr::null_mut(),
            fonts,
            brushes,
            bg_cache: None,
            ctl: Controls {
                combo_type: std::ptr::null_mut(),
                edit_time: std::ptr::null_mut(),
                edit_text: std::ptr::null_mut(),
                combo_char: std::ptr::null_mut(),
            },
            type_labels,
            all_labels,
            ready: false,
            chars,
            visible: Vec::new(),
            char_index: default_idx,
            img,
            icon,
            tray_added: false,
            store: Store::load(),
            selected: None,
            scroll: 0,
            hover: -1,
            mode: 0,
            status: "提示：关闭窗口只会最小化到任务栏，右键托盘图标可退出".to_string(),
            paused: settings.paused,
            queue: VecDeque::new(),
            popup_text: String::new(),
            popup_alpha: 0,
            popup_open: false,
            popup_hover: -1,
            settings,
            dlg: None,
            about_hwnd: std::ptr::null_mut(),
            about_parent: std::ptr::null_mut(),
            about_hover: false,
            about_link_hover: false,
            last_rotate: now(),
            rng: seed_rng(),
        };
        a.rebuild_visible();
        a
    }

    pub fn set_character(&mut self, idx: usize) {
        if idx < self.chars.len() {
            self.img = GdiImage::new(&self.chars[idx]);
            self.char_index = idx;
        }
    }

    /// 依据设置重算下拉菜单里要显示的立绘（chars 已按音序排好）。
    pub fn rebuild_visible(&mut self) {
        if self.chars.is_empty() {
            self.visible.clear();
            return;
        }
        let mut v: Vec<usize> = (0..self.chars.len())
            .filter(|&i| self.settings.enabled.get(i).copied().unwrap_or(true))
            .collect();
        if v.is_empty() {
            let d = self.settings.default_idx.min(self.chars.len().saturating_sub(1));
            v.push(d);
            if d < self.settings.enabled.len() {
                self.settings.enabled[d] = true;
            }
        }
        self.visible = v;
    }

    pub fn visible_pos(&self, char_idx: usize) -> usize {
        self.visible.iter().position(|&x| x == char_idx).unwrap_or(0)
    }
}

static mut APP: *mut App = std::ptr::null_mut();

pub fn init_app(a: App) {
    unsafe { APP = Box::into_raw(Box::new(a)) }
}

#[allow(clippy::mut_from_ref)]
pub fn app() -> &'static mut App {
    unsafe { &mut *APP }
}
