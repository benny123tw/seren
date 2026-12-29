//! 丟到系統的垃圾桶，也能拿回來。永遠不會直接刪除：丟不進去就回報錯誤，檔案留在原處。
use crate::{Error, Result, error::At};
use std::{fs, path::{Path, PathBuf}};

pub trait Bin {
    /// 丟進去，回傳檔案在垃圾桶裡的位置。
    fn put(&self, file: &Path) -> Result<PathBuf>;

    /// 從垃圾桶拿回原處。原處已經有別的檔案時不覆蓋。
    fn back(&self, inside: &Path, to: &Path) -> Result<()> {
        if !inside.exists() {
            return Err(Error::Missing(inside.into())); // 垃圾桶清空了
        }
        if to.symlink_metadata().is_ok() {
            return Err(Error::Taken(to.into()));
        }
        fs::rename(inside, to).at(to)
    }
}

/// 系統真正的垃圾桶。
pub struct System;

#[cfg(target_os = "macos")]
impl Bin for System {
    fn put(&self, file: &Path) -> Result<PathBuf> {
        use objc2_foundation::{NSFileManager, NSString, NSURL};
        if file.symlink_metadata().is_err() {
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

/// 只在 mac 上確認過能編譯，還沒在 Windows 上跑過。
#[cfg(windows)]
impl Bin for System {
    fn put(&self, file: &Path) -> Result<PathBuf> {
        if file.symlink_metadata().is_err() {
            return Err(Error::Missing(file.into()));
        }
        // 這個介面規定要在單執行緒的 COM 裡用，所以開一條自己的執行緒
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
        // 垃圾桶裡每個 `$R…` 都配一個記錄原位置的 `$I…`，檔案拿走後它就沒用了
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

    /// 回傳檔案在資源回收筒裡的位置。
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
            // 沒有這個記號，表示這次會直接刪掉（檔案太大、網路磁碟）。寧可不刪
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 { Err(E_ABORT.into()) } else { Ok(()) }
        }
        fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, done: HRESULT, new: Ref<IShellItem>) -> Result<()> {
            if done.is_ok() && let Some(i) = new.as_ref() {
                let p = crate::win::taken(unsafe { i.GetDisplayName(SIGDN_FILESYSPATH)? });
                *self.0.lock().unwrap() = Some(p.into());
            }
            Ok(())
        }
        // 其他的用不到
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
