use crate::{Error, Result};
use std::path::{Path, PathBuf};

/// Passed when opened at login; when the app sees it, it shouldn't show a window.
pub const QUIET: &str = "--quiet";

#[cfg(target_os = "macos")]
pub struct Login {
    id: String,
    file: PathBuf,
    exe: PathBuf,
}

#[cfg(target_os = "macos")]
impl Login {
    pub fn new(id: &str) -> Result<Self> {
        let home = std::env::home_dir().ok_or_else(|| Error::Login("找不到家目錄".into()))?;
        Self::at(&home.join("Library/LaunchAgents"), id)
    }

    pub fn at(dir: &Path, id: &str) -> Result<Self> {
        let exe = std::env::current_exe().map_err(|e| Error::Login(e.to_string()))?;
        Ok(Login { id: id.into(), file: dir.join(format!("{id}.plist")), exe })
    }

    fn text(&self) -> String {
        let exe = self.exe.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let id = &self.id;
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{id}</string>
  <key>AssociatedBundleIdentifiers</key><string>{id}</string>
  <key>ProgramArguments</key><array><string>{exe}</string><string>{QUIET}</string></array>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Interactive</string>
  <key>LimitLoadToSessionType</key><string>Aqua</string>
</dict>
</plist>
"#
        )
    }

    /// After the app is moved, the old setting no longer points to it, so it counts as off.
    pub fn on(&self) -> bool {
        std::fs::read_to_string(&self.file).is_ok_and(|t| t == self.text())
    }

    pub fn set(&self, on: bool) -> Result<()> {
        use crate::error::At;
        if !on {
            return match std::fs::remove_file(&self.file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).at(&self.file),
                _ => Ok(()),
            };
        }
        // macOS opens a freshly downloaded app from a temporary location
        if self.exe.components().any(|c| c.as_os_str() == "AppTranslocation") {
            return Err(Error::Login("先把 Seren 搬進「應用程式」資料夾".into()));
        }
        let dir = self.file.parent().unwrap_or(Path::new("/"));
        std::fs::create_dir_all(dir).at(dir)?;
        std::fs::write(&self.file, self.text()).at(&self.file)
    }
}

#[cfg(windows)]
pub struct Login {
    name: windows::core::HSTRING,
    line: String,
}

#[cfg(windows)]
mod keys {
    use windows::core::{PCWSTR, w};
    pub const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    /// Recorded here when the user turns it off in Task Manager.
    pub const SAID: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
}

#[cfg(windows)]
impl Login {
    pub fn new(id: &str) -> Result<Self> {
        let exe: PathBuf = std::env::current_exe().map_err(|e| Error::Login(e.to_string()))?;
        Ok(Login { name: id.into(), line: line(&exe) })
    }

    pub fn on(&self) -> bool {
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegGetValueW};
        let mut text = [0u16; 1024];
        let mut size = size_of_val(&text) as u32;
        let have = unsafe { RegGetValueW(HKEY_CURRENT_USER, keys::RUN, &self.name, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)) };
        let len = (size as usize / 2).saturating_sub(1).min(text.len());
        let mut said = [0u8; 12];
        let mut size = size_of_val(&said) as u32;
        let _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, keys::SAID, &self.name, RRF_RT_REG_BINARY, None, Some(said.as_mut_ptr().cast()), Some(&mut size)) };
        have.is_ok() && String::from_utf16_lossy(&text[..len]) == self.line && said[0] & 1 == 0
    }

    pub fn set(&self, on: bool) -> Result<()> {
        use windows::Win32::{
            Foundation::ERROR_FILE_NOT_FOUND,
            System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW},
        };
        let done = unsafe {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, keys::SAID, &self.name);
            if on {
                let text: Vec<u16> = self.line.encode_utf16().chain([0]).collect();
                RegSetKeyValueW(HKEY_CURRENT_USER, keys::RUN, &self.name, REG_SZ.0, Some(text.as_ptr().cast()), size_of_val(&text[..]) as u32)
            } else {
                match RegDeleteKeyValueW(HKEY_CURRENT_USER, keys::RUN, &self.name) {
                    ERROR_FILE_NOT_FOUND => return Ok(()),
                    e => e,
                }
            }
        };
        done.ok().map_err(|e| Error::Login(e.message()))
    }
}

#[cfg(windows)]
fn line(exe: &Path) -> String {
    format!("\"{}\" {QUIET}", exe.display())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn turning_it_on_leaves_a_file_the_system_can_read() {
        let tmp = tempfile::tempdir().unwrap();
        let mut l = Login::at(&tmp.path().join("not-yet"), "test.seren").unwrap();
        l.exe = "/Applications/<Seren> & 朋友.app/Contents/MacOS/seren".into(); // Chinese on purpose: a non-English path
        assert!(!l.on());
        l.set(false).unwrap();
        l.set(true).unwrap();
        l.set(true).unwrap();
        assert!(l.on());
        let ask = |key: &str| {
            let out = std::process::Command::new("plutil").args(["-extract", key, "raw", "-o", "-"]).arg(&l.file).output().unwrap();
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        };
        assert_eq!(ask("ProgramArguments.0"), l.exe.to_str().unwrap());
        assert_eq!((ask("ProgramArguments.1").as_str(), ask("Label").as_str(), ask("RunAtLoad").as_str()), (QUIET, "test.seren", "true"));
        l.set(false).unwrap();
        assert!(!l.on() && !l.file.exists());
    }

    #[test]
    fn a_moved_app_counts_as_off() {
        let tmp = tempfile::tempdir().unwrap();
        let mut l = Login::at(tmp.path(), "test.seren").unwrap();
        l.set(true).unwrap();
        l.exe = "/Applications/Seren.app/Contents/MacOS/seren".into();
        assert!(!l.on());
        l.set(true).unwrap();
        assert!(l.on());
        l.exe = "/private/var/folders/x/AppTranslocation/y/d/Seren.app/Contents/MacOS/seren".into();
        assert_eq!(l.set(true).unwrap_err().code(), "login");
    }
}
