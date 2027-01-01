//! touches: windows
//! The small icon by the clock: type a task, switch the camera on and off, open the settings, quit.
use super::{typebox, wide, Wide};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Type,
    Hand,
    Settings,
    Quit,
}
static TO: OnceLock<Sender<Pick>> = OnceLock::new();
/// There is a mark beside "Raise a hand to talk".
static HAND: AtomicBool = AtomicBool::new(false);
const CALL: u32 = WM_APP + 9;
/// Setup looks for these three names in `scripts/setup.iss`: the window it asks to quit, the sign that a copy still runs, and
/// the message of a copy that could not start.
const WINDOW: &str = "TalkItDoneTray";
pub const NO_START: &str = "Talk It Done Desktop can't start";
#[cfg(not(feature = "practice"))]
const RUNNING: &str = "talk-it-done-desktop-running";
/// A copy for practice may run beside the real one.
#[cfg(feature = "practice")]
const RUNNING: &str = "talk-it-done-desktop-practice";

/// Marks that a copy runs. Not true: another one does already.
pub fn only_copy() -> bool {
    unsafe {
        let Ok(sign) = CreateMutexW(None, false, wide(RUNNING).ptr()) else { return false };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // The sign is the other copy's. While this one still shows its message, it must not hold on to it.
            let _ = CloseHandle(sign);
            return false;
        }
    }
    // Ours is never closed on purpose. Windows takes it away when the program has really ended, and Setup waits for that.
    true
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == CALL && matches!(l.0 as u32, WM_RBUTTONUP | WM_LBUTTONUP | WM_CONTEXTMENU) {
        if let Ok(menu) = CreatePopupMenu() {
            let words: [(usize, Wide); 4] = [(1, wide("Type a task")), (4, wide("Raise a hand to talk (camera)")), (2, wide("Settings")), (3, wide("Quit"))];
            for (id, t) in &words {
                let mark = if *id == 4 && HAND.load(SeqCst) { MF_CHECKED } else { MF_UNCHECKED };
                let _ = AppendMenuW(menu, MF_STRING | mark, *id, t.ptr());
            }
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let _ = SetForegroundWindow(h);
            let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN, p.x, p.y, None, h, None).0;
            let _ = DestroyMenu(menu);
            let what = match picked {
                1 => Some(Pick::Type),
                2 => Some(Pick::Settings),
                3 => Some(Pick::Quit),
                4 => Some(Pick::Hand),
                _ => None,
            };
            if let (Some(p), Some(to)) = (what, TO.get()) {
                let _ = to.send(p);
            }
        }
        return LRESULT(0);
    }
    if m == WM_CLOSE {
        // The app may be waiting for the box, and then it wouldn't hear this.
        typebox::close();
        if let Some(to) = TO.get() {
            let _ = to.send(Pick::Quit);
        }
        return LRESULT(0);
    }
    DefWindowProcW(h, m, w, l)
}

pub struct Tray(isize);
impl Tray {
    pub fn start(tip: String, to: Sender<Pick>) -> Self {
        let _ = TO.set(to);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let Ok(module) = GetModuleHandleW(None) else { return };
            let class = wide(WINDOW);
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module.into(), lpszClassName: class.ptr(), ..Default::default() });
            let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), class.ptr(), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(module.into()), None) else { return };
            let mut d = icon(h);
            d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            d.uCallbackMessage = CALL;
            d.hIcon = LoadIconW(None, IDI_APPLICATION).unwrap_or_default();
            put(&mut d, &tip);
            let _ = Shell_NotifyIconW(NIM_ADD, &d);
            let _ = tx.send(h.0 as isize);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        });
        Tray(rx.recv().unwrap_or(0))
    }
    /// What it says when the mouse is over it, and whether the camera is switched on.
    pub fn say(&self, tip: &str, hand: bool) {
        HAND.store(hand, SeqCst);
        unsafe {
            let mut d = icon(HWND(self.0 as *mut _));
            d.uFlags = NIF_TIP;
            put(&mut d, tip);
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }
}
fn put(d: &mut NOTIFYICONDATAW, tip: &str) {
    for (o, c) in d.szTip.iter_mut().zip(tip.encode_utf16().take(127)) {
        *o = c;
    }
}
fn icon(h: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, ..Default::default() }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &icon(HWND(self.0 as *mut _)));
        }
    }
}
