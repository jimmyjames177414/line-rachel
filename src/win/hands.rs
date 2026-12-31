//! touches: windows, screen, keys
//! Presses and types. Right before each press Windows is asked again what is there, and every key goes through `Stops`.
use super::eyes::{front, handle, id_of, key_of, still, Desk, Once, Reader};
use super::{stop::Stops, OURS};
use line_core::deeds::flat;
use line_core::screen::{Item, Role, Window};
use line_core::step::normal_keys;
use line_core::world::Slip;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// So many characters go out between two looks at the stop signal.
const CHUNK: usize = 8;
const CHECK_FOCUS_EVERY: usize = 5;
/// A job that acts gets this long.
const ACT_MS: u64 = 3500;

fn failed(s: &str) -> Slip {
    Slip::Failed(s.to_string())
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    // Keys on the grey block need this mark, or some programs read them as the number pad.
    let grey = matches!(vk, VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_INSERT | VK_DELETE | VK_LWIN);
    let mut f = KEYBD_EVENT_FLAGS(0);
    if up {
        f |= KEYEVENTF_KEYUP;
    }
    if grey {
        f |= KEYEVENTF_EXTENDEDKEY;
    }
    let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: f, time: 0, dwExtraInfo: OURS } } }
}
fn unit(c: u16, up: bool) -> INPUT {
    let f = if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: c, dwFlags: f, time: 0, dwExtraInfo: OURS } } }
}
fn mouse(flags: MOUSE_EVENT_FLAGS, x: i32, y: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: x, dy: y, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: OURS } } }
}
fn send(list: &[INPUT]) -> bool {
    unsafe { SendInput(list, std::mem::size_of::<INPUT>() as i32) as usize == list.len() }
}

/// ctrl+shift+s as key presses: all down, then all up in the other order.
pub fn chord(keys: &str) -> Option<Vec<VIRTUAL_KEY>> {
    let k = normal_keys(keys)?;
    k.split('+')
        .map(|p| {
            Some(match p {
                "ctrl" => VK_CONTROL,
                "alt" => VK_MENU,
                "shift" => VK_SHIFT,
                "win" => VK_LWIN,
                "enter" => VK_RETURN,
                "esc" => VK_ESCAPE,
                "tab" => VK_TAB,
                "space" => VK_SPACE,
                "backspace" => VK_BACK,
                "delete" => VK_DELETE,
                "insert" => VK_INSERT,
                "home" => VK_HOME,
                "end" => VK_END,
                "pageup" => VK_PRIOR,
                "pagedown" => VK_NEXT,
                "up" => VK_UP,
                "down" => VK_DOWN,
                "left" => VK_LEFT,
                "right" => VK_RIGHT,
                p if p.len() == 1 => VIRTUAL_KEY(p.to_ascii_uppercase().as_bytes()[0] as u16),
                p => VIRTUAL_KEY(VK_F1.0 + p.strip_prefix('f')?.parse::<u16>().ok()? - 1),
            })
        })
        .collect()
}
fn tap(chord: &[VIRTUAL_KEY]) -> Vec<INPUT> {
    chord.iter().map(|k| key(*k, false)).chain(chord.iter().rev().map(|k| key(*k, true))).collect()
}

/// How a job that acts can go wrong.
enum Late {
    /// It didn't act, and it never will.
    No(Slip),
    /// It began and didn't come back in time.
    Began,
}

/// Short pieces, and every line break by itself.
fn parts(text: &str) -> Vec<String> {
    let mut out = vec![];
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 {
            out.push("\n".to_string());
        }
        let c: Vec<char> = line.chars().collect();
        out.extend(c.chunks(CHUNK).map(|p| p.iter().collect::<String>()));
    }
    out
}

/// How it went to select a text.
#[derive(Debug, PartialEq, Eq)]
pub enum Picked {
    Yes,
    /// Something else stands there.
    Other,
    /// The field doesn't let me, or he stopped it.
    No,
}

/// Takes the mark away and puts the cursor at the end. A text that stays selected would be gone with his next key.
fn let_go(p: &IUIAutomationTextPattern) {
    unsafe {
        if let Ok(r) = p.DocumentRange() {
            if r.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &r, TextPatternRangeEndpoint_End).is_ok() {
                let _ = r.Select();
            }
        }
    }
}

/// Selects this text at the end of the field. Unless it says yes, nothing is left selected. `off`: is it over?
pub fn select_end(p: &IUIAutomationTextPattern, text: &str, off: impl Fn() -> bool) -> Picked {
    match select(p, text, off) {
        Some(true) => Picked::Yes,
        Some(false) => Picked::Other,
        None => {
            let_go(p);
            Picked::No
        }
    }
}
fn select(p: &IUIAutomationTextPattern, text: &str, off: impl Fn() -> bool) -> Option<bool> {
    let text = flat(text);
    let read = |r: &IUIAutomationTextRange| unsafe { r.GetText(-1) }.ok().map(|t| flat(&t.to_string()));
    unsafe {
        let r = p.DocumentRange().ok()?;
        let long = |r: &IUIAutomationTextRange| read(r).map(|t| t.chars().count());
        let step = |by| r.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, by).ok();
        r.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &r, TextPatternRangeEndpoint_End).ok()?;
        let want = text.chars().count();
        step(-(want as i32))?;
        // Some fields count a line break, or a sign made of several parts, in another way than we do.
        for _ in 0..200 {
            if long(&r)? <= want || step(1)? == 0 {
                break;
            }
        }
        for _ in 0..200 {
            if long(&r)? >= want || step(-1)? == 0 {
                break;
            }
        }
        if want == 0 || read(&r)? != text {
            return Some(false);
        }
        r.Select().ok()?;
        // The same words may stand further up as well, and he may have marked those. So it has to end where the text ends.
        // What comes behind it is read, because a browser gives the same place two different addresses.
        let at_the_end = |s: &IUIAutomationTextRange| {
            let Ok(rest) = p.DocumentRange() else { return false };
            rest.MoveEndpointByRange(TextPatternRangeEndpoint_Start, s, TextPatternRangeEndpoint_End).is_ok() && read(&rest).is_some_and(|t| t.trim_matches('\n').is_empty())
        };
        let selected = || p.GetSelection().ok().filter(|s| s.Length().is_ok_and(|n| n == 1)).and_then(|s| s.GetElement(0).ok());
        // A browser needs a moment until it tells what is selected.
        for _ in 0..30 {
            if off() {
                return None;
            }
            if selected().is_some_and(|s| at_the_end(&s) && read(&s).is_some_and(|t| t == text)) {
                return Some(true);
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        None
    }
}

pub struct Hand {
    pub reader: Arc<Reader>,
    pub stops: Arc<Stops>,
}

impl Hand {
    fn sent(&self, list: Vec<INPUT>) -> Result<(), Slip> {
        if self.stops.send(|| send(&list))? {
            Ok(())
        } else {
            Err(failed("Windows did not take the keys"))
        }
    }

    /// Runs a job that acts. After too long a wait it is called off, or it is known to have begun.
    fn act<R: Send + 'static>(&self, f: impl FnOnce(&mut Desk, &Once) -> Result<R, Slip> + Send + 'static) -> Result<R, Late> {
        let once = Once::default();
        let mine = once.clone();
        match self.reader.run(ACT_MS, move |d| f(d, &mine)) {
            Ok(r) => r.map_err(Late::No),
            Err(e) if once.call_off() => Err(Late::No(Slip::Failed(e))),
            Err(_) => Err(Late::Began),
        }
    }

    pub fn press(&self, item: &Item) -> Result<(), Slip> {
        let stops = self.stops.clone();
        let it = item.clone();
        let r = self.act(move |d, once| {
            let (e, at) = d.again(&it).ok_or(Slip::Changed)?;
            if stops.stopped() || !once.begin() {
                return Err(Slip::Stopped);
            }
            // The program presses its own control where it can. That needs no mouse and can't miss.
            let own = unsafe {
                match it.role {
                    Role::Tick => e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId).ok().map(|p| p.Toggle()),
                    Role::Choice | Role::Tab | Role::Item => e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId).ok().map(|p| p.Select()),
                    Role::Field => Some(e.SetFocus()),
                    _ => e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).ok().map(|p| p.Invoke()),
                }
            };
            match own {
                Some(Ok(())) => Ok(None),
                // Never a second press with the mouse: the first one may have worked all the same.
                Some(Err(_)) => Err(failed("the program reported an error, and the press may still have worked")),
                None => Ok(Some(at)),
            }
        });
        match r {
            // It was pressed, and the program is busy with it: many hold the line until their question is answered.
            Err(Late::Began) => Ok(()),
            Err(Late::No(s)) => Err(s),
            Ok(None) => {
                // Windows' own buttons lose a press that comes right behind another one.
                std::thread::sleep(Duration::from_millis(40));
                Ok(())
            }
            Ok(Some(at)) => self.click(item, at),
        }
    }

    /// With the mouse, for controls that can't press themselves. The pointer goes back to where it was.
    fn click(&self, item: &Item, at: (i32, i32)) -> Result<(), Slip> {
        let it = item.clone();
        let again = self.reader.run(2500, move |d| d.again(&it).map(|x| x.1)).map_err(Slip::Failed)?;
        if again != Some(at) {
            return Err(Slip::Changed);
        }
        let mut was = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut was);
        }
        let (l, t, w, h) =
            unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN).max(2), GetSystemMetrics(SM_CYVIRTUALSCREEN).max(2)) };
        let to = |x: i32, y: i32| (((x - l) as i64 * 65535 + (w as i64 - 1) / 2) / (w as i64 - 1), ((y - t) as i64 * 65535 + (h as i64 - 1) / 2) / (h as i64 - 1));
        let (x, y) = to(at.0, at.1);
        let (bx, by) = to(was.x, was.y);
        let go = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
        self.sent(vec![mouse(go, x as i32, y as i32), mouse(MOUSEEVENTF_LEFTDOWN, 0, 0), mouse(MOUSEEVENTF_LEFTUP, 0, 0)])?;
        std::thread::sleep(Duration::from_millis(30));
        let _ = self.sent(vec![mouse(go, bx as i32, by as i32)]);
        Ok(())
    }

    /// The cursor must be in this control, in this window.
    fn focus_is(&self, window: u64, k: &str) -> bool {
        let k = k.to_string();
        id_of(front()) == window && self.reader.run(2000, move |d| d.focus_key().is_some_and(|e| d.within(&e, &k))).unwrap_or(false)
    }

    /// Puts the cursor into the field and waits until it is there. Gives the window.
    fn enter(&self, item: &Item) -> Result<u64, Slip> {
        let it = item.clone();
        let window = self.act(move |d, once| {
            let (e, _) = d.again(&it).ok_or(Slip::Changed)?;
            if !once.begin() {
                return Err(Slip::Stopped);
            }
            unsafe { e.SetFocus() }.map_err(|_| failed("the field did not take the cursor"))?;
            Ok(d.window)
        });
        let window = window.map_err(|l| match l {
            Late::No(s) => s,
            Late::Began => failed("the field did not take the cursor"),
        })?;
        for _ in 0..10 {
            if self.focus_is(window, &item.key) {
                return Ok(window);
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        Err(failed("the field did not take the cursor"))
    }

    pub fn type_text(&self, item: &Item, text: &str, replace: bool) -> Result<(), Slip> {
        let window = self.enter(item)?;
        if replace {
            // Ctrl+A is unknown to plain Windows fields. Start and end work everywhere.
            let ctrl = item.multiline;
            self.sent(tap(&if ctrl { vec![VK_CONTROL, VK_HOME] } else { vec![VK_HOME] }))?;
            self.sent(tap(&if ctrl { vec![VK_CONTROL, VK_SHIFT, VK_END] } else { vec![VK_SHIFT, VK_END] }))?;
        } else {
            // Behind what is already there.
            self.sent(tap(&if item.multiline { vec![VK_CONTROL, VK_END] } else { vec![VK_END] }))?;
        }
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let lost = || failed("the cursor went somewhere else while I was typing, so part of the text may be missing");
        for (n, part) in parts(&text).into_iter().enumerate() {
            // In a wrong window Enter could send or confirm, so before each one the cursor is looked up.
            let whole = part == "\n" || n % CHECK_FOCUS_EVERY == 0;
            if id_of(front()) != window || whole && !self.focus_is(window, &item.key) {
                return Err(lost());
            }
            let mut list = vec![];
            for c in part.chars() {
                match c {
                    '\n' => list.extend(tap(&[VK_RETURN])),
                    '\t' => list.extend([unit(9, false), unit(9, true)]),
                    c => {
                        let mut b = [0u16; 2];
                        for u in c.encode_utf16(&mut b) {
                            list.extend([unit(*u, false), unit(*u, true)]);
                        }
                    }
                }
            }
            self.sent(list)?;
            std::thread::sleep(Duration::from_millis(6));
        }
        Ok(())
    }

    /// Takes this text away from the end of the field, and only when it stands there exactly. The program itself says what is
    /// selected before the one key goes out.
    pub fn take_out(&self, item: &Item, text: &str) -> Result<(), Slip> {
        let window = self.enter(item)?;
        let (it, text, stops) = (item.clone(), text.to_string(), self.stops.clone());
        let r = self.act(move |d, once| {
            let from = Instant::now();
            let (e, _) = d.again(&it).ok_or(Slip::Changed)?;
            let p = unsafe { e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }.map_err(|_| failed("this field doesn't let me select its text"))?;
            if !once.begin() {
                return Err(Slip::Stopped);
            }
            // Whoever waits for this gives up after a while. Then nobody would press Delete, and nobody would take the mark away.
            let off = || stops.stopped() || from.elapsed().as_millis() as u64 > ACT_MS - 300;
            match select_end(&p, &text, off) {
                Picked::Yes if off() => {
                    let_go(&p);
                    Err(failed("the field did not answer in time"))
                }
                Picked::Yes => Ok(()),
                Picked::Other => Err(Slip::Changed),
                Picked::No if stops.stopped() => Err(Slip::Stopped),
                Picked::No => Err(failed("this field doesn't let me select its text")),
            }
        });
        r.map_err(|l| match l {
            Late::No(s) => s,
            Late::Began => failed("the field did not answer in time"),
        })?;
        let r = if self.focus_is(window, &item.key) { self.sent(tap(&[VK_DELETE])) } else { Err(Slip::Changed) };
        if r.is_err() {
            let key = item.key.clone();
            let _ = self.reader.run(1500, move |d| {
                if let Some(p) = d.known.get(&key).and_then(|e| unsafe { e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }.ok()) {
                    let_go(&p);
                }
            });
        }
        r
    }

    /// Brings an open window to the front, also one that is minimised.
    pub fn bring(&self, w: &Window) -> Result<(), Slip> {
        let h = handle(w.id);
        if !still(h, w) {
            return Err(Slip::Changed);
        }
        if unsafe { IsHungAppWindow(h) }.as_bool() {
            return Err(failed("that program doesn't answer right now"));
        }
        // Windows only lets a program do that which had the last input. An empty mouse event moves and presses nothing.
        self.sent(vec![mouse(MOUSE_EVENT_FLAGS(0), 0, 0)])?;
        // Its own question stands before a window that waits for an answer.
        let top = unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindowAsync(h, SW_RESTORE);
            }
            let top = GetLastActivePopup(h);
            if IsWindowVisible(top).as_bool() {
                top
            } else {
                h
            }
        };
        for n in 0..40 {
            if self.stops.stopped() {
                return Err(Slip::Stopped);
            }
            if n % 10 == 0 {
                let _ = unsafe { SetForegroundWindow(top) };
            }
            if [h, top].contains(&front()) && !unsafe { IsIconic(h) }.as_bool() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err(failed("Windows did not let that window come to the front"))
    }

    pub fn keys(&self, window: u64, focus: Option<&Item>, keys: &str) -> Result<(), Slip> {
        let c = chord(keys).ok_or_else(|| failed("I don't know that key"))?;
        if id_of(front()) != window || focus.is_some_and(|f| !self.focus_is(window, &f.key)) {
            return Err(Slip::Changed);
        }
        self.sent(tap(&c))
    }

    pub fn scroll(&self, item: &Item, down: bool) -> Result<(), Slip> {
        let stops = self.stops.clone();
        let it = item.clone();
        let r = self.act(move |d, once| unsafe {
            let e = d.known.get(&it.key).ok_or(Slip::Changed)?.clone();
            if key_of(&e).as_deref() != Some(it.key.as_str()) {
                return Err(Slip::Changed);
            }
            let walk = d.uia.RawViewWalker().map_err(|_| failed("it can't be scrolled"))?;
            let mut at = Some(e);
            for _ in 0..12 {
                let Some(x) = at else { break };
                if let Ok(p) = x.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId) {
                    if p.CurrentVerticallyScrollable().is_ok_and(|b| b.as_bool()) {
                        let by = if down { ScrollAmount_LargeIncrement } else { ScrollAmount_LargeDecrement };
                        return if stops.stopped() || !once.begin() { Err(Slip::Stopped) } else { p.Scroll(ScrollAmount_NoAmount, by).map_err(|_| failed("it can't be scrolled")) };
                    }
                }
                at = walk.GetParentElement(&x).ok();
            }
            Err(failed("nothing here can be scrolled"))
        });
        match r {
            Ok(()) | Err(Late::Began) => Ok(()),
            Err(Late::No(s)) => Err(s),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_line_break_goes_out_alone() {
        assert_eq!(parts("Dear Anna,\n\nHi"), ["Dear Ann", "a,", "\n", "\n", "Hi"]);
        assert_eq!(parts("\nx\n"), ["\n", "x", "\n"]);
    }
    /// Windows that nobody sees: the text is selected by the fields themselves, and no key is pressed.
    #[test]
    fn exactly_the_end_is_selected() {
        use crate::win::wide;
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
        use windows::Win32::System::LibraryLoader::LoadLibraryW;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            LoadLibraryW(wide("Msftedit.dll").ptr()).unwrap();
            let many = WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL) as u32);
            let make = |kind: &str, style, on: Option<HWND>| CreateWindowExW(WINDOW_EX_STYLE(0), wide(kind).ptr(), None, style, 0, 0, 300, 200, on, None, None, None).unwrap();
            let top = make("STATIC", WS_POPUP, None);
            let all = [("EDIT", WS_CHILD), ("EDIT", WS_CHILD | many), ("RICHEDIT50W", WS_CHILD | many)].map(|(k, s)| make(k, s, Some(top)).0 as isize);
            tx.send(all).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        let fields = rx.recv().unwrap();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
            for (n, h) in fields.into_iter().enumerate() {
                let h = HWND(h as *mut _);
                let p: IUIAutomationTextPattern = uia.ElementFromHandle(h).unwrap().GetCurrentPatternAs(UIA_TextPatternId).unwrap();
                // Before, typed, and whether it is found at the end.
                for (all, end, ok) in [
                    ("Dear Anna, hello", "hello", true),
                    ("hello", "hello", true),
                    ("Grüße, 你好 and 😀", "你好 and 😀", true),
                    ("family 👨‍👩‍👧 and é", " 👨‍👩‍👧 and é", true),
                    ("one\r\ntwo\r\n\r\nthree", "\ntwo\n\nthree", n > 0),
                    ("hello hello", "hello", true),
                    ("hello!", "hello", false),
                    ("Hello", "hello", false),
                    ("lo", "hello", false),
                    ("", "hello", false),
                    ("hello", "", false),
                ] {
                    if n == 0 && all.contains('\n') {
                        continue; // a field with one line
                    }
                    SendMessageW(h, WM_SETTEXT, None, Some(LPARAM(wide(all).ptr().0 as isize)));
                    let got = select_end(&p, end, || false) == Picked::Yes;
                    assert_eq!(got, ok, "field {n}: {end:?} in {all:?}");
                    if ok {
                        // The field itself says where the selection begins and ends.
                        let (mut from, mut to) = (0u32, 0u32);
                        SendMessageW(h, 0xB0, Some(WPARAM(&mut from as *mut _ as usize)), Some(LPARAM(&mut to as *mut _ as isize)));
                        let units = |s: &str| if n == 2 { flat(s) } else { s.replace('\n', "\r\n").replace("\r\r", "\r") }.encode_utf16().count() as u32;
                        assert_eq!((from, to), (units(all) - units(end), units(all)), "field {n}: {end:?} in {all:?}");
                    }
                }
            }
        }
    }
    #[test]
    fn chords() {
        assert_eq!(chord("ctrl+shift+s"), Some(vec![VK_CONTROL, VK_SHIFT, VIRTUAL_KEY(b'S' as u16)]));
        assert_eq!(chord("f12"), Some(vec![VK_F12]));
        assert_eq!(chord("nonsense"), None);
        let t = tap(&[VK_CONTROL, VK_RETURN]);
        assert_eq!(t.len(), 4);
        assert!(unsafe { t[3].Anonymous.ki.dwFlags.contains(KEYEVENTF_KEYUP) && t[3].Anonymous.ki.wVk == VK_CONTROL && t.iter().all(|i| i.Anonymous.ki.dwExtraInfo == OURS) });
    }
}
