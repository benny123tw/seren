use crate::{Error, Result, decode, display::Rect, error::At, store::write};
use image::{DynamicImage, RgbImage, codecs::jpeg::JpegEncoder, imageops};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// The system caches wallpapers; new content under the same name won't show.
pub fn pieces(src: &Path, hash: &str, pieces: &[(Rect, (u32, u32))], dir: &Path) -> Result<Vec<PathBuf>> {
    let names: Vec<PathBuf> = pieces
        .iter()
        .map(|(r, px)| {
            let key = format!("{hash} {:.2} {:.2} {:.2} {:.2} {}x{}", r.x, r.y, r.w, r.h, px.0, px.1);
            dir.join(format!("{}.jpg", &blake3::hash(key.as_bytes()).to_hex()[..24]))
        })
        .collect();
    if names.iter().all(|n| n.exists()) {
        return Ok(names);
    }
    if !src.exists() {
        return Err(Error::Missing(src.into()));
    }
    let full = decode::decode(&fs::read(src).at(src)?, None)?.rgb;
    for ((r, px), name) in pieces.iter().zip(&names) {
        if !name.exists() {
            let mut out = vec![];
            JpegEncoder::new_with_quality(&mut out, 95).encode_image(&crop(&full, r, *px)).map_err(|_| Error::Broken)?;
            write(name, &out)?;
        }
    }
    Ok(names)
}

/// Width, height, and every pixel as red, green, blue and alpha.
pub fn pixels(src: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let img = DynamicImage::from(decode::decode(&fs::read(src).at(src)?, None)?.rgb).into_rgba8();
    Ok((img.width(), img.height(), img.into_raw()))
}

pub fn large(src: &Path, height: u32) -> Result<Vec<u8>> {
    let img = decode::decode(&fs::read(src).at(src)?, Some(height))?.rgb;
    let mut out = vec![];
    JpegEncoder::new_with_quality(&mut out, 90).encode_image(&img).map_err(|_| Error::Broken)?;
    Ok(out)
}

fn crop(img: &RgbImage, r: &Rect, (w, h): (u32, u32)) -> RgbImage {
    let x0 = (r.x.round().max(0.0) as u32).min(img.width() - 1);
    let y0 = (r.y.round().max(0.0) as u32).min(img.height() - 1);
    let cw = (r.w.round().max(1.0) as u32).min(img.width() - x0);
    let ch = (r.h.round().max(1.0) as u32).min(img.height() - y0);
    imageops::resize(&*imageops::crop_imm(img, x0, y0, cw, ch), w, h, imageops::FilterType::CatmullRom)
}
