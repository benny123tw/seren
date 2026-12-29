//! 一張圖要算的全部東西：三種縮圖、平均色、主色、比對用的指紋。只解碼一次。
use crate::{
    Result,
    color::{self, Lab, Swatch},
    decode::{Picture, decode},
};
use image::{RgbImage, codecs::jpeg::JpegEncoder, imageops};

/// 縮圖高度。圖牆的五段大小和 2 倍螢幕都從這三種裡挑。
pub const TIERS: [u32; 3] = [128, 320, 640];

pub struct Analysis {
    pub size: (u32, u32),
    pub average: Lab,
    pub palette: Vec<Swatch>,
    pub print: Print,
    /// 和 `TIERS` 同順序的 JPEG。
    pub thumbs: [Vec<u8>; 3],
}

pub fn analyze(bytes: &[u8]) -> Result<Analysis> {
    let Picture { size, rgb } = decode(bytes, Some(TIERS[2]))?;
    let shrink = |img: &RgbImage, t: u32| -> RgbImage {
        if img.height() <= t {
            return img.clone();
        }
        let w = (img.width() as f64 * t as f64 / img.height() as f64).round().max(1.0) as u32;
        imageops::resize(img, w, t, imageops::FilterType::Triangle)
    };
    let big = shrink(&rgb, TIERS[2]);
    let mid = shrink(&big, TIERS[1]);
    let small = shrink(&mid, TIERS[0]);
    let px = color::pixels(&small);
    Ok(Analysis {
        size,
        average: color::average(&px),
        palette: color::palette(&px),
        print: Print::of(&small),
        thumbs: [jpeg(&small), jpeg(&mid), jpeg(&big)],
    })
}

fn jpeg(img: &RgbImage) -> Vec<u8> {
    let mut out = vec![];
    JpegEncoder::new_with_quality(&mut out, 84).encode_image(img).expect("寫進記憶體不會失敗");
    out
}

const SIDE: usize = 16;

/// 把圖縮成 16×16 格的顏色，用來找「同一張圖的不同版本」。
/// 比常見的雜湊大，但漸層和純色桌布不會被誤認成同一張。
#[derive(Clone, Debug, PartialEq)]
pub struct Print(Vec<Lab>);

impl Print {
    pub fn of(img: &RgbImage) -> Self {
        let n = SIDE as u32;
        Print(color::pixels(&imageops::resize(img, n, n, imageops::FilterType::Triangle)))
    }

    /// (平均差, 最不像那一格的差)。後者用來抓局部改過的圖。
    pub fn compare(&self, o: &Print) -> (f32, f32) {
        let d = self.0.iter().zip(&o.0).map(|(a, b)| a.distance(*b));
        let (sum, max) = d.fold((0.0, 0f32), |(s, m), d| (s + d, m.max(d)));
        (sum / self.0.len().max(1) as f32, max)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.0.iter().flat_map(|c| [c.l * 255.0, (c.a + 0.5) * 255.0, (c.b + 0.5) * 255.0].map(|v| v.round().clamp(0.0, 255.0) as u8)).collect()
    }

    pub fn from_bytes(b: &[u8]) -> Self {
        Print(b.chunks_exact(3).map(|c| Lab { l: c[0] as f32 / 255.0, a: c[1] as f32 / 255.0 - 0.5, b: c[2] as f32 / 255.0 - 0.5 }).collect())
    }
}
