//! touches: windows, keys, programs, files
//! Only for the tests. `practice <log file>` is a window with fields and buttons that writes down every press.
//! `practice <log file> aware` knows about enlarged screens. Without that Windows enlarges it, as it does with old programs.
//! `practice <log file> quiet` opens without taking the focus. Both can stand there.
//! `practice hang` holds Shift down in the middle of sending and then hangs, as a broken app would.
//! `practice hang-stop` does the same, and another part of it asks for the stop by itself.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    imp::main();
}

#[cfg(windows)]
mod imp {
    use std::sync::OnceLock;
    use talk_it_done_desktop::win::{stop::Stops, wide, OURS};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{GetStockObject, WHITE_BRUSH};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
    use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    static LOG: OnceLock<String> = OnceLock::new();
    const NAMES: [(&str, i32); 7] = [("Bold", 101), ("Save", 102), ("", 103), ("Pay $12", 104), ("Löschen", 105), ("Off", 106), ("Agree", 107)];

    fn note(what: &str) {
        if let Some(p) = LOG.get() {
            use std::io::Write;
            let _ = std::fs::OpenOptions::new().create(true).append(true).open(p).and_then(|mut f| writeln!(f, "{what}"));
        }
    }

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match m {
            WM_COMMAND if l.0 != 0 && (w.0 >> 16) & 0xffff == 0 => {
                let id = (w.0 & 0xffff) as i32;
                if let Some((n, _)) = NAMES.iter().find(|x| x.1 == id) {
                    note(if n.is_empty() { "nameless" } else { n });
                }
                if id == 102 {
                    if let Ok(s) = GetDlgItem(Some(h), 120) {
                        let _ = SetWindowTextW(s, wide("Saved").ptr());
                    }
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, m, w, l),
        }
    }

    pub fn main() {
        let arg = std::env::args().nth(1).unwrap_or_default();
        if arg.starts_with("hang") {
            return hang(arg == "hang-stop");
        }
        let _ = LOG.set(arg);
        let more: Vec<String> = std::env::args().skip(2).collect();
        let (aware, quiet) = (more.iter().any(|m| m == "aware"), more.iter().any(|m| m == "quiet"));
        unsafe {
            if aware {
                let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            }
            let Ok(module) = GetModuleHandleW(None) else { return };
            let class = wide("TalkItDonePractice");
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: module.into(),
                lpszClassName: class.ptr(),
                hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(GetStockObject(WHITE_BRUSH).0),
                ..Default::default()
            });
            let Ok(h) = CreateWindowExW(
                WS_EX_TOPMOST,
                class.ptr(),
                wide("Practice").ptr(),
                WS_OVERLAPPEDWINDOW | if quiet { WINDOW_STYLE(0) } else { WS_VISIBLE },
                60,
                60,
                640,
                460,
                None,
                None,
                Some(module.into()),
                None,
            ) else {
                return;
            };
            let add = |kind: &str, name: &str, style: u32, id: i32, x: i32, y: i32, w: i32, t: i32| {
                let _ = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    wide(kind).ptr(),
                    wide(name).ptr(),
                    WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                    x,
                    y,
                    w,
                    t,
                    Some(h),
                    Some(HMENU(id as isize as *mut _)),
                    Some(module.into()),
                    None,
                );
            };
            // A label right before a field gives it its name.
            add("STATIC", "Letter", 0, 1, 10, 10, 80, 20);
            add("EDIT", "", WS_BORDER.0 | WS_TABSTOP.0 | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32, 110, 10, 32, 600, 150);
            add("STATIC", "Name", 0, 2, 10, 192, 80, 20);
            add("EDIT", "", WS_BORDER.0 | WS_TABSTOP.0 | ES_AUTOHSCROLL as u32, 111, 100, 190, 200, 24);
            add("STATIC", "Password", 0, 3, 10, 224, 80, 20);
            add("EDIT", "", WS_BORDER.0 | WS_TABSTOP.0 | ES_PASSWORD as u32, 112, 100, 222, 200, 24);
            // A field that can hold bold words. Windows keeps that kind in a file of its own.
            let _ = LoadLibraryW(wide("Msftedit.dll").ptr());
            add("STATIC", "Notes", 0, 4, 320, 192, 50, 20);
            add("RICHEDIT50W", "", WS_BORDER.0 | WS_TABSTOP.0 | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32, 113, 380, 190, 230, 70);
            for (i, (n, id)) in NAMES.iter().enumerate() {
                let style = WS_TABSTOP.0 | if *id == 106 { WS_DISABLED.0 } else { 0 } | if *id == 107 { BS_AUTOCHECKBOX as u32 } else { 0 };
                add("BUTTON", n, style, *id, 10 + i as i32 * 86, 270, 80, 30);
            }
            add("STATIC", "Not yet", 0, 120, 10, 330, 300, 20);
            if quiet {
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            } else {
                let _ = SetForegroundWindow(h);
            }
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }

    fn hang(by_itself: bool) {
        let Ok(s) = Stops::start() else { return };
        let s = std::sync::Arc::new(s);
        s.arm();
        if by_itself {
            let s = s.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(400));
                s.stop_now();
            });
        }
        let _ = s.send(|| {
            let k = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_LSHIFT, wScan: 0, dwFlags: KEYBD_EVENT_FLAGS(0), time: 0, dwExtraInfo: OURS } } };
            unsafe {
                SendInput(&[k], std::mem::size_of::<INPUT>() as i32);
            }
            println!("hanging");
            loop {
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
        });
    }
}
