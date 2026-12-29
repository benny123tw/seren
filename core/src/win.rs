//! Windows 各處共用的小東西。
use std::{cell::Cell, path::Path};
use windows::{
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree},
    core::{HSTRING, PWSTR},
};

/// 這條執行緒第一次用 COM 前要先說一聲。別人已經用別的方式說過也沒關係。
pub fn com() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if !DONE.replace(true) {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    }
}

/// 接手系統給的字串，讀完就還給它。
pub fn taken(s: PWSTR) -> String {
    unsafe {
        let out = s.to_string().unwrap_or_default();
        CoTaskMemFree(Some(s.0 as _));
        out
    }
}

/// Rust 解開捷徑後的路徑會帶 `\\?\`，檔案總管那邊的功能看不懂。
pub fn plain(p: &Path) -> HSTRING {
    let s = p.to_string_lossy();
    HSTRING::from(match (s.strip_prefix(r"\\?\UNC\"), s.strip_prefix(r"\\?\")) {
        (Some(share), _) => format!(r"\\{share}"),
        (_, Some(local)) => local.into(),
        _ => s.into_owned(),
    })
}
