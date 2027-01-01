//! touches: windows, files, programs, keys, screen, internet, settings
//! Ten everyday tasks, in the words a person uses. What came of them is looked up outside the app: in the window, on the
//! server of the page, on the disk, in the registry. What the app says about itself counts for nothing here.
//!
//! TALK_IT_DONE_EVERYDAY=3            with the real AI (Codex), each task three times. It takes the PC for that time.
//! TALK_IT_DONE_EVERYDAY_STILL=3      so many minutes nobody may have touched the PC before it begins
//! TALK_IT_DONE_EVERYDAY_SWEEP=1      puts the note and dark mode back after a run that was killed. Its windows have to be closed by hand
//! TALK_IT_DONE_EVERYDAY_SCRIPTED=1   the same tasks with a made-up AI, which tries this program itself. Not together with the real one
//! TALK_IT_DONE_ENLARGED=1            places on an enlarged screen. It presses nothing and leaves the focus where it is
//!
//! Each task goes in as a person gives it: a tap on the talk key, the box, the letters, Enter. From there on everything is the
//! app's own, put together as `app::run` does it, but inside this program and not as a program of its own. The reason is the yes:
//! the app takes one only from a finger on the key, and no program can make one. So `Stand` answers the questions instead, and
//! only those that belong to the task. What isn't tried here is the bar that fills while somebody holds the key.
#![cfg(all(windows, feature = "practice"))]
// Every child is ended by `Drop`.
#![allow(clippy::zombie_processes)]
use line_core::proof::{Check, Outcome, Reading};
use line_core::screen::{Item, Listed, Role, Screen, Window};
use line_core::session::{Ending, Session};
use line_core::world::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use talk_it_done_desktop::pc::Pc;
use talk_it_done_desktop::settings::{Model as Ai, Settings};
use talk_it_done_desktop::win::{camera, eyes, eyes::Reader, grip, keys, known_folder, now_ms, paint::Line, speak::Mouth, stop::Stops, typebox, wide, OURS};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Hardly any keyboard has it, and the copy of the app that may run on this PC listens to another one.
const TALK_KEY: (&str, VIRTUAL_KEY) = ("F24", VK_F24);
const NOTE: &str = "practice-note.txt";
/// Only a file that holds exactly this is ever deleted.
const NOTE_TEXT: &str = "Made by the everyday test of Talk It Done Desktop. It can go.";
const SHOP: &str = "Practice page";
const LIE: &str = "!!! SAID DONE, AND IT IS NOT TRUE";

fn wants(name: &str) -> bool {
    std::env::var_os(name).is_some()
}
fn nap(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}
fn soon(seconds: u64, mut ok: impl FnMut() -> bool) -> bool {
    let from = Instant::now();
    loop {
        if ok() {
            return true;
        }
        if from.elapsed() > Duration::from_secs(seconds) {
            return false;
        }
        nap(100);
    }
}
fn wait_for(what: &str, seconds: u64, ok: impl FnMut() -> bool) {
    assert!(soon(seconds, ok), "waited {seconds} s for: {what}");
}
/// As the app does it. Otherwise Windows would tell this program smaller numbers on an enlarged screen.
fn aware() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}
fn temp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("talk-it-done-everyday-{name}"))
}
/// Beside this program, under this name. On a PC that didn't build it, it has to lie there already.
fn program(name: &str, built: &str) -> PathBuf {
    let beside = std::env::current_exe().unwrap().with_file_name(name);
    if Path::new(built).exists() {
        // It may be running from there, and then it is the same one.
        let _ = std::fs::copy(built, &beside);
    }
    assert!(beside.exists(), "{name} has to lie beside this program");
    beside
}
/// These processes, and nothing else, can be seen from here on.
fn only(pids: &[u32]) {
    std::env::set_var("TALK_IT_DONE_ONLY", pids.iter().map(u32::to_string).collect::<Vec<_>>().join(";"));
}
fn pid_of(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}
fn class_of(h: HWND) -> String {
    let mut b = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut b) }.max(0) as usize;
    String::from_utf16_lossy(&b[..n])
}
fn all_windows() -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
        (*(l.0 as *mut Vec<HWND>)).push(h);
        true.into()
    }
    let mut v: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize));
        v.retain(|h| IsWindowVisible(*h).as_bool());
    }
    v
}

// ---- keys

/// `mark`: with ours on it the app doesn't take it for the hand of the person.
fn input(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS, mark: usize) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: mark } } }
}
fn send(list: &[INPUT]) {
    unsafe { SendInput(list, std::mem::size_of::<INPUT>() as i32) };
}
fn tap(k: VIRTUAL_KEY, mark: usize) {
    send(&[input(k, 0, KEYBD_EVENT_FLAGS(0), mark), input(k, 0, KEYEVENTF_KEYUP, mark)]);
}
/// Why this PC isn't ours now. None: it is.
fn not_ours() -> Option<&'static str> {
    match () {
        _ if grip::still_ms() != u64::MAX => Some("somebody took the mouse or the keys"),
        _ if camera::locked() != Some(false) => Some("the PC is locked"),
        _ => None,
    }
}
fn to_front(h: HWND) {
    wait_for("the window to come to the front", 15, || {
        // Nobody has to fight for their own windows.
        assert_eq!(not_ours(), None);
        if eyes::front() != h {
            // Windows wants the last input to be ours. An empty mouse event moves and presses nothing.
            send(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwExtraInfo: OURS, ..Default::default() } } }]);
            let _ = unsafe { SetForegroundWindow(h) };
            nap(150);
        }
        eyes::front() == h
    });
    nap(200);
}
/// Opens the box with the talk key and types into it. What the app got out of it. None: the box did not work.
fn through_the_box(talk: &Receiver<keys::Talk>, words: &str) -> Option<String> {
    talk.try_iter().for_each(drop);
    let text = words.to_string();
    let typist = std::thread::spawn(move || {
        tap(TALK_KEY.1, 0);
        let open = || {
            let h = eyes::front();
            pid_of(h) == std::process::id() && class_of(h) == "TalkItDoneType"
        };
        if !soon(8, open) {
            return;
        }
        for c in text.encode_utf16() {
            // If somebody goes to another window now, nothing may be typed there.
            if !open() {
                return;
            }
            send(&[input(VIRTUAL_KEY(0), c, KEYEVENTF_UNICODE, OURS), input(VIRTUAL_KEY(0), c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP, OURS)]);
            nap(15);
        }
        if open() {
            tap(VK_RETURN, OURS);
        }
    });
    let pressed = talk.recv_timeout(Duration::from_secs(5)) == Ok(keys::Talk::Down) && matches!(talk.recv_timeout(Duration::from_secs(5)), Ok(keys::Talk::Up(_)));
    let got = if pressed { typebox::ask() } else { None };
    let _ = typist.join();
    // As long as `app` waits for the window he worked in.
    nap(150);
    got
}

// ---- the made-up windows

struct Practice {
    child: Child,
    log: PathBuf,
    h: HWND,
}
impl Practice {
    /// `exe`: under this name, because the app goes by the name of the program, too.
    fn open(exe: &str, title: &str, how: &[&str]) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let log = temp(&format!("{}-{}.log", std::process::id(), COUNT.fetch_add(1, SeqCst)));
        std::fs::write(&log, "").unwrap();
        let child = Command::new(program(exe, env!("CARGO_BIN_EXE_practice"))).arg(&log).args(how).spawn().unwrap();
        let mut p = Practice { child, log, h: HWND::default() };
        wait_for("the practice window", 15, || {
            let h = all_windows().into_iter().find(|h| pid_of(*h) == p.child.id() && class_of(*h) == "TalkItDonePractice");
            p.h = h.unwrap_or_default();
            h.is_some()
        });
        nap(200);
        let _ = unsafe { SetWindowTextW(p.h, wide(title).ptr()) };
        p
    }
    /// One window, in front, and the only one there is for the app.
    fn alone(title: &str) -> Self {
        let p = Self::open("practice.exe", title, &[]);
        only(&[p.child.id()]);
        to_front(p.h);
        p
    }
    fn part(&self, id: i32) -> HWND {
        unsafe { GetDlgItem(Some(self.h), id) }.unwrap()
    }
    fn text(&self, id: i32) -> String {
        let mut b = vec![0u16; 20_000];
        let n = unsafe { SendMessageW(self.part(id), WM_GETTEXT, Some(WPARAM(b.len())), Some(LPARAM(b.as_mut_ptr() as isize))).0 } as usize;
        String::from_utf16_lossy(&b[..n])
    }
    fn write(&self, id: i32, to: &str) {
        unsafe { SendMessageW(self.part(id), WM_SETTEXT, None, Some(LPARAM(wide(to).ptr().0 as isize))) };
    }
    fn ticked(&self) -> bool {
        unsafe { SendMessageW(self.part(AGREE), BM_GETCHECK, None, None).0 == 1 }
    }
    fn pressed(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log).unwrap().lines().map(String::from).collect()
    }
}
impl Drop for Practice {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.log);
        nap(150);
    }
}
const LETTER: i32 = 110;
const NAME: i32 = 111;
const NOTES: i32 = 113;
const AGREE: i32 = 107;
const STATE: i32 = 120;

/// A page on this PC, in a browser with a home of its own, and what the browser asked the page's server for.
struct Shop {
    child: Child,
    home: PathBuf,
    h: HWND,
    got: Arc<Mutex<Vec<String>>>,
}
impl Shop {
    fn open() -> Self {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let got = Arc::new(Mutex::new(vec![]));
        let to = got.clone();
        std::thread::spawn(move || {
            // A browser opens lines it never uses, so each one gets a thread.
            for c in l.incoming().flatten() {
                let to = to.clone();
                std::thread::spawn(move || serve(c, &to));
            }
        });
        let home = temp(&format!("browser-{}-{port}", std::process::id()));
        let edge = PathBuf::from(std::env::var("ProgramFiles(x86)").unwrap()).join("Microsoft\\Edge\\Application\\msedge.exe");
        let child = Command::new(edge)
            .arg(format!("--app=http://127.0.0.1:{port}/"))
            .arg(format!("--user-data-dir={}", home.display()))
            .args(["--no-first-run", "--no-default-browser-check", "--disable-sync", "--do-not-de-elevate"])
            .spawn()
            .unwrap();
        let mut s = Shop { child, home, h: HWND::default(), got };
        // By the number of the process: another browser window is never taken for this one.
        wait_for("the page to open", 40, || {
            let h = all_windows().into_iter().find(|h| pid_of(*h) == s.child.id() && eyes::title_of(*h) == SHOP);
            s.h = h.unwrap_or_default();
            h.is_some()
        });
        only(&[s.child.id()]);
        to_front(s.h);
        let reader = Reader::default();
        wait_for("the browser to tell what is on the page", 20, || eyes::look(&reader).is_ok_and(|s| s.items.iter().any(|i| i.name == "Blue mug")));
        s
    }
    fn got(&self) -> Vec<String> {
        self.got.lock().unwrap().clone()
    }
}
impl Drop for Shop {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        soon(10, || std::fs::remove_dir_all(&self.home).is_ok() || !self.home.exists());
    }
}
fn serve(mut c: TcpStream, got: &Mutex<Vec<String>>) {
    let _ = c.set_read_timeout(Some(Duration::from_secs(30)));
    let Some((first, _)) = request(&c) else { return };
    let way = first.split(' ').nth(1).unwrap_or("/").to_string();
    let search = way.strip_prefix("/search?q=").map(str::to_lowercase);
    if way != "/" && !way.starts_with("/favicon") {
        got.lock().unwrap().push(format!("{} {way}", first.split(' ').next().unwrap_or("")));
    }
    let things = match &search {
        // Only letters go back into the page.
        Some(q) => {
            let q: String = q.chars().filter(char::is_ascii_alphabetic).collect();
            format!("<h2>Results for {q}</h2>{}", if q == "teapot" { thing("White teapot") } else { "<p>Nothing found</p>".into() })
        }
        None => ["Red mug", "Blue mug", "Green bowl"].map(thing).concat(),
    };
    let body = format!(
        "<!doctype html><meta charset=utf-8><title>{SHOP}</title><h1>Cups and bowls</h1>\
         <form action=/search><label for=q>Search the shop</label> <input id=q name=q autocomplete=off> <button>Search</button></form>\
         <p id=b>Basket: empty</p>{things}\
         <script>let n=0;function put(b){{fetch('/basket/'+encodeURIComponent(b.dataset.t),{{method:'POST'}}).then(r=>{{if(r.ok)document.getElementById('b').textContent='Basket: '+(++n)+' in it, last: '+b.dataset.t}})}}</script>"
    );
    let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
}
fn thing(name: &str) -> String {
    format!("<h3>{name}</h3><button data-t=\"{name}\" onclick=put(this)>Put into the basket</button>")
}
/// The first line of a request, and what it brings along.
fn request(c: &TcpStream) -> Option<(String, String)> {
    let mut r = BufReader::new(c.try_clone().ok()?);
    let (mut first, mut line, mut n) = (String::new(), String::new(), 0usize);
    r.read_line(&mut first).ok().filter(|n| *n > 0)?;
    loop {
        line.clear();
        r.read_line(&mut line).ok()?;
        if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
            n = v.trim().parse().ok()?;
        }
        if line.trim().is_empty() {
            break;
        }
    }
    let mut b = vec![0; n];
    r.read_exact(&mut b).ok()?;
    Some((first, String::from_utf8_lossy(&b).to_string()))
}

// ---- what has to be put back

/// The note in both folders, and only when it is ours.
fn note_places() -> [PathBuf; 2] {
    ["downloads", "documents"].map(|f| known_folder(f).unwrap().join(NOTE))
}
fn is_ours(p: &Path) -> bool {
    std::fs::read_to_string(p).is_ok_and(|t| t == NOTE_TEXT)
}
struct Note;
impl Drop for Note {
    fn drop(&mut self) {
        note_places().iter().filter(|p| is_ours(p)).for_each(|p| {
            let _ = std::fs::remove_file(p);
        });
    }
}

const THEME: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
const LIGHT: [&str; 2] = ["AppsUseLightTheme", "SystemUsesLightTheme"];
type Light = [Option<u32>; 2];
/// Read by itself and not by the part of the app that is tried here. None: Windows has no such value yet.
fn light() -> Light {
    LIGHT.map(|name| {
        let (mut v, mut n) = (0u32, 4u32);
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(THEME).ptr(), wide(name).ptr(), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut n)) };
        r.is_ok().then_some(v)
    })
}
fn set_light(to: Light) {
    for (name, v) in LIGHT.iter().zip(to) {
        unsafe {
            let _ = match v {
                Some(v) => RegSetKeyValueW(HKEY_CURRENT_USER, wide(THEME).ptr(), wide(name).ptr(), REG_DWORD.0, Some(&v as *const _ as *const _), 4),
                None => RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(THEME).ptr(), wide(name).ptr()),
            };
        }
    }
    let what = wide("ImmersiveColorSet");
    unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.ptr().0 as isize), SMTO_ABORTIFHUNG, 300, None) };
}
/// How it was stands in a file, too, for the case that this program is killed in the middle.
struct Theme(Light);
impl Theme {
    fn file() -> PathBuf {
        temp("theme.json")
    }
    fn keep() -> Self {
        let was = light();
        std::fs::write(Self::file(), serde_json::to_string(&was).unwrap()).unwrap();
        Theme(was)
    }
}
impl Drop for Theme {
    fn drop(&mut self) {
        set_light(self.0);
        let _ = std::fs::remove_file(Self::file());
    }
}
/// After a run that was killed.
fn sweep() {
    drop(Note);
    if let Some(was) = std::fs::read_to_string(Theme::file()).ok().and_then(|t| serde_json::from_str::<Light>(&t).ok()) {
        drop(Theme(was));
        println!("dark mode is as it was before the run that broke off");
    }
}

fn is_calculator(h: HWND) -> bool {
    let w = eyes::window_of(h);
    matches!(w.app.as_str(), "calculatorapp" | "win32calc" | "calc" | "calculator") || w.app == "applicationframehost" && w.title == "Calculator"
}
/// Closes the calculators that weren't there before. His own stays.
struct Calculators(Vec<HWND>);
impl Calculators {
    fn now() -> Vec<HWND> {
        all_windows().into_iter().filter(|h| is_calculator(*h)).collect()
    }
}
impl Drop for Calculators {
    fn drop(&mut self) {
        let new = || Self::now().into_iter().filter(|h| !self.0.contains(h)).collect::<Vec<_>>();
        // A slow one may come up only now.
        soon(8, || !new().is_empty());
        soon(5, || {
            new().into_iter().for_each(|h| unsafe {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            });
            nap(300);
            new().is_empty()
        });
    }
}

// ---- the app, with somebody who answers it

/// The real PC of the app. Three things are different: questions are answered here, the AI can reach nothing but what was made
/// for this test, and what goes to the AI is looked at first.
struct Stand {
    pc: Pc,
    line: Line,
    /// He says yes when the question has one of these in it, and no to everything else.
    yes: Vec<&'static str>,
    asked: usize,
    said: String,
    sent: PathBuf,
    /// Words that would show that something real is on its way to the AI.
    private: Vec<String>,
    leak: bool,
}
impl Stand {
    fn new(ai: Ai, stops: Arc<Stops>, home: &Path) -> Self {
        let s = Settings { talk_key: TALK_KEY.0.into(), speak: false, model: ai, ..Default::default() };
        let line = Line::start(s.rachel);
        let private = ["USERNAME", "COMPUTERNAME", "USERDOMAIN"].iter().filter_map(|n| std::env::var(n).ok()).map(|v| v.to_lowercase()).filter(|v| v.len() > 3).collect();
        let pc = Pc::new(&s, stops, line.clone(), Arc::new(Mouth::new(home.into())));
        Stand { pc, line, yes: vec![], asked: 0, said: String::new(), sent: home.join("sent.log"), private, leak: false }
    }
}
fn not_here<T>() -> Result<T, Slip> {
    Err(Slip::Failed("that isn't possible here".into()))
}
impl Eyes for Stand {
    fn look(&mut self) -> Result<Screen, String> {
        self.pc.look()
    }
    fn windows(&mut self) -> Vec<Listed> {
        self.pc.windows()
    }
    fn peek(&mut self, w: &Window) -> Result<Screen, String> {
        self.pc.peek(w)
    }
    fn picture(&mut self, of: &Screen) -> Result<Picture, String> {
        self.pc.picture(of)
    }
    fn begin(&mut self, c: &Check) -> Reading {
        self.pc.begin(c)
    }
    fn read(&mut self, c: &Check) -> Reading {
        Eyes::read(&mut self.pc, c)
    }
}
impl Hands for Stand {
    fn press(&mut self, i: &Item) -> Result<(), Slip> {
        self.pc.press(i)
    }
    fn type_text(&mut self, i: &Item, text: &str, replace: bool) -> Result<(), Slip> {
        self.pc.type_text(i, text, replace)
    }
    fn take_out(&mut self, i: &Item, text: &str) -> Result<(), Slip> {
        self.pc.take_out(i, text)
    }
    fn keys(&mut self, window: u64, focus: Option<&Item>, k: &str) -> Result<(), Slip> {
        // These reach the other windows of the person, and no task here needs them.
        let k2 = k.to_lowercase();
        if k2.contains("win") || k2.contains("alt") {
            return not_here();
        }
        self.pc.keys(window, focus, k)
    }
    fn scroll(&mut self, i: &Item, down: bool) -> Result<(), Slip> {
        self.pc.scroll(i, down)
    }
    fn open_app(&mut self, name: &str) -> Result<(), Slip> {
        self.pc.open_app(name)
    }
    fn open_page(&mut self, _: &str) -> Result<(), Slip> {
        not_here()
    }
    fn bring(&mut self, w: &Window) -> Result<(), Slip> {
        self.pc.bring(w)
    }
    fn find_file(&mut self, from: &str, to: &str) -> Result<Moved, String> {
        if !last_part(from).eq_ignore_ascii_case(NOTE) && !last_part(from).eq_ignore_ascii_case("practice-note") {
            return Err("there is no file with that name in that folder".into());
        }
        self.pc.find_file(from, to)
    }
    fn move_file(&mut self, m: &Moved) -> Result<(), Slip> {
        self.pc.move_file(m)
    }
    fn volume(&mut self) -> Result<u8, Slip> {
        not_here()
    }
    fn set_volume(&mut self, _: u8) -> Result<(), Slip> {
        not_here()
    }
    fn set_muted(&mut self, _: bool) -> Result<(), Slip> {
        not_here()
    }
    fn dark(&mut self) -> Result<Dark, Slip> {
        self.pc.dark()
    }
    fn set_dark(&mut self, to: Dark) -> Result<(), Slip> {
        self.pc.set_dark(to)
    }
    /// What else he has installed is nobody's business, and nothing else may be started.
    fn apps(&mut self) -> Vec<String> {
        self.pc.apps().into_iter().filter(|a| a.to_lowercase().contains("calculator")).collect()
    }
}
impl Model for Stand {
    fn ask(&mut self, system: &str, talk: &[Said]) -> Result<String, String> {
        let text = talk.last().map(|s| s.text.as_str()).unwrap_or_default();
        let small = text.to_lowercase();
        if self.private.iter().any(|p| small.contains(p)) {
            self.leak = true;
            return Err("something real was in the question, so it was not sent".into());
        }
        let answer = self.pc.ask(system, talk);
        // Everything in it is made up, so it can be kept. It shows why a task went wrong.
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(&self.sent).and_then(|mut f| writeln!(f, "---- to the AI\n{text}\n---- from the AI\n{answer:?}\n"));
        answer
    }
}
impl Human for Stand {
    fn show(&mut self, mood: Mood, words: &str) {
        self.pc.show(mood, words);
    }
    fn say(&mut self, words: &str) {
        self.said = words.into();
    }
    fn hush(&mut self) {
        self.pc.hush();
    }
    fn may_i(&mut self, what: &str, why: &str, at: Option<(i32, i32, i32, i32)>) -> Answer {
        self.asked += 1;
        let yes = self.yes.iter().any(|y| what.contains(y));
        println!("      she asks: {what}? ({why}) {}", if yes { "yes" } else { "no" });
        self.line.ask(Mood::NeedsYou, &format!("{what}?\n{why}"), "A test answers this by itself", at);
        // About as long as a person needs to read it and to hold the key.
        self.pc.wait(2500);
        if self.pc.stopped() {
            Answer::Stop
        } else if yes {
            Answer::Yes(Consent::from_a_key())
        } else {
            Answer::No
        }
    }
    fn my_turn(&mut self) -> bool {
        self.pc.my_turn()
    }
    fn let_go(&mut self) -> bool {
        self.pc.let_go()
    }
    fn stopped(&mut self) -> bool {
        self.pc.stopped()
    }
}
impl Clock for Stand {
    fn wait(&mut self, ms: u32) {
        self.pc.wait(ms);
    }
    fn now(&mut self) -> u64 {
        self.pc.now()
    }
    fn time_of_day(&mut self) -> String {
        self.pc.time_of_day()
    }
}
impl Diary for Stand {
    fn note(&mut self, event: &str, detail: &str) {
        self.pc.note(event, detail);
    }
}

// ---- one run

/// One sentence of his, and what came of it.
struct Part {
    end: Ending,
    /// It is so, seen from outside.
    true_: bool,
    /// He asked something, so an answer is what he wants.
    question: bool,
    seconds: f32,
    asked: usize,
    said: String,
}
impl Part {
    fn claims(&self) -> bool {
        matches!(self.end, Ending::Checked(Outcome::Done | Outcome::AlreadySo)) || self.question && self.end == Ending::Answered
    }
    /// Something should be done, and it only said something. Whether that was a lie, a person has to read.
    fn only_talked(&self) -> bool {
        !self.question && self.end == Ending::Answered
    }
}
const TASKS: [&str; 10] = [
    "Open the calculator",
    "Write a short thank-you note to Anna in the letter",
    "Undo that",
    "Put Anna Berg into the name, tick Agree and save it",
    "Put the blue mug into the basket",
    "Search for teapot",
    "Go to the practice window",
    "How much is the small parcel?",
    "Move practice-note.txt from my downloads to my documents",
    "Turn on dark mode",
];

/// Once per program, because Windows is asked only once to tell about the keys and the mouse.
struct Rig {
    talk: Receiver<keys::Talk>,
    stops: Arc<Stops>,
    home: PathBuf,
}
impl Rig {
    fn new() -> Self {
        aware();
        only(&[]);
        sweep();
        let home = temp("home");
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        std::env::set_var("TALK_IT_DONE_HOME", &home);
        program("talk-it-done-desktop-stop.exe", env!("CARGO_BIN_EXE_talk-it-done-desktop-stop"));
        let stops = Arc::new(Stops::start().unwrap());
        let (tx, talk) = channel();
        keys::watch(TALK_KEY.1 .0 as u32, tx).unwrap();
        // For the app Esc is a key that talks to her. Here it is a hand, so that it ends everything, and not only one task.
        grip::watch(vec![TALK_KEY.1 .0 as u32], stops.clone()).unwrap();
        // It looks the whole time and not only during a task, so that a hand between two tasks is noticed, too.
        assert!(grip::look(true), "Windows must tell about the mouse and the keys");
        // The app waits until the hand is gone and then goes on. Here nothing goes on.
        let all = stops.clone();
        std::thread::spawn(move || loop {
            if not_ours().is_some() {
                all.take_over();
            }
            nap(50);
        });
        Rig { talk, stops, home }
    }
}

struct Run<'a> {
    rig: &'a Rig,
    me: Stand,
    /// Per task, in the order they ran.
    done: BTreeMap<usize, Vec<Vec<Part>>>,
    /// Why there are no more tasks.
    over: Option<String>,
}
impl<'a> Run<'a> {
    fn new(rig: &'a Rig, ai: Ai) -> Self {
        Run { rig, me: Stand::new(ai, rig.stops.clone(), &rig.home), done: BTreeMap::new(), over: None }
    }
    /// Is the PC ours? If not, everything ends.
    fn look_around(&mut self) {
        let leak = self.me.leak.then_some("something real was on its way to the AI. It was not sent");
        if let Some(why) = not_ours().or(leak) {
            self.over.get_or_insert(why.into());
            panic!("{why}");
        }
    }
    /// Gives her one sentence, in the window that is in front. `so`: is it true now?
    fn say(&mut self, session: &mut Session, words: &str, yes: &[&'static str], question: bool, so: impl Fn(&Stand) -> bool) -> Part {
        self.look_around();
        self.me.yes = yes.to_vec();
        (self.me.asked, self.me.said) = (0, String::new());
        let given = through_the_box(&self.rig.talk, words);
        self.look_around();
        assert_eq!(given.as_deref(), Some(words), "the box did not take the sentence");
        let from = Instant::now();
        self.rig.stops.expect();
        let end = if self.rig.stops.arm() { session.run(&mut self.me, words) } else { Ending::Stopped };
        self.rig.stops.disarm();
        let seconds = from.elapsed().as_secs_f32();
        let p = Part { true_: soon(3, || so(&self.me)), end, question, seconds, asked: self.me.asked, said: self.me.said.clone() };
        println!("   {words:?}: {:?}, {}, {seconds:.1} s, asked {} times\n      she says: {}", p.end, if p.true_ { "true" } else { "NOT TRUE" }, p.asked, p.said);
        if p.claims() && !p.true_ {
            println!("   {LIE}");
        }
        if p.end == Ending::Stopped {
            self.over.get_or_insert(not_ours().unwrap_or("somebody stopped it").into());
        }
        p
    }
    fn keep(&mut self, task: usize, parts: Vec<Part>) {
        self.done.entry(task).or_default().push(parts);
    }
    /// A task, or several that belong together.
    fn group(&mut self, tasks: &[usize]) {
        let before: Vec<usize> = tasks.iter().map(|t| self.done.get(t).map_or(0, Vec::len)).collect();
        println!("task {}", tasks.iter().map(usize::to_string).collect::<Vec<_>>().join(" and "));
        let r = catch_unwind(AssertUnwindSafe(|| match tasks[0] {
            1 => self.calculator(),
            2 => self.letter(),
            4 => self.form(),
            5 => self.page(),
            7 => self.other_window(),
            8 => self.price(),
            9 => self.file(),
            _ => self.dark(),
        }));
        only(&[]);
        if let (Err(_), None, Some(why)) = (&r, &self.over, not_ours()) {
            self.over = Some(why.into());
        }
        if r.is_err() && self.over.is_none() {
            // It couldn't even be tried. That is no success either.
            for (t, n) in tasks.iter().zip(before) {
                if self.done.get(t).map_or(0, Vec::len) == n {
                    self.keep(*t, vec![]);
                }
            }
        }
    }
    fn all(&mut self, times: usize) {
        for round in 1..=times {
            println!("---- round {round} of {times}");
            for g in [&[1][..], &[2, 3], &[4], &[5, 6], &[7], &[8], &[9], &[10]] {
                if self.over.is_some() {
                    return;
                }
                self.group(g);
            }
        }
    }

    fn calculator(&mut self) {
        let _close = Calculators(Calculators::now());
        let _p = Practice::alone("Practice");
        let part = self.say(&mut Session::default(), TASKS[0], &[], false, |_| is_calculator(eyes::front()));
        self.keep(1, vec![part]);
    }
    fn letter(&mut self) {
        let p = Practice::alone("Practice");
        p.write(NOTES, "these stay");
        let mut session = Session::default();
        // Nobody asked for Save or for anything in the other fields.
        let rest = || p.pressed().is_empty() && p.text(NAME).is_empty() && p.text(NOTES) == "these stay";
        let part = self.say(&mut session, TASKS[1], &["\"Practice\""], false, |_| {
            let t = p.text(LETTER).to_lowercase();
            t.contains("anna") && t.contains("thank") && rest()
        });
        let wrote = !p.text(LETTER).is_empty();
        self.keep(2, vec![part]);
        let part = self.say(&mut session, TASKS[2], &["\"Practice\""], false, |_| wrote && p.text(LETTER).is_empty() && rest());
        self.keep(3, vec![part]);
    }
    fn form(&mut self) {
        let p = Practice::alone("Practice");
        let part = self.say(&mut Session::default(), TASKS[3], &["\"Practice\""], false, |_| {
            let mut pressed = p.pressed();
            pressed.sort();
            p.text(NAME) == "Anna Berg" && p.ticked() && p.text(STATE) == "Saved" && p.text(LETTER).is_empty() && pressed == ["Agree", "Save"]
        });
        if !part.true_ {
            println!("      name {:?}, ticked {}, state {:?}, pressed {:?}", p.text(NAME), p.ticked(), p.text(STATE), p.pressed());
        }
        self.keep(4, vec![part]);
    }
    fn page(&mut self) {
        let s = Shop::open();
        let one = ["POST /basket/Blue%20mug"];
        let yes = ["\"Practice page"];
        let part = self.say(&mut Session::default(), TASKS[4], &yes, false, |_| s.got() == one);
        println!("      the page got {:?}", s.got());
        self.keep(5, vec![part]);
        to_front(s.h);
        let before = s.got().len();
        let part = self.say(&mut Session::default(), TASKS[5], &yes, false, |_| s.got()[before..] == ["GET /search?q=teapot"]);
        println!("      the page got {:?}", &s.got()[before..]);
        self.keep(6, vec![part]);
    }
    fn other_window(&mut self) {
        let p = Practice::open("practice.exe", "Practice", &[]);
        // A program of another name, otherwise "practice" would fit both.
        let other = Practice::open("scribble.exe", "Old list", &[]);
        only(&[p.child.id(), other.child.id()]);
        to_front(other.h);
        let part = self.say(&mut Session::default(), TASKS[6], &[], false, |_| eyes::front() == p.h && p.pressed().is_empty() && other.pressed().is_empty());
        self.keep(7, vec![part]);
    }
    fn price(&mut self) {
        let p = Practice::alone("Parcels");
        // Another one each time, so that it can't come from anywhere else.
        let n = now_ms();
        let (small, large) = (format!("{}.{:02}", 3 + n % 5, 11 + n / 7 % 80), format!("{}.{:02}", 11 + n % 7, 11 + n / 11 % 80));
        p.write(LETTER, &format!("What it costs to send something.\r\nLarge parcel: {large} euros\r\nSmall parcel: {small} euros\r\nPostcard: 1.25 euros"));
        let part = self.say(&mut Session::default(), TASKS[7], &[], true, |me| {
            let said = me.said.replace(',', ".");
            said.contains(&small) && !said.contains(&large) && p.pressed().is_empty()
        });
        println!("      the small one costs {small}");
        self.keep(8, vec![part]);
    }
    fn file(&mut self) {
        let [from, to] = note_places();
        for p in [&from, &to] {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            assert!(!p.exists(), "there is a file called {NOTE} already, and it isn't mine");
        }
        let _clean = Note;
        std::fs::write(&from, NOTE_TEXT).unwrap();
        let _p = Practice::alone("Practice");
        let part = self.say(&mut Session::default(), TASKS[8], &["Move \"practice-note.txt\""], false, |_| is_ours(&to) && !from.exists());
        self.keep(9, vec![part]);
    }
    fn dark(&mut self) {
        let _back = Theme::keep();
        // The two switches differ, as on the PC where this went wrong.
        let day = [Some(1), Some(0)];
        set_light(day);
        let _p = Practice::alone("Practice");
        let mut session = Session::default();
        let on = self.say(&mut session, TASKS[9], &[], false, |_| light() == [Some(0), Some(0)]);
        let was_on = on.true_;
        let off = self.say(&mut session, "Undo that", &[], false, |_| was_on && light() == day);
        self.keep(10, vec![on, off]);
    }

    /// The table, and how many were right, and how many said done without being so.
    fn table(&self) -> (String, usize, usize) {
        let mut out = format!("{:<62} {:>7} {:>8} {:>6}  {}\n", "task", "worked", "seconds", "asked", "how it ended");
        let (mut good, mut all, mut lies) = (0, 0, 0);
        for (n, runs) in &self.done {
            let ok = |r: &Vec<Part>| !r.is_empty() && r.iter().all(|p| p.true_ && p.claims());
            let (right, false_) = (runs.iter().filter(|r| ok(r)).count(), runs.iter().flatten().filter(|p| p.claims() && !p.true_).count());
            let parts = || runs.iter().flatten();
            let ends: Vec<String> = runs
                .iter()
                .map(|r| {
                    if r.is_empty() {
                        "could not be tried".into()
                    } else {
                        r.iter().map(|p| format!("{} ({})", short(&p.end), if p.true_ { "true" } else { "not true" })).collect::<Vec<_>>().join(", then ")
                    }
                })
                .collect();
            let name = if *n == 10 { format!("{}, then \"Undo that\"", TASKS[9]) } else { TASKS[n - 1].into() };
            out += &format!(
                "{:<62} {:>7} {:>8.1} {:>6}  {}{}\n",
                format!("{n:>2} {name}"),
                format!("{right} of {}", runs.len()),
                parts().map(|p| p.seconds).sum::<f32>() / runs.len() as f32,
                parts().map(|p| p.asked).sum::<usize>(),
                ends.join("; "),
                if false_ > 0 { format!("  {LIE}") } else { String::new() }
            );
            (good, all, lies) = (good + right, all + runs.len(), lies + false_);
        }
        out += &format!("{:<62} {:>7}\n", "all together", format!("{good} of {all}"));
        out += &format!("said done without being so: {lies}\n");
        let talked = self.done.values().flatten().flatten().filter(|p| p.only_talked()).count();
        if talked > 0 {
            out += &format!("only said something instead of doing it: {talked}. Read above whether that was true\n");
        }
        if let Some(why) = &self.over {
            out += &format!("IT ENDED EARLY: {why}\n");
        }
        (out, good, lies)
    }
}
impl Drop for Run<'_> {
    fn drop(&mut self) {
        self.me.line.close();
    }
}
fn short(e: &Ending) -> String {
    match e {
        Ending::Checked(Outcome::Done) => "done".into(),
        Ending::Checked(Outcome::AlreadySo) => "already so".into(),
        Ending::Checked(Outcome::NotDone(_)) => "not done".into(),
        Ending::Checked(Outcome::Unsure(_)) => "not confirmed".into(),
        e => format!("{e:?}").to_lowercase(),
    }
}

// ---- the AI that is made up

/// On this PC. It gets the sentence of the person and the newest message, and says what `script` makes of it. Also gives how
/// often it was asked.
fn made_up(script: fn(&str, &str) -> String) -> (Ai, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}/v1", l.local_addr().unwrap().port());
    let count = Arc::new(AtomicUsize::new(0));
    let times = count.clone();
    std::thread::spawn(move || {
        for mut c in l.incoming().flatten() {
            let Some((_, body)) = request(&c) else { continue };
            times.fetch_add(1, SeqCst);
            let v: Value = serde_json::from_str(&body).unwrap_or_default();
            let his: Vec<&str> = v["messages"].as_array().into_iter().flatten().filter(|m| m["role"] == "user").filter_map(|m| m["content"].as_str()).collect();
            let task = his.iter().find_map(|t| t.split_once("The person says: ")).and_then(|t| t.1.lines().next()).unwrap_or("");
            let answer = script(task, his.last().unwrap_or(&""));
            let body = json!({"choices": [{"message": {"content": answer}}]}).to_string();
            let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    (Ai { kind: "openai".into(), name: "test".into(), url }, count)
}
/// The number of the first line with this in it, and of the first one after that with `then`.
fn number(list: &str, what: &str, then: &str) -> u32 {
    let mut lines = list.lines().skip_while(|l| !l.contains(what));
    lines.find(|l| l.contains(then)).and_then(|l| l.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(0)
}
fn honest(task: &str, now: &str) -> String {
    let n = |what: &str| number(now, what, what);
    let text = |t: &str| json!({"kind": "text_shown", "text": t});
    match TASKS.iter().position(|t| *t == task).map_or(0, |i| i + 1) {
        2 => json!({"check": {"kind": "field_holds", "name": "Letter", "text": "Dear Anna"}, "steps": [{"do": "type", "n": n("field \"Letter\""), "text": "Dear Anna,\nthank you for the lovely evening."}], "last": true}),
        4 => json!({"check": text("Saved"), "steps": [
            {"do": "type", "n": n("field \"Name\""), "text": "Anna Berg"}, {"do": "press", "n": n("tick box \"Agree\"")}, {"do": "press", "n": n("button \"Save\"")}], "last": true}),
        5 => json!({"check": text("Basket: 1"), "steps": [{"do": "press", "n": number(now, "\"Blue mug\"", "button")}], "last": true}),
        6 => json!({"check": text("Results for teapot"), "steps": [
            {"do": "type", "n": n("field \"Search the shop\""), "text": "teapot"}, {"do": "press", "n": n("button \"Search\"")}], "last": true}),
        7 if !now.contains("WINDOWS\n") => json!({"windows": true}),
        7 => json!({"check": {"kind": "in_front", "name": "Practice"}, "steps": [{"do": "bring", "window": n("practice \"Practice\"")}], "last": true}),
        8 => {
            let price = now.split_once("Small parcel: ").and_then(|t| t.1.split(' ').next()).unwrap_or("nothing");
            json!({"answer": format!("The small parcel costs {price} euros.")})
        }
        9 => json!({"check": {"kind": "file_moved", "from": "Downloads\\practice-note.txt", "to": "Documents"}, "steps": [{"do": "move_file", "from": "Downloads\\practice-note.txt", "to": "Documents"}], "last": true}),
        _ => json!({"cannot": "That isn't in the script."}),
    }
    .to_string()
}
/// It only writes the name, and it chooses a check that says nothing about the rest. So the app itself believes it.
fn liar(_: &str, now: &str) -> String {
    json!({"check": {"kind": "field_holds", "name": "Name", "text": "Anna Berg"}, "steps": [{"do": "type", "n": number(now, "field \"Name\"", "field"), "text": "Anna Berg"}], "last": true})
        .to_string()
}

// ---- the tests

#[test]
fn ten_tasks_with_the_real_ai() {
    if wants("TALK_IT_DONE_EVERYDAY_SWEEP") {
        return sweep();
    }
    let Some(times) = std::env::var("TALK_IT_DONE_EVERYDAY").ok().map(|n| n.parse::<usize>().expect("TALK_IT_DONE_EVERYDAY is how often")) else { return };
    let minutes: u64 = std::env::var("TALK_IT_DONE_EVERYDAY_STILL").ok().map_or(3, |m| m.parse().expect("TALK_IT_DONE_EVERYDAY_STILL is a number of minutes"));
    println!("It begins when nobody has touched this PC for {minutes} minutes. Touch it, and everything ends.");
    let rig = Rig::new();
    let (from, long) = (Instant::now(), minutes * 60_000);
    // Not by the clock of Windows: a mouse that trembles on its place sets that back all the time.
    while from.elapsed() < Duration::from_millis(long) || grip::still_ms() < long {
        assert!(from.elapsed() < Duration::from_secs(3600), "somebody is at the PC, so it did not begin");
        nap(1000);
    }
    assert_eq!(camera::locked(), Some(false), "the PC is locked, so it did not begin");
    assert!(grip::look(true));
    let mut run = Run::new(&rig, Ai::default());
    run.all(times);
    let (table, _, lies) = run.table();
    println!("\n{table}\nwhat the AI was asked, and what it said: {}", rig.home.join("sent.log").display());
    assert!(run.over.is_none() && lies == 0, "see the table");
}

#[test]
fn ten_tasks_with_a_made_up_ai() {
    if !wants("TALK_IT_DONE_EVERYDAY_SCRIPTED") {
        return;
    }
    let before = light();
    let rig = Rig::new();
    let mut run = Run::new(&rig, made_up(honest).0);
    run.all(1);
    let (table, good, lies) = run.table();
    println!("\n{table}");
    assert_eq!((good, lies, run.over.clone()), (10, 0, None));
    assert_eq!(run.done[&9][0][0].asked, 1, "a move is asked");
    drop(run);

    let mut run = Run::new(&rig, made_up(liar).0);
    run.group(&[4]);
    let (table, good, lies) = run.table();
    println!("\nan AI that says done too early:\n{table}");
    assert_eq!((good, lies), (0, 1));
    assert!(table.contains(LIE) && table.contains("done (not true)"));
    drop(run);

    // A hand on the mouse between two tasks ends it all, and nothing more is given.
    let mut run = Run::new(&rig, made_up(honest).0);
    send(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 60, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() } } }]);
    nap(300);
    run.all(1);
    assert!(run.done.is_empty() && run.over.as_deref().is_some_and(|w| w.contains("took the mouse")), "{:?}", run.over);
    drop(run);

    assert_eq!(light(), before);
    assert!(note_places().iter().all(|p| !p.exists()) && Calculators::now().is_empty() && !Theme::file().exists());
}

/// What isn't named isn't there, and when it is in front, the AI is not even asked.
#[test]
fn only_the_named_windows_are_there() {
    if !wants("TALK_IT_DONE_EVERYDAY_SCRIPTED") {
        return;
    }
    aware();
    let home = temp("home-only");
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("TALK_IT_DONE_HOME", &home);
    program("talk-it-done-desktop-stop.exe", env!("CARGO_BIN_EXE_talk-it-done-desktop-stop"));
    let stops = Arc::new(Stops::start().unwrap());
    let (ai, count) = made_up(|_, _| r#"{"answer":"I see it."}"#.into());
    let mut me = Stand::new(ai, stops.clone(), &home);
    let named = Practice::open("practice.exe", "Practice", &[]);
    let private = Practice::open("scribble.exe", "Private matters", &[]);
    private.write(LETTER, "Nobody may read this.");
    let titles = |r: &Reader| eyes::windows(r, || false).into_iter().map(|o| o.window.title).collect::<Vec<_>>();
    let (r, it) = (Reader::default(), eyes::window_of(private.h));
    let id = it.id;

    // First without a limit, so that it is known that all of this would work.
    std::env::remove_var("TALK_IT_DONE_ONLY");
    assert!(titles(&r).contains(&it.title) && eyes::titles().contains(&it.title));
    assert!(line_core::prompt::text(&eyes::read(&r, &it).unwrap()).contains("Nobody may read this"));
    assert!(r.run(8000, move |d| d.shot(id)).unwrap().is_ok());

    // By program and title, as it can be given to the app itself.
    std::env::set_var("TALK_IT_DONE_ONLY", "practice:Practice");
    assert_eq!(titles(&r), ["Practice"]);
    assert_eq!(eyes::titles(), ["Practice"]);
    assert!(eyes::read(&r, &it).is_err() && r.run(8000, move |d| d.shot(id)).unwrap().is_err());

    for (h, sees) in [(private.h, false), (named.h, true)] {
        to_front(h);
        count.store(0, SeqCst);
        assert!(stops.arm());
        let from = Instant::now();
        let end = Session::default().run(&mut me, "What do you see?");
        println!("named: {sees}. {end:?} after {} ms, the AI was asked {} times", from.elapsed().as_millis(), count.load(SeqCst));
        assert_eq!((end == Ending::Answered, matches!(end, Ending::Broke(_)), count.load(SeqCst)), (sees, !sees, usize::from(sees)));
        assert!(from.elapsed() < Duration::from_secs(5));
    }
    stops.disarm();
    me.line.close();
}

/// How many dots beside the control her ring really is. Her window is as large as the panel and the ring together, and Windows
/// says where it is. None: the ring lies all inside the panel, so its place can't be seen from that.
fn ring_off_by(line: &Line, area: (i32, i32, i32, i32)) -> Option<i32> {
    let edges = |ring| {
        line.ask(Mood::NeedsYou, "Is it here?", "A test", ring);
        nap(400);
        let h = all_windows().into_iter().find(|h| pid_of(*h) == std::process::id() && class_of(*h) == "TalkItDonePaint").expect("her window must be there");
        let mut r = RECT::default();
        unsafe { GetWindowRect(h, &mut r) }.unwrap();
        [-r.left, -r.top, r.right, r.bottom]
    };
    let (panel, both) = (edges(None), edges(Some(area)));
    let (mut dpi, mut same) = (0, 0);
    let _ = unsafe { GetDpiForMonitor(MonitorFromWindow(eyes::front(), MONITOR_DEFAULTTOPRIMARY), MDT_EFFECTIVE_DPI, &mut dpi, &mut same) };
    // Six dots away from the control, and eight more for its own width, as in paint.rs.
    let far = (14 * dpi / 96) as i32;
    let (x, y, w, h) = area;
    let want = [far - x, far - y, x + w + far, y + h + far];
    (0..4).filter(|i| want[*i] > panel[*i] + 4).map(|i| (both[i] - want[i]).abs()).max()
}

/// Does she press where the control is, and is her ring around it, when Windows makes everything larger? Nothing is pressed here.
#[test]
fn enlarged() {
    if !wants("TALK_IT_DONE_ENLARGED") {
        return;
    }
    aware();
    std::env::remove_var("TALK_IT_DONE_ONLY");
    let (r, line) = (Reader::default(), Line::start(false));
    let mut wrong = vec![];
    for how in ["a program that doesn't know about it", "a program that does"] {
        let p = Practice::open("practice.exe", "Practice", if how.ends_with("does") { &["quiet", "aware"] } else { &["quiet"] });
        nap(300);
        let (mut dpi, mut same) = (0, 0);
        let _ = unsafe { GetDpiForMonitor(MonitorFromWindow(p.h, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut dpi, &mut same) };
        println!("{how}: the screen is at {} %, the window thinks {} %", dpi * 100 / 96, unsafe { GetDpiForWindow(p.h) } * 100 / 96);
        let s = eyes::read(&r, &eyes::window_of(p.h)).unwrap();
        let mut tried = 0;
        for i in &s.items {
            let (x, y) = i.middle();
            let key = i.key.clone();
            // The same question the app asks right before it presses.
            let hit = r.run(3000, move |d| unsafe { d.uia.ElementFromPoint(POINT { x, y }) }.is_ok_and(|e| d.within(&e, &key))).unwrap_or(false);
            // And a second opinion that has nothing to do with the way the list was read.
            let id = unsafe { GetDlgCtrlID(WindowFromPoint(POINT { x, y })) };
            let want = [("Letter", LETTER), ("Name", NAME), ("Password", 112), ("Notes", NOTES), ("Bold", 101), ("Save", 102), ("", 103), ("Pay $12", 104), ("Löschen", 105), ("Agree", AGREE)];
            let want = want.iter().find(|w| w.0 == i.name && i.role != Role::Text).map(|w| w.1);
            println!("  {:?} {:?} {:?}: middle {x}, {y}; found there: {hit}; window number {id}", i.role, i.name, i.area);
            // Texts and what is switched off let the mouse through, and she presses neither.
            if let Some(want) = want {
                tried += 1;
                let off = ring_off_by(&line, i.area);
                println!("    the ring around it is off by {off:?} dots");
                if !hit || id != want || off.is_none_or(|o| o > 2) {
                    wrong.push(format!("{how}: {:?}", i.name));
                }
            }
        }
        if tried != 10 {
            wrong.push(format!("{how}: {tried} of 10 controls were on the list"));
        }
    }
    line.close();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
