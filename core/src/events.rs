#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Woke,
    Displays,
    Space,
    Battery(bool),
}

#[cfg(target_os = "macos")]
pub use mac::{Events, on_battery};

#[cfg(windows)]
pub use win::{Events, on_battery};

#[cfg(target_os = "macos")]
mod mac {
    use super::Event;
    use block2::RcBlock;
    use objc2::{MainThreadMarker, rc::Retained, runtime::{NSObjectProtocol, ProtocolObject}};
    use objc2_app_kit::{NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceDidWakeNotification};
    use objc2_core_foundation::{CFRetained, CFRunLoop, CFRunLoopSource, CFString, CFType, kCFRunLoopCommonModes};
    use objc2_foundation::{NSNotification, NSNotificationCenter, NSString};
    use std::{cell::Cell, ffi::c_void, ptr::NonNull, sync::Arc};

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C-unwind" {
        fn IOPSCopyPowerSourcesInfo() -> Option<NonNull<CFType>>;
        fn IOPSGetProvidingPowerSourceType(snapshot: &CFType) -> Option<NonNull<CFString>>;
        fn IOPSNotificationCreateRunLoopSource(call: extern "C-unwind" fn(*mut c_void), context: *mut c_void) -> Option<NonNull<CFRunLoopSource>>;
    }

    pub fn on_battery() -> bool {
        unsafe {
            let Some(info) = IOPSCopyPowerSourcesInfo() else { return false };
            let info = CFRetained::from_raw(info);
            IOPSGetProvidingPowerSourceType(&info).is_some_and(|k| k.as_ref().to_string() != "AC Power")
        }
    }

    /// Must be created on the main thread, and that thread must be running an event loop (Tauri already does).
    pub struct Events {
        seen: Vec<(Retained<NSNotificationCenter>, Token)>,
        power: Option<CFRetained<CFRunLoopSource>>,
        /// The power notification holds its address, so it must outlive the notification.
        _told: Box<Power>,
    }

    type Token = Retained<ProtocolObject<dyn NSObjectProtocol>>;

    struct Power {
        on: Arc<dyn Fn(Event) + Send + Sync>,
        was: Cell<bool>,
    }

    /// Fires on every step of the battery level; only pass on a change of power source.
    extern "C-unwind" fn power(context: *mut c_void) {
        let p = unsafe { &*context.cast::<Power>() };
        let now = on_battery();
        if p.was.replace(now) != now {
            (p.on)(Event::Battery(now));
        }
    }

    impl Events {
        pub fn listen(_main: MainThreadMarker, on: impl Fn(Event) + Send + Sync + 'static) -> Self {
            let on: Arc<dyn Fn(Event) + Send + Sync> = Arc::new(on);
            let work = NSWorkspace::sharedWorkspace().notificationCenter();
            let screens = NSString::from_str("NSApplicationDidChangeScreenParametersNotification");
            let names = unsafe {
                [
                    (work.clone(), NSWorkspaceDidWakeNotification, Event::Woke),
                    (work, NSWorkspaceActiveSpaceDidChangeNotification, Event::Space),
                    (NSNotificationCenter::defaultCenter(), &*screens, Event::Displays),
                ]
            };
            let seen = names
                .into_iter()
                .map(|(center, name, e)| {
                    let on = on.clone();
                    let block = RcBlock::new(move |_: NonNull<NSNotification>| on(e));
                    let token = unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) };
                    (center, token)
                })
                .collect();
            let told = Box::new(Power { on, was: Cell::new(on_battery()) });
            let source = unsafe {
                let s = IOPSNotificationCreateRunLoopSource(power, (&raw const *told).cast_mut().cast()).map(|s| CFRetained::from_raw(s));
                if let (Some(s), Some(main)) = (&s, CFRunLoop::main()) {
                    main.add_source(Some(s), kCFRunLoopCommonModes);
                }
                s
            };
            Events { seen, power: source, _told: told }
        }
    }

    impl Drop for Events {
        fn drop(&mut self) {
            for (center, token) in &self.seen {
                unsafe { center.removeObserver(token.as_ref()) };
            }
            if let Some(s) = &self.power {
                s.invalidate();
            }
        }
    }
}

#[cfg(windows)]
mod win {
    use super::Event;
    use std::{cell::Cell, sync::mpsc::channel, thread::JoinHandle};
    use windows::{
        Win32::{
            Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM},
            System::{
                LibraryLoader::GetModuleHandleW,
                Power::{GetSystemPowerStatus, RegisterSuspendResumeNotification, SYSTEM_POWER_STATUS},
            },
            UI::WindowsAndMessaging::*,
        },
        core::w,
    };

    pub fn on_battery() -> bool {
        let mut s = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.ACLineStatus == 0
    }

    struct Ear {
        on: Box<dyn Fn(Event) + Send>,
        was: Cell<bool>,
    }

    pub struct Events(isize, Option<JoinHandle<()>>);

    impl Events {
        pub fn listen(on: impl Fn(Event) + Send + 'static) -> Option<Self> {
            let (tx, rx) = channel();
            let thread = std::thread::spawn(move || unsafe {
                let ear = Box::new(Ear { on: Box::new(on), was: Cell::new(on_battery()) });
                let window = open(&ear);
                let _ = tx.send(window.as_ref().ok().map(|h| h.0 as isize));
                if window.is_ok() {
                    let mut m = MSG::default();
                    while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                        DispatchMessageW(&m);
                    }
                }
            });
            Some(Events(rx.recv().ok()??, Some(thread)))
        }
    }

    impl Drop for Events {
        fn drop(&mut self) {
            unsafe {
                let _ = PostMessageW(Some(HWND(self.0 as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            if let Some(t) = self.1.take() {
                let _ = t.join();
            }
        }
    }

    unsafe fn open(ear: &Ear) -> windows::core::Result<HWND> {
        unsafe {
            let (class, app) = (w!("SerenEvents"), GetModuleHandleW(None)?.into());
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hear), hInstance: app, lpszClassName: class, ..Default::default() });
            // A "message-only window" won't do: it doesn't receive broadcasts
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), class, class, WS_OVERLAPPED, 0, 0, 0, 0, None, None, Some(app), None)?;
            SetWindowLongPtrW(h, GWLP_USERDATA, (&raw const *ear) as isize);
            // Modern Standby computers only notify if registered; duplicates are merged into one by `resident`
            let _ = RegisterSuspendResumeNotification(HANDLE(h.0), DEVICE_NOTIFY_WINDOW_HANDLE);
            Ok(h)
        }
    }

    unsafe extern "system" fn hear(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            if let Some(ear) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *const Ear).as_ref() {
                match (msg, wp.0 as u32) {
                    (WM_DISPLAYCHANGE, _) => (ear.on)(Event::Displays),
                    (WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC) => (ear.on)(Event::Woke),
                    (WM_POWERBROADCAST, PBT_APMPOWERSTATUSCHANGE) => {
                        let now = on_battery();
                        if ear.was.replace(now) != now {
                            (ear.on)(Event::Battery(now));
                        }
                    }
                    (WM_DESTROY, _) => PostQuitMessage(0),
                    _ => {}
                }
            }
            DefWindowProcW(h, msg, wp, lp)
        }
    }
}
