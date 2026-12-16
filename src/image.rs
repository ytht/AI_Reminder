// 内嵌立绘资源的解码与 GDI 绘制。运行时只调用系统自带的 GDI，无第三方图像库。
use crate::util::null;
use std::ffi::c_void;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, ICONINFO};

static BLOB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/characters.bin"));

pub struct Character {
    pub display: String,
    pub w: u32,
    pub h: u32,
    data: &'static [u8],
}

fn pretty(raw: &str) -> String {
    let s = match raw {
        "hunyuan" => "混元",
        "deepseek" => "大肥鱼",
        "deepseek-harness" => "大肥鱼 Harness",
        "deepseek-v4flash" => "大肥鱼 V4",
        "qwen" => "千问大小姐",
        "wenxin" => "文心",
        "glm" => "GLM",
        "kimi" => "Kimi",
        "minimax" => "MiniMax",
        "gpt" => "GPT",
        "gpt-astra" => "GPT Astra",
        "gpt-image2" => "GPT Image2",
        "claude" => "Claude",
        "gemini" => "Gemini",
        "grok" => "Grok",
        "llama" => "Llama",
        "mistral" => "Mistral",
        "perplexity" => "Perplexity",
        "rwkv" => "RWKV",
        "seed" => "Seed",
        "jev" => "JEV",
        _ => raw,
    };
    s.to_string()
}

/// 音序排序用的键：中文名转成拼音，英文/数字名统一小写。
/// 这样中英混排也能得到一个稳定的字母序，且不会把"混元"特殊地提到最前。
fn sort_key(name: &str) -> String {
    let pinyin = match name {
        "混元" => "hunyuan",
        "大肥鱼" => "dafeiyu",
        "大肥鱼 Harness" => "dafeiyu harness",
        "大肥鱼 V4" => "dafeiyu v4",
        "千问大小姐" => "qianwendaxiaojie",
        "文心" => "wenxin",
        _ => "",
    };
    if pinyin.is_empty() {
        name.to_lowercase()
    } else {
        pinyin.to_string()
    }
}

pub fn load_characters() -> Vec<Character> {
    let mut out = Vec::new();
    if BLOB.len() < 9 || &BLOB[..5] != b"AICH1" {
        return out;
    }
    let count = u32::from_le_bytes(BLOB[5..9].try_into().unwrap()) as usize;
    let mut p = 9usize;
    for _ in 0..count {
        if p + 14 > BLOB.len() {
            break;
        }
        let nl = u16::from_le_bytes(BLOB[p..p + 2].try_into().unwrap()) as usize;
        p += 2;
        if p + nl + 12 > BLOB.len() {
            break;
        }
        let name = String::from_utf8_lossy(&BLOB[p..p + nl]).into_owned();
        p += nl;
        let w = u32::from_le_bytes(BLOB[p..p + 4].try_into().unwrap());
        p += 4;
        let h = u32::from_le_bytes(BLOB[p..p + 4].try_into().unwrap());
        p += 4;
        let dl = u32::from_le_bytes(BLOB[p..p + 4].try_into().unwrap()) as usize;
        p += 4;
        if p + dl > BLOB.len() {
            break;
        }
        let data = &BLOB[p..p + dl];
        p += dl;
        out.push(Character {
            display: pretty(&name),
            w,
            h,
            data,
        });
    }
    out.sort_by(|a, b| {
        sort_key(&a.display)
            .cmp(&sort_key(&b.display))
            .then_with(|| a.display.cmp(&b.display))
    });
    out
}

unsafe fn create_dib(dc: HDC, w: i32, h: i32) -> (HBITMAP, *mut c_void) {
    let mut bi = BITMAPINFO::default();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h; // top-down
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    let mut bits: *mut c_void = null();
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null(), 0);
    (bmp, bits)
}

pub struct GdiImage {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    pub w: i32,
    pub h: i32,
}

impl GdiImage {
    pub fn new(ch: &Character) -> Option<Self> {
        let pixels = miniz_oxide::inflate::decompress_to_vec_zlib(ch.data).ok()?;
        unsafe {
            let dc = CreateCompatibleDC(null());
            let (bmp, bits) = create_dib(dc, ch.w as i32, ch.h as i32);
            if bmp.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let len = ((ch.w * ch.h * 4) as usize).min(pixels.len());
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, len);
            let old = SelectObject(dc, bmp as HGDIOBJ);
            Some(Self {
                dc,
                bmp,
                old,
                w: ch.w as i32,
                h: ch.h as i32,
            })
        }
    }

    /// 以给定的整体不透明度把立绘混合到目标 DC，可缩放。
    pub fn blend(&self, dst: HDC, x: i32, y: i32, w: i32, h: i32, alpha: u8) {
        if w <= 0 || h <= 0 {
            return;
        }
        let bf = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            AlphaBlend(dst, x, y, w, h, self.dc, 0, 0, self.w, self.h, bf);
        }
    }
}

impl Drop for GdiImage {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp as HGDIOBJ);
            DeleteDC(self.dc);
        }
    }
}

fn in_round(x: i32, y: i32, l: i32, t: i32, r: i32, b: i32, rad: i32) -> bool {
    if x < l || x >= r || y < t || y >= b {
        return false;
    }
    if (x >= l + rad && x < r - rad) || (y >= t + rad && y < b - rad) {
        return true;
    }
    let cx = if x < l + rad { l + rad } else { r - rad - 1 };
    let cy = if y < t + rad { t + rad } else { b - rad - 1 };
    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= rad * rad
}

/// 用纯像素运算画一个 32x32 的时钟图标，避免引入图标资源文件。
pub fn make_tray_icon() -> *mut c_void {
    const S: i32 = 32;
    let mut px = vec![0u8; (S * S * 4) as usize];
    for y in 0..S {
        for x in 0..S {
            if !in_round(x, y, 1, 1, 31, 31, 8) {
                continue;
            }
            let t = (x + y) as f32 / 62.0;
            let mut col = (
                (88.0 + 34.0 * t) as u8,
                (126.0 - 26.0 * t) as u8,
                (246.0 - 14.0 * t) as u8,
            ); // (r,g,b)
            let dx = x - 16;
            let dy = y - 16;
            let d2 = dx * dx + dy * dy;
            if d2 >= 78 && d2 <= 100 {
                col = (255, 255, 255);
            }
            if (dx == 0 && (-7..=0).contains(&dy)) || (dy == 0 && (0..=6).contains(&dx)) {
                col = (255, 255, 255);
            }
            if d2 <= 2 {
                col = (255, 255, 255);
            }
            let o = ((y * S + x) * 4) as usize;
            px[o] = col.2;
            px[o + 1] = col.1;
            px[o + 2] = col.0;
            px[o + 3] = 255;
        }
    }
    unsafe {
        let dc = CreateCompatibleDC(null());
        let (bmp, bits) = create_dib(dc, S, S);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(dc);
            return null();
        }
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u8, px.len());
        let mask_bits = [0u8; 4 * 32];
        let mask = CreateBitmap(S, S, 1, 1, mask_bits.as_ptr() as *const c_void);
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: bmp,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(mask as HGDIOBJ);
        DeleteObject(bmp as HGDIOBJ);
        DeleteDC(dc);
        icon as *mut c_void
    }
}
