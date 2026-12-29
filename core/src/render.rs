//! 裁好要掛的桌布。只有系統自己裁不出來的才走這裡：移過焦點的，和橫跨多個螢幕的。
use crate::{Error, Result, decode, display::Rect, error::At, store::write};
use image::{RgbImage, codecs::jpeg::JpegEncoder, imageops};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// 一張圖裁成好幾塊，只解碼一次。回傳的檔案和 `pieces` 同順序。
///
/// 檔名由內容決定：同一塊不會重做，不同塊一定不同名。系統會快取桌布，同名換內容不會更新。
/// 裁出來的是 sRGB，廣色域的圖會變成一般色域。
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

/// 看大圖用的 JPEG，縮到大約這麼高。原圖比較小就照原尺寸。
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
