//! 跟作業系統打交道的地方：有哪些螢幕、現在掛什麼、換一張。
use crate::{Result, display::Display};
use std::path::{Path, PathBuf};

pub trait Desktop {
    fn displays(&self) -> Result<Vec<Display>>;
    /// 系統現在記的桌布檔案。問不到就是 None。剛換完的零點幾秒內可能還是舊的。
    fn current(&self, display: &str) -> Option<PathBuf>;
    /// 填滿整個螢幕，多的從中間往兩邊裁。
    fn set(&self, display: &str, file: &Path) -> Result<()>;
    /// 系統能不能直接拿這個檔案當桌布。不能的話，會先轉成 JPEG 再給它。
    fn shows(&self, _file: &Path) -> bool {
        true
    }
    /// 換鎖定畫面。mac 的鎖定畫面本來就跟著桌面，不用做事。
    fn lock(&self, _file: &Path) -> Result<()> {
        Ok(())
    }
}

#[cfg(target_os = "macos")]
pub use mac::Mac;

#[cfg(windows)]
pub use win::Win;

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use crate::{Error, display::Rect};
    use dispatch2::run_on_main;
    use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
    use objc2_app_kit::{NSImageScaling, NSScreen, NSWorkspace, NSWorkspaceDesktopImageAllowClippingKey, NSWorkspaceDesktopImageScalingKey};
    use objc2_core_foundation::{CFRetained, CFString, CFType};
    use objc2_core_graphics::{CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayIsMain, CGDisplayMode, CGDisplayScreenSize};
    use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
    use std::ptr::NonNull;

    #[link(name = "ColorSync", kind = "framework")]
    unsafe extern "C-unwind" {
        fn CGDisplayCreateUUIDFromDisplayID(display: CGDirectDisplayID) -> Option<NonNull<CFType>>;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C-unwind" {
        fn CFUUIDCreateString(alloc: *const CFType, uuid: &CFType) -> Option<NonNull<CFString>>;
    }

    /// 可以在任何執行緒用。AppKit 規定要在主執行緒做，所以會轉過去、等它做完再回來，
    /// 主執行緒要有在跑事件迴圈（Tauri 本來就有）。
    ///
    /// 系統的限制：換桌布只影響每個螢幕目前的「空間」，其他空間要等切過去時再補。
    pub struct Mac;

    /// (編號, 識別碼, 螢幕)
    fn screens(main: MainThreadMarker) -> Vec<(CGDirectDisplayID, String, Retained<NSScreen>)> {
        NSScreen::screens(main)
            .into_iter()
            .filter_map(|s| {
                let n = s.deviceDescription().objectForKey(&NSString::from_str("NSScreenNumber"))?;
                let id = n.downcast::<NSNumber>().ok()?.as_u32();
                Some((id, uuid(id)?, s))
            })
            .collect()
    }

    fn screen(main: MainThreadMarker, display: &str) -> Option<Retained<NSScreen>> {
        screens(main).into_iter().find(|s| s.1 == display).map(|s| s.2)
    }

    /// 編號重插就會變，UUID 不會。
    fn uuid(id: CGDirectDisplayID) -> Option<String> {
        unsafe {
            let u = CFRetained::from_raw(CGDisplayCreateUUIDFromDisplayID(id)?);
            Some(CFRetained::from_raw(CFUUIDCreateString(std::ptr::null(), &u)?).to_string())
        }
    }

    impl Desktop for Mac {
        fn displays(&self) -> Result<Vec<Display>> {
            Ok(run_on_main(|m| {
                screens(m)
                    .into_iter()
                    .map(|(id, uuid, s)| {
                        let (b, mm, mode) = (CGDisplayBounds(id), CGDisplayScreenSize(id), CGDisplayCopyDisplayMode(id));
                        let px = (CGDisplayMode::pixel_width(mode.as_deref()) as u32, CGDisplayMode::pixel_height(mode.as_deref()) as u32);
                        let k = s.backingScaleFactor();
                        let points = ((b.size.width * k) as u32, (b.size.height * k) as u32);
                        Display {
                            id: uuid,
                            name: s.localizedName().to_string(),
                            main: CGDisplayIsMain(id),
                            frame: Rect { x: b.origin.x, y: b.origin.y, w: b.size.width, h: b.size.height },
                            // 轉成直的時候，顯示模式可能還是回報橫的；方向以排列為準
                            px: match px {
                                (0, _) | (_, 0) => points,
                                (w, h) if (w > h) != (points.0 > points.1) => (h, w),
                                px => px,
                            },
                            mm: (mm.width, mm.height),
                        }
                    })
                    .collect()
            }))
        }

        fn current(&self, display: &str) -> Option<PathBuf> {
            run_on_main(|m| {
                let url = NSWorkspace::sharedWorkspace().desktopImageURLForScreen(&*screen(m, display)?)?;
                Some(PathBuf::from(url.path()?.to_string()))
            })
        }

        fn set(&self, display: &str, file: &Path) -> Result<()> {
            run_on_main(|m| {
                let screen = screen(m, display).ok_or_else(|| Error::NotFound(format!("螢幕 {display}")))?;
                // 檔案不在時系統有時照樣說成功，然後畫面變成純色
                if !file.exists() {
                    return Err(Error::Missing(file.into()));
                }
                let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
                let scale = NSNumber::new_usize(NSImageScaling::ScaleProportionallyUpOrDown.0);
                let clip = NSNumber::new_bool(true);
                unsafe {
                    let opts = NSDictionary::<NSString, AnyObject>::from_slices(
                        &[NSWorkspaceDesktopImageScalingKey, NSWorkspaceDesktopImageAllowClippingKey],
                        &[scale.as_ref(), clip.as_ref()],
                    );
                    NSWorkspace::sharedWorkspace()
                        .setDesktopImageURL_forScreen_options_error(&url, &screen, &opts)
                        .map_err(|e| Error::Desktop(e.localizedDescription().to_string()))
                }
            })
        }
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use crate::{Error, display::Rect, win::{com, plain, taken}};
    use windows::{
        Devices::Display::DisplayMonitor,
        Storage::StorageFile,
        System::UserProfile::LockScreen,
        Win32::{
            System::Com::{CLSCTX_ALL, CoCreateInstance},
            UI::Shell::{DWPOS_FILL, DesktopWallpaper, IDesktopWallpaper},
        },
        core::HSTRING,
    };

    /// 可以在任何執行緒用。只在 mac 上確認過能編譯，還沒在 Windows 上跑過。
    ///
    /// 還不知道的事：開了好幾個虛擬桌面時，換的是目前這個還是全部。文件沒寫，也查不到通知可以聽。
    pub struct Win;

    fn wallpaper() -> windows::core::Result<IDesktopWallpaper> {
        com();
        unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
    }
    fn refused(e: windows::core::Error) -> Error {
        Error::Desktop(e.message())
    }

    /// 螢幕的名字和實體尺寸。問不到就算了，不影響換桌布。
    fn about(id: &str) -> windows::core::Result<(String, (f64, f64))> {
        let m = DisplayMonitor::FromInterfaceIdAsync(&HSTRING::from(id))?.join()?;
        let mm = m.PhysicalSizeInInches().and_then(|s| s.Value()).map_or((0.0, 0.0), |s| (s.Width as f64 * 25.4, s.Height as f64 * 25.4));
        Ok((m.DisplayName()?.to_string_lossy(), mm))
    }

    impl Desktop for Win {
        fn displays(&self) -> Result<Vec<Display>> {
            let w = wallpaper().map_err(refused)?;
            let mut out = vec![];
            for i in 0..unsafe { w.GetMonitorDevicePathCount() }.map_err(refused)? {
                let Ok(id) = (unsafe { w.GetMonitorDevicePathAt(i) }) else { continue };
                let id = taken(id);
                // 以前接過、現在沒接的螢幕也會列出來，但沒有範圍
                let Ok(r) = (unsafe { w.GetMonitorRECT(&HSTRING::from(&id)) }) else { continue };
                let (wide, high) = (r.right - r.left, r.bottom - r.top);
                if wide <= 0 || high <= 0 {
                    continue;
                }
                let (name, mm) = about(&id).unwrap_or_default();
                out.push(Display {
                    name: if name.is_empty() { format!("螢幕 {}", out.len() + 1) } else { name },
                    id,
                    main: (r.left, r.top) == (0, 0),
                    frame: Rect { x: r.left as f64, y: r.top as f64, w: wide as f64, h: high as f64 },
                    px: (wide as u32, high as u32),
                    mm,
                });
            }
            Ok(out)
        }

        fn current(&self, display: &str) -> Option<PathBuf> {
            let file = taken(unsafe { wallpaper().ok()?.GetWallpaper(&HSTRING::from(display)) }.ok()?);
            (!file.is_empty()).then(|| file.into())
        }

        fn set(&self, display: &str, file: &Path) -> Result<()> {
            if !file.exists() {
                return Err(Error::Missing(file.into()));
            }
            let w = wallpaper().map_err(refused)?;
            unsafe {
                // 顯示方式是所有螢幕共用的，不能一個填滿、一個置中
                if w.GetPosition().map_err(refused)? != DWPOS_FILL {
                    w.SetPosition(DWPOS_FILL).map_err(refused)?;
                }
                w.SetWallpaper(&HSTRING::from(display), &plain(file)).map_err(refused)
            }
        }

        /// WebP、AVIF、HEIC 要看電腦裝了什麼，不冒險。
        fn shows(&self, file: &Path) -> bool {
            file.extension().is_some_and(|e| ["jpg", "jpeg", "png", "bmp"].contains(&e.to_string_lossy().to_lowercase().as_str()))
        }

        fn lock(&self, file: &Path) -> Result<()> {
            com();
            let set = || LockScreen::SetImageFileAsync(&StorageFile::GetFileFromPathAsync(&plain(file))?.join()?)?.join();
            set().map_err(refused)
        }
    }
}
