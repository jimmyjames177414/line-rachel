//! touches: windows, keys
//! Watches the talk key. Only a real press counts as a yes: keys made by a program, this one included, are marked by Windows.
use super::{now_ms, OURS};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Talk {
    Down,
    /// It was held this long, in milliseconds.
    Up(u64),
}

struct Watch {
    key: u32,
    to: Sender<Talk>,
}
static WATCH: OnceLock<Watch> = OnceLock::new();
/// When the key went down, 0 when it is up. `REAL` only follows a finger.
static DOWN: AtomicU64 = AtomicU64::new(0);
static REAL: AtomicU64 = AtomicU64::new(0);

/// A yes needs a finger on the key: not a key press made by software.
pub fn by_a_finger(flags: KBDLLHOOKSTRUCT_FLAGS, extra: usize) -> bool {
    flags.0 & (LLKHF_INJECTED.0 | LLKHF_LOWER_IL_INJECTED.0) == 0 && extra != OURS
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if let Some(watch) = WATCH.get().filter(|x| x.key == k.vkCode && k.dwExtraInfo != OURS) {
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            if down {
                if DOWN.compare_exchange(0, now_ms(), SeqCst, SeqCst).is_ok() {
                    let _ = watch.to.send(Talk::Down);
                }
                if by_a_finger(k.flags, k.dwExtraInfo) {
                    let _ = REAL.compare_exchange(0, now_ms(), SeqCst, SeqCst);
                }
            } else {
                REAL.store(0, SeqCst);
                let since = DOWN.swap(0, SeqCst);
                if since != 0 {
                    let _ = watch.to.send(Talk::Up(now_ms().saturating_sub(since)));
                }
            }
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, w, l)
}

/// How long a finger has been on the key.
pub fn held_ms() -> u64 {
    match REAL.load(SeqCst) {
        0 => 0,
        t => now_ms().saturating_sub(t),
    }
}
/// When the finger that is on the key now came down. 0: there is none.
pub fn since() -> u64 {
    REAL.load(SeqCst)
}
pub fn is_down() -> bool {
    DOWN.load(SeqCst) != 0
}

pub fn watch(key: u32, to: Sender<Talk>) -> Result<(), String> {
    WATCH.set(Watch { key, to }).map_err(|_| "the talk key is already watched")?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0);
        let _ = tx.send(h.is_ok());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    });
    rx.recv().ok().filter(|ok| *ok).map(|_| ()).ok_or_else(|| "Windows did not let me watch the talk key".into())
}

/// "F9" and so on, as Windows counts them. Letters and digits are refused: he needs those to write.
pub fn code_of(name: &str) -> Option<u32> {
    let n = name.trim().to_uppercase();
    match n.as_str() {
        "PAUSE" => Some(0x13),
        "SCROLL LOCK" => Some(0x91),
        "RIGHT CTRL" => Some(0xA3),
        "RIGHT ALT" => Some(0xA5),
        _ => n.strip_prefix('F').and_then(|d| d.parse::<u32>().ok()).filter(|d| (1..=24).contains(d)).map(|d| 0x6F + d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn software_cannot_say_yes() {
        assert!(by_a_finger(KBDLLHOOKSTRUCT_FLAGS(0), 0));
        assert!(!by_a_finger(LLKHF_INJECTED, 0));
        assert!(!by_a_finger(LLKHF_LOWER_IL_INJECTED, 0));
        assert!(!by_a_finger(KBDLLHOOKSTRUCT_FLAGS(0), OURS));
    }
    #[test]
    fn key_names() {
        assert_eq!(code_of("f9"), Some(0x78));
        assert_eq!(code_of("A"), None);
        assert_eq!(code_of("F99"), None);
    }
}
