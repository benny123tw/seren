use crate::{Result, display::Display};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How the user laid out their own wallpaper: fill, center, background color. `scale` is the system's own number.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub scale: i64,
    pub clip: bool,
    pub color: Option<[f64; 4]>,
}

pub trait Desktop {
    fn displays(&self) -> Result<Vec<Display>>;
    fn current(&self, display: &str) -> Option<PathBuf>;
    fn set(&self, display: &str, file: &Path) -> Result<()>;
    fn style(&self, _display: &str) -> Option<Style> {
        None
    }
    fn set_styled(&self, display: &str, file: &Path, _style: &Style) -> Result<()> {
        self.set(display, file)
    }
    /// All screens have to share one style.
    fn one_style(&self) -> bool {
        false
    }
    /// One screen has several Spaces, and `current` can only ask about the one showing now.
    fn spaces(&self) -> bool {
        false
    }
    fn shows(&self, _file: &Path) -> bool {
        true
    }
    /// Changes the lock screen. The macOS lock screen already follows the desktop, so there is nothing to do.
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
    use objc2_app_kit::{
        NSColor, NSColorSpace, NSImageScaling, NSScreen, NSWorkspace, NSWorkspaceDesktopImageAllowClippingKey, NSWorkspaceDesktopImageFillColorKey,
        NSWorkspaceDesktopImageScalingKey,
    };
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

    /// Can be used on any thread. AppKit requires the main thread, so calls hop there and return once done;
    /// the main thread must be running an event loop (Tauri already does).
    ///
    /// A system limit: changing the wallpaper only affects each screen's current Space; other Spaces are filled in when switched to.
    pub struct Mac;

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

    /// The number changes on replug, the UUID doesn't.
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
                            // When rotated to portrait, the display mode may still report landscape; the arrangement decides the orientation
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

        fn spaces(&self) -> bool {
            true
        }

        fn style(&self, display: &str) -> Option<Style> {
            run_on_main(|m| {
                let opts = NSWorkspace::sharedWorkspace().desktopImageOptionsForScreen(&*screen(m, display)?)?;
                let num = |k: &NSString| opts.objectForKey(k).and_then(|v| v.downcast::<NSNumber>().ok());
                let (scale, clip) = unsafe { (num(NSWorkspaceDesktopImageScalingKey)?, num(NSWorkspaceDesktopImageAllowClippingKey)) };
                let color = opts
                    .objectForKey(unsafe { NSWorkspaceDesktopImageFillColorKey })
                    .and_then(|v| v.downcast::<NSColor>().ok())
                    .and_then(|c| c.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()))
                    .map(|c| [c.redComponent(), c.greenComponent(), c.blueComponent(), c.alphaComponent()]);
                Some(Style { scale: scale.as_i64(), clip: clip.is_some_and(|c| c.as_bool()), color })
            })
        }

        fn set(&self, display: &str, file: &Path) -> Result<()> {
            self.set_styled(display, file, &Style { scale: NSImageScaling::ScaleProportionallyUpOrDown.0 as i64, clip: true, color: None })
        }

        fn set_styled(&self, display: &str, file: &Path, style: &Style) -> Result<()> {
            run_on_main(|m| {
                let screen = screen(m, display).ok_or_else(|| Error::NotFound(format!("螢幕 {display}")))?;
                // When the file is gone the system sometimes still reports success, and the screen turns a solid color
                if !file.exists() {
                    return Err(Error::Missing(file.into()));
                }
                let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
                let scale = NSNumber::new_i64(style.scale);
                let clip = NSNumber::new_bool(style.clip);
                let color = style.color.map(|[r, g, b, a]| NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, a));
                unsafe {
                    let mut keys = vec![NSWorkspaceDesktopImageScalingKey, NSWorkspaceDesktopImageAllowClippingKey];
                    let mut values: Vec<&AnyObject> = vec![scale.as_ref(), clip.as_ref()];
                    if let Some(c) = &color {
                        keys.push(NSWorkspaceDesktopImageFillColorKey);
                        values.push(c.as_ref());
                    }
                    let opts = NSDictionary::<NSString, AnyObject>::from_slices(&keys, &values);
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
            UI::Shell::{DESKTOP_WALLPAPER_POSITION, DWPOS_FILL, DesktopWallpaper, IDesktopWallpaper},
        },
        core::HSTRING,
    };

    pub struct Win;

    fn wallpaper() -> windows::core::Result<IDesktopWallpaper> {
        com();
        unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
    }
    fn refused(e: windows::core::Error) -> Error {
        Error::Desktop(e.message())
    }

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
                // Screens connected before but not now are listed too, but have no bounds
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

        fn one_style(&self) -> bool {
            true
        }

        fn style(&self, _display: &str) -> Option<Style> {
            let at = unsafe { wallpaper().ok()?.GetPosition() }.ok()?;
            Some(Style { scale: at.0.into(), clip: false, color: None })
        }

        fn set(&self, display: &str, file: &Path) -> Result<()> {
            self.set_styled(display, file, &Style { scale: DWPOS_FILL.0.into(), clip: false, color: None })
        }

        fn set_styled(&self, display: &str, file: &Path, style: &Style) -> Result<()> {
            if !file.exists() {
                return Err(Error::Missing(file.into()));
            }
            let w = wallpaper().map_err(refused)?;
            let at = DESKTOP_WALLPAPER_POSITION(style.scale as i32);
            unsafe {
                let was = w.GetPosition().map_err(refused)?;
                if was != at {
                    w.SetPosition(at).map_err(refused)?;
                }
                w.SetWallpaper(&HSTRING::from(display), &plain(file)).map_err(|e| {
                    let _ = w.SetPosition(was);
                    refused(e)
                })
            }
        }

        /// WebP, AVIF and HEIC depend on what the computer has installed, so don't risk it.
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
