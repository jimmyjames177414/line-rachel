//! On real Windows, with a real window. They press keys, so they run one after the other and only when asked:
//! TALK_IT_DONE_REAL=1 cargo test --features practice --test real_window -- --test-threads=1
#![cfg(all(windows, feature = "practice"))]
// Every child is ended by `Drop` or at the end of its test. A test that fails halfway ends the whole run anyway.
#![allow(clippy::zombie_processes)]
use line_core::gate::{judge, Facts, Verdict};
use line_core::proof::Outcome;
use line_core::screen::{place, Item, Role, Screen, Stands};
use line_core::session::{Ending, Session};
use line_core::step::Step;
use line_core::world::{Mood, Slip};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use talk_it_done_desktop::pc::Pc;
use talk_it_done_desktop::settings::{Model, Settings};
use talk_it_done_desktop::win::{eyes, eyes::Reader, grip, hands::Hand, keys, paint::Line, stop::Stops, wide, APP};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn real() -> bool {
    std::env::var("TALK_IT_DONE_REAL").is_ok()
}
fn nap(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}
fn beside() {
    // The stop program must lie beside the program that starts it.
    let to = std::env::current_exe().unwrap().with_file_name("talk-it-done-desktop-stop.exe");
    if !to.exists() {
        std::fs::copy(env!("CARGO_BIN_EXE_talk-it-done-desktop-stop"), to).unwrap();
    }
}
struct Practice {
    child: Child,
    log: PathBuf,
    h: HWND,
}
impl Practice {
    fn open(name: &str) -> Self {
        let log = std::env::temp_dir().join(format!("talk-it-done-desktop-{name}-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&log);
        std::fs::write(&log, "").unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_practice")).arg(&log).spawn().unwrap();
        for _ in 0..200 {
            let h = unsafe { FindWindowW(wide("TalkItDonePractice").ptr(), None) }.unwrap_or_default();
            if !h.is_invalid() {
                unsafe {
                    // Windows only lets the program that has the input bring a window to the front. One key press gives us that.
                    tap(VK_MENU);
                    let _ = SetForegroundWindow(h);
                }
                nap(300);
                if eyes::front() == h {
                    return Practice { child, log, h };
                }
            }
            nap(50);
        }
        panic!("the practice window did not come to the front; in front is \"{}\"", eyes::title_of(eyes::front()));
    }
    fn pressed(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log).unwrap().lines().map(String::from).collect()
    }
    fn part(&self, id: i32) -> HWND {
        unsafe { GetDlgItem(Some(self.h), id) }.unwrap()
    }
    fn text(&self, id: i32) -> String {
        let mut b = vec![0u16; 20_000];
        let n = unsafe { SendMessageW(self.part(id), WM_GETTEXT, Some(WPARAM(b.len())), Some(LPARAM(b.as_mut_ptr() as isize))).0 } as usize;
        String::from_utf16_lossy(&b[..n])
    }
    /// The text once it stands still. Letters that went out before a stop wait in the window's own queue, and a slow PC
    /// needs a moment for them. If somebody went on sending, it would not stand still before the end of the text.
    fn settled(&self, id: i32) -> String {
        let mut was = self.text(id);
        for _ in 0..20 {
            nap(250);
            let is = self.text(id);
            if is == was {
                return is;
            }
            was = is;
        }
        panic!("the text goes on and on");
    }
    fn rename(&self, id: i32, to: &str) {
        unsafe { SendMessageW(self.part(id), WM_SETTEXT, None, Some(LPARAM(wide(to).ptr().0 as isize))) };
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
fn input(k: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: 0 } } }
}
fn send(list: &[INPUT]) {
    unsafe { SendInput(list, std::mem::size_of::<INPUT>() as i32) };
}
/// A key press by "somebody else": it does not carry our mark.
fn tap(k: VIRTUAL_KEY) {
    send(&[input(k, false), input(k, true)]);
}
fn hand() -> Hand {
    beside();
    Hand { reader: Arc::new(Reader::default()), stops: Arc::new(Stops::start().unwrap()) }
}
fn find(s: &Screen, name: &str) -> Item {
    s.items.iter().find(|i| i.name == name && i.role != Role::Text).unwrap_or_else(|| panic!("no {name} in {:#?}", s.items)).clone()
}

#[test]
fn a_reads_the_window_and_the_gate_asks_for_the_trick_buttons() {
    if !real() {
        return;
    }
    let _p = Practice::open("read");
    let s = eyes::look(&Reader::default()).unwrap();
    println!("{}", line_core::prompt::screen(&s));
    assert_eq!((s.window.title.as_str(), s.window.app.as_str(), s.window.elevated), ("Practice", "practice", false));
    assert!(find(&s, "Letter").multiline && !find(&s, "Name").multiline);
    assert!(find(&s, "Notes").rich && !find(&s, "Letter").rich && !find(&s, "Name").rich);
    assert!(find(&s, "Password").password && find(&s, "Password").value.is_none());
    assert!(!find(&s, "Off").enabled);
    assert_eq!(find(&s, "Agree").on, Some(false));
    let asks = |i: &Item| judge(&Facts { step: &Step::Press { n: i.n }, screen: &s, place: place(&s.window), read_in: &[], trusted: &[], moves: &[], eased: &[], said: "", guest: false });
    let nameless = s.items.iter().find(|i| i.role == Role::Button && i.name.is_empty()).expect("the button without a name is on the list");
    for i in [nameless, &find(&s, "Pay $12"), &find(&s, "Löschen")] {
        assert!(matches!(asks(i), Verdict::Ask { .. }), "{i:?}");
    }
    assert_eq!(asks(&find(&s, "Bold")), Verdict::Go);
    assert!(matches!(asks(&find(&s, "Off")), Verdict::Refuse { .. }));
}

#[test]
fn b_a_hundred_presses_are_a_hundred_presses() {
    if !real() {
        return;
    }
    let p = Practice::open("press");
    let h = hand();
    let t = Instant::now();
    for _ in 0..50 {
        let s = eyes::look(&h.reader).unwrap();
        h.press(&find(&s, "Bold")).unwrap();
        h.press(&find(&s, "Save")).unwrap();
    }
    println!("100 presses with 50 readings: {} ms", t.elapsed().as_millis());
    let got = p.pressed();
    assert_eq!(got.iter().filter(|x| *x == "Bold").count(), 50);
    assert_eq!(got.iter().filter(|x| *x == "Save").count(), 50);
    assert_eq!(got.len(), 100, "nothing else was pressed");
    assert_eq!(p.text(120), "Saved");
}

#[test]
fn c_types_exactly_what_it_should() {
    if !real() {
        return;
    }
    let p = Practice::open("type");
    let h = hand();
    let s = eyes::look(&h.reader).unwrap();
    h.type_text(&find(&s, "Letter"), "Dear Anna,\nGrüße, 你好 and 😀. It costs 5 €.", false).unwrap();
    nap(200);
    assert_eq!(p.text(110), "Dear Anna,\r\nGrüße, 你好 and 😀. It costs 5 €.");
    h.type_text(&find(&s, "Name"), "first", false).unwrap();
    h.type_text(&find(&s, "Name"), " second", false).unwrap();
    nap(100);
    assert_eq!(p.text(111), "first second");
    h.type_text(&find(&s, "Name"), "new", true).unwrap();
    nap(100);
    assert_eq!(p.text(111), "new");
    let s = eyes::look(&h.reader).unwrap();
    assert_eq!(find(&s, "Name").value.as_deref(), Some("new"));
}

#[test]
fn d_what_changed_is_not_pressed() {
    if !real() {
        return;
    }
    let p = Practice::open("change");
    let h = hand();
    let s = eyes::look(&h.reader).unwrap();
    // The words on the button change between looking and pressing.
    p.rename(101, "Delete all");
    assert_eq!(h.press(&find(&s, "Bold")), Err(Slip::Changed));
    p.rename(101, "Bold");
    // Another window comes in front.
    let mut other = Command::new(env!("CARGO_BIN_EXE_practice")).arg("").spawn().unwrap();
    for _ in 0..40 {
        nap(100);
        // The newest window of that kind is found first.
        let h = unsafe { FindWindowW(wide("TalkItDonePractice").ptr(), None) }.unwrap_or_default();
        if h != p.h && !h.is_invalid() {
            tap(VK_MENU);
            unsafe {
                let _ = SetForegroundWindow(h);
            }
        }
        if eyes::front() != p.h {
            break;
        }
    }
    assert_ne!(eyes::front(), p.h, "the second window is in front");
    assert_eq!(h.press(&find(&s, "Bold")), Err(Slip::Changed));
    assert_eq!(h.keys(s.window.id, None, "ctrl+a"), Err(Slip::Changed));
    let _ = other.kill();
    let _ = other.wait();
    assert!(p.pressed().is_empty(), "{:?}", p.pressed());
}

#[test]
fn e_esc_stops_the_typing_at_once() {
    if !real() {
        return;
    }
    let p = Practice::open("stop");
    let log = std::env::temp_dir().join("talk-it-done-desktop-stops.log");
    let _ = std::fs::remove_file(&log);
    std::env::set_var("TALK_IT_DONE_STOP_LOG", &log);
    let h = Arc::new(hand());
    let long = "abcdefgh ".repeat(400);
    let (mut worst, mut late) = (0, 0);
    for round in 0..10 {
        h.stops.arm();
        p.rename(110, "");
        let s = eyes::look(&h.reader).unwrap();
        let (h2, field, text) = (h.clone(), find(&s, "Letter"), long.clone());
        let t = std::thread::spawn(move || h2.type_text(&field, &text, false));
        nap(500 + round * 37);
        let at = Instant::now();
        tap(VK_ESCAPE);
        let r = t.join().unwrap();
        let ms = at.elapsed().as_millis();
        assert_eq!(r, Err(Slip::Stopped), "round {round}");
        worst = worst.max(ms);
        let at_once = p.text(110).len();
        let n = p.settled(110).len();
        late = late.max(n - at_once);
        assert!(n > 0 && n < long.len(), "it was in the middle: {n}");
    }
    h.stops.disarm();
    println!("slowest stop, seen from the app: {worst} ms; at most {late} letters were still on their way");
    let l = std::fs::read_to_string(&log).unwrap();
    println!("stop program: {}", l.replace('\n', ", "));
    assert_eq!(l.lines().count(), 10);
    assert!(l.lines().all(|x| x.ends_with("stopped")), "nobody had to be closed");
    assert!(worst < 200, "{worst} ms");
    // Without a task Esc belongs to the window.
    h.stops.arm();
    h.stops.disarm();
    tap(VK_ESCAPE);
    nap(100);
    assert!(!h.stops.stopped(), "Esc without a task is not ours");
}

/// One test, because a program can be watched only once.
#[test]
fn e2_when_he_takes_the_mouse_or_a_key_the_typing_ends() {
    if !real() {
        return;
    }
    let p = Practice::open("grip");
    let h = hand();
    grip::watch(vec![VK_ESCAPE.0 as u32, VK_F9.0 as u32], h.stops.clone()).unwrap();
    let way = |x: i32| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: x, dy: 0, mouseData: 0, dwFlags: MOUSEEVENTF_MOVE, time: 0, dwExtraInfo: 0 } } };
    let long = "She types and types, and he can take over whenever he likes. ".repeat(6);
    let s = eyes::look(&h.reader).unwrap();
    // What comes in the middle of the typing, and whether it is his hand.
    let cases: [(&str, Vec<INPUT>, bool); 5] = [
        ("nothing", vec![], false),
        ("a bump", vec![way(6), way(-5)], false),
        ("the talk key", vec![input(VK_F9, false), input(VK_F9, true)], false),
        ("the mouse", vec![way(60)], true),
        ("a key", vec![input(VK_RIGHT, false), input(VK_RIGHT, true)], true),
    ];
    for (what, his, stops) in cases {
        assert!(h.stops.arm() && grip::look(true), "{what}: Windows must tell about the devices");
        assert_eq!(grip::still_ms(), u64::MAX, "{what}: a new task knows nothing of before");
        h.type_text(&find(&s, "Letter"), " ", true).unwrap();
        assert_eq!(grip::still_ms(), u64::MAX, "{what}: her own keys are not his");
        grip::at_work(true);
        let after = std::thread::spawn(move || {
            nap(150);
            if !his.is_empty() {
                unsafe { SendInput(&his, std::mem::size_of::<INPUT>() as i32) };
            }
        });
        let t = Instant::now();
        let r = h.type_text(&find(&s, "Letter"), &long, true);
        println!("{what}: {r:?} after {} ms", t.elapsed().as_millis());
        after.join().unwrap();
        let there = p.settled(110);
        assert_eq!((r == Err(Slip::Stopped), h.stops.taken()), (stops, stops), "{what}");
        assert_eq!(there.len() < long.len(), stops, "{what}: {} of {} letters", there.len(), long.len());
        assert_eq!(grip::still_ms() < 60_000, stops, "{what}");
        grip::look(false);
    }
    // When no task is at work, nobody looks.
    send(&[way(60)]);
    nap(100);
    assert_eq!(grip::still_ms(), u64::MAX);
}

#[test]
fn f_a_hanging_app_is_closed_and_no_key_stays_down() {
    if !real() {
        return;
    }
    let log = std::env::temp_dir().join("talk-it-done-desktop-hang.log");
    for round in 0..5 {
        let _ = std::fs::remove_file(&log);
        let mut c = Command::new(env!("CARGO_BIN_EXE_practice")).arg("hang").env("TALK_IT_DONE_STOP_LOG", &log).stdout(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(c.stdout.take().unwrap()).read_line(&mut line).unwrap();
        assert_eq!(line.trim(), "hanging");
        nap(50);
        assert!(unsafe { GetAsyncKeyState(VK_LSHIFT.0 as i32) } < 0, "Shift is held");
        let at = Instant::now();
        tap(VK_ESCAPE);
        let end = loop {
            if let Some(s) = c.try_wait().unwrap() {
                break s;
            }
            assert!(at.elapsed() < Duration::from_secs(5), "round {round}: it was never closed");
            nap(5);
        };
        let ms = at.elapsed().as_millis();
        nap(60);
        assert_eq!(end.code(), Some(3));
        assert!(unsafe { GetAsyncKeyState(VK_LSHIFT.0 as i32) } >= 0, "round {round}: Shift is still held");
        println!("closed after {ms} ms; {}", std::fs::read_to_string(&log).unwrap_or_default().trim());
        assert!(ms < 400, "{ms} ms");
    }
}

#[test]
fn f2_a_hang_is_closed_when_the_app_itself_asks_for_the_stop() {
    if !real() {
        return;
    }
    let mut c = Command::new(env!("CARGO_BIN_EXE_practice")).arg("hang-stop").stdout(Stdio::null()).spawn().unwrap();
    let at = Instant::now();
    let end = loop {
        if let Some(s) = c.try_wait().unwrap() {
            break s;
        }
        assert!(at.elapsed() < Duration::from_secs(10), "it was never closed");
        nap(5);
    };
    nap(60);
    assert_eq!(end.code(), Some(3));
    assert!(unsafe { GetAsyncKeyState(VK_LSHIFT.0 as i32) } >= 0, "Shift is still held");
}

#[test]
fn g_a_key_pressed_by_software_is_no_yes() {
    if !real() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    keys::watch(0x78, tx).unwrap();
    send(&[input(VK_F9, false)]);
    nap(1200);
    assert!(keys::is_down(), "the key was seen");
    assert_eq!(keys::held_ms(), 0, "but not as a finger");
    send(&[input(VK_F9, true)]);
    nap(100);
    assert_eq!(rx.try_recv(), Ok(keys::Talk::Down));
    assert!(matches!(rx.try_recv(), Ok(keys::Talk::Up(ms)) if ms > 900));
}

/// A model that says what the test wrote down, on this PC.
fn model(answers: Vec<&'static str>) -> (u16, std::thread::JoinHandle<Vec<String>>) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let t = std::thread::spawn(move || {
        let mut asked = vec![];
        for a in answers {
            let (mut c, _) = l.accept().unwrap();
            let mut r = BufReader::new(c.try_clone().unwrap());
            let (mut n, mut line) = (0usize, String::new());
            loop {
                line.clear();
                r.read_line(&mut line).unwrap();
                if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                    n = v.trim().parse().unwrap();
                }
                if line.trim().is_empty() {
                    break;
                }
            }
            let mut b = vec![0; n];
            r.read_exact(&mut b).unwrap();
            asked.push(String::from_utf8_lossy(&b).to_string());
            let body = serde_json::json!({"choices": [{"message": {"content": a}}]}).to_string();
            write!(c, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
        asked
    });
    (port, t)
}
fn whole(name: &str, task: &str, answers: Vec<&'static str>) -> (String, Vec<String>, Vec<String>, String) {
    whole_with(name, task, answers, true)
}
fn whole_with(name: &str, task: &str, answers: Vec<&'static str>, pictures: bool) -> (String, Vec<String>, Vec<String>, String) {
    let p = Practice::open(name);
    let home = std::env::temp_dir().join(format!("talk-it-done-desktop-home-{name}"));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let (port, t) = model(answers);
    let model = serde_json::json!({"kind": "openai", "name": "test", "url": format!("http://127.0.0.1:{port}/v1")});
    std::fs::write(home.join("settings.json"), serde_json::json!({"speak": false, "pictures": pictures, "model": model}).to_string()).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_talk-it-done-desktop")).args(["do", task]).env("TALK_IT_DONE_HOME", &home).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    println!("{name}: {said}");
    let diary = std::fs::read_to_string(home.join("diary.log")).unwrap_or_default();
    (said, t.join().unwrap(), p.pressed(), diary)
}

#[test]
fn h_a_whole_task_with_proof() {
    if !real() {
        return;
    }
    let s = {
        let _p = Practice::open("numbers");
        eyes::look(&Reader::default()).unwrap()
    };
    let (letter, save) = (find(&s, "Letter").n, find(&s, "Save").n);
    let plan = format!(r#"{{"check":{{"kind":"text_shown","text":"Saved"}},"steps":[{{"do":"type","n":{letter},"text":"hello from the test"}},{{"do":"press","n":{save}}}],"last":true}}"#);
    let (said, asked, pressed, diary) = whole("done", "write hello from the test and save it", vec![Box::leak(plan.into_boxed_str())]);
    assert!(said.contains("Checked(Done)"), "{said}");
    assert_eq!(pressed, ["Save"]);
    assert!(asked[0].contains("write hello from the test and save it") && asked[0].contains("Practice"));
    assert!(diary.contains("end done") && !diary.contains("hello"), "{diary}");
}
#[test]
fn i_a_model_that_lies_is_found_out() {
    if !real() {
        return;
    }
    let s = {
        let _p = Practice::open("numbers");
        eyes::look(&Reader::default()).unwrap()
    };
    let plan = format!(r#"{{"check":{{"kind":"text_shown","text":"Saved"}},"steps":[{{"do":"press","n":{}}}],"last":true}}"#, find(&s, "Bold").n);
    let (said, asked, pressed, _) = whole("lie", "save it", vec![Box::leak(plan.into_boxed_str()), r#"{"finished":true}"#]);
    assert!(said.contains("Checked(NotDone"), "{said}");
    assert!(asked[1].contains("Not done yet"));
    assert_eq!(pressed, ["Bold"]);
}
/// The task and "undo that" need one session, so this runs in here and not in a program of its own.
fn session(answers: Vec<&'static str>) -> (Session, Pc) {
    let home = std::env::temp_dir().join("talk-it-done-desktop-home-undo");
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("TALK_IT_DONE_HOME", &home);
    let (port, _) = model(answers);
    let s = Settings { speak: false, model: Model { kind: "openai".into(), name: "test".into(), url: format!("http://127.0.0.1:{port}/v1") }, ..Default::default() };
    beside();
    let stops = Arc::new(Stops::start().unwrap());
    stops.arm();
    let mouth = Arc::new(talk_it_done_desktop::win::speak::Mouth::new(home.clone()));
    (Session::default(), Pc::new(&s, stops, Line::start(false), mouth))
}
#[test]
fn i3_undo_takes_the_text_back_and_nothing_else() {
    if !real() {
        return;
    }
    let p = Practice::open("undo");
    let texts = || [110, 111, 113].map(|id| p.text(id).replace('\r', "\n").replace("\n\n", "\n"));
    let before = ["Dear Anna,\nit is late. ", "Old name", "some notes"];
    for (id, t) in [110, 111, 113].into_iter().zip(before) {
        p.rename(id, &t.replace('\n', "\r\n"));
    }
    let s = eyes::look(&Reader::default()).unwrap();
    let n = |name| find(&s, name).n;
    let write = |check: &str| {
        let plan = format!(
            r#"{{"check":{check},"steps":[{{"do":"type","n":{},"text":"Grüße 😀\nand bye"}},{{"do":"type","n":{},"text":"New name","replace":true}},{{"do":"type","n":{},"text":" and\nmore"}}],"last":true}}"#,
            n("Letter"),
            n("Name"),
            n("Notes")
        );
        &*Box::leak(plan.into_boxed_str())
    };
    let first = write(r#"{"kind":"field_holds","name":"Name","text":"New name"}"#);
    let second = write(r#"{"kind":"field_holds","name":"Notes","text":"more"}"#);
    let (mut session, mut pc) = session(vec![first, second]);
    assert_eq!(session.run(&mut pc, "write it"), Ending::Checked(Outcome::Done));
    let written = ["Dear Anna,\nit is late. Grüße 😀\nand bye", "New name", "some notes and\nmore"];
    assert_eq!(texts(), written);
    let t = Instant::now();
    assert_eq!(session.run(&mut pc, "undo that"), Ending::Checked(Outcome::Done));
    println!("three texts taken back in {} ms", t.elapsed().as_millis());
    assert_eq!(texts(), before);
    // Again, and now he goes on writing in the last field. The newest text isn't as it was, so nothing at all is touched.
    assert_eq!(session.run(&mut pc, "write it again"), Ending::Checked(Outcome::Done));
    p.rename(113, "some notes and\r\nmore of mine");
    assert_eq!(session.run(&mut pc, "undo that"), Ending::CannotDo);
    assert_eq!(texts(), [written[0], written[1], "some notes and\nmore of mine"]);
    // The hand by itself: exactly this text, once.
    let h = hand();
    let name = find(&eyes::look(&h.reader).unwrap(), "Name");
    assert_eq!(h.take_out(&name, "name"), Ok(()));
    nap(100);
    assert_eq!(p.text(111), "New ");
    assert_eq!(h.take_out(&name, "name"), Err(Slip::Changed), "it isn't there any more");
    assert_eq!(p.text(111), "New ");
    assert!(p.pressed().is_empty());
}
#[test]
fn i4_an_undo_he_stopped_gives_the_whole_old_text_back_next_time() {
    if !real() {
        return;
    }
    let p = Practice::open("undo-stopped");
    // Longer than what Windows hands out as the value of a field.
    let old = "A line he wrote himself, with an ü.\r\n".repeat(160);
    p.rename(110, &old);
    let n = find(&eyes::look(&Reader::default()).unwrap(), "Letter").n;
    let plan = format!(r#"{{"check":{{"kind":"field_holds","name":"Letter","text":"New text"}},"steps":[{{"do":"type","n":{n},"text":"New text","replace":true}}],"last":true}}"#);
    let (mut session, mut pc) = session(vec![Box::leak(plan.into_boxed_str())]);
    assert_eq!(session.run(&mut pc, "write it"), Ending::Checked(Outcome::Done));
    assert_eq!(p.text(110), "New text");
    let esc = std::thread::spawn(|| {
        nap(1300);
        tap(VK_ESCAPE);
    });
    assert_eq!(session.run(&mut pc, "undo that"), Ending::Stopped);
    esc.join().unwrap();
    let half = p.settled(110);
    println!("after Esc {} of {} letters stand there", half.len(), old.len());
    assert!(!half.is_empty() && half.len() < old.len() && old.starts_with(&half), "{half:?}");
    pc.stops.arm();
    assert_eq!(session.run(&mut pc, "undo that"), Ending::Checked(Outcome::Done));
    assert_eq!(p.text(110), old);
    // A text that is longer than what is read never counts as read whole, also when Windows counts an emoji as two.
    let long = format!("😀 {}", "word ".repeat(5000));
    for (id, name) in [(110, "Letter"), (113, "Notes")] {
        p.rename(id, &long);
        nap(100);
        let i = find(&eyes::look(&Reader::default()).unwrap(), name);
        let v = i.value.as_deref().unwrap_or("");
        println!("{name}: read {} letters, {} units", v.chars().count(), v.encode_utf16().count());
        assert!(v.len() > 19_000, "it reads on where Windows cuts");
        assert!(v.starts_with("😀 word") && i.whole().is_none());
    }
}
/// A browser tells a little late what is selected. On the first real PC "undo that" gave up there.
#[test]
fn i5_undo_in_a_browser() {
    if !real() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("talk-it-done-desktop-browser-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = dir.join("page.html");
    std::fs::write(&page, "<title>Practice page</title><label for=t>Letter</label><br><textarea id=t rows=8 cols=60>Dear Anna, </textarea><button>Save</button>").unwrap();
    let edge = PathBuf::from(std::env::var("ProgramFiles(x86)").unwrap()).join("Microsoft\\Edge\\Application\\msedge.exe");
    let mut child = Command::new(edge)
        .arg(format!("--app=file:///{}", page.display().to_string().replace('\\', "/")))
        .arg(format!("--user-data-dir={}", dir.join("home").display()))
        .args(["--no-first-run", "--no-default-browser-check", "--do-not-de-elevate"])
        .spawn()
        .unwrap();
    let reader = Reader::default();
    let letter = || eyes::look(&reader).ok().and_then(|s| s.items.iter().find(|i| i.role == Role::Field && i.name == "Letter").cloned());
    wait_for("the page to open in front", 40, || {
        if let Ok(h) = unsafe { FindWindowW(None, wide("Practice page").ptr()) } {
            if eyes::front() != h {
                tap(VK_MENU);
                let _ = unsafe { SetForegroundWindow(h) };
            }
        }
        letter().is_some()
    });
    let n = letter().unwrap().n;
    let plan = format!(r#"{{"check":{{"kind":"field_holds","name":"Letter","text":"see you 😀 soon"}},"steps":[{{"do":"type","n":{n},"text":"see you 😀 soon"}}],"last":true}}"#);
    let (mut session, mut pc) = session(vec![Box::leak(plan.into_boxed_str())]);
    let text = || letter().and_then(|i| i.value).unwrap_or_default();
    let wrote = (session.run(&mut pc, "write it"), text());
    let back = (session.run(&mut pc, "undo that"), text());
    let _ = child.kill();
    let _ = child.wait();
    println!("in a browser: {wrote:?}, then {back:?}");
    assert_eq!(wrote, (Ending::Checked(Outcome::Done), "Dear Anna, see you 😀 soon".to_string()));
    assert_eq!(back, (Ending::Checked(Outcome::Done), "Dear Anna, ".to_string()));
}
/// The other windows: listed, read where they are, and brought to the front.
#[test]
fn i6_the_windows_behind_the_one_in_front() {
    if !real() {
        return;
    }
    let p = Practice::open("behind");
    let _ = unsafe { SetWindowTextW(p.h, wide("Sums").ptr()) };
    let long = format!("The sum is 128. {}", "And one more line. ".repeat(60));
    p.rename(110, &long);
    // A second one, right on top of it.
    let mut front = Command::new(env!("CARGO_BIN_EXE_practice")).arg("").spawn().unwrap();
    wait_for("the second window to cover the first", 10, || {
        let h = unsafe { FindWindowW(wide("TalkItDonePractice").ptr(), wide("Practice").ptr()) }.unwrap_or_default();
        if !h.is_invalid() && eyes::front() != h {
            tap(VK_MENU);
            let _ = unsafe { SetForegroundWindow(h) };
        }
        !h.is_invalid() && eyes::front() == h
    });
    nap(300);
    let h = hand();
    let t = Instant::now();
    let all = eyes::windows(&h.reader, || false);
    println!("{} windows in {} ms\n{}", all.len(), t.elapsed().as_millis(), line_core::prompt::windows(&all, 0));
    assert_eq!((all[0].stands, all[0].window.title.as_str()), (Stands::Front, "Practice"));
    let find_it = |all: &[line_core::screen::Listed]| all.iter().find(|o| o.window.id == eyes::id_of(p.h)).expect("it is on the list").clone();
    let it = find_it(&all);
    assert_eq!((it.stands, it.window.title.as_str(), it.window.app.as_str()), (Stands::Behind, "Sums", "practice"));

    // Reading it changes nothing about the list the hands work with.
    let here = eyes::look(&h.reader).unwrap();
    let there = eyes::read(&h.reader, &it.window).unwrap();
    assert_eq!(find(&there, "Letter").value.as_deref(), Some(long.as_str()));
    let told = line_core::prompt::text(&there);
    assert!(told.contains("title: Sums") && told.contains(long.trim()), "the whole text, not its beginning: {told}");
    assert_eq!(h.press(&find(&there, "Bold")), Err(Slip::Changed), "what was only read can't be pressed");
    assert_eq!(h.press(&find(&here, "Bold")), Ok(()));
    assert!(p.pressed().is_empty());

    assert_eq!(h.bring(&it.window), Ok(()));
    assert_eq!(eyes::front(), p.h);
    assert_eq!(h.press(&find(&eyes::look(&h.reader).unwrap(), "Bold")), Ok(()));
    wait_for("the press in the window that came to the front", 3, || p.pressed() == ["Bold"]);

    let _ = unsafe { ShowWindow(p.h, SW_MINIMIZE) };
    nap(400);
    let it = find_it(&eyes::windows(&h.reader, || false));
    assert_eq!(it.stands, Stands::Minimised);
    assert!(eyes::read(&h.reader, &it.window).unwrap_err().contains("minimised"));
    assert_eq!(h.bring(&it.window), Ok(()));
    assert!(eyes::front() == p.h && !unsafe { IsIconic(p.h) }.as_bool());

    // Gone, or somebody else's window by now.
    let mut other = it.window.clone();
    other.app = "notepad".into();
    assert_eq!(h.bring(&other), Err(Slip::Changed));
    let (id, title) = (it.window.id, it.window.title.clone());
    drop(p);
    assert_eq!(h.bring(&it.window), Err(Slip::Changed), "{title}");
    assert!(eyes::read(&h.reader, &it.window).is_err() && eyes::windows(&h.reader, || false).iter().all(|o| o.window.id != id));
    let _ = front.kill();
    let _ = front.wait();
}
/// A picture holds the window it is asked for, also when another one lies on top of it, and never what is private in it.
#[test]
fn i9_a_picture_of_one_window_without_what_is_private() {
    if !real() {
        return;
    }
    let p = Practice::open("picture");
    let _ = unsafe { SetWindowTextW(p.h, wide("Sums").ptr()) };
    p.rename(112, "my secret word");
    let r = Reader::default();
    let this = eyes::look(&r).unwrap();
    let id = this.window.id;
    // How many dark points there are in a control, and how many there could be.
    let dark = |name: &str| {
        let (s, a) = (r.run(8000, move |d| d.shot(id)).unwrap().unwrap(), find(&this, name).area);
        let all: Vec<[u8; 3]> = (a.1..a.1 + a.3).flat_map(|y| (a.0..a.0 + a.2).map(move |x| (x, y))).filter_map(|(x, y)| s.dot(x, y)).collect();
        (all.iter().filter(|d| d.iter().all(|c| *c < 90)).count(), all.len())
    };
    let all_black = |(n, of): (usize, usize)| n == of && of > 1000;
    assert!(all_black(dark("Password")), "{:?}", dark("Password"));
    let empty = dark("Letter").0;
    assert!(empty * 50 < dark("Letter").1, "an empty field is light: {:?}", dark("Letter"));

    // Another window with a lot of text right on top of it. The picture is still of the one below.
    let mut front = Command::new(env!("CARGO_BIN_EXE_practice")).arg("").spawn().unwrap();
    let top = || unsafe { FindWindowW(wide("TalkItDonePractice").ptr(), wide("Practice").ptr()) }.unwrap_or_default();
    wait_for("the second window to cover the first", 10, || {
        if !top().is_invalid() && eyes::front() != top() {
            tap(VK_MENU);
            let _ = unsafe { SetForegroundWindow(top()) };
        }
        !top().is_invalid() && eyes::front() == top()
    });
    let words = "MMMMMMMM ".repeat(200);
    unsafe { SendMessageW(GetDlgItem(Some(top()), 110).unwrap(), WM_SETTEXT, None, Some(LPARAM(wide(&words).ptr().0 as isize))) };
    nap(300);
    let covered = dark("Letter").0;
    p.rename(110, &words);
    nap(300);
    let full = dark("Letter").0;
    println!("dark points in the field: {empty} empty, {covered} while the other one is full, {full} when it is full itself");
    assert!(covered <= empty + 20 && full > empty + 1000);
    // A card number in it, and the whole field is gone.
    p.rename(110, "It is 4111 1111 1111 1111.");
    nap(300);
    assert!(all_black(dark("Letter")), "{:?}", dark("Letter"));
    // Far down in a long text. It counts when he scrolls there, and the beginning of the text says nothing about it.
    let long = format!("{}4111 1111 1111 1111", "A line like any other.\r\n".repeat(1500));
    p.rename(113, &long);
    nap(300);
    let light = dark("Notes");
    unsafe { SendMessageW(p.part(113), WM_VSCROLL, Some(WPARAM(SB_BOTTOM.0 as usize)), None) };
    nap(300);
    println!("a long text at its beginning: {light:?} dark, at its end: {:?}", dark("Notes"));
    assert!(!all_black(light) && all_black(dark("Notes")));
    let small = eyes::picture(&r, &this).unwrap();
    println!("{small:?}, {} bytes", small.jpeg.len());
    assert!(small.jpeg.starts_with(&[0xff, 0xd8, 0xff]) && small.size.0 > 500);
    let _ = front.kill();
    let _ = front.wait();

    drop(p);
    assert!(eyes::picture(&r, &this).is_err(), "a window that is gone");
}
/// The app itself: the picture goes to the AI with the question after it, and only when the settings allow it.
#[test]
fn i91_the_ai_gets_a_picture_when_it_asks_for_one() {
    if !real() {
        return;
    }
    for allowed in [true, false] {
        let (said, asked, pressed, diary) = whole_with("looks", "what does this window look like?", vec![r#"{"picture":0}"#, r#"{"answer":"A form with seven buttons."}"#], allowed);
        assert!(said.contains("Answered") && pressed.is_empty(), "{said}");
        assert!(!asked[0].contains("data:image"));
        assert_eq!((asked[1].contains("data:image/jpeg;base64,/9j/"), asked[1].contains("switched pictures off")), (allowed, !allowed));
        assert_eq!(diary.contains(" picture"), allowed, "{diary}");
    }
}
/// "Is a window called ... open?" is about his windows. The panel is there during every task and must not be the answer.
#[test]
fn i8_the_panel_is_no_answer() {
    if !real() {
        return;
    }
    let _p = Practice::open("beside-the-panel");
    let line = Line::start(false);
    line.show(Mood::Thinking, "Thinking", "");
    let panel = || unsafe { FindWindowW(wide("TalkItDonePaint").ptr(), wide(APP).ptr()) }.is_ok_and(|h| unsafe { IsWindowVisible(h) }.as_bool());
    wait_for("the panel", 10, panel);
    let all = eyes::titles();
    assert!(panel(), "it is still there after the look");
    line.close();
    assert!(all.iter().any(|t| t == "Practice") && !all.iter().any(|t| t == APP), "{all:?}");
}
/// A browser behind another window: which page it shows, and what stands there.
#[test]
fn i7_a_page_behind_another_window() {
    if !real() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("talk-it-done-desktop-behind-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = dir.join("page.html");
    std::fs::write(&page, "<title>Weather page</title><body style='background:#1e90ff'><h1>Tomorrow</h1><p>Rain from three in the afternoon.</p><button>Reload</button>").unwrap();
    let edge = PathBuf::from(std::env::var("ProgramFiles(x86)").unwrap()).join("Microsoft\\Edge\\Application\\msedge.exe");
    let mut child = Command::new(edge)
        .arg(format!("--app=file:///{}", page.display().to_string().replace('\\', "/")))
        .arg(format!("--user-data-dir={}", dir.join("home").display()))
        .args(["--no-first-run", "--no-default-browser-check", "--do-not-de-elevate"])
        .spawn()
        .unwrap();
    let the_page = || unsafe { FindWindowW(None, wide("Weather page").ptr()) }.unwrap_or_default();
    wait_for("the page to open", 40, || !the_page().is_invalid());
    nap(1500);
    let _p = Practice::open("before-a-page");
    let h = hand();
    // First a part of it can be seen, then nothing at all.
    let mut seen = vec![];
    for (x, y, w, t) in [(420, 200, 560, 420), (80, 80, 520, 380)] {
        let _ = unsafe { SetWindowPos(the_page(), None, x, y, w, t, SWP_NOZORDER | SWP_NOACTIVATE) };
        nap(1500);
        // A list is never held up for long. A browser that has only just started may still owe its address the first time.
        let listed = || {
            let at = Instant::now();
            let all = eyes::windows(&h.reader, || false);
            let it = all.iter().find(|o| o.window.title == "Weather page").expect("the page is on the list").clone();
            println!("listed in {} ms: {:?}, its address {:?}", at.elapsed().as_millis(), it.stands, it.window.page);
            it
        };
        let mut it = listed();
        if it.window.page.is_none() {
            nap(1000);
            it = listed();
        }
        let at = Instant::now();
        let s = eyes::read(&h.reader, &it.window).map(|s| line_core::prompt::text(&s));
        println!("read in {} ms: {s:?}", at.elapsed().as_millis());
        // The colour of the page near its lower right corner.
        let at = Instant::now();
        let (id, place) = (it.window.id, eyes::area(the_page()));
        let blue = h.reader.run(8000, move |d| d.shot(id)).and_then(|x| x).map(|s| s.dot(place.0 + place.2 - 60, place.1 + place.3 - 60));
        println!("picture in {} ms: {blue:?}", at.elapsed().as_millis());
        seen.push((it, s, blue));
    }
    let came = h.bring(&seen[1].0.window);
    let mut front = String::new();
    for _ in 0..30 {
        front = eyes::look(&h.reader).map(|s| line_core::prompt::screen(&s)).unwrap_or_default();
        if front.contains("Rain from three") {
            break;
        }
        nap(100);
    }
    let _ = child.kill();
    let _ = child.wait();
    let rain = "Rain from three in the afternoon.";
    let (it, text, blue) = &seen[0];
    assert!(it.stands == Stands::InView && it.window.page.as_deref().is_some_and(|p| p.starts_with("file://")), "{it:?}");
    assert!(text.as_ref().is_ok_and(|t| t.contains(rain)), "{text:?}");
    let is_blue = |d: &Option<[u8; 3]>| d.is_some_and(|d| d == [0x1e, 0x90, 0xff]);
    assert!(blue.as_ref().is_ok_and(is_blue), "{blue:?}");
    let (it, text, blue) = &seen[1];
    // Covered all over, a browser may draw nothing. Then there is no picture, and never a wrong one.
    assert!(blue.as_ref().map_or(true, is_blue), "{blue:?}");
    assert_eq!(it.stands, Stands::Behind);
    // Either all of it or a clear no. Never a page without its text, as if nothing stood there.
    assert!(text.as_ref().map_or_else(|e| e.contains("Bring it to the front"), |t| t.contains(rain)), "{text:?}");
    assert_eq!(came, Ok(()));
    assert!(front.contains(rain), "{front}");
}
#[test]
fn i2_it_shows_the_button_and_leaves_the_press_to_him() {
    if !real() {
        return;
    }
    let save = {
        let _p = Practice::open("numbers");
        find(&eyes::look(&Reader::default()).unwrap(), "Save")
    };
    // He presses Esc once the ring is there. The diary says when that is.
    let diary = std::env::temp_dir().join("talk-it-done-desktop-home-show").join("diary.log");
    let _ = std::fs::remove_file(&diary);
    let esc = std::thread::spawn(move || {
        let from = Instant::now();
        while !std::fs::read_to_string(&diary).unwrap_or_default().contains(" point ") {
            assert!(from.elapsed() < Duration::from_secs(60), "it never pointed");
            nap(50);
        }
        nap(2500);
        tap(VK_ESCAPE);
        Instant::now()
    });
    let show = format!(r#"{{"show":{{"n":{},"say":"Press Save."}},"last":false}}"#, save.n);
    let (said, asked, pressed, diary) = whole("show", "where do I save this?", vec![Box::leak(show.into_boxed_str())]);
    let late = esc.join().unwrap().elapsed();
    assert!(said.contains("Stopped"), "{said}");
    assert!(late < Duration::from_secs(5), "it went on for {late:?} after Esc");
    assert!(asked[0].contains("where do I save this?") && asked[0].contains("You only point"));
    let a = save.area;
    assert!(diary.contains(&format!(" point {} {} {} {}\n", a.0, a.1, a.2, a.3)), "{a:?} in {diary}");
    assert!(diary.contains("end stopped") && !diary.contains(" step ") && pressed.is_empty(), "{diary} {pressed:?}");
}
#[test]
fn j_dark_mode_there_and_back() {
    // It changes the whole PC, so only on a test machine.
    if !real() || std::env::var("CI").is_err() {
        return;
    }
    let was = talk_it_done_desktop::win::system::dark().unwrap();
    let word = |d: bool| if d { "turn on dark mode" } else { "turn off dark mode" };
    let (said, asked, _, _) = whole("dark", word(!was.programs), vec![]);
    assert!(said.contains("Checked(Done)"), "{said}");
    assert!(asked.is_empty());
    assert_eq!(talk_it_done_desktop::win::system::dark().unwrap().programs, !was.programs);
    talk_it_done_desktop::win::system::set_dark(was).unwrap();
}

fn wait_for(what: &str, seconds: u64, mut ok: impl FnMut() -> bool) {
    let from = Instant::now();
    while !ok() {
        assert!(from.elapsed() < Duration::from_secs(seconds), "waited {seconds} s for: {what}");
        nap(100);
    }
}
fn write_like_a_person(text: &str) {
    for c in text.encode_utf16() {
        let unit = |up| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: c, dwFlags: if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE }, time: 0, dwExtraInfo: 0 } },
        };
        send(&[unit(false), unit(true)]);
        nap(10);
    }
}

/// The app itself beside NVDA, a real screen reader. Only on a test machine: TALK_IT_DONE_NVDA is the path of its nvda.exe.
/// Our own answers come from our own voice, so they are not in NVDA's log. `pc.rs` has the test for their words.
#[test]
fn k_a_screen_reader_says_the_box_and_our_keys_still_work() {
    let Ok(nvda) = std::env::var("TALK_IT_DONE_NVDA") else { return };
    if !real() {
        return;
    }
    let dir = std::env::temp_dir().join("talk-it-done-desktop-nvda");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // No sound card is needed, and no question at the start.
    std::fs::write(dir.join("nvda.ini"), "[general]\n\tshowWelcomeDialogAtStartup = False\n[speech]\n\tsynth = silence\n[update]\n\tautoCheck = False\n\taskedAllowUsageStats = True\n").unwrap();
    let log = dir.join("nvda.log");
    // At level 12 its log holds every sentence it says.
    let mut reader =
        Command::new(&nvda).args(["--minimal", "--disable-addons", "--log-level=12"]).arg(format!("--log-file={}", log.display())).arg(format!("--config-path={}", dir.display())).spawn().unwrap();
    let said = || String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default()).lines().filter(|l| l.starts_with("Speaking ")).map(String::from).collect::<Vec<_>>();
    wait_for("NVDA to start", 90, || String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default()).contains("NVDA initialized"));
    let p = Practice::open("reader");
    wait_for("NVDA to say our test window, so it does speak", 20, || said().iter().any(|l| l.contains("Practice")));

    let letter = find(&eyes::look(&Reader::default()).unwrap(), "Letter").n;
    let long = "abcdefgh ".repeat(500);
    let plan = format!(r#"{{"check":{{"kind":"text_shown","text":"Never there"}},"steps":[{{"do":"type","n":{letter},"text":"{long}"}}]}}"#);
    let (port, asked) = model(vec![Box::leak(plan.into_boxed_str())]);
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("settings.json"), serde_json::json!({"speak": false, "model": {"kind": "openai", "name": "test", "url": format!("http://127.0.0.1:{port}/v1")}}).to_string()).unwrap();
    let mut app = Command::new(env!("CARGO_BIN_EXE_talk-it-done-desktop")).env("TALK_IT_DONE_HOME", &home).spawn().unwrap();
    wait_for("the app to start", 30, || unsafe { FindWindowW(wide("TalkItDoneTray").ptr(), None) }.is_ok());
    nap(1000);

    // He taps the talk key: the box opens, and NVDA says what it is for.
    let before = said().len();
    tap(VK_F9);
    let mut seen = std::collections::BTreeSet::new();
    wait_for("the box to open in front", 10, || {
        let open = unsafe { FindWindowW(wide("TalkItDoneType").ptr(), None) };
        if seen.insert((open.is_ok(), eyes::title_of(eyes::front()))) {
            println!("box open: {}, in front: {:?}", open.is_ok(), eyes::title_of(eyes::front()));
        }
        open.is_ok_and(|h| h == eyes::front())
    });
    wait_for("NVDA to say the name of the box", 10, || said()[before..].iter().any(|l| l.contains("Type what you want, then press Enter")));
    write_like_a_person("fill the letter");
    tap(VK_RETURN);
    // It types, and Esc stops it although NVDA watches the keys too.
    let began = || p.text(110).len() > 40;
    let from = Instant::now();
    while !began() && from.elapsed() < Duration::from_secs(30) {
        nap(100);
    }
    if !began() {
        println!("in front: {:?}, letters: {}, NVDA: {:?}\n{}", eyes::title_of(eyes::front()), p.text(110).len(), said().last(), std::fs::read_to_string(home.join("diary.log")).unwrap_or_default());
    }
    assert!(began(), "the typing did not begin within 30 s");
    let at = Instant::now();
    tap(VK_ESCAPE);
    wait_for("the stop", 5, || std::fs::read_to_string(home.join("diary.log")).unwrap_or_default().contains("end stopped"));
    println!("stopped after {} ms, seen from the diary", at.elapsed().as_millis());
    let n = p.text(110).len();
    nap(300);
    assert_eq!(p.text(110).len(), n, "nothing comes after the stop");
    assert!(n < long.len());
    assert!(asked.join().unwrap()[0].contains("fill the letter"));
    // After that it reads letter by letter.
    for l in said()[before..].iter().take(2) {
        println!("NVDA: {l}");
    }
    let _ = app.kill();
    let _ = app.wait();
    let _ = Command::new(&nvda).arg("--quit").status();
    nap(1000);
    let _ = reader.kill();
    let _ = reader.wait();
}

/// A program on the other side of `mcp`, such as Claude Code.
struct Claude {
    p: Child,
    out: BufReader<std::process::ChildStdout>,
    n: u64,
}
impl Claude {
    fn start(home: &std::path::Path) -> Self {
        let mut p = Command::new(env!("CARGO_BIN_EXE_talk-it-done-desktop")).arg("mcp").env("TALK_IT_DONE_HOME", home).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let out = BufReader::new(p.stdout.take().unwrap());
        let mut c = Claude { p, out, n: 0 };
        c.send("initialize", serde_json::json!({"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "claude-code", "version": "1"}}));
        assert_eq!(c.get()["serverInfo"]["name"], "talk-it-done-desktop");
        c
    }
    fn send(&mut self, method: &str, params: serde_json::Value) {
        self.n += 1;
        let l = serde_json::json!({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params});
        writeln!(self.p.stdin.as_ref().unwrap(), "{l}").unwrap();
    }
    fn get(&mut self) -> serde_json::Value {
        let mut l = String::new();
        self.out.read_line(&mut l).unwrap();
        let v: serde_json::Value = serde_json::from_str(&l).unwrap();
        assert_eq!(v["id"], self.n);
        v["result"].clone()
    }
    fn wants(&mut self, tool: &str, arguments: serde_json::Value) {
        self.send("tools/call", serde_json::json!({"name": tool, "arguments": arguments}));
    }
    /// What came of it, and whether nothing came of it.
    fn got(&mut self) -> (String, bool) {
        let v = self.get();
        (v["content"][0]["text"].as_str().unwrap().into(), v["isError"] == true)
    }
    fn call(&mut self, tool: &str, arguments: serde_json::Value) -> (String, bool) {
        self.wants(tool, arguments);
        self.got()
    }
}

#[test]
fn l_claude_code_goes_through_the_same_rules() {
    if !real() {
        return;
    }
    use serde_json::json;
    beside();
    let home = std::env::temp_dir().join("talk-it-done-desktop-home-claude");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let start = |on: bool| {
        std::fs::write(home.join("settings.json"), json!({"speak": false, "claude_code": on}).to_string()).unwrap();
        let app = Command::new(env!("CARGO_BIN_EXE_talk-it-done-desktop")).env("TALK_IT_DONE_HOME", &home).spawn().unwrap();
        wait_for("the app to start", 30, || unsafe { FindWindowW(wide("TalkItDoneTray").ptr(), None) }.is_ok());
        nap(1000);
        app
    };
    let end = |mut app: Child| {
        let _ = app.kill();
        let _ = app.wait();
        wait_for("the app to be gone", 10, || unsafe { FindWindowW(wide("TalkItDoneTray").ptr(), None) }.is_err());
    };
    let diary = || std::fs::read_to_string(home.join("diary.log")).unwrap_or_default();
    let number = |line: &str| line.split(' ').next().unwrap().parse::<u32>().unwrap();
    let press_bold = |list: &str| json!({"why": "Make it bold", "steps": [{"do": "press", "n": number(list.lines().find(|l| l.contains("\"Bold\"")).unwrap())}]});

    // He hasn't switched it on.
    let app = start(false);
    let mut c = Claude::start(&home);
    let (said, bad) = c.call("look", json!({}));
    assert!(bad && said.contains("has not let other programs use this PC"), "{said}");
    end(app);

    let app = start(true);
    let p = Practice::open("claude");
    let (said, bad) = c.call("look", json!({}));
    assert!(!bad && said.contains("Practice") && said.contains("\"Bold\""), "{said}");

    // It can press the talk key like any other program, twice and long enough. That is no yes, and Esc ends it.
    c.wants("act", press_bold(&said));
    wait_for("the question", 20, || diary().contains("asked R21"));
    for _ in 0..2 {
        send(&[input(VK_F9, false)]);
        nap(1500);
        send(&[input(VK_F9, true)]);
        nap(300);
    }
    tap(VK_ESCAPE);
    let (said, bad) = c.got();
    println!("after Esc: {said}");
    assert!(bad && !diary().contains("yes R"), "{said}\n{}", diary());
    assert!(p.pressed().is_empty() && said.contains("Step 1"), "{said}");
    // It can't ask again at once: first he gets his talk key back.
    let (said, bad) = c.call("look", json!({}));
    assert!(bad && said.contains("has just said no, or stopped you"), "{said}");
    nap(10_500);

    // A window that is behind comes to the front. That changes nothing, so it isn't asked.
    let mut other = Command::new(env!("CARGO_BIN_EXE_practice")).arg("").spawn().unwrap();
    wait_for("another window in front", 10, || {
        let h = unsafe { FindWindowW(wide("TalkItDonePractice").ptr(), None) }.unwrap_or_default();
        if h != p.h && !h.is_invalid() {
            tap(VK_MENU);
            unsafe {
                let _ = SetForegroundWindow(h);
            }
        }
        nap(200);
        eyes::front() == h && h != p.h
    });
    let (list, bad) = c.call("windows", json!({}));
    let behind = list.lines().find(|l| l.contains("practice \"Practice\"") && !l.contains("in front")).unwrap_or_else(|| panic!("{list}"));
    assert!(!bad);
    let n = number(behind);
    let (text, bad) = c.call("read_window", json!({"window": n}));
    assert!(!bad && text.contains("Practice"), "{text}");
    let (said, bad) = c.call("act", json!({"why": "Go back to the first window", "steps": [{"do": "bring", "window": n}]}));
    println!("brought: {}", said.lines().next().unwrap_or_default());
    assert!(!bad && eyes::front() == p.h, "{said}\nin front: {}", eyes::title_of(eyes::front()));

    // A question stays until somebody answers it or it is called off, and the next one may come right after that.
    let asked = || diary().matches("asked R21").count();
    for _ in 0..8 {
        let (said, bad) = c.call("look", json!({}));
        assert!(!bad, "{said}");
        let before = asked();
        c.wants("act", press_bold(&said));
        wait_for("the question", 20, || asked() > before);
        nap(1000);
        assert!(diary().lines().last().is_some_and(|l| l.contains("asked R21")), "{}", diary());
        writeln!(c.p.stdin.as_ref().unwrap(), "{}", json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": c.n}})).unwrap();
        wait_for("the end of the question", 10, || diary().lines().last().is_some_and(|l| l.contains("end stopped")));
    }

    // It goes away in the middle of a question. Then the question goes away, too.
    let (said, bad) = c.call("look", json!({}));
    assert!(!bad, "{said}");
    let before = asked();
    c.wants("act", press_bold(&said));
    wait_for("the question", 20, || asked() > before);
    let _ = c.p.kill();
    let _ = c.p.wait();
    wait_for("the end of the visit", 10, || diary().lines().last().is_some_and(|l| l.contains("end stopped")));
    assert!(p.pressed().is_empty());
    let _ = other.kill();
    let _ = other.wait();
    end(app);
}
