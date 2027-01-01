//! touches: windows
//! The small icon by the clock: type a task, switch the camera and the doors for the Echo and for Claude Code on and off, open
//! the settings, quit.
use super::{typebox, wide, Wide};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Type,
    Hand,
    Echo,
    Claude,
    Settings,
    Quit,
}
static TO: OnceLock<Sender<Pick>> = OnceLock::new();
/// There is a mark beside "Raise a hand to talk".
static HAND: AtomicBool = AtomicBool::new(false);
/// There is one beside "Take requests from an Echo".
static ECHO: AtomicBool = AtomicBool::new(false);
/// And beside "Let Claude Code use this PC".
static CLAUDE: AtomicBool = AtomicBool::new(false);
const CALL: u32 = WM_APP + 9;
/// Setup looks for these three names in `scripts/setup.iss`: the window it asks to quit, the sign that a copy still runs, and
/// the message of a copy that could not start.
const WINDOW: &str = "TalkItDoneTray";
pub const NO_START: &str = "Talk It Done Desktop can't start";
const RUNNING: &str = "talk-it-done-desktop-running";
/// A copy for practice, or a test, may run beside the real one. It has signs and a door of its own.
pub const PRACTICE: &str = if cfg!(test) {
    "-test"
} else if cfg!(feature = "practice") {
    "-practice"
} else {
    ""
};

fn running() -> Wide {
    wide(&format!("{RUNNING}{PRACTICE}"))
}
/// Is there a copy, this one or another?
pub fn app_runs() -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, running().ptr()) }.map(|h| drop(super::Owned(h))).is_ok()
}

/// Marks that a copy runs. Not true: another one does already.
pub fn only_copy() -> bool {
    unsafe {
        let Ok(sign) = CreateMutexW(None, false, running().ptr()) else { return false };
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
            let words = [
                (1, wide("Type a task"), false),
                (4, wide("Raise a hand to talk (camera)"), HAND.load(SeqCst)),
                (5, wide("Take requests from an Echo (Talk It Done)"), ECHO.load(SeqCst)),
                (6, wide("Let Claude Code use this PC"), CLAUDE.load(SeqCst)),
                (2, wide("Settings"), false),
                (3, wide("Quit"), false),
            ];
            for (id, t, on) in &words {
                let _ = AppendMenuW(menu, MF_STRING | if *on { MF_CHECKED } else { MF_UNCHECKED }, *id, t.ptr());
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
                5 => Some(Pick::Echo),
                6 => Some(Pick::Claude),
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
    /// The marks in its menu.
    pub fn mark(&self, hand: bool, echo: bool, claude: bool) {
        HAND.store(hand, SeqCst);
        ECHO.store(echo, SeqCst);
        CLAUDE.store(claude, SeqCst);
    }
    /// What it says when the mouse is over it.
    pub fn say(&self, tip: &str) {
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
