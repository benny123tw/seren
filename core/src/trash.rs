use crate::{Error, Result, error::At};
use std::{fs, path::{Path, PathBuf}};

pub trait Bin {
    /// Takes files only. A folder that took the name of one would go with everything in it.
    fn put(&self, file: &Path) -> Result<PathBuf>;

    fn back(&self, inside: &Path, to: &Path) -> Result<()> {
        if !inside.exists() {
            return Err(Error::Missing(inside.into()));
        }
        if to.symlink_metadata().is_ok() {
            return Err(Error::Taken(to.into()));
        }
        fs::rename(inside, to).at(to)
    }
}

pub struct System;

#[cfg(target_os = "macos")]
impl Bin for System {
    fn put(&self, file: &Path) -> Result<PathBuf> {
        use objc2_foundation::{NSFileManager, NSString, NSURL};
        if !file.is_file() {
            return Err(Error::Missing(file.into()));
        }
        objc2::rc::autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
            let mut to = None;
            NSFileManager::defaultManager()
                .trashItemAtURL_resultingItemURL_error(&url, Some(&mut to))
                .map_err(|e| Error::Trash(e.localizedDescription().to_string()))?;
            let to = to.and_then(|u| u.path()).ok_or_else(|| Error::Trash("系統沒有說放到哪裡".into()))?;
            Ok(PathBuf::from(to.to_string()))
        })
    }
}

#[cfg(windows)]
impl Bin for System {
    fn put(&self, file: &Path) -> Result<PathBuf> {
        if !file.is_file() {
            return Err(Error::Missing(file.into()));
        }
        // This interface must be used in single-threaded COM, so start a thread of our own
        let path = crate::win::plain(file);
        let to = std::thread::spawn(move || win::recycle(&path)).join().map_err(|_| Error::Trash("內部錯誤".into()))?;
        to.map_err(|e| Error::Trash(e.message())).and_then(|p| p.ok_or_else(|| Error::Trash("系統沒有說放到哪裡".into())))
    }

    fn back(&self, inside: &Path, to: &Path) -> Result<()> {
        if !inside.exists() {
            return Err(Error::Missing(inside.into()));
        }
        if to.symlink_metadata().is_ok() {
            return Err(Error::Taken(to.into()));
        }
        fs::rename(inside, to).at(to)?;
        // Each `$R…` in the Recycle Bin comes with an `$I…` recording the original location, useless once the file is taken out
        if let Some(name) = inside.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix("$R")) {
            let _ = fs::remove_file(inside.with_file_name(format!("$I{name}")));
        }
        Ok(())
    }
}

#[cfg(windows)]
mod win {
    use std::{path::PathBuf, sync::{Arc, Mutex}};
    use windows::{
        Win32::{
            Foundation::E_ABORT,
            System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize},
            UI::Shell::*,
        },
        core::{HRESULT, HSTRING, PCWSTR, Ref, Result, implement},
    };

    pub fn recycle(path: &HSTRING) -> Result<Option<PathBuf>> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let out = run(path);
            CoUninitialize();
            out
        }
    }

    unsafe fn run(path: &HSTRING) -> Result<Option<PathBuf>> {
        let to = Arc::new(Mutex::new(None));
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(FOF_NO_UI | FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE)?;
            let item: IShellItem = SHCreateItemFromParsingName(path, None)?;
            let sink: IFileOperationProgressSink = Sink(to.clone()).into();
            op.DeleteItem(&item, &sink)?;
            op.PerformOperations()?;
            if op.GetAnyOperationsAborted()?.as_bool() {
                return Err(E_ABORT.into());
            }
        }
        Ok(to.lock().unwrap().take())
    }

    #[implement(IFileOperationProgressSink)]
    struct Sink(Arc<Mutex<Option<PathBuf>>>);

    impl IFileOperationProgressSink_Impl for Sink_Impl {
        fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Result<()> {
            // Without this flag, this one would be deleted outright (file too large, network drive)
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 { Err(E_ABORT.into()) } else { Ok(()) }
        }
        fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, done: HRESULT, new: Ref<IShellItem>) -> Result<()> {
            if done.is_ok() && let Some(i) = new.as_ref() {
                let p = crate::win::taken(unsafe { i.GetDisplayName(SIGDN_FILESYSPATH)? });
                *self.0.lock().unwrap() = Some(p.into());
            }
            Ok(())
        }
        fn StartOperations(&self) -> Result<()> { Ok(()) }
        fn FinishOperations(&self, _: HRESULT) -> Result<()> { Ok(()) }
        fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
        fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
        fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
        fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
        fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
        fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
        fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
        fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
        fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> { Ok(()) }
        fn ResetTimer(&self) -> Result<()> { Ok(()) }
        fn PauseTimer(&self) -> Result<()> { Ok(()) }
        fn ResumeTimer(&self) -> Result<()> { Ok(()) }
    }
}
