//! touches: windows, keys, programs, files
//! The stop. A program of its own, so that it works when the app hangs: Esc raises the stop signal at once. If the app is in
//! the middle of sending keys and does not end that within 150 ms, it is closed. Then no key stays held down.
//! Usage: talk-it-done-desktop-stop <process id of the app> <token>. It ends when the app ends.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    windows_main::run();
}

#[cfg(windows)]
mod windows_main {
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};
    use std::sync::OnceLock;
    use talk_it_done_desktop::win::{now_ms, stop::Signal, OURS};
    use windows::Win32::Foundation::{HANDLE, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM};
    use windows::Win32::System::Threading::{GetCurrentThreadId, OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE};
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    const PATIENCE_MS: u64 = 150;
    /// Ctrl+Alt+Shift+Esc: close the app, whatever it says it is doing.
    const CLOSE: u32 = WM_APP + 2;

    struct Shared {
        stop: Signal,
        armed: Signal,
        busy: Signal,
        esc: Signal,
        work: Signal,
    }
    static SHARED: OnceLock<Shared> = OnceLock::new();
    static ME: AtomicU32 = AtomicU32::new(0);
    /// Windows repeats a key that is held. Only the first of those counts.
    static ESC_IS_DOWN: AtomicBool = AtomicBool::new(false);
    static SINCE: AtomicU64 = AtomicU64::new(0);
    /// Which of the keys below he holds down himself. Those are never let go for him.
    static HELD: AtomicU32 = AtomicU32::new(0);
    const LET_GO: [VIRTUAL_KEY; 8] = [VK_LCONTROL, VK_RCONTROL, VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN];

    unsafe extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            if k.dwExtraInfo != OURS {
                if let Some(i) = LET_GO.iter().position(|v| v.0 as u32 == k.vkCode) {
                    if down {
                        HELD.fetch_or(1 << i, SeqCst);
                    } else {
                        HELD.fetch_and(!(1 << i), SeqCst);
                    }
                }
                if k.vkCode == VK_ESCAPE.0 as u32 {
                    let held = HELD.load(SeqCst);
                    let fresh = !ESC_IS_DOWN.swap(down, SeqCst) && down;
                    if down && held & 0b11 != 0 && held & 0b1100 != 0 && held & 0b11_0000 != 0 {
                        let _ = PostThreadMessageW(ME.load(SeqCst), CLOSE, WPARAM(0), LPARAM(0));
                        return LRESULT(1);
                    }
                    if let Some(s) = SHARED.get() {
                        if s.armed.up() {
                            // Every new press, also when the stop is already up: the sending may still hang.
                            if fresh {
                                s.esc.raise();
                                s.stop.raise();
                                SINCE.store(now_ms(), SeqCst);
                                s.work.raise();
                            }
                            return LRESULT(1);
                        }
                    }
                }
            }
        }
        CallNextHookEx(None, code, w, l)
    }

    fn let_go() {
        let mut up = vec![];
        for (i, v) in LET_GO.iter().enumerate() {
            let down = unsafe { GetAsyncKeyState(v.0 as i32) } < 0;
            if down && HELD.load(SeqCst) & (1 << i) == 0 {
                up.push(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *v, wScan: 0, dwFlags: KEYEVENTF_KEYUP, time: 0, dwExtraInfo: OURS } } });
            }
        }
        for (v, flag) in [(VK_LBUTTON, MOUSEEVENTF_LEFTUP), (VK_RBUTTON, MOUSEEVENTF_RIGHTUP)] {
            if unsafe { GetAsyncKeyState(v.0 as i32) } < 0 {
                up.push(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flag, dwExtraInfo: OURS, ..Default::default() } } });
            }
        }
        if !up.is_empty() {
            unsafe {
                SendInput(&up, std::mem::size_of::<INPUT>() as i32);
            }
        }
    }

    /// Waits for the app to end what it is sending, and closes it when it doesn't. This must not happen on the thread that
    /// watches the keys: Windows shows every key the app sends to that thread first, so the app would wait for us and we for it.
    fn guard(s: &'static Shared, app: usize) {
        let app = HANDLE(app as *mut _);
        loop {
            if !s.work.wait(u32::MAX) {
                return;
            }
            s.work.lower();
            // 0: the app itself asked.
            let t0 = match SINCE.swap(0, SeqCst) {
                0 => now_ms(),
                t => t,
            };
            let mut closed = false;
            while s.busy.up() {
                if now_ms().saturating_sub(t0) >= PATIENCE_MS {
                    unsafe {
                        let _ = TerminateProcess(app, 3);
                        WaitForSingleObject(app, 1000);
                    }
                    closed = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let_go();
            if let Ok(p) = std::env::var("TALK_IT_DONE_STOP_LOG") {
                let line = format!("{} {}\n", now_ms().saturating_sub(t0), if closed { "closed" } else { "stopped" });
                use std::io::Write;
                let _ = std::fs::OpenOptions::new().create(true).append(true).open(p).and_then(|mut f| f.write_all(line.as_bytes()));
            }
        }
    }

    pub fn run() {
        let mut args = std::env::args().skip(1);
        let (Some(pid), Some(token)) = (args.next().and_then(|p| p.parse::<u32>().ok()), args.next()) else { return };
        let open = |w| Signal::open(&token, w);
        let (Ok(stop), Ok(armed), Ok(busy), Ok(ready)) = (open("stop"), open("armed"), open("busy"), open("ready")) else { return };
        let (Ok(esc), Ok(work)) = (open("esc"), open("work")) else { return };
        let _ = SHARED.set(Shared { stop, armed, busy, esc, work });
        let Some(s) = SHARED.get() else { return };
        unsafe {
            let Ok(app) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) else { return };
            ME.store(GetCurrentThreadId(), SeqCst);
            let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), None, 0) else { return };
            let handle = app.0 as usize;
            std::thread::spawn(move || guard(s, handle));
            ready.raise();
            let wait: [HANDLE; 1] = [app];
            loop {
                let r = MsgWaitForMultipleObjects(Some(&wait), false, INFINITE_MS, QS_ALLINPUT);
                if r == WAIT_OBJECT_0 {
                    // The app ended, maybe because we closed it. The other thread may still be letting keys go.
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    break;
                }
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == CLOSE {
                        s.stop.raise();
                        let _ = TerminateProcess(app, 4);
                    }
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            let_go();
            let _ = UnhookWindowsHookEx(hook);
        }
    }
    const INFINITE_MS: u32 = u32::MAX;
}
