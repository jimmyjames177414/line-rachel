//! A pretend PC: a few windows, a clock that only moves when somebody waits, and a model that says what the test wrote down.
#![allow(dead_code)]
use line_core::proof::{Check, Reading};
use line_core::screen::{Item, Listed, Role, Screen, Stands, Window};
use line_core::world::*;
use std::collections::{BTreeMap, VecDeque};

pub fn item(n: u32, role: Role, name: &str) -> Item {
    Item { n, key: format!("k{n}"), role, name: name.into(), value: None, on: None, enabled: true, focused: false, password: false, multiline: false, rich: false, area: (100, 100, 80, 30) }
}
pub fn field(n: u32, name: &str, many: bool) -> Item {
    Item { multiline: many, value: Some(String::new()), ..item(n, Role::Field, name) }
}
pub fn window(id: u64, app: &str, title: &str) -> Window {
    Window { id, title: title.into(), app: app.into(), page: None, elevated: false }
}

pub fn dice(mut seed: u64) -> impl FnMut(u64) -> u64 {
    move |n| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    }
}

type Hook = Box<dyn FnMut(&mut Pc)>;

#[derive(Default)]
pub struct Pc {
    pub screen: Screen,
    /// Other open windows, behind the one in front.
    pub others: Vec<Screen>,
    pub model: VecDeque<Result<String, String>>,
    /// What the model was sent, newest last.
    pub sent: Vec<String>,
    /// How many pictures went along each time.
    pub pictures: Vec<usize>,
    /// Which windows a picture was taken of.
    pub taken: Vec<String>,
    /// Everything the hands really did.
    pub did: Vec<String>,
    pub said: Vec<String>,
    pub said_at: Vec<u64>,
    pub hushed: u32,
    pub asked: Vec<String>,
    pub why: Vec<String>,
    /// Where the ring was drawn while he was asked.
    pub rings: Vec<Option<(i32, i32, i32, i32)>>,
    pub answers: VecDeque<bool>,
    pub notes: Vec<String>,
    pub moods: Vec<Mood>,
    /// What the panel said while the AI was thinking.
    pub shown: Vec<String>,
    pub now: u64,
    pub stop_at: Option<u64>,
    pub volume: u8,
    pub muted: bool,
    pub dark: Dark,
    pub apps: Vec<String>,
    /// The hands do nothing and still report success.
    pub limp: bool,
    /// This hand slips. With `late` it did its work all the same.
    pub slips: VecDeque<Slip>,
    pub late: bool,
    /// He stops the typing after so many letters.
    pub stop_typing: Option<usize>,
    /// The cursor goes somewhere else after so many letters.
    pub lose_typing: Option<usize>,
    /// His files: size and time.
    pub files: BTreeMap<String, (u64, u64)>,
    moving: Option<Moved>,
    /// The checks can't be read.
    pub blind: bool,
    /// So often she finds him at the mouse and has to wait.
    pub at_it: u32,
    /// He takes the mouse while she does her next step.
    pub takes_over: bool,
    /// From a `my_turn` without a wait to `let_go`: only then his hands stop her.
    pub hers: bool,
    /// Runs before every look.
    pub on_look: Option<Hook>,
    /// Runs after every press.
    pub on_press: Option<Hook>,
    /// Runs while he is being asked.
    pub on_ask: Option<Hook>,
}

impl Pc {
    pub fn new(screen: Screen, model: &[&str]) -> Self {
        Pc {
            screen,
            model: model.iter().map(|s| Ok(s.to_string())).collect(),
            volume: 30,
            apps: ["Notepad", "Calculator", "Windows PowerShell", "Paint"].map(String::from).to_vec(),
            files: ["Downloads\\a.pdf", "Downloads\\b.pdf", "Downloads\\two.pdf", "Downloads\\two.txt", "Documents\\old.txt"].iter().zip(1..).map(|(f, n)| (f.to_string(), (n * 10, n))).collect(),
            ..Default::default()
        }
    }
    /// Does this hand change anything, and what does it say?
    fn hand(&mut self, what: String) -> (bool, Result<(), Slip>) {
        if self.stopped() {
            return (false, Err(Slip::Stopped));
        }
        let touches = ["press ", "type ", "take out ", "keys ", "bring ", "scroll"].iter().any(|w| what.starts_with(w));
        assert!(self.hers || !touches, "{what}: his hands could not have stopped that");
        self.did.push(what);
        match self.slips.pop_front() {
            Some(s) => (self.late && !self.limp, Err(s)),
            None => (!self.limp, Ok(())),
        }
    }
    /// A file is there now, with this size and time.
    pub fn put(&mut self, file: &str, n: u64) {
        self.files.insert(file.into(), (n, n));
    }
    pub fn field(&mut self, n: usize) -> &mut String {
        self.screen.items[n].value.as_mut().unwrap()
    }
    pub fn truth(&self, c: &Check) -> bool {
        match c {
            Check::TextShown { text } => self.screen.items.iter().any(|i| i.name.contains(text.as_str()) || i.value.as_deref().unwrap_or("").contains(text.as_str())),
            Check::FieldHolds { name, text } => self.screen.items.iter().any(|i| i.name == *name && i.value.as_deref().unwrap_or("").contains(text.as_str())),
            Check::Volume { percent } => self.volume == *percent,
            Check::SwitchIs { name, on } => self.screen.items.iter().any(|i| i.name == *name && i.on == Some(*on)),
            Check::Muted { on } => self.muted == *on,
            Check::DarkMode { on } => self.dark.programs == *on,
            Check::InFront { name } => self.screen.window.title.contains(name.as_str()),
            Check::FileMoved { .. } => self.moving.as_ref().is_some_and(|m| self.files.get(&m.to) == Some(&(m.size, m.time)) && !self.files.contains_key(&m.from)),
            Check::PageIs { starts } => self.screen.window.page.as_deref().unwrap_or("").starts_with(starts.as_str()),
            _ => false,
        }
    }
    fn reading(&self, c: &Check) -> Reading {
        if self.blind || matches!(c, Check::FileMoved { .. }) && self.moving.is_none() {
            Reading::Unknown("the window did not answer".into())
        } else if self.truth(c) {
            Reading::Yes
        } else {
            Reading::No
        }
    }
}

impl Eyes for Pc {
    fn look(&mut self) -> Result<Screen, String> {
        if let Some(mut h) = self.on_look.take() {
            h(self);
            if self.on_look.is_none() {
                self.on_look = Some(h);
            }
        }
        Ok(self.screen.clone())
    }
    fn windows(&mut self) -> Vec<Listed> {
        let front = [(&self.screen, Stands::Front)].into_iter();
        front.chain(self.others.iter().map(|s| (s, Stands::Behind))).map(|(s, stands)| Listed { window: s.window.clone(), stands, screen: (1, 1) }).collect()
    }
    fn peek(&mut self, w: &Window) -> Result<Screen, String> {
        self.others.iter().chain([&self.screen]).find(|s| s.window.id == w.id).cloned().ok_or("it is gone".into())
    }
    fn picture(&mut self, s: &Screen) -> Result<Picture, String> {
        self.taken.push(s.window.title.clone());
        Ok(Picture { jpeg: vec![1, 2, 3], size: (800, 600) })
    }
    fn begin(&mut self, c: &Check) -> Reading {
        // As the real one does it: a new beginning forgets the file of the one before.
        self.moving = if let Check::FileMoved { from, to } = c { self.find_file(from, to).ok() } else { None };
        self.reading(c)
    }
    fn read(&mut self, c: &Check) -> Reading {
        self.reading(c)
    }
}
impl Hands for Pc {
    fn press(&mut self, i: &Item) -> Result<(), Slip> {
        let (go, r) = self.hand(format!("press {}", i.name));
        if go {
            if i.name == "Save" {
                self.screen.items.push(item(90, Role::Text, "Saved"));
            }
            if let Some(on) = self.screen.items.iter_mut().find(|x| x.key == i.key).and_then(|x| x.on.as_mut()) {
                *on = !*on;
            }
        }
        if let Some(mut h) = self.on_press.take() {
            h(self);
            self.on_press = Some(h);
        }
        r
    }
    fn type_text(&mut self, i: &Item, text: &str, replace: bool) -> Result<(), Slip> {
        let (go, r) = self.hand(format!("type {text}"));
        if go {
            if let Some(x) = self.screen.items.iter_mut().find(|x| x.key == i.key) {
                let end = if x.rich { "\r" } else { "" };
                let old = if replace { String::new() } else { x.value.clone().unwrap_or_default() };
                let some: String = text.chars().take(self.stop_typing.or(self.lose_typing).unwrap_or(usize::MAX)).collect();
                // The first letter is what replaces the old text.
                let old = if some.is_empty() { x.value.clone().unwrap_or_default() } else { old };
                x.value = Some(old.strip_suffix(end).unwrap_or(&old).to_string() + &some + end);
            }
            if self.stop_typing.take().is_some() {
                self.stop_at = Some(self.now);
                return Err(Slip::Stopped);
            }
            if self.lose_typing.take().is_some() {
                return Err(Slip::Failed("the cursor went somewhere else".into()));
            }
        }
        r
    }
    fn take_out(&mut self, i: &Item, text: &str) -> Result<(), Slip> {
        let end = if i.rich { "\r" } else { "" };
        let at = self.screen.items.iter().position(|x| x.key == i.key).ok_or(Slip::Changed)?;
        let v = self.field(at).clone();
        let Some(rest) = v.strip_suffix(end).and_then(|v| v.strip_suffix(text)) else { return Err(Slip::Changed) };
        let (go, r) = self.hand(format!("take out {text}"));
        if go {
            *self.field(at) = rest.to_string() + end;
        }
        r
    }
    fn keys(&mut self, _w: u64, _f: Option<&Item>, keys: &str) -> Result<(), Slip> {
        self.hand(format!("keys {keys}")).1
    }
    fn scroll(&mut self, _i: &Item, _down: bool) -> Result<(), Slip> {
        self.hand("scroll".into()).1
    }
    fn open_app(&mut self, name: &str) -> Result<(), Slip> {
        let (go, r) = self.hand(format!("open {name}"));
        if go {
            self.screen = Screen { window: window(50, &name.to_lowercase(), &format!("Untitled - {name}")), items: vec![field(1, "", true)], cut: false };
        }
        r
    }
    fn open_page(&mut self, url: &str) -> Result<(), Slip> {
        let (go, r) = self.hand(format!("page {url}"));
        if go {
            self.screen.window = Window { page: Some(url.into()), ..window(60, "chrome", "Page") };
        }
        r
    }
    fn bring(&mut self, window: &Window) -> Result<(), Slip> {
        let n = self.others.iter().position(|s| s.window.id == window.id).ok_or(Slip::Changed)?;
        let (go, r) = self.hand(format!("bring {}", window.title));
        if go {
            std::mem::swap(&mut self.screen, &mut self.others[n]);
        }
        r
    }
    fn find_file(&mut self, from: &str, to: &str) -> Result<Moved, String> {
        let fits: Vec<String> = if self.files.contains_key(from) { vec![from.into()] } else { self.files.keys().filter(|f| f.rsplit_once('.').is_some_and(|x| x.0 == from)).cloned().collect() };
        let [one] = &fits[..] else { return Err(if fits.is_empty() { "there is no such file".into() } else { several(&fits) }) };
        let to = format!("{to}\\{}", last_part(one));
        if self.files.contains_key(&to) {
            return Err("there is already a file with that name".into());
        }
        let (size, time) = self.files[one];
        Ok(Moved { from: one.clone(), to, size, time })
    }
    fn move_file(&mut self, m: &Moved) -> Result<(), Slip> {
        if self.find_file(&m.from, folder_of(&m.to)).as_ref() != Ok(m) {
            return Err(Slip::Changed);
        }
        let (go, r) = self.hand(format!("move {} to {}", m.from, m.to));
        if go {
            let x = self.files.remove(&m.from).unwrap();
            self.files.insert(m.to.clone(), x);
        }
        r
    }
    fn volume(&mut self) -> Result<u8, Slip> {
        Ok(self.volume)
    }
    fn set_volume(&mut self, p: u8) -> Result<(), Slip> {
        let (go, r) = self.hand(format!("volume {p}"));
        if go {
            self.volume = p;
        }
        r
    }
    fn set_muted(&mut self, on: bool) -> Result<(), Slip> {
        let (go, r) = self.hand(format!("muted {on}"));
        if go {
            self.muted = on;
        }
        r
    }
    fn dark(&mut self) -> Result<Dark, Slip> {
        Ok(self.dark)
    }
    fn set_dark(&mut self, to: Dark) -> Result<(), Slip> {
        let (go, r) = self.hand(format!("dark {}", to.programs));
        if go {
            self.dark = to;
        }
        r
    }
    fn apps(&mut self) -> Vec<String> {
        self.apps.clone()
    }
}
impl Model for Pc {
    fn ask(&mut self, _system: &str, talk: &[Said]) -> Result<String, String> {
        assert!(!self.hers, "while the AI thinks his hands are his own");
        self.sent.push(talk.iter().map(|s| s.text.clone()).collect::<Vec<_>>().join("\n---\n"));
        self.pictures.push(talk.iter().filter(|s| s.picture.is_some()).count());
        self.now += 2000;
        self.model.pop_front().unwrap_or(Err("nothing more was written down".into()))
    }
}
impl Human for Pc {
    fn show(&mut self, m: Mood, w: &str) {
        self.moods.push(m);
        if m == Mood::Thinking {
            self.shown.push(w.into());
        }
    }
    fn say(&mut self, w: &str) {
        self.said.push(w.into());
        self.said_at.push(self.now);
    }
    fn hush(&mut self) {
        self.hushed += 1;
    }
    fn may_i(&mut self, what: &str, why: &str, at: Option<(i32, i32, i32, i32)>) -> Answer {
        assert!(!self.hers, "while he is asked his hands are his own");
        self.asked.push(what.into());
        self.why.push(why.into());
        self.rings.push(at);
        self.now += 1000;
        if let Some(mut h) = self.on_ask.take() {
            h(self);
        }
        if self.stopped() {
            return Answer::Stop;
        }
        match self.answers.pop_front() {
            Some(true) => Answer::Yes(Consent::from_a_key()),
            _ => Answer::No,
        }
    }
    fn my_turn(&mut self) -> bool {
        let waits = self.at_it > 0;
        self.hers = !waits;
        self.at_it = self.at_it.saturating_sub(1);
        if self.takes_over && !waits {
            self.stop_at = Some(self.now);
        }
        waits
    }
    fn let_go(&mut self) -> bool {
        self.hers = false;
        self.takes_over && self.stop_at.is_some()
    }
    fn stopped(&mut self) -> bool {
        self.stop_at.is_some_and(|t| self.now >= t)
    }
}
impl Clock for Pc {
    fn wait(&mut self, ms: u32) {
        self.now += ms as u64;
    }
    fn now(&mut self) -> u64 {
        self.now
    }
    fn time_of_day(&mut self) -> String {
        "ten past nine".into()
    }
}
impl Diary for Pc {
    fn note(&mut self, e: &str, d: &str) {
        self.notes.push(format!("{e} {d}"));
    }
}
