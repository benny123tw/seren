use crate::{Fail, Reply};
use arboard::{Clipboard, ImageData};

pub fn put((width, height, bytes): (u32, u32, Vec<u8>)) -> Reply<()> {
    #[cfg(all(feature = "probe", target_os = "macos"))]
    if let Some(fake) = crate::probe::beside("clip") {
        return std::fs::write(fake, format!("{width} x {height}, {} bytes", bytes.len())).map_err(trouble);
    }
    let image = ImageData { width: width as usize, height: height as usize, bytes: bytes.into() };
    let copy = || Clipboard::new().and_then(|mut c| c.set_image(image));
    // The threads that run commands never end, so without a pool every copied picture stays in memory
    #[cfg(target_os = "macos")]
    let copy = || objc2::rc::autoreleasepool(|_| copy());
    copy().map_err(trouble)
}

fn trouble(e: impl ToString) -> Fail {
    Fail { code: "clipboard", message: format!("沒辦法放進剪貼簿：{}", e.to_string()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only in CI: on someone's own computer it would replace what they last copied.
    #[test]
    fn a_copied_picture_comes_back_from_the_clipboard() {
        if std::env::var_os("CI").is_none() {
            return;
        }
        let red = [200, 30, 30, 255].repeat(6);
        put((3, 2, red.clone())).unwrap();
        let got = Clipboard::new().unwrap().get_image().unwrap();
        assert_eq!((got.width, got.height), (3, 2));
        assert_eq!(&*got.bytes, &*red);
    }
}
