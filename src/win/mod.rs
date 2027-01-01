//! touches: windows
//! Small helpers for calls into Windows.
pub mod camera;
pub mod codex;
pub mod door;
pub mod eyes;
pub mod finder;
pub mod grip;
pub mod hands;
pub mod keys;
pub mod mic;
pub mod net;
pub mod paint;
pub mod pipe;
pub mod secret;
pub mod shot;
pub mod sound;
pub mod speak;
pub mod spotter;
pub mod stop;
pub mod system;
pub mod tray;
pub mod typebox;
pub mod voice;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};

/// The name of the app: in the Start menu and on its own windows.
pub const APP: &str = "Talk It Done Desktop";

/// Text for Windows: UTF-16 with a zero at the end.
pub struct Wide(Vec<u16>);
impl Wide {
    pub fn ptr(&self) -> PCWSTR {
        PCWSTR(self.0.as_ptr())
    }
    pub fn slice(&self) -> &[u16] {
        &self.0
    }
    pub fn mut_ptr(&mut self) -> windows::core::PWSTR {
        windows::core::PWSTR(self.0.as_mut_ptr())
    }
}
pub fn wide(s: &str) -> Wide {
    Wide(s.encode_utf16().filter(|c| *c != 0).chain([0]).collect())
}
pub fn text(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}

/// A handle that closes itself and may cross threads.
pub struct Owned(pub HANDLE);
unsafe impl Send for Owned {}
unsafe impl Sync for Owned {}
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

pub fn now_ms() -> u64 {
    unsafe { windows::Win32::System::SystemInformation::GetTickCount64() }
}

/// Marks input as ours, so that our own hooks can tell it apart.
pub const OURS: usize = 0x4c69_6e65;

/// His own Desktop, Documents and so on, wherever Windows keeps them.
pub fn known_folder(name: &str) -> Option<std::path::PathBuf> {
    use windows::Win32::UI::Shell::*;
    let id = match name.trim().to_lowercase().as_str() {
        "desktop" => FOLDERID_Desktop,
        "documents" => FOLDERID_Documents,
        "downloads" => FOLDERID_Downloads,
        "pictures" => FOLDERID_Pictures,
        "music" => FOLDERID_Music,
        "videos" => FOLDERID_Videos,
        _ => return None,
    };
    unsafe {
        let p = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        s.map(Into::into)
    }
}
