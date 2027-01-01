use crate::{Error, Result};
use image::RgbImage;
use std::path::Path;

const PICTURES: &[&str] = &["jpg", "jpeg", "png", "webp", "heic", "heif", "avif", "tif", "tiff", "bmp"];
/// What macOS can play. On Windows videos are not taken in yet.
const FILMS: &[&str] = if cfg!(target_os = "macos") { &["mp4", "mov", "m4v"] } else { &[] };
const MAX_PIXELS: u64 = 500_000_000;

fn ends(p: &Path, with: &[&str]) -> bool {
    p.extension().is_some_and(|e| with.contains(&e.to_string_lossy().to_lowercase().as_str()))
}
pub fn is_image(p: &Path) -> bool {
    ends(p, PICTURES)
}
pub fn is_film(p: &Path) -> bool {
    ends(p, FILMS)
}

pub struct Picture {
    pub size: (u32, u32),
    pub rgb: RgbImage,
}

pub fn decode(bytes: &[u8], min_height: Option<u32>) -> Result<Picture> {
    if !complete(bytes) {
        return Err(Error::Broken);
    }
    #[cfg(target_os = "macos")]
    return system::decode(bytes, min_height);
    #[cfg(windows)]
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return wic::decode(bytes, min_height);
    }
    #[cfg(not(target_os = "macos"))]
    return portable::decode(bytes, min_height);
}

/// Whether the file has an ending. Decoders mostly accept a half-downloaded picture and leave the bottom gray, so check it ourselves.
fn complete(b: &[u8]) -> bool {
    if b.starts_with(&[0xFF, 0xD8]) {
        // Skip the leading segments (they may hide a small thumbnail with its own ending) and look for the end from the real image data
        let mut i = 2;
        while i + 4 <= b.len() && b[i] == 0xFF {
            match b[i + 1] {
                0xFF => i += 1,
                0xDA => return b[i + 2..].windows(2).any(|w| w == [0xFF, 0xD9]),
                _ => i += 2 + u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize,
            }
        }
        return false;
    }
    if b.starts_with(b"\x89PNG") {
        let mut i = 8;
        while i + 12 <= b.len() {
            if &b[i + 4..i + 8] == b"IEND" {
                return true;
            }
            i += 12 + u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        }
        return false;
    }
    if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        return u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize + 8 <= b.len();
    }
    if b.len() >= 12 && &b[4..8] == b"ftyp" {
        let mut i = 0;
        while i + 8 <= b.len() {
            let n = match u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) {
                0 => return true, // 0 means it runs to the end of the file, so there is no way to tell
                1 if i + 16 <= b.len() => u64::from_be_bytes(b[i + 8..i + 16].try_into().unwrap()) as usize,
                1 => return false,
                n => n as usize,
            };
            // A name that doesn't look like a box is extra data a phone tacked on; everything before it is complete
            if n < 8 || !b[i + 4..i + 8].iter().all(|c| c.is_ascii_graphic() || *c == b' ') {
                return i > 0;
            }
            if n > b.len() - i {
                return false;
            }
            i += n;
        }
    }
    true
}

pub(crate) fn check(w: u32, h: u32) -> Result<()> {
    match w as u64 * h as u64 {
        0 => Err(Error::Broken),
        n if n > MAX_PIXELS => Err(Error::TooBig),
        _ => Ok(()),
    }
}

pub mod portable {
    use super::*;
    use image::{DynamicImage, ImageDecoder, ImageError, ImageReader};
    use std::io::Cursor;

    pub fn decode(bytes: &[u8], min_height: Option<u32>) -> Result<Picture> {
        let bad = |e: ImageError| match e {
            ImageError::Unsupported(_) => Error::Unsupported,
            ImageError::Limits(_) => Error::TooBig,
            _ => Error::Broken,
        };
        let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| Error::Broken)?;
        let mut dec = reader.into_decoder().map_err(bad)?;
        let (w, h) = dec.dimensions();
        check(w, h)?;
        let turn = dec.orientation().map_err(bad)?;
        // A broken file can make the decoder panic, which must not take down the whole import
        let mut img = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| DynamicImage::from_decoder(dec)))
            .map_err(|_| Error::Broken)?
            .map_err(bad)?;
        img.apply_orientation(turn);
        Ok(shrink(flatten(img), min_height))
    }

    pub(super) fn shrink(rgb: RgbImage, min_height: Option<u32>) -> Picture {
        let size = rgb.dimensions();
        let rgb = match min_height {
            Some(m) if m < size.1 => {
                let w = (size.0 as f64 * m as f64 / size.1 as f64).round().max(1.0) as u32;
                image::imageops::thumbnail(&rgb, w, m)
            }
            _ => rgb,
        };
        Picture { size, rgb }
    }

    fn flatten(img: DynamicImage) -> RgbImage {
        if !img.color().has_alpha() {
            return img.into_rgb8();
        }
        let img = img.into_rgba8();
        RgbImage::from_fn(img.width(), img.height(), |x, y| {
            let [r, g, b, a] = img.get_pixel(x, y).0;
            image::Rgb([r, g, b].map(|c| (c as u16 * a as u16 / 255) as u8))
        })
    }
}

#[cfg(target_os = "macos")]
pub(crate) mod system {
    use super::*;
    use objc2_core_foundation::{CFBoolean, CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, kCGColorSpaceSRGB};
    use objc2_image_io::*;
    use std::{ffi::c_void, ptr::NonNull};

    unsafe extern "C-unwind" {
        fn CGBitmapContextCreate(
            data: *mut c_void,
            width: usize,
            height: usize,
            bits: usize,
            stride: usize,
            space: Option<&CGColorSpace>,
            info: u32,
        ) -> Option<NonNull<CGContext>>;
    }

    pub fn decode(bytes: &[u8], min_height: Option<u32>) -> Result<Picture> {
        objc2::rc::autoreleasepool(|_| unsafe {
            let src = CGImageSource::with_data(&CFData::from_bytes(bytes), None).ok_or(Error::Unsupported)?;
            if src.count() == 0 {
                return Err(match src.status() {
                    CGImageSourceStatus::StatusUnknownType | CGImageSourceStatus::StatusInvalidData => Error::Unsupported,
                    _ => Error::Broken,
                });
            }
            let i = src.primary_image_index();
            if src.status_at_index(i) != CGImageSourceStatus::StatusComplete {
                return Err(Error::Broken);
            }
            let props = src.properties_at_index(i, None).ok_or(Error::Broken)?;
            let props: CFRetained<CFDictionary<CFString, CFType>> = CFRetained::cast_unchecked(props);
            let num = |k: &CFString| props.get(k).and_then(|v| v.downcast::<CFNumber>().ok()).and_then(|n| n.as_i64());
            let (w, h) = (num(kCGImagePropertyPixelWidth).unwrap_or(0) as u32, num(kCGImagePropertyPixelHeight).unwrap_or(0) as u32);
            check(w, h)?;
            let size = if num(kCGImagePropertyOrientation).unwrap_or(1) >= 5 { (h, w) } else { (w, h) };
            let long = size.0.max(size.1);
            let max = match min_height {
                Some(m) if m < size.1 => (m as f64 * long as f64 / size.1 as f64).ceil() as i64,
                _ => long as i64,
            };
            let (yes, max) = (CFBoolean::new(true), CFNumber::new_i64(max));
            let opts = CFDictionary::<CFString, CFType>::from_slices(
                &[kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceThumbnailMaxPixelSize],
                &[yes, yes, &max],
            );
            let img = src.thumbnail_at_index(i, Some(opts.as_opaque())).ok_or(Error::Broken)?;
            Ok(Picture { size, rgb: pixels(&img)? })
        })
    }

    pub(crate) unsafe fn pixels(img: &CGImage) -> Result<RgbImage> {
        let (w, h) = (CGImage::width(Some(img)), CGImage::height(Some(img)));
        let mut buf = vec![0u8; w * h * 4];
        unsafe {
            let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB));
            let ctx = CGBitmapContextCreate(buf.as_mut_ptr().cast(), w, h, 8, w * 4, space.as_deref(), CGImageAlphaInfo::NoneSkipLast.0)
                .ok_or(Error::Broken)?;
            let ctx = CFRetained::from_raw(ctx);
            CGContext::draw_image(Some(&ctx), CGRect::new(CGPoint::ZERO, CGSize::new(w as f64, h as f64)), Some(img));
        }
        let rgb = buf.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        RgbImage::from_raw(w as u32, h as u32, rgb).ok_or(Error::Broken)
    }
}

#[cfg(windows)]
mod wic {
    use super::*;
    use image::{DynamicImage, metadata::Orientation};
    use windows::{
        Win32::{
            Graphics::Imaging::*,
            System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            UI::Shell::SHCreateMemStream,
        },
        core::{Interface, Result as Win, w},
    };

    pub fn decode(bytes: &[u8], min_height: Option<u32>) -> Result<Picture> {
        crate::win::com();
        let (rgb, turn) = unsafe { read(bytes) }.map_err(|_| Error::Codec)?;
        let mut img = DynamicImage::ImageRgb8(rgb.ok_or(Error::TooBig)?);
        img.apply_orientation(turn);
        Ok(portable::shrink(img.into_rgb8(), min_height))
    }

    unsafe fn read(bytes: &[u8]) -> Win<(Option<RgbImage>, Orientation)> {
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let stream = SHCreateMemStream(Some(bytes));
            let frame = wic.CreateDecoderFromStream(stream.as_ref(), std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            let turn = turn(&frame).and_then(Orientation::from_exif).unwrap_or(Orientation::NoTransforms);
            if check(w, h).is_err() {
                return Ok((None, turn));
            }
            let bgr = &GUID_WICPixelFormat24bppBGR;
            let src = match srgb(&wic, &frame, bgr) {
                Ok(s) => s,
                Err(_) => WICConvertBitmapSource(bgr, &frame)?,
            };
            let row = w as usize * 3;
            let stride = row.next_multiple_of(4);
            let mut buf = vec![0u8; stride * h as usize];
            src.CopyPixels(std::ptr::null(), stride as u32, &mut buf)?;
            let rgb = buf.chunks_exact(stride).flat_map(|l| l[..row].chunks_exact(3)).flat_map(|p| [p[2], p[1], p[0]]).collect();
            Ok((RgbImage::from_raw(w, h, rgb), turn))
        }
    }

    unsafe fn srgb(wic: &IWICImagingFactory, frame: &IWICBitmapFrameDecode, to: &windows::core::GUID) -> Win<IWICBitmapSource> {
        unsafe {
            let (from, ours) = (wic.CreateColorContext()?, wic.CreateColorContext()?);
            ours.InitializeFromExifColorSpace(1)?;
            let mut n = 0;
            frame.GetColorContexts(&mut [Some(from.clone())], &mut n)?;
            if n == 0 {
                return Err(windows::Win32::Foundation::E_FAIL.into());
            }
            let t = wic.CreateColorTransformer()?;
            t.Initialize(frame, &from, &ours, to)?;
            t.cast()
        }
    }

    unsafe fn turn(frame: &IWICBitmapFrameDecode) -> Option<u8> {
        unsafe {
            let mut v = Default::default();
            frame.GetMetadataQueryReader().ok()?.GetMetadataByName(w!("System.Photo.Orientation"), &mut v).ok()?;
            u16::try_from(&v).ok().map(|n| n as u8)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ExtendedColorType, ImageEncoder, codecs::jpeg::JpegEncoder};

    fn jpeg(turn: Option<u8>) -> Vec<u8> {
        let img = RgbImage::from_fn(200, 100, |x, _| image::Rgb(if x < 100 { [250, 10, 10] } else { [10, 10, 250] }));
        let mut out = vec![];
        let mut enc = JpegEncoder::new_with_quality(&mut out, 95);
        if let Some(t) = turn {
            let mut exif = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
            exif.extend([t, 0, 0, 0, 0, 0, 0]);
            enc.set_exif_metadata(exif).unwrap();
        }
        enc.write_image(&img, 200, 100, ExtendedColorType::Rgb8).unwrap();
        out
    }
    fn red(p: [u8; 3]) -> bool {
        p[0] > 200 && p[2] < 60
    }

    fn check_all(decode: fn(&[u8], Option<u32>) -> Result<Picture>) {
        let p = decode(&jpeg(None), None).unwrap();
        assert_eq!((p.size, p.rgb.dimensions()), ((200, 100), (200, 100)));
        assert!(red(p.rgb.get_pixel(20, 50).0) && !red(p.rgb.get_pixel(180, 50).0));

        let p = decode(&jpeg(Some(6)), None).unwrap();
        assert_eq!((p.size, p.rgb.dimensions()), ((100, 200), (100, 200)));
        assert!(red(p.rgb.get_pixel(50, 20).0) && !red(p.rgb.get_pixel(50, 180).0));

        let p = decode(&jpeg(Some(6)), Some(50)).unwrap();
        assert_eq!((p.size, p.rgb.dimensions()), ((100, 200), (25, 50)));
        assert_eq!(decode(&jpeg(None), Some(640)).unwrap().rgb.dimensions(), (200, 100));

        assert!(matches!(decode(b"not an image at all, just text", None), Err(Error::Unsupported | Error::Broken)));
        assert!(decode(&[], None).is_err());
    }

    #[test]
    fn half_downloaded_files_are_refused() {
        let img = RgbImage::from_fn(300, 200, |x, y| image::Rgb([(x * 7 % 256) as u8, (y * 5 % 256) as u8, ((x ^ y) % 256) as u8]));
        for f in [image::ImageFormat::Jpeg, image::ImageFormat::Png, image::ImageFormat::WebP] {
            let mut b = std::io::Cursor::new(vec![]);
            img.write_to(&mut b, f).unwrap();
            let b = b.into_inner();
            assert_eq!(decode(&b, None).unwrap().size, (300, 200), "{f:?}");
            for part in [10, 50, 90, 99] {
                assert!(matches!(decode(&b[..b.len() * part / 100], None), Err(Error::Broken)), "{f:?} with only {part}%");
            }
            assert!(decode(&[&b[..], &[0; 64]].concat(), None).is_ok(), "{f:?} with extra data at the end");
        }
        let heic = [&[0, 0, 0, 16][..], b"ftypheic", &[0; 4], &[0, 0, 0, 12], b"mdat", &[1; 4]].concat();
        assert!(complete(&heic) && !complete(&heic[..heic.len() - 1]));
        assert!(complete(&[&heic[..], &[9; 40]].concat()));
    }

    #[test]
    fn portable_decoder() {
        check_all(portable::decode);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn system_decoder() {
        check_all(system::decode);
    }
}
