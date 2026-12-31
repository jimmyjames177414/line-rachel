//! touches: windows, keys
//! A small box to type into, for when he doesn't want to talk. A short tap on the talk key opens it.
use super::{now_ms, text, wide};
use std::cell::RefCell;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForMonitor;
use windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI;
use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, SetFocus, INPUT, INPUT_MOUSE, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::*;

const BOX: &str = "TalkItDoneType";

thread_local! {
    static OUT: RefCell<Option<Option<String>>> = const { RefCell::new(None) };
}

unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_CLOSE => {
            OUT.with(|o| *o.borrow_mut() = Some(None));
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let dc = HDC(w.0 as *mut _);
            SetTextColor(dc, windows::Win32::Foundation::COLORREF(0x00ff_ffff));
            SetBkColor(dc, windows::Win32::Foundation::COLORREF(0x0014_0c0e));
            LRESULT(GetStockObject(BLACK_BRUSH).0 as isize)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

/// Windows takes the text right before a field for its name, and a screen reader says it. It has no size, so nobody sees it.
unsafe fn label(win: HWND) {
    const NAME: &str = "Type what you want, then press Enter. Escape closes this.";
    let _ = CreateWindowExW(WINDOW_EX_STYLE(0), wide("STATIC").ptr(), wide(NAME).ptr(), WS_CHILD | WS_VISIBLE, 0, 0, 0, 0, Some(win), None, None, None);
}

pub fn close() {
    unsafe {
        if let Ok(h) = FindWindowW(wide(BOX).ptr(), None) {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Waits for Enter or Esc. Then the window he worked in comes back to the front. None: he changed his mind.
pub fn ask() -> Option<String> {
    unsafe {
        let before = GetForegroundWindow();
        let module = GetModuleHandleW(None).ok()?;
        let class = wide(BOX);
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(plain),
            hInstance: module.into(),
            lpszClassName: class.ptr(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            hCursor: LoadCursorW(None, IDC_IBEAM).unwrap_or_default(),
            ..Default::default()
        });
        let m = MonitorFromWindow(before, MONITOR_DEFAULTTOPRIMARY);
        let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(m, &mut i).as_bool() {
            i.rcWork = RECT { left: 0, top: 0, right: 1280, bottom: 720 };
        }
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let k = dx as f32 / 96.0;
        let (w, h) = ((640.0 * k) as i32, (52.0 * k) as i32);
        let (x, y) = ((i.rcWork.left + i.rcWork.right - w) / 2, i.rcWork.bottom - h - (40.0 * k) as i32);
        let win = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, class.ptr(), wide("Talk It Done Desktop").ptr(), WS_POPUP | WS_BORDER, x, y, w, h, None, None, Some(module.into()), None).ok()?;
        label(win);
        let pad = (12.0 * k) as i32;
        let edit = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            wide("EDIT").ptr(),
            None,
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            pad,
            pad,
            w - 2 * pad,
            h - 2 * pad,
            Some(win),
            None,
            Some(module.into()),
            None,
        )
        .ok()?;
        let f = CreateFontW(-(19.0 * k) as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, wide("Segoe UI").ptr());
        SendMessageW(edit, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(1)));
        // Windows only lets a program to the front that had the last input, and the talk key was taken before it got anywhere.
        // An empty mouse event, which moves and presses nothing, counts as such.
        SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], std::mem::size_of::<INPUT>() as i32);
        let _ = ShowWindow(win, SW_SHOW);
        let _ = SetForegroundWindow(win);
        let _ = SetFocus(Some(edit));
        OUT.with(|o| *o.borrow_mut() = None);
        // A box that stays open behind another window would swallow the next thing he types. So it closes with the switch.
        SetTimer(Some(win), 1, 200, None);
        let (since, mut was_in_front) = (now_ms(), false);
        let mut m = MSG::default();
        let mut out = None;
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.message == WM_KEYDOWN && m.wParam.0 == VK_RETURN.0 as usize {
                let mut b = vec![0u16; 2000];
                let n = GetWindowTextW(edit, &mut b).max(0) as usize;
                out = Some(text(&b[..n]));
                break;
            }
            if m.message == WM_KEYDOWN && m.wParam.0 == VK_ESCAPE.0 as usize {
                break;
            }
            if m.message == WM_TIMER {
                let front = GetForegroundWindow() == win;
                was_in_front |= front;
                if !front && (was_in_front || now_ms().saturating_sub(since) > 2000) {
                    break;
                }
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
            if OUT.with(|o| o.borrow_mut().take()).is_some() {
                break;
            }
        }
        // Only if he didn't go to another window by himself.
        let back = GetForegroundWindow() == win;
        let _ = DestroyWindow(win);
        let _ = DeleteObject(f.into());
        if back && !before.is_invalid() {
            let _ = SetForegroundWindow(before);
        }
        out.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::UI::Accessibility::{CUIAutomation8, IUIAutomation};
    #[test]
    fn the_box_has_a_name() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            // Never shown. The fields inside behave as if it were.
            let win = CreateWindowExW(WINDOW_EX_STYLE(0), wide("STATIC").ptr(), None, WS_POPUP, 0, 0, 300, 50, None, None, None, None).unwrap();
            label(win);
            let edit = CreateWindowExW(WINDOW_EX_STYLE(0), wide("EDIT").ptr(), None, WS_CHILD | WS_VISIBLE, 0, 0, 300, 50, Some(win), None, None, None).unwrap();
            tx.send(edit.0 as isize).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        let edit = HWND(rx.recv().unwrap() as *mut _);
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
            let name = uia.ElementFromHandle(edit).unwrap().CurrentName().unwrap().to_string();
            assert_eq!(name, "Type what you want, then press Enter. Escape closes this.");
        }
    }
}
