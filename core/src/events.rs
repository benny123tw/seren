//! 聽系統的動靜：醒來、螢幕插拔、切換空間、拔電源。只負責轉達，要做什麼由 `resident` 決定。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// 電腦從睡眠醒來。只有螢幕變暗再亮起來不算。
    Woke,
    /// 螢幕插拔、改解析度或重新排列。一次動作可能連續來好幾個。
    Displays,
    /// mac 切換到別的空間。
    Space,
    /// 電源變了，`true` 是正在用電池。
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

    /// 現在是不是用電池。桌機和問不到的都當作插著電。不斷電系統供電也算用電池。
    pub fn on_battery() -> bool {
        unsafe {
            let Some(info) = IOPSCopyPowerSourcesInfo() else { return false };
            let info = CFRetained::from_raw(info);
            IOPSGetProvidingPowerSourceType(&info).is_some_and(|k| k.as_ref().to_string() != "AC Power")
        }
    }

    /// 丟掉它就不再聽。要在主執行緒建立，而且主執行緒要有在跑事件迴圈（Tauri 本來就有）。
    pub struct Events {
        seen: Vec<(Retained<NSNotificationCenter>, Token)>,
        power: Option<CFRetained<CFRunLoopSource>>,
        /// 電源通知拿著它的位址，要活得比通知久。
        _told: Box<Power>,
    }

    type Token = Retained<ProtocolObject<dyn NSObjectProtocol>>;

    struct Power {
        on: Arc<dyn Fn(Event) + Send + Sync>,
        was: Cell<bool>,
    }

    /// 電量每變一格都會來，只有換了電源才轉達。
    extern "C-unwind" fn power(context: *mut c_void) {
        let p = unsafe { &*context.cast::<Power>() };
        let now = on_battery();
        if p.was.replace(now) != now {
            (p.on)(Event::Battery(now));
        }
    }

    impl Events {
        /// `on` 會在主執行緒上叫，要馬上回來，丟進 channel 就好。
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

    /// 現在是不是用電池。桌機和問不到的都當作插著電。
    pub fn on_battery() -> bool {
        let mut s = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.ACLineStatus == 0
    }

    struct Ear {
        on: Box<dyn Fn(Event) + Send>,
        was: Cell<bool>,
    }

    /// 丟掉它就不再聽。自己開一條執行緒和一個看不見的視窗，系統的廣播只送給視窗。
    /// 只在 mac 上確認過能編譯，還沒在 Windows 上跑過。
    pub struct Events(isize, Option<JoinHandle<()>>);

    impl Events {
        /// `on` 會在專用的執行緒上叫，要馬上回來，丟進 channel 就好。視窗開不起來時回傳 None。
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
            // 不能用「只收訊息的視窗」，那種收不到廣播
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), class, class, WS_OVERLAPPED, 0, 0, 0, 0, None, None, Some(app), None)?;
            SetWindowLongPtrW(h, GWLP_USERDATA, (&raw const *ear) as isize);
            // 新式待機的電腦要登記才會通知；重複的會被 `resident` 併成一次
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
