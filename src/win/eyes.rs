//! touches: windows, screen
//! Reads the window in front, or another open one, through UI Automation, the service screen readers use. It runs on a thread of its own, so a
//! program that does not answer can't hang the app.
use super::shot::{self, Shot};
use super::{now_ms, text, Owned};
use line_core::gate::looks_secret;
use line_core::screen::{hidden_between, in_view, is_browser, page_of, Item, Listed, Role, Screen, Stands, Window, MOST_VALUE, WINDOWS_CUTS};
use line_core::world::Picture;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{Interface, BSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, MonitorFromWindow, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const MOST_FOUND: i32 = 4000;
/// So many controls to press, and so many plain texts. A window that is only read gives more texts.
const TO_USE: (usize, usize) = (120, 60);
const TO_READ: (usize, usize) = (120, 600);
/// For a picture everything has to be looked through that could be private.
const TO_HIDE: (usize, usize) = (usize::MAX, usize::MAX);

/// What lives on the reading thread.
pub struct Desk {
    pub uia: IUIAutomation,
    /// The controls of the last list, by their key.
    pub known: HashMap<String, IUIAutomationElement>,
    pub window: u64,
}

type Job = Box<dyn FnOnce(&mut Desk) + Send>;

/// For a job that does something. It begins, or it is called off because nobody waits for it any more. Never both:
/// otherwise a slow program could be pressed long after the app had given up on it.
#[derive(Clone, Default)]
pub struct Once(Arc<AtomicBool>);
impl Once {
    /// The job asks right before it acts. False: leave it.
    pub fn begin(&self) -> bool {
        self.first()
    }
    /// The one who waited gives up. False: too late, it began.
    pub fn call_off(&self) -> bool {
        self.first()
    }
    fn first(&self) -> bool {
        !self.0.swap(true, SeqCst)
    }
}

/// Hands work to the reading thread and waits a limited time. A thread that hangs is left behind and replaced.
pub struct Reader(Mutex<Option<Sender<Job>>>);

impl Default for Reader {
    fn default() -> Self {
        Reader(Mutex::new(None))
    }
}

impl Reader {
    fn start() -> Sender<Job> {
        let (tx, rx) = channel::<Job>();
        std::thread::Builder::new()
            .name("reader".into())
            .spawn(move || unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) else { return };
                if let Ok(two) = uia.cast::<IUIAutomation2>() {
                    let _ = two.SetConnectionTimeout(1500);
                    let _ = two.SetTransactionTimeout(3000);
                }
                let mut desk = Desk { uia, known: HashMap::new(), window: 0 };
                for job in rx {
                    job(&mut desk);
                }
            })
            .ok();
        tx
    }
    pub fn run<R: Send + 'static>(&self, ms: u64, f: impl FnOnce(&mut Desk) -> R + Send + 'static) -> Result<R, String> {
        let (tx, rx) = channel();
        let job: Job = Box::new(move |d| {
            let _ = tx.send(f(d));
        });
        {
            let mut slot = self.0.lock().map_err(|_| "the reader broke")?;
            let sender = slot.get_or_insert_with(Self::start);
            if sender.send(job).is_err() {
                *slot = None;
                return Err("the reader could not start".into());
            }
        }
        match rx.recv_timeout(Duration::from_millis(ms)) {
            Ok(r) => Ok(r),
            Err(e) => {
                if let Ok(mut slot) = self.0.lock() {
                    *slot = None;
                }
                Err(if e == RecvTimeoutError::Timeout { "the program did not answer in time".into() } else { "the reader broke".into() })
            }
        }
    }
}

pub fn front() -> HWND {
    unsafe { GetForegroundWindow() }
}
pub fn id_of(h: HWND) -> u64 {
    h.0 as usize as u64
}
pub fn handle(id: u64) -> HWND {
    HWND(id as usize as *mut _)
}

pub fn title_of(h: HWND) -> String {
    let mut b = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, &mut b) }.max(0) as usize;
    text(&b[..n])
}

/// Where the file of this program lies. Empty: Windows doesn't tell.
pub(super) fn path_of(pid: u32) -> String {
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.map(|p| path(&Owned(p))).unwrap_or_default()
}
fn path(p: &Owned) -> String {
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    match unsafe { QueryFullProcessImageNameW(p.0, PROCESS_NAME_WIN32, windows::core::PWSTR(b.as_mut_ptr()), &mut n) } {
        Ok(()) => text(&b[..n as usize]),
        Err(_) => String::new(),
    }
}

/// The program's file name and whether it has more rights than we do. No answer counts as more rights.
pub(super) fn program(pid: u32) -> (String, bool) {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return (String::new(), true) };
        let p = Owned(p);
        let path = path(&p);
        let name = path.rsplit('\\').next().unwrap_or("").to_lowercase();
        let name = name.strip_suffix(".exe").unwrap_or(&name).to_string();
        let admin = |h| -> Option<bool> {
            let mut t = Default::default();
            OpenProcessToken(h, TOKEN_QUERY, &mut t).ok()?;
            let t = Owned(t);
            let mut e = TOKEN_ELEVATION::default();
            let mut got = 0;
            GetTokenInformation(t.0, TokenElevation, Some(&mut e as *mut _ as *mut _), std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut got).ok()?;
            Some(e.TokenIsElevated != 0)
        };
        let ours = admin(GetCurrentProcess()).unwrap_or(false);
        (name, !ours && admin(p.0).unwrap_or(true))
    }
}

pub fn window_of(h: HWND) -> Window {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    let (mut app, elevated) = program(pid);
    if app == "applicationframehost" {
        // A Store app sits in a frame of Windows. Its own process owns a child window.
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
            let out = &mut *(l.0 as *mut (u32, u32));
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid != out.0 {
                out.1 = pid;
                return false.into();
            }
            true.into()
        }
        let mut found = (pid, 0u32);
        unsafe {
            let _ = EnumChildWindows(Some(h), Some(each), LPARAM(&mut found as *mut _ as isize));
        }
        if found.1 != 0 {
            app = program(found.1).0;
        }
    }
    Window { id: id_of(h), title: title_of(h), app, page: None, elevated }
}

pub fn key_of(e: &IUIAutomationElement) -> Option<String> {
    unsafe {
        let a = e.GetRuntimeId().ok()?;
        if a.is_null() {
            return None;
        }
        let r = (|| {
            use windows::Win32::System::Ole::{SafeArrayAccessData, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData};
            let (lo, hi) = (SafeArrayGetLBound(a, 1).ok()?, SafeArrayGetUBound(a, 1).ok()?);
            let mut p = std::ptr::null_mut();
            SafeArrayAccessData(a, &mut p).ok()?;
            let ids = std::slice::from_raw_parts(p as *const i32, (hi - lo + 1).max(0) as usize).iter().map(|i| format!("{i:x}")).collect::<Vec<_>>().join(".");
            let _ = SafeArrayUnaccessData(a);
            Some(ids)
        })();
        let _ = windows::Win32::System::Ole::SafeArrayDestroy(a);
        r
    }
}

fn say(b: BSTR) -> String {
    String::from_utf16_lossy(&b)
}
fn yes(v: windows::core::Result<VARIANT>) -> bool {
    v.ok().and_then(|v| bool::try_from(&v).ok()).unwrap_or(false)
}
fn words(v: windows::core::Result<VARIANT>) -> String {
    v.ok().and_then(|v| BSTR::try_from(&v).ok()).map(say).unwrap_or_default()
}
fn number(v: windows::core::Result<VARIANT>) -> Option<i32> {
    v.ok().and_then(|v| i32::try_from(&v).ok())
}

#[allow(non_upper_case_globals)]
pub fn role_of(t: UIA_CONTROLTYPE_ID) -> Role {
    match t {
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => Role::Button,
        UIA_EditControlTypeId | UIA_DocumentControlTypeId | UIA_ComboBoxControlTypeId | UIA_SpinnerControlTypeId => Role::Field,
        UIA_CheckBoxControlTypeId => Role::Tick,
        UIA_RadioButtonControlTypeId => Role::Choice,
        UIA_HyperlinkControlTypeId => Role::Link,
        UIA_ListItemControlTypeId | UIA_TreeItemControlTypeId | UIA_DataItemControlTypeId => Role::Item,
        UIA_TabItemControlTypeId => Role::Tab,
        UIA_MenuItemControlTypeId => Role::Menu,
        UIA_SliderControlTypeId => Role::Slider,
        UIA_TextControlTypeId => Role::Text,
        _ => Role::Other,
    }
}

/// Can text in this field be bold, large or a heading? Of the ones with many lines only the simple kinds of Windows can't.
/// What isn't known counts as yes: then an old text is never typed over it again.
fn holds_formatting(multiline: bool, class: &str) -> bool {
    let c = class.to_lowercase();
    c.contains("rich") || multiline && !(c == "edit" || c.contains(".edit.") || c == "textbox")
}

/// The part of a long text that can be seen right now.
fn in_sight(e: &IUIAutomationElement) -> Option<String> {
    unsafe {
        let p: IUIAutomationTextPattern = e.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let parts = p.GetVisibleRanges().ok()?;
        let all: windows::core::Result<Vec<String>> = (0..parts.Length().ok()?).map(|n| parts.GetElement(n)?.GetText(MOST_VALUE as i32).map(say)).collect();
        Some(all.ok()?.join("\n")).filter(|t| !t.trim().is_empty())
    }
}

/// The text of an editor that has no plain value.
fn long_text(e: &IUIAutomationElement) -> Option<String> {
    unsafe {
        let p: IUIAutomationTextPattern = e.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        Some(say(p.DocumentRange().ok()?.GetText(MOST_VALUE as i32).ok()?))
    }
}

impl Desk {
    pub fn list(&mut self) -> Result<Screen, String> {
        let h = front();
        if h.is_invalid() {
            return Err("there is no window in front".into());
        }
        if ours(h) {
            return Err("my own window is in front".into());
        }
        if kept_out(h) {
            return Err(KEPT_OUT.into());
        }
        let mut w = window_of(h);
        self.known.clear();
        self.window = w.id;
        let items = unsafe { self.collect(h, &mut w, TO_USE) }.map_err(|e| format!("Windows says: {}", e.message()))?;
        // What changed under us while reading is not worth showing.
        if front() != h {
            return Err("another window came to the front".into());
        }
        let cut = items.1;
        Ok(Screen { window: w, items: items.0, cut }.without_private_tabs())
    }

    /// A window that needn't be in front. The hands keep to the list of the front one, so nothing here can be pressed.
    pub fn read(&mut self, id: u64) -> Result<Screen, String> {
        self.all_of(id, TO_READ).map(Screen::without_private_tabs)
    }

    fn all_of(&mut self, id: u64, most: (usize, usize)) -> Result<Screen, String> {
        let h = handle(id);
        if kept_out(h) {
            return Err(KEPT_OUT.into());
        }
        let mut w = window_of(h);
        let known = std::mem::take(&mut self.known);
        let items = unsafe { self.collect(h, &mut w, most) };
        self.known = known;
        let (items, cut) = items.map_err(|e| format!("Windows says: {}", e.message()))?;
        Ok(Screen { window: w, items, cut })
    }

    /// The picture comes between two readings that look for what is private, and is only used when both say the same.
    pub fn shot(&mut self, id: u64) -> Result<Shot, String> {
        let mut before = self.all_of(id, TO_HIDE)?;
        let mut why = "";
        for _ in 0..4 {
            let mut shot = shot::of(handle(id))?;
            let after = self.all_of(id, TO_HIDE)?;
            match hidden_between(&before, &after) {
                Ok(_) if shot.empty() => return Err("it came out empty. The program may keep itself out of pictures, or draw nothing while other windows cover it".into()),
                Ok(places) => return shot.hide(&places).map(|_| shot),
                Err(e) => why = e,
            }
            before = after;
            std::thread::sleep(Duration::from_millis(150));
        }
        Err(why.into())
    }

    /// The address a browser window shows, without reading the page.
    pub fn page(&self, id: u64) -> Option<String> {
        if kept_out(handle(id)) {
            return None;
        }
        unsafe {
            let ask = self.uia.CreateCacheRequest().ok()?;
            ask.AddProperty(UIA_ValueValuePropertyId).ok()?;
            let kind = self.uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_DocumentControlTypeId.0)).ok()?;
            // The pages of other tabs are off the screen.
            let shown = self.uia.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false)).ok()?;
            let both = self.uia.CreateAndCondition(&shown, &kind).ok()?;
            let all = self.uia.ElementFromHandle(handle(id)).ok()?.FindAllBuildCache(TreeScope_Descendants, &both, &ask).ok()?;
            let urls: Vec<String> = (0..all.Length().ok()?).filter_map(|i| all.GetElement(i).ok()).map(|e| words(e.GetCachedPropertyValue(UIA_ValueValuePropertyId))).collect();
            page_of(&urls)
        }
    }

    unsafe fn collect(&mut self, h: HWND, w: &mut Window, most: (usize, usize)) -> windows::core::Result<(Vec<Item>, bool)> {
        let root = self.uia.ElementFromHandle(h)?;
        let ask = self.uia.CreateCacheRequest()?;
        for p in [
            UIA_NamePropertyId,
            UIA_ControlTypePropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_IsEnabledPropertyId,
            UIA_HasKeyboardFocusPropertyId,
            UIA_IsPasswordPropertyId,
            UIA_IsKeyboardFocusablePropertyId,
            UIA_NativeWindowHandlePropertyId,
            UIA_AriaPropertiesPropertyId,
            UIA_IsInvokePatternAvailablePropertyId,
            UIA_IsValuePatternAvailablePropertyId,
            UIA_ValueValuePropertyId,
            UIA_IsTogglePatternAvailablePropertyId,
            UIA_ToggleToggleStatePropertyId,
            UIA_IsSelectionItemPatternAvailablePropertyId,
            UIA_SelectionItemIsSelectedPropertyId,
            UIA_IsTextPatternAvailablePropertyId,
            UIA_HelpTextPropertyId,
            UIA_RuntimeIdPropertyId,
            UIA_ClassNamePropertyId,
        ] {
            ask.AddProperty(p)?;
        }
        let shown = self.uia.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?;
        let control = self.uia.CreatePropertyCondition(UIA_IsControlElementPropertyId, &VARIANT::from(true))?;
        let both = self.uia.CreateAndCondition(&shown, &control)?;
        let found = root.FindAllBuildCache(TreeScope_Descendants, &both, &ask)?;
        let all = found.Length()?;
        let browser = is_browser(&w.app);
        // Nothing is left out because it is no use to the AI.
        let all_of_it = most == TO_HIDE;
        let (mut acts, mut texts, mut n, mut cut) = (0usize, 0usize, 0u32, all > MOST_FOUND);
        let mut out: Vec<Item> = vec![];
        let mut pages: Vec<String> = vec![];
        let mut last_name = String::new();
        for i in 0..all.min(MOST_FOUND) {
            let e = found.GetElement(i)?;
            let kind = e.CachedControlType()?;
            let get = |p| e.GetCachedPropertyValue(p);
            if browser && kind == UIA_DocumentControlTypeId {
                pages.push(words(get(UIA_ValueValuePropertyId)));
                continue;
            }
            let invoke = yes(get(UIA_IsInvokePatternAvailablePropertyId));
            let role = role_of(kind);
            let password = yes(get(UIA_IsPasswordPropertyId));
            if role == Role::Other && !invoke && !password {
                continue;
            }
            let r: RECT = e.CachedBoundingRectangle()?;
            let area = (r.left, r.top, r.right - r.left, r.bottom - r.top);
            if area.2 <= 1 || area.3 <= 1 {
                continue;
            }
            let mut name = say(e.CachedName()?);
            if name.trim().is_empty() && role != Role::Text {
                // The hint that shows when the mouse rests on it. It names icon buttons.
                name = words(get(UIA_HelpTextPropertyId));
            }
            let name = name.trim().to_string();
            if role == Role::Text && (name.is_empty() || name == last_name) && !all_of_it {
                continue;
            }
            if role == Role::Text {
                if texts >= most.1 {
                    cut = true;
                    continue;
                }
                texts += 1;
            } else {
                if acts >= most.0 {
                    cut = true;
                    continue;
                }
                acts += 1;
            }
            let Some(key) = key_of(&e).or(all_of_it.then(String::new)) else { continue };
            let on = if yes(get(UIA_IsTogglePatternAvailablePropertyId)) {
                number(get(UIA_ToggleToggleStatePropertyId)).map(|s| s == ToggleState_On.0)
            } else if matches!(role, Role::Choice | Role::Tab | Role::Item) && yes(get(UIA_IsSelectionItemPatternAvailablePropertyId)) {
                Some(yes(get(UIA_SelectionItemIsSelectedPropertyId)))
            } else {
                None
            };
            let mut value: Option<String> = if password || role == Role::Text {
                None
            } else if yes(get(UIA_IsValuePatternAvailablePropertyId)) {
                let v = words(get(UIA_ValueValuePropertyId));
                // It may be cut there. The other way to read a field gives more.
                let more = if role == Role::Field && v.encode_utf16().count() == WINDOWS_CUTS { long_text(&e) } else { None };
                Some(more.filter(|m| m.len() > v.len()).unwrap_or(v))
            } else if role == Role::Field && yes(get(UIA_IsTextPatternAvailablePropertyId)) {
                long_text(&e)
            } else {
                None
            }
            .map(|v| v.chars().take(MOST_VALUE).collect());
            // What he sees of a long text may lie far below its beginning. A terminal has nothing but such a text.
            let long = matches!(role, Role::Field | Role::Text) && yes(get(UIA_IsTextPatternAvailablePropertyId));
            if all_of_it && long && !password && !value.as_deref().is_some_and(looks_secret) {
                value = in_sight(&e).or(value);
            }
            let hwnd = HWND(e.CachedNativeWindowHandle()?.0);
            let multiline = kind == UIA_DocumentControlTypeId
                || words(get(UIA_AriaPropertiesPropertyId)).contains("multiline=true")
                || (kind == UIA_EditControlTypeId && !hwnd.is_invalid() && GetWindowLongW(hwnd, GWL_STYLE) & ES_MULTILINE != 0);
            let rich = holds_formatting(multiline, &say(e.CachedClassName()?));
            n += 1;
            last_name = name.clone();
            out.push(Item { n, key: key.clone(), role, name, value, on, enabled: e.CachedIsEnabled()?.as_bool(), focused: e.CachedHasKeyboardFocus()?.as_bool(), password, multiline, rich, area });
            self.known.insert(key, e);
        }
        w.page = page_of(&pages);
        Ok((out, cut))
    }

    /// Is this still the same control, still in front, and really under this point? Gives the element and the point.
    pub fn again(&self, item: &Item) -> Option<(IUIAutomationElement, (i32, i32))> {
        unsafe {
            if id_of(front()) != self.window {
                return None;
            }
            let e = self.known.get(&item.key)?;
            if key_of(e)? != item.key || role_of(e.CurrentControlType().ok()?) != item.role || !e.CurrentIsEnabled().ok()?.as_bool() || e.CurrentIsPassword().ok()?.as_bool() != item.password {
                return None;
            }
            let mut name = say(e.CurrentName().ok()?).trim().to_string();
            if name.is_empty() && item.role != Role::Text {
                name = say(e.CurrentHelpText().unwrap_or_default()).trim().to_string();
            }
            if name != item.name {
                return None;
            }
            let r = e.CurrentBoundingRectangle().ok()?;
            let at = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            let under = self.uia.ElementFromPoint(POINT { x: at.0, y: at.1 }).ok()?;
            self.within(&under, &item.key).then(|| (e.clone(), at))
        }
    }

    /// Is this element the one with that key, or a part of it?
    pub fn within(&self, e: &IUIAutomationElement, key: &str) -> bool {
        unsafe {
            let Ok(walk) = self.uia.RawViewWalker() else { return false };
            let mut at = Some(e.clone());
            for _ in 0..8 {
                let Some(x) = at else { return false };
                if key_of(&x).as_deref() == Some(key) {
                    return true;
                }
                at = walk.GetParentElement(&x).ok();
            }
            false
        }
    }

    pub fn focus_key(&self) -> Option<IUIAutomationElement> {
        unsafe { self.uia.GetFocusedElement().ok() }
    }
}

/// Is it a window of this app?
fn ours(h: HWND) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid == unsafe { GetCurrentProcessId() }
}

const KEPT_OUT: &str = "this try is only about other windows";
/// For a try with a real AI on a PC that somebody uses, so that nothing real gets to it. TALK_IT_DONE_ONLY names the windows
/// there are then, with ";" between them: a program ("practice"), a program and the whole title of its window
/// ("practice:Practice"), or the number of a process ("1234"). Without it every window is there. In the app that is given out
/// there is no such thing.
#[cfg(feature = "practice")]
fn kept_out(h: HWND) -> bool {
    let Some(only) = std::env::var_os("TALK_IT_DONE_ONLY") else { return false };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    !allowed(&only.to_string_lossy(), pid, &window_of(h).app, &title_of(h))
}
#[cfg(not(feature = "practice"))]
fn kept_out(_: HWND) -> bool {
    false
}
#[cfg(feature = "practice")]
fn allowed(only: &str, pid: u32, app: &str, title: &str) -> bool {
    only.split(';').map(str::trim).filter(|o| !o.is_empty()).any(|o| match o.split_once(':') {
        Some((a, t)) => a == app && t == title,
        None => o == app || o.parse() == Ok(pid),
    })
}

/// Titles of all windows that can be seen. Not our own: the panel is there during every task and proves nothing.
pub fn titles() -> Vec<String> {
    all().into_iter().filter(|h| unsafe { IsWindowVisible(*h) }.as_bool() && !ours(*h) && !kept_out(*h)).map(title_of).filter(|t| !t.is_empty()).collect()
}

/// Every window there is, the topmost first.
fn all() -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
        (*(l.0 as *mut Vec<HWND>)).push(h);
        true.into()
    }
    let mut v: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

/// The screens, from the left to the right.
fn screens() -> Vec<HMONITOR> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, r: *mut RECT, l: LPARAM) -> windows::core::BOOL {
        (*(l.0 as *mut Vec<(i32, i32, HMONITOR)>)).push(((*r).left, (*r).top, m));
        true.into()
    }
    let mut v: Vec<(i32, i32, HMONITOR)> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|m| (m.0, m.1));
    v.into_iter().map(|m| m.2).collect()
}

/// Is this a window he would call one? Windows keeps many that are never seen, and those of other desktops are hidden.
fn his(h: HWND) -> bool {
    unsafe {
        let mut hidden = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut hidden as *mut _ as *mut _, 4);
        let style = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        let mut class = [0u16; 64];
        let n = GetClassNameW(h, &mut class).max(0) as usize;
        IsWindowVisible(h).as_bool()
            && hidden == 0
            && !ours(h)
            && !matches!(text(&class[..n]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
            && (style.contains(WS_EX_APPWINDOW) || !style.contains(WS_EX_TOOLWINDOW) && !style.contains(WS_EX_NOACTIVATE) && GetWindow(h, GW_OWNER).unwrap_or_default().is_invalid())
    }
}

/// Without the shadow around it, which counts as window but shows nothing.
pub fn area(h: HWND) -> (i32, i32, i32, i32) {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, std::mem::size_of::<RECT>() as u32).is_err() {
            let _ = GetWindowRect(h, &mut r);
        }
    }
    (r.left, r.top, r.right - r.left, r.bottom - r.top)
}

/// All open windows, the front one first, then from top to bottom.
/// `off`: is it over?
pub fn windows(reader: &Reader, off: impl Fn() -> bool) -> Vec<Listed> {
    let (front, screens) = (front(), screens());
    let mut above = vec![];
    let mut out = vec![];
    for h in all().into_iter().filter(|h| his(*h)) {
        if kept_out(h) {
            // Nothing is told about it, but what lies under it is covered all the same.
            if !unsafe { IsIconic(h) }.as_bool() {
                above.push(area(h));
            }
            continue;
        }
        let w = window_of(h);
        if w.title.trim().is_empty() {
            continue;
        }
        let small = unsafe { IsIconic(h) }.as_bool();
        let a = area(h);
        let stands = if h == front {
            Stands::Front
        } else if small {
            Stands::Minimised
        } else if in_view(a, &above) {
            Stands::InView
        } else {
            Stands::Behind
        };
        if !small {
            above.push(a);
        }
        let m = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
        out.push(Listed { window: w, stands, screen: (screens.iter().position(|s| *s == m).unwrap_or(0) + 1, screens.len().max(1)) });
    }
    // Which page it is decides whether a browser window is told at all. It makes its list only when somebody asks for the
    // first time, so there is a second try. No answer: then the title has to do.
    for again in [false, true] {
        let mut silent = out.iter_mut().filter(|o: &&mut Listed| is_browser(&o.window.app) && o.window.page.is_none()).peekable();
        if again && silent.peek().is_some() {
            std::thread::sleep(Duration::from_millis(400));
        }
        for o in silent.take_while(|_| !off()) {
            let id = o.window.id;
            o.window.page = reader.run(1500, move |d| d.page(id)).ok().flatten();
        }
    }
    out.sort_by_key(|o| o.stands != Stands::Front);
    out
}

/// The text of a window that may lie behind others.
pub fn read(r: &Reader, w: &Window) -> Result<Screen, String> {
    let h = handle(w.id);
    if !still(h, w) {
        return Err("it is gone".into());
    }
    if unsafe { IsIconic(h) }.as_bool() {
        return Err("it is minimised, and only a window that is open on the screen has its text. Bring it to the front first".into());
    }
    let id = w.id;
    for _ in 0..4 {
        let s = r.run(6000, move |d| d.read(id)).and_then(|x| x)?;
        if !is_browser(&w.app) || s.window.page.is_some() {
            return Ok(s);
        }
        // A browser makes its list only when somebody asks for the first time.
        std::thread::sleep(Duration::from_millis(400));
    }
    // One that is covered all over doesn't draw its page, and then it has no text for anybody.
    Err("the browser doesn't tell what is on its page while other windows cover it. Bring it to the front first".into())
}

/// How a window looks. It may lie behind others.
pub fn picture(r: &Reader, of: &Screen) -> Result<Picture, String> {
    if !still(handle(of.window.id), &of.window) {
        return Err("it is gone".into());
    }
    let id = of.window.id;
    r.run(8000, move |d| d.shot(id)?.picture()).and_then(|x| x)
}

/// Windows gives the number of a closed window to a new one some day.
pub fn still(h: HWND, w: &Window) -> bool {
    unsafe { IsWindow(Some(h)) }.as_bool() && window_of(h).app == w.app
}

/// Reads the list, with one more try when a window is just changing.
pub fn look(r: &Reader) -> Result<Screen, String> {
    /// This browser window was asked twice and doesn't tell its address.
    static SILENT: AtomicU64 = AtomicU64::new(0);
    let until = now_ms() + 2500;
    loop {
        match r.run(6000, |d| d.list()).and_then(|x| x) {
            // Its first answer comes before it has made its list. Whether it is a bank has to be known before anybody reads it.
            Ok(s) if is_browser(&s.window.app) && s.window.page.is_none() && SILENT.swap(s.window.id, SeqCst) != s.window.id => std::thread::sleep(Duration::from_millis(400)),
            Ok(s) => return Ok(s),
            Err(e) if e == KEPT_OUT || now_ms() >= until => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(120)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_fields_count_as_formatted() {
        for plain in ["Edit", "WindowsForms10.EDIT.app.0.1a", "TextBox"] {
            assert!(!holds_formatting(true, plain), "{plain}");
        }
        for rich in ["RICHEDIT50W", "RichEditD2DPT", "RichEditBox", "_WwG", ""] {
            assert!(holds_formatting(true, rich), "{rich}");
        }
        assert!(!holds_formatting(false, "") && holds_formatting(false, "RichEdit20W"), "one line in a browser is plain");
    }
    #[cfg(feature = "practice")]
    #[test]
    fn only_the_windows_that_are_named() {
        let is = |only, title| allowed(only, 12, "practice", title);
        for only in ["practice", "other; practice", "practice:Sums: two", "12"] {
            assert!(is(only, "Sums: two"), "{only}");
        }
        for only in ["", ";", "pract", "practice:Sums", "other:Sums: two", "1", ":Sums: two"] {
            assert!(!is(only, "Sums: two"), "{only}");
        }
        // A program that Windows doesn't name has an empty name.
        assert!(!allowed("practice;;", 0, "", ""));
    }
    #[test]
    fn a_job_that_was_given_up_never_acts() {
        let r = Reader::default();
        let (once, did) = (Once::default(), Arc::new(AtomicBool::new(false)));
        let (o, d) = (once.clone(), did.clone());
        let end = r.run(100, move |_| {
            std::thread::sleep(Duration::from_millis(400));
            if o.begin() {
                d.store(true, SeqCst);
            }
        });
        assert!(end.is_err() && once.call_off());
        std::thread::sleep(Duration::from_millis(600));
        assert!(!did.load(SeqCst));
        let late = Once::default();
        assert!(late.begin() && !late.call_off(), "what has begun can't be called off");
    }
}
