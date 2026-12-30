use std::{cell::Cell, path::Path};
use windows::{
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree},
    core::{HSTRING, PWSTR},
};

/// A thread has to declare itself before first using COM. It's fine if someone already did so another way.
pub fn com() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if !DONE.replace(true) {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    }
}

pub fn taken(s: PWSTR) -> String {
    unsafe {
        let out = s.to_string().unwrap_or_default();
        CoTaskMemFree(Some(s.0 as _));
        out
    }
}

/// Paths with symlinks resolved by Rust carry `\\?\`, which File Explorer features don't understand.
pub fn plain(p: &Path) -> HSTRING {
    let s = p.to_string_lossy();
    HSTRING::from(match (s.strip_prefix(r"\\?\UNC\"), s.strip_prefix(r"\\?\")) {
        (Some(share), _) => format!(r"\\{share}"),
        (_, Some(local)) => local.into(),
        _ => s.into_owned(),
    })
}
