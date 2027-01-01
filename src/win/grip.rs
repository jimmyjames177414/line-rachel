//! touches: windows, his hands
//! Notices when he takes the mouse or the keys while she works. Windows tells it about every device, and nothing has to pass
//! through here first, so neither gets slower. It looks only while a task is at work. Of all that it hears only one thing is
//! kept: when his hands last did something.
use super::stop::Stops;
use super::{now_ms, wide, OURS};
use line_core::grip::{Grip, Touch};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, OnceLock};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;

struct Hers {
    /// The keys that talk to her.
    keys: Vec<u32>,
    stops: Arc<Stops>,
}
static HERS: OnceLock<Hers> = OnceLock::new();
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// When his hands last did something. 0: not since this task began.
static LAST: AtomicU64 = AtomicU64::new(0);
/// She is pointing, pressing or typing right now.
static AT_WORK: AtomicBool = AtomicBool::new(false);
const LOOK: u32 = WM_APP + 1;

/// What was felt so far, and the last place of a device that tells places and not ways, such as a remote control.
#[derive(Default)]
struct Felt {
    grip: Grip,
    place: Option<(i32, i32)>,
}
thread_local! { static FELT: RefCell<Felt> = RefCell::default(); }

/// Gets ready. Nothing is looked at before `look(true)`.
pub fn watch(keys: Vec<u32>, stops: Arc<Stops>) -> Result<(), String> {
    HERS.set(Hers { keys, stops }).map_err(|_| "it is watched already")?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let class = wide("TalkItDoneGrip");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(heard), lpszClassName: class.ptr(), ..Default::default() });
        // It is never seen. It is only where Windows sends its news to.
        let w = CreateWindowExW(WINDOW_EX_STYLE(0), class.ptr(), class.ptr(), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None);
        let _ = tx.send(w.as_ref().map(|w| w.0 as isize).map_err(|e| e.message()));
        let mut m = MSG::default();
        while w.is_ok() && GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
    WINDOW.store(rx.recv().unwrap_or_else(|_| Err("it ended at once".into()))?, SeqCst);
    Ok(())
}
/// A task begins or is over. True: Windows does it.
pub fn look(on: bool) -> bool {
    AT_WORK.store(false, SeqCst);
    LAST.store(0, SeqCst);
    let w = WINDOW.load(SeqCst);
    w != 0 && unsafe { SendMessageW(HWND(w as *mut _), LOOK, Some(WPARAM(on as usize)), None) }.0 == 1
}
/// From here on his hands stop her, or they don't any more.
pub fn at_work(on: bool) {
    AT_WORK.store(on, SeqCst);
}
/// For how long his hands have been still.
pub fn still_ms() -> u64 {
    match LAST.load(SeqCst) {
        0 => u64::MAX,
        t => now_ms().saturating_sub(t),
    }
}

/// A mouse (2) and a keyboard (6), as Windows numbers them, also while another window is in front.
unsafe fn ask_for(w: HWND, on: bool) -> bool {
    let one = |usage| RAWINPUTDEVICE { usUsagePage: 1, usUsage: usage, dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE }, hwndTarget: if on { w } else { HWND::default() } };
    RegisterRawInputDevices(&[one(2), one(6)], std::mem::size_of::<RAWINPUTDEVICE>() as u32).is_ok()
}

unsafe extern "system" fn heard(w: HWND, m: u32, a: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        LOOK => {
            FELT.with_borrow_mut(|f| *f = Felt::default());
            return LRESULT(ask_for(w, a.0 == 1) as isize);
        }
        WM_INPUT => {
            if let (Some(t), Some(h)) = (read(HRAWINPUT(l.0 as *mut _)), HERS.get()) {
                let now = now_ms();
                if FELT.with_borrow_mut(|f| f.grip.takes(now, t, &h.keys)) {
                    LAST.store(now, SeqCst);
                    if AT_WORK.swap(false, SeqCst) {
                        h.stops.take_over();
                    }
                }
            }
        }
        _ => {}
    }
    DefWindowProcW(w, m, a, l)
}

/// What his hand did. None: it was this app, or it means nothing, such as a key that comes up again.
unsafe fn read(h: HRAWINPUT) -> Option<Touch> {
    let mut r = RAWINPUT::default();
    let mut n = std::mem::size_of::<RAWINPUT>() as u32;
    let got = GetRawInputData(h, RID_INPUT, Some(&mut r as *mut _ as *mut _), &mut n, std::mem::size_of::<RAWINPUTHEADER>() as u32);
    if got == 0 || got == u32::MAX {
        return None;
    }
    if r.header.dwType == RIM_TYPEKEYBOARD.0 {
        let k = r.data.keyboard;
        let up = k.Flags & RI_KEY_BREAK as u16 != 0;
        // The right one of these has the same number here, and a sign of its own.
        let key = match (k.VKey as u32, k.Flags & RI_KEY_E0 as u16 != 0) {
            (0x11, true) => 0xA3,
            (0x12, true) => 0xA5,
            (v, _) => v,
        };
        return (k.ExtraInformation as usize != OURS && !up).then_some(Touch::Key(key));
    }
    if r.header.dwType != RIM_TYPEMOUSE.0 {
        return None;
    }
    let m = r.data.mouse;
    if m.ulExtraInformation as usize == OURS {
        return None;
    }
    const DOWN_OR_WHEEL: u32 =
        RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN | RI_MOUSE_MIDDLE_BUTTON_DOWN | RI_MOUSE_BUTTON_4_DOWN | RI_MOUSE_BUTTON_5_DOWN | RI_MOUSE_WHEEL | RI_MOUSE_HWHEEL;
    if m.Anonymous.Anonymous.usButtonFlags as u32 & DOWN_OR_WHEEL != 0 {
        return Some(Touch::Button);
    }
    if m.usFlags.0 & MOUSE_MOVE_ABSOLUTE.0 == 0 {
        return Some(Touch::Moved(m.lLastX, m.lLastY));
    }
    // Places go from 0 to 65535 over one screen or over all of them.
    let all = m.usFlags.0 & MOUSE_VIRTUAL_DESKTOP.0 != 0;
    let (w, h) = if all { (SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN) } else { (SM_CXSCREEN, SM_CYSCREEN) };
    let at = ((m.lLastX as i64 * GetSystemMetrics(w) as i64 / 65535) as i32, (m.lLastY as i64 * GetSystemMetrics(h) as i64 / 65535) as i32);
    let was = FELT.with_borrow_mut(|f| f.place.replace(at)).unwrap_or(at);
    Some(Touch::Moved(at.0 - was.0, at.1 - was.1))
}
