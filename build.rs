// 构建期立绘预处理：webp -> 抠白底 -> 预乘 BGRA -> zlib 压缩 -> 内嵌资源
// 这样主程序运行时不需要任何图像解码库，只依赖 Windows 自带的 GDI。
use image::{imageops::FilterType, RgbaImage};
use std::{env, fs, path::PathBuf};

// 分发包不必追求极限体积，立绘按较高分辨率、完整 8bit 颜色内嵌，观感更细腻
const TARGET_H: u32 = 420;

fn is_white(px: &[u8], i: usize) -> bool {
    let o = i * 4;
    let r = px[o] as i32;
    let g = px[o + 1] as i32;
    let b = px[o + 2] as i32;
    let mn = r.min(g).min(b);
    let mx = r.max(g).max(b);
    mn >= 243 && mx - mn <= 10
}

/// 从四边泛洪，只清除与画面外相连的近白背景；人物内部白色衣物不会被误删。
fn cut_white_background(px: &mut [u8], w: usize, h: usize) {
    let n = w * h;
    let mut bg = vec![false; n];
    let mut stack: Vec<usize> = Vec::with_capacity(n / 4);
    for x in 0..w {
        stack.push(x);
        stack.push((h - 1) * w + x);
    }
    for y in 0..h {
        stack.push(y * w);
        stack.push(y * w + w - 1);
    }
    while let Some(i) = stack.pop() {
        if bg[i] || !is_white(px, i) {
            continue;
        }
        bg[i] = true;
        let x = i % w;
        let y = i / w;
        if x > 0 {
            stack.push(i - 1);
        }
        if x + 1 < w {
            stack.push(i + 1);
        }
        if y > 0 {
            stack.push(i - w);
        }
        if y + 1 < h {
            stack.push(i + w);
        }
    }
    // 背景像素与人物交界处保留一点过渡，避免锯齿边
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if !bg[i] {
                continue;
            }
            let mut edge = false;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                        if !bg[ny as usize * w + nx as usize] {
                            edge = true;
                        }
                    }
                }
            }
            px[i * 4 + 3] = if edge { 90 } else { 0 };
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=characters");
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dir = manifest.join("characters");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("找不到 characters 目录: {e}"))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .map(|x| x.eq_ignore_ascii_case("webp"))
                .unwrap_or(false)
        })
        .collect();
    files.sort();
    // 内嵌顺序无关紧要：运行时 load_characters() 会按音序重排

    let mut blob: Vec<u8> = Vec::new();
    blob.extend_from_slice(b"AICH1");
    blob.extend_from_slice(&(files.len() as u32).to_le_bytes());

    for path in &files {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let img = image::open(path)
            .unwrap_or_else(|e| panic!("无法解码 {}: {e}", path.display()))
            .to_rgba8();
        let (w, h) = img.dimensions();
        let nh = TARGET_H;
        let nw = ((w as f64 * nh as f64 / h as f64).round() as u32).max(1);
        let resized: RgbaImage = image::imageops::resize(&img, nw, nh, FilterType::Lanczos3);
        let mut px = resized.into_raw();
        cut_white_background(&mut px, nw as usize, nh as usize);

        // RGBA -> 预乘 alpha 的 BGRA（GDI AlphaBlend 要求）。保留完整色深，避免渐变色带。
        let mut bgra = vec![0u8; px.len()];
        for (src, dst) in px.chunks_exact(4).zip(bgra.chunks_exact_mut(4)) {
            let (r, g, b, a) = (
                src[0] as u32,
                src[1] as u32,
                src[2] as u32,
                src[3] as u32,
            );
            dst[0] = (b * a / 255) as u8;
            dst[1] = (g * a / 255) as u8;
            dst[2] = (r * a / 255) as u8;
            dst[3] = a as u8;
        }
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(&bgra, 10);
        let nb = name.as_bytes();
        blob.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        blob.extend_from_slice(nb);
        blob.extend_from_slice(&(nw).to_le_bytes());
        blob.extend_from_slice(&(nh).to_le_bytes());
        blob.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        blob.extend_from_slice(&packed);
    }

    fs::write(out_dir.join("characters.bin"), &blob).unwrap();
    println!(
        "cargo:warning=内嵌立绘 {} 张，压缩后 {} KB",
        files.len(),
        blob.len() / 1024
    );
}
