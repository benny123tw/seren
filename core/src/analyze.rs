use crate::{
    Error, Result,
    color::{self, Lab, Swatch},
    decode::{Picture, decode},
};
use image::{RgbImage, codecs::jpeg::JpegEncoder, imageops};

pub const TIERS: [u32; 3] = [128, 320, 640];

pub struct Analysis {
    pub size: (u32, u32),
    /// How long a video runs.
    pub seconds: Option<f64>,
    pub average: Lab,
    pub palette: Vec<Swatch>,
    pub print: Print,
    pub thumbs: [Vec<u8>; 3],
}

pub fn analyze(bytes: &[u8]) -> Result<Analysis> {
    of(&decode(bytes, Some(TIERS[2]))?, None)
}

pub(crate) fn of(Picture { size, rgb }: &Picture, seconds: Option<f64>) -> Result<Analysis> {
    let shrink = |img: &RgbImage, t: u32| -> RgbImage {
        if img.height() <= t {
            return img.clone();
        }
        let w = (img.width() as f64 * t as f64 / img.height() as f64).round().max(1.0) as u32;
        imageops::resize(img, w, t, imageops::FilterType::Triangle)
    };
    let big = shrink(rgb, TIERS[2]);
    let mid = shrink(&big, TIERS[1]);
    let small = shrink(&mid, TIERS[0]);
    let px = color::pixels(&small);
    Ok(Analysis {
        size: *size,
        seconds,
        average: color::average(&px),
        palette: color::palette(&px),
        print: Print::of(&small),
        thumbs: [jpeg(&small)?, jpeg(&mid)?, jpeg(&big)?],
    })
}

/// JPEG can be at most 65,535 pixels wide.
fn jpeg(img: &RgbImage) -> Result<Vec<u8>> {
    let mut out = vec![];
    JpegEncoder::new_with_quality(&mut out, 84).encode_image(img).map_err(|_| Error::TooBig)?;
    Ok(out)
}

const SIDE: usize = 16;

#[derive(Clone, Debug, PartialEq)]
pub struct Print(Vec<Lab>);

impl Print {
    pub fn of(img: &RgbImage) -> Self {
        let n = SIDE as u32;
        Print(color::pixels(&imageops::resize(img, n, n, imageops::FilterType::Triangle)))
    }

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
