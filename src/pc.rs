//! touches: files
//! The real PC, in the shape the thinking part expects. Everything here hands on to the files in `win`.
use crate::files::{self, local_path};
use crate::guest::Guest;
use crate::models::{base64, Brain};
use crate::settings::Settings;
use crate::win::door::Reply;
use crate::win::eyes::{self, Reader};
use crate::win::hands::Hand;
use crate::win::paint::Line;
use crate::win::sound::{self, Tone};
use crate::win::speak::Mouth;
use crate::win::stop::Stops;
use crate::win::{grip, keys, now_ms, system};
use line_core::aloud::question;
use line_core::echo::State;
use line_core::proof::{Check, Reading};
use line_core::screen::{host_of, is_browser, Item, Listed, Role, Screen, Window};
use line_core::words::plain;
use line_core::world::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::time::Duration;

/// So long he has to hold the key for a yes.
pub const YES_MS: u64 = 1200;
/// Shorter than this is a tap, and a tap means no.
const TAP_MS: u64 = 300;
/// A hold that began this soon was meant for something else: he can't have read the question yet.
const READ_MS: u64 = 1000;
const ASK_MS: u64 = 60_000;
/// His hands have to be still for so long before she takes the mouse or the keys.
const STILL_MS: u64 = 700;
/// So long she waits for that. Then he has other things to do.
const WAIT_MS: u64 = 60_000;
/// A shorter wait is nothing to talk about.
const SHORT_MS: u64 = 300;

/// A question is open: the talk key now means yes and nothing else.
pub static ASKING: AtomicBool = AtomicBool::new(false);
/// The AI is thinking, or it is about to. Nothing is said meanwhile, so `app` lets a tone be heard now and then.
pub static THINKING: AtomicBool = AtomicBool::new(false);
/// The task is for somebody else: another room, or another program. Then the answers go there, and here only the panel shows
/// them.
pub static FAR: AtomicBool = AtomicBool::new(false);

/// Whom a task is for, when it isn't for him at the PC.
pub enum For {
    Echo(Reply),
    Program(Guest),
}

type Stamp = Option<(u64, std::time::SystemTime)>;

pub struct Pc {
    pub reader: Arc<Reader>,
    pub stops: Arc<Stops>,
    hand: Hand,
    line: Line,
    mouth: Arc<Mouth>,
    brain: Brain,
    key: String,
    speak: bool,
    pictures: bool,
    apps: Vec<(String, String)>,
    file: Option<(PathBuf, Stamp)>,
    moved: Option<Moved>,
    /// Where the answers go, and the last one.
    far: Option<For>,
    said: String,
}

impl Pc {
    pub fn new(s: &Settings, stops: Arc<Stops>, line: Line, mouth: Arc<Mouth>) -> Self {
        let reader = Arc::new(Reader::default());
        Pc {
            hand: Hand { reader: reader.clone(), stops: stops.clone() },
            reader,
            stops,
            line,
            mouth,
            brain: Brain::new(s.model.clone()),
            key: s.talk_key.clone(),
            speak: s.speak,
            pictures: s.pictures,
            apps: vec![],
            file: None,
            moved: None,
            far: None,
            said: String::new(),
        }
    }
    /// From here on this is for somebody else, or for him at the PC again. Gives back whom it was for.
    pub fn answer_to(&mut self, far: Option<For>) -> Option<For> {
        FAR.store(far.is_some(), SeqCst);
        self.said.clear();
        std::mem::replace(&mut self.far, far)
    }
    /// The last thing she said to somebody else.
    pub fn said(&self) -> &str {
        &self.said
    }
    fn stamp(p: &PathBuf) -> Stamp {
        std::fs::metadata(p).ok().filter(|m| m.is_file()).and_then(|m| Some((m.len(), m.modified().ok()?)))
    }
}

/// Does the program in front go by this name?
pub fn goes_by(name: &str, title: &str, app: &str) -> bool {
    let (n, t) = (plain(name), plain(title));
    let short = |s: &str| s.replace(' ', "");
    !n.is_empty() && (format!(" {t} ").contains(&format!(" {n} ")) || short(&plain(app)) == short(&n) || !app.is_empty() && format!(" {n} ").contains(&format!(" {} ", plain(app))))
}

pub fn page_is(page: &str, starts: &str) -> bool {
    let cut = |u: &str| {
        let u = u.trim().to_lowercase();
        let u = u.split_once("://").map(|x| x.1.to_string()).unwrap_or(u);
        u.strip_prefix("www.").map(String::from).unwrap_or(u).trim_end_matches('/').to_string()
    };
    let (p, s) = (cut(page), cut(starts));
    let strip = |h: String| h.strip_prefix("www.").map(String::from).unwrap_or(h);
    strip(host_of(page)) == strip(host_of(starts)) && p.starts_with(&s)
}

impl Pc {
    fn reading(&mut self, c: &Check) -> Reading {
        let is = |b: bool| if b { Reading::Yes } else { Reading::No };
        let from = |r: Result<bool, String>| r.map(is).unwrap_or_else(Reading::Unknown);
        match c {
            Check::DarkMode { on } => from(system::dark().map(|d| d == *on)),
            Check::Volume { percent } => from(system::volume().map(|v| v.abs_diff(*percent) <= 1)),
            Check::Muted { on } => from(system::muted().map(|m| m == *on)),
            Check::WindowOpen { title, open } => {
                let t = plain(title);
                is(eyes::titles().iter().any(|x| plain(x).contains(&t)) == *open)
            }
            Check::InFront { name } => {
                let w = eyes::window_of(eyes::front());
                is(goes_by(name, &w.title, &w.app))
            }
            Check::FileSaved { path } => match &self.file {
                Some((p, was)) => is(Self::stamp(p).is_some_and(|s| Some(s) != *was)),
                None => Reading::Unknown(format!("{path} isn't a place on this PC I can look at")),
            },
            Check::FileMoved { .. } => self.moved.as_ref().map(|m| is(files::arrived(m))).unwrap_or(Reading::Unknown("I couldn't find that file before I started".into())),
            Check::CannotTell { why } => Reading::Unknown(why.clone()),
            Check::TextShown { .. } | Check::FieldHolds { .. } | Check::SwitchIs { .. } | Check::PageIs { .. } => match eyes::look(&self.reader) {
                Err(e) => Reading::Unknown(e),
                Ok(s) => on_screen(c, &s),
            },
        }
    }
}

/// The checks that need the list of controls.
pub fn on_screen(c: &Check, s: &Screen) -> Reading {
    let has = |i: &Item, t: &str| {
        let flat = |x: &str| x.replace("\r\n", "\n").replace('\r', "\n").to_lowercase();
        flat(&i.name).contains(&flat(t)) || i.value.as_deref().is_some_and(|v| flat(v).contains(&flat(t)))
    };
    let miss = || if s.cut { Reading::Unknown("there is more in this window than I can read".into()) } else { Reading::No };
    match c {
        Check::TextShown { text } => {
            if s.items.iter().any(|i| has(i, text)) {
                Reading::Yes
            } else {
                miss()
            }
        }
        Check::FieldHolds { name, text } => {
            let fit = |i: &&Item| i.role == Role::Field && (plain(&i.name) == plain(name) || name.trim().is_empty() && (i.multiline || i.focused));
            let mut found = s.items.iter().filter(fit).peekable();
            if found.peek().is_none() {
                return miss();
            }
            if found.any(|i| i.value.as_deref().is_some_and(|v| v.replace("\r\n", "\n").replace('\r', "\n").contains(&text.replace("\r\n", "\n")))) {
                Reading::Yes
            } else {
                Reading::No
            }
        }
        Check::SwitchIs { name, on } => {
            let v: Vec<bool> = s.items.iter().filter(|i| plain(&i.name) == plain(name)).filter_map(|i| i.on).collect();
            match v.as_slice() {
                [one] => {
                    if one == on {
                        Reading::Yes
                    } else {
                        Reading::No
                    }
                }
                [] => Reading::Unknown(format!("I can't find a switch called {name}")),
                _ => Reading::Unknown(format!("there are several switches called {name}")),
            }
        }
        Check::PageIs { starts } => match &s.window.page {
            Some(p) if page_is(p, starts) => Reading::Yes,
            None if is_browser(&s.window.app) => Reading::Unknown("the browser doesn't tell which page it shows".into()),
            _ => Reading::No,
        },
        _ => Reading::Unknown("I can't read that on the screen".into()),
    }
}

impl Eyes for Pc {
    fn look(&mut self) -> Result<Screen, String> {
        eyes::look(&self.reader)
    }
    fn windows(&mut self) -> Vec<Listed> {
        eyes::windows(&self.reader, || self.stops.stopped())
    }
    fn peek(&mut self, w: &Window) -> Result<Screen, String> {
        eyes::read(&self.reader, w)
    }
    fn picture(&mut self, of: &Screen) -> Result<Picture, String> {
        if !self.pictures {
            return Err("the person has switched pictures off in the settings".into());
        }
        eyes::picture(&self.reader, of)
    }
    fn begin(&mut self, c: &Check) -> Reading {
        (self.file, self.moved) = (None, None);
        if let Check::FileMoved { from, to } = c {
            self.moved = files::find(from, to).ok();
        }
        if let Check::FileSaved { path } = c {
            self.file = local_path(path).map(|p| {
                let s = Self::stamp(&p);
                (p, s)
            });
        }
        self.reading(c)
    }
    fn read(&mut self, c: &Check) -> Reading {
        self.reading(c)
    }
}

impl Hands for Pc {
    fn press(&mut self, i: &Item) -> Result<(), Slip> {
        self.hand.press(i)
    }
    fn type_text(&mut self, i: &Item, text: &str, replace: bool) -> Result<(), Slip> {
        self.hand.type_text(i, text, replace)
    }
    fn take_out(&mut self, i: &Item, text: &str) -> Result<(), Slip> {
        self.hand.take_out(i, text)
    }
    fn keys(&mut self, window: u64, focus: Option<&Item>, k: &str) -> Result<(), Slip> {
        self.hand.keys(window, focus, k)
    }
    fn scroll(&mut self, i: &Item, down: bool) -> Result<(), Slip> {
        self.hand.scroll(i, down)
    }
    fn open_app(&mut self, name: &str) -> Result<(), Slip> {
        self.apps();
        let id = self.apps.iter().find(|a| a.0 == name).map(|a| a.1.clone()).ok_or_else(|| Slip::Failed(format!("there is no program called {name}")))?;
        self.guarded(|| system::open_app(&id))
    }
    fn open_page(&mut self, url: &str) -> Result<(), Slip> {
        let url = url.to_string();
        self.guarded(move || system::open_page(&url))
    }
    fn bring(&mut self, w: &Window) -> Result<(), Slip> {
        self.hand.bring(w)
    }
    fn find_file(&mut self, from: &str, to: &str) -> Result<Moved, String> {
        files::find(from, to)
    }
    fn move_file(&mut self, m: &Moved) -> Result<(), Slip> {
        self.guarded(|| files::put(m))
    }
    fn volume(&mut self) -> Result<u8, Slip> {
        system::volume().map_err(Slip::Failed)
    }
    fn set_volume(&mut self, p: u8) -> Result<(), Slip> {
        self.guarded(|| system::set_volume(p).map_err(Slip::Failed))
    }
    fn set_muted(&mut self, on: bool) -> Result<(), Slip> {
        self.guarded(|| system::set_muted(on).map_err(Slip::Failed))
    }
    fn set_dark(&mut self, on: bool) -> Result<(), Slip> {
        self.guarded(|| system::set_dark(on).map_err(Slip::Failed))
    }
    fn apps(&mut self) -> Vec<String> {
        if self.apps.is_empty() {
            self.apps = system::apps();
        }
        self.apps.iter().map(|a| a.0.clone()).collect()
    }
}
impl Pc {
    /// Aloud at the PC, also when the task came from another room.
    fn here(&self, words: &str) {
        if self.speak {
            self.mouth.say(words);
        }
    }
    fn guarded(&self, f: impl FnOnce() -> Result<(), Slip>) -> Result<(), Slip> {
        if self.stops.stopped() {
            Err(Slip::Stopped)
        } else {
            f()
        }
    }
}

impl Model for Pc {
    fn ask(&mut self, system: &str, talk: &[Said]) -> Result<String, String> {
        if let (Some(For::Program(g)), Some(last)) = (&mut self.far, talk.last()) {
            let (line, picture) = (&self.line, last.picture.as_ref().map(|p| base64(&p.jpeg)));
            return g.ask(&last.text, picture, &self.stops, || line.show(Mood::Resting, "", ""));
        }
        let s = self.stops.clone();
        self.brain.ask(system, talk, &move || s.stopped())
    }
}

impl Human for Pc {
    fn show(&mut self, mood: Mood, words: &str) {
        let (at_work, mut whole) = (matches!(mood, Mood::Thinking | Mood::Pointing(..)), words.to_string());
        let hint = match &self.far {
            _ if !at_work => String::new(),
            None => "Esc stops it".into(),
            Some(For::Echo(_)) => "From the Echo. Esc stops it".into(),
            Some(For::Program(g)) => {
                if words.is_empty() {
                    whole.clone_from(&g.why);
                }
                format!("{} does this. Esc stops it", g.name)
            }
        };
        THINKING.store(mood == Mood::Thinking, SeqCst);
        self.line.show(mood, &whole, &hint);
    }
    fn say(&mut self, words: &str) {
        if self.far.is_some() {
            self.said = words.into();
        } else if self.speak {
            self.mouth.say(words);
        }
    }
    fn hush(&mut self) {
        self.mouth.hush();
    }
    fn may_i(&mut self, what: &str, why: &str, at: Option<(i32, i32, i32, i32)>) -> Answer {
        ASKING.store(true, SeqCst);
        let (words, hint) = (format!("{what}?\n{}", first_up(why)), format!("Hold {} until the bar is full: yes.   Tap it: no.   Esc: stop.", self.key));
        let mut turn = Turn::new(self.far.is_some(), now_ms());
        if let Some(far) = &self.far {
            let asks = format!("{} {}.", question(what), first_up(why));
            let (from, somebody) = match far {
                For::Echo(to) => {
                    to.send(State::Asks, &asks);
                    ("From the Echo".to_string(), "Somebody asks from the Echo".to_string())
                }
                For::Program(g) => (g.name.clone(), format!("{} asks", g.name)),
            };
            self.line.ask(Mood::NeedsYou, &format!("{from}: {words}"), &format!("Press {} when you are here.   Esc: stop.", self.key), at);
            self.here(&format!("{somebody}. {asks} Press {} when you are here.", self.key));
        } else {
            self.line.ask(Mood::NeedsYou, &words, &hint, at);
            self.here(&aloud(what, why, &self.key));
        }
        // The last hold that counted, to tell a tap when it ends.
        let mut last = (0, 0);
        let answer = loop {
            if self.stops.stopped() {
                break Answer::Stop;
            }
            if now_ms() > turn.asked + ASK_MS {
                self.mouth.hush();
                break Answer::No;
            }
            if turn.comes(now_ms(), keys::since()) {
                self.line.ask(Mood::NeedsYou, &words, &hint, at);
                self.here(&aloud(what, why, &self.key));
            }
            let fresh = turn.counts(keys::since());
            let held = if fresh { keys::held_ms() } else { 0 };
            self.line.held(held as f32 / YES_MS as f32);
            if held > 0 {
                last = (keys::since(), held);
            } else if last.0 != 0 && !keys::is_down() {
                if last.1 < TAP_MS {
                    self.mouth.hush();
                    break Answer::No;
                }
                // Let go too early for a yes and too late for a no: he can try again.
                last = (0, 0);
            }
            if fresh && keys::held_ms() >= YES_MS {
                self.mouth.hush();
                if self.speak {
                    sound::play(Tone::Yes);
                }
                break Answer::Yes(Consent::from_a_key());
            }
            std::thread::sleep(Duration::from_millis(15));
        };
        ASKING.store(false, SeqCst);
        answer
    }
    fn my_turn(&mut self) -> bool {
        let (from, mut told) = (now_ms(), false);
        while grip::still_ms() < STILL_MS && !self.stops.stopped() {
            let waited = now_ms() - from;
            if waited > WAIT_MS {
                self.stops.take_over();
            }
            if waited > SHORT_MS && !told {
                told = true;
                self.show(Mood::Thinking, "I wait until you let go of the mouse and the keys");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        grip::at_work(true);
        told
    }
    fn let_go(&mut self) -> bool {
        grip::at_work(false);
        self.stops.taken()
    }
    fn stopped(&mut self) -> bool {
        self.stops.stopped()
    }
}

/// The question as it is said. Whoever doesn't see the screen has to hear how to answer.
fn aloud(what: &str, why: &str, key: &str) -> String {
    format!("{} {}. Hold {key} for yes. Tap it for no.", question(what), first_up(why))
}

/// Did this hold begin after he could read the question? A key that is still down from before doesn't count.
fn began_after(asked: u64, since: u64) -> bool {
    since >= asked + READ_MS
}

/// When a finger on the key is an answer. Nobody at the PC waits for a question from another room: whoever presses the key then
/// wants to talk or to type. So the first press only says that he is there, and then he is asked.
struct Turn {
    here: bool,
    asked: u64,
}
impl Turn {
    fn new(far: bool, now: u64) -> Self {
        Turn { here: !far, asked: now }
    }
    /// True once: he has just come, so ask him.
    fn comes(&mut self, now: u64, since: u64) -> bool {
        if self.here || since < self.asked {
            return false;
        }
        (self.here, self.asked) = (true, now);
        true
    }
    fn counts(&self, since: u64) -> bool {
        self.here && began_after(self.asked, since)
    }
}

pub fn first_up(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

impl Clock for Pc {
    fn wait(&mut self, ms: u32) {
        let end = now_ms() + ms as u64;
        while now_ms() < end && !self.stops.stopped() {
            std::thread::sleep(Duration::from_millis((end - now_ms().min(end)).min(20)));
        }
    }
    fn now(&mut self) -> u64 {
        now_ms()
    }
    fn time_of_day(&mut self) -> String {
        system::time_of_day()
    }
}

impl Diary for Pc {
    fn note(&mut self, event: &str, detail: &str) {
        crate::diary::note(event, detail);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_question_says_how_to_answer() {
        let t = aloud("Press \"Pay $12\" in \"Shop\"", "there is an amount of money on it", "Right Ctrl");
        assert_eq!(t, "Shall I press \"Pay $12\" in \"Shop\"? There is an amount of money on it. Hold Right Ctrl for yes. Tap it for no.");
    }
    #[test]
    fn a_hold_from_before_the_question_is_no_yes() {
        assert!(!began_after(5000, 0), "no finger on the key");
        assert!(!began_after(5000, 4900) && !began_after(5000, 5600), "it began before he could read");
        assert!(began_after(5000, 6000));
    }
    #[test]
    fn a_question_from_another_room_takes_two_presses() {
        let mut t = Turn::new(true, 5000);
        assert!(!t.comes(5100, 0) && !t.counts(0));
        assert!(!t.comes(5100, 4000) && !t.counts(4000), "the key was down before the question came");
        // Half a minute later he holds it to talk. However long he holds it, that is no yes.
        assert!(!t.counts(35_000) && t.comes(35_010, 35_000) && !t.comes(35_030, 35_000) && !t.counts(35_000));
        assert!(!t.counts(35_900) && t.counts(36_100), "now he has heard it");
        let mut near = Turn::new(false, 5000);
        assert!(!near.comes(7000, 6500) && near.counts(6500), "here one is enough");
    }
    fn item(role: Role, name: &str, value: Option<&str>, on: Option<bool>) -> Item {
        Item { n: 1, key: "k".into(), role, name: name.into(), value: value.map(Into::into), on, enabled: true, focused: false, password: false, multiline: false, rich: false, area: (0, 0, 9, 9) }
    }
    fn reads(c: Check, items: Vec<Item>, cut: bool) -> Reading {
        on_screen(&c, &Screen { items, cut, ..Default::default() })
    }
    #[test]
    fn text_on_the_screen() {
        let c = || Check::TextShown { text: "saved".into() };
        assert_eq!(reads(c(), vec![item(Role::Text, "All Saved.", None, None)], false), Reading::Yes);
        assert_eq!(reads(c(), vec![item(Role::Field, "x", Some("was saved"), None)], false), Reading::Yes);
        assert_eq!(reads(c(), vec![item(Role::Text, "Saving", None, None)], false), Reading::No);
        assert!(matches!(reads(c(), vec![item(Role::Text, "Saving", None, None)], true), Reading::Unknown(_)), "a list that was cut proves no absence");
    }
    #[test]
    fn text_in_a_field() {
        let c = |name: &str| Check::FieldHolds { name: name.into(), text: "a\nb".into() };
        assert_eq!(reads(c("Name"), vec![item(Role::Field, "name:", Some("xa\r\nb"), None)], false), Reading::Yes);
        assert_eq!(reads(c("Name"), vec![item(Role::Field, "Name", Some("ab"), None)], false), Reading::No);
        assert_eq!(reads(c("Name"), vec![item(Role::Field, "City", Some("a\nb"), None)], false), Reading::No);
        assert!(matches!(reads(c("Name"), vec![item(Role::Field, "City", Some("a\nb"), None)], true), Reading::Unknown(_)));
        assert_eq!(reads(c("Name"), vec![item(Role::Text, "Name", Some("a\nb"), None)], false), Reading::No, "a label is no field");
    }
    #[test]
    fn switches() {
        let c = |on| Check::SwitchIs { name: "Wi-Fi".into(), on };
        assert_eq!(reads(c(true), vec![item(Role::Tick, "Wi-Fi", None, Some(true))], false), Reading::Yes);
        assert_eq!(reads(c(true), vec![item(Role::Tick, "Wi-Fi", None, Some(false))], false), Reading::No);
        assert!(matches!(reads(c(true), vec![], false), Reading::Unknown(_)));
        let two = || item(Role::Tick, "Wi-Fi", None, Some(true));
        assert!(matches!(reads(c(true), vec![two(), two()], false), Reading::Unknown(_)), "two with one name");
    }
    #[test]
    fn a_browser_that_does_not_tell_its_page() {
        let c = Check::PageIs { starts: "https://a.example".into() };
        let mut s = Screen::default();
        assert_eq!(on_screen(&c, &s), Reading::No);
        s.window.app = "chrome".into();
        assert!(matches!(on_screen(&c, &s), Reading::Unknown(_)));
        s.window.page = Some("https://a.example/x".into());
        assert_eq!(on_screen(&c, &s), Reading::Yes);
    }
    #[test]
    fn names_and_pages() {
        assert!(goes_by("Notepad", "Untitled - Notepad", "notepad"));
        assert!(goes_by("Visual Studio Code", "x", "code") && !goes_by("Word", "Password list", "notepad"));
        assert!(page_is("https://www.youtube.com/", "https://youtube.com"));
        assert!(page_is("https://en.wikipedia.org/wiki/Line", "https://en.wikipedia.org/wiki"));
        assert!(!page_is("https://youtube.com.evil.example/", "https://youtube.com"));
    }
}
