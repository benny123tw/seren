//! Videos. Wherever a picture is needed (the desktop, crops, previews) a video is stood in for by its first frame, kept as a file in the library.

use crate::{
    Error, Result,
    analyze::{self, Analysis},
    decode::{self, Picture},
    store::{Store, write},
};
use image::codecs::jpeg::JpegEncoder;
use std::path::{Path, PathBuf};

/// The file to read pixels from: a picture itself, or the still of a video, taken again if it is gone.
pub fn source(store: &Store, path: &Path, hash: &str) -> Result<PathBuf> {
    if !decode::is_film(path) {
        return Ok(path.into());
    }
    let still = store.still(hash);
    if !still.exists() {
        if !path.exists() {
            return Err(Error::Missing(path.into()));
        }
        analyze(store, path, hash)?;
    }
    Ok(still)
}

/// Also keeps the still.
pub(crate) fn analyze(store: &Store, path: &Path, hash: &str) -> Result<Analysis> {
    let (seconds, first) = first(path)?;
    let a = analyze::of(&first, Some(seconds))?;
    let mut out = vec![];
    JpegEncoder::new_with_quality(&mut out, 95).encode_image(&first.rgb).map_err(|_| Error::TooBig)?;
    write(&store.still(hash), &out)?;
    Ok(a)
}

/// How long it runs, and its first frame the way up it plays.
#[cfg(target_os = "macos")]
#[expect(deprecated, reason = "the replacement only answers through a callback, and here the caller waits anyway")]
fn first(path: &Path) -> Result<(f64, Picture)> {
    use objc2_av_foundation::{AVAssetImageGenerator, AVMediaTypeVideo, AVURLAsset};
    use objc2_core_graphics::CGImage;
    use objc2_core_media::kCMTimeZero;
    use objc2_foundation::{NSString, NSURL};

    let path = path.to_str().ok_or(Error::Film)?;
    objc2::rc::autoreleasepool(|_| unsafe {
        let film = AVURLAsset::URLAssetWithURL_options(&NSURL::fileURLWithPath(&NSString::from_str(path)), None);
        let seconds = film.duration().seconds();
        if !seconds.is_finite() || seconds <= 0.0 {
            return Err(Error::Film);
        }
        let track = film.tracksWithMediaType(AVMediaTypeVideo.ok_or(Error::Film)?).firstObject().ok_or(Error::Film)?;
        // Some videos begin with a moment of nothing
        let start = track.segments().iter().find(|s| !s.isEmpty()).ok_or(Error::Film)?.timeMapping().target.start;
        let frames = AVAssetImageGenerator::assetImageGeneratorWithAsset(&film);
        frames.setAppliesPreferredTrackTransform(true);
        frames.setRequestedTimeToleranceBefore(kCMTimeZero);
        frames.setRequestedTimeToleranceAfter(kCMTimeZero);
        let img = frames.copyCGImageAtTime_actualTime_error(start, std::ptr::null_mut()).map_err(|_| Error::Film)?;
        let size = (CGImage::width(Some(&img)) as u32, CGImage::height(Some(&img)) as u32);
        decode::check(size.0, size.1)?;
        Ok((seconds, Picture { size, rgb: decode::system::pixels(&img)? }))
    })
}

#[cfg(not(target_os = "macos"))]
fn first(_: &Path) -> Result<(f64, Picture)> {
    Err(Error::Film)
}
