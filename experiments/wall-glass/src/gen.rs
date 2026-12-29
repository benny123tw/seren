//! 產生像照片一樣有細節的假縮圖（固定種子，每台機器都一樣），三種高度各一份。
use image::{codecs::jpeg::JpegEncoder, imageops, Rgb, RgbImage};
use std::{fs, path::Path, sync::atomic::{AtomicUsize, Ordering}};

pub const TIERS: [u32; 3] = [128, 320, 640];
const RATIOS: [f32; 10] = [1.778, 1.778, 1.6, 1.6, 1.5, 1.5, 2.389, 1.333, 0.5625, 1.0];

fn hash(x: i32, y: i32, s: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E3779B1) ^ (y as u32).wrapping_mul(0x85EBCA77) ^ s.wrapping_mul(0xC2B2AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A2D39);
    ((h ^ (h >> 15)) & 0xFFFFFF) as f32 / 16777215.0
}

fn noise(x: f32, y: f32, s: u32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (u, v) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (i, j) = (xi as i32, yi as i32);
    let a = hash(i, j, s) + (hash(i + 1, j, s) - hash(i, j, s)) * u;
    let b = hash(i, j + 1, s) + (hash(i + 1, j + 1, s) - hash(i, j + 1, s)) * u;
    a + (b - a) * v
}

fn fbm(x: f32, y: f32, s: u32) -> f32 {
    let (mut f, mut amp, mut t) = (1.0, 0.5, 0.0);
    for o in 0..7 {
        t += amp * noise(x * f, y * f, s + o);
        f *= 2.03;
        amp *= 0.56;
    }
    t / 1.12
}

fn one(i: u32) -> (RgbImage, [u8; 3]) {
    let r = |k: u32| hash(i as i32, k as i32, 7);
    let ar = RATIOS[(r(0) * 9.99) as usize];
    let (h, w) = (640u32, (640.0 * ar) as u32);
    let hue = |t: f32, p: f32| 0.5 + 0.5 * (std::f32::consts::TAU * (t + p)).cos();
    let (base, spread, bright) = (r(1), 0.1 + r(2) * 0.35, 0.35 + r(3) * 0.75);
    let scale = 2.0 + r(4) * 5.0;
    let mut sum = [0f64; 3];
    let img = RgbImage::from_fn(w, h, |x, y| {
        let (u, v) = (x as f32 / 640.0, y as f32 / 640.0);
        let warp = fbm(u * scale, v * scale, i * 31);
        let n = fbm(u * scale + warp * 2.2, v * scale * 1.4 + warp * 1.3, i * 31 + 9);
        let t = base + spread * n + v * 0.12;
        let l = (bright * (0.35 + 0.95 * n) * (1.15 - 0.45 * v)).clamp(0.0, 1.0);
        let c = [hue(t, 0.0), hue(t, 0.33), hue(t, 0.67)].map(|c| ((0.35 + 0.65 * c) * l * 255.0).min(255.0) as u8);
        for k in 0..3 {
            sum[k] += c[k] as f64;
        }
        Rgb(c)
    });
    let n = (w * h) as f64;
    (img, sum.map(|s| (s / n) as u8))
}

pub fn generate(dir: &Path, count: u32) {
    for t in TIERS {
        fs::create_dir_all(dir.join(t.to_string())).unwrap();
    }
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(2).max(1));
    let mut items: Vec<(u32, serde_json::Value)> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut out = vec![];
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed) as u32;
                        if i >= count {
                            return out;
                        }
                        let (img, c) = one(i);
                        for t in TIERS {
                            let w = (img.width() * t / 640).max(1);
                            let small = if t == 640 { img.clone() } else { imageops::resize(&img, w, t, imageops::FilterType::Triangle) };
                            let mut buf = vec![];
                            JpegEncoder::new_with_quality(&mut buf, 84).encode_image(&small).unwrap();
                            fs::write(dir.join(format!("{t}/{i}.jpg")), buf).unwrap();
                        }
                        let v = serde_json::json!({"ar": img.width() as f32 / 640.0, "c": format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])});
                        out.push((i, v));
                    }
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    items.sort_by_key(|x| x.0);
    let list: Vec<_> = items.into_iter().map(|x| x.1).collect();
    fs::write(dir.join("manifest.json"), serde_json::to_string(&list).unwrap()).unwrap();
}
