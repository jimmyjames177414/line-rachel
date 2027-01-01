//! The pretend PC of one picture. Its clock moves when somebody waits, and every change is written down with its time.
use crate::{aloud, first_up, Wish, YES_MS};
use line_core::proof::{Check, Reading};
use line_core::screen::{Item, Listed, Role, Screen, Stands, Window};
use line_core::session::Session;
use line_core::world::*;
use std::collections::VecDeque;

const THINK_MS: u64 = 600;
const LETTER_MS: u64 = 24;
/// The app waits 350 ms before it presses. Here it waits longer.
const POINT_MS: u64 = 1050;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Who {
    Nobody,
    You,
    Line,
}

#[derive(Clone)]
pub enum Ev {
    Panel {
        mood: Mood,
        words: String,
        hint: String,
        ring: Option<(i32, i32, i32, i32)>,
    },
    Screen(Screen),
    /// Another window, half behind the one in front.
    Behind(Screen),
    /// Below the screen: who, and what is said or done.
    Tell(Who, String),
    Key(&'static str, bool),
    Talks(u64),
    Mouse((f32, f32)),
    Click,
}

pub struct Film {
    pub events: Vec<(u64, Ev)>,
    pub start: u64,
    pub end: u64,
}

/// How everything is at one moment.
pub struct Now {
    pub wish: Wish,
    pub called: bool,
    pub screen: Screen,
    pub behind: Option<Screen>,
    pub who: Who,
    pub told: String,
    pub key: Option<&'static str>,
    pub key_since: u64,
    pub talks_until: u64,
    pub mouse: ((f32, f32), (f32, f32), u64),
    pub click: u64,
}
pub const MOUSE_MS: u64 = 600;
impl Default for Now {
    fn default() -> Self {
        let far = (crate::WIDE - 60.0, 330.0);
        Now {
            wish: Wish::new(Mood::Resting, "", "", None, 0),
            called: false,
            screen: Screen::default(),
            behind: None,
            who: Who::Nobody,
            told: String::new(),
            key: None,
            key_since: 0,
            talks_until: 0,
            mouse: (far, far, 0),
            click: 0,
        }
    }
}
impl Now {
    pub fn take(&mut self, e: &Ev, t: u64) {
        match e.clone() {
            Ev::Panel { mood, words, hint, ring } => {
                self.wish = Wish::new(mood, &words, &hint, ring, t);
                self.called = true;
            }
            Ev::Screen(s) => self.screen = s,
            Ev::Behind(s) => self.behind = Some(s),
            Ev::Tell(who, what) => (self.who, self.told) = (who, what),
            Ev::Key(k, down) => (self.key, self.key_since) = (down.then_some(k), t),
            Ev::Talks(until) => self.talks_until = until,
            Ev::Mouse(to) => self.mouse = (self.mouse.1, to, t),
            Ev::Click => self.click = t,
        }
    }
    /// How much of a yes is held. Only a question has that bar.
    pub fn held(&self, t: u64) -> f32 {
        if self.wish.mood == Mood::NeedsYou && self.key == Some("F9") {
            (t - self.key_since) as f32 / YES_MS as f32
        } else {
            0.0
        }
    }
}

pub fn item(n: u32, role: Role, name: &str, area: (i32, i32, i32, i32)) -> Item {
    Item { n, key: format!("k{n}-{name}"), role, name: name.into(), value: None, on: None, enabled: true, focused: false, password: false, multiline: false, rich: false, area }
}
pub fn field(n: u32, name: &str, value: &str, area: (i32, i32, i32, i32)) -> Item {
    Item { value: Some(value.into()), multiline: true, focused: true, ..item(n, Role::Field, name, area) }
}
pub fn window(app: &str, title: &str, items: Vec<Item>) -> Screen {
    Screen { window: Window { id: 1, title: title.into(), app: app.into(), page: None, elevated: false }, items, cut: false }
}

/// What a press changes in the window.
pub type Pressed = fn(&mut Screen, &str);

pub struct Pc {
    pub now: u64,
    pub log: Vec<(u64, Ev)>,
    pub screen: Screen,
    pub pressed: Pressed,
    behind: Option<Screen>,
    model: VecDeque<&'static str>,
    /// He presses Esc after so many letters.
    pub esc_after: Option<usize>,
    stopped: bool,
    saved: bool,
    /// In Show me: when he will press the button the line points at.
    finger: Option<(u64, Item)>,
    pointing: bool,
    moving: Option<Moved>,
}

impl Pc {
    pub fn new(screen: Screen, pressed: Pressed, model: &[&'static str]) -> Self {
        let log = vec![(0, Ev::Screen(screen.clone()))];
        Pc { now: 500, log, screen, pressed, behind: None, model: model.iter().copied().collect(), esc_after: None, stopped: false, saved: false, finger: None, pointing: false, moving: None }
    }
    pub fn behind(&mut self, mut s: Screen) {
        s.window.id = 2;
        self.log.push((0, Ev::Behind(s.clone())));
        self.behind = Some(s);
    }
    pub fn ev(&mut self, e: Ev) {
        self.log.push((self.now, e));
    }
    fn changed(&mut self) {
        let s = self.screen.clone();
        self.ev(Ev::Screen(s));
    }
    fn panel(&mut self, mood: Mood, words: &str, hint: &str, ring: Option<(i32, i32, i32, i32)>) {
        self.ev(Ev::Panel { mood, words: words.into(), hint: hint.into(), ring });
    }
    /// He holds F9 and talks. The words come up while he does, as they do in the app.
    pub fn hears(&mut self, what: &str) {
        self.ev(Ev::Key("F9", true));
        self.panel(Mood::Listening, "", "", None);
        self.ev(Ev::Tell(Who::You, format!("\u{201c}{what}\u{201d}")));
        let words: Vec<&str> = what.split(' ').collect();
        let long = 170 * words.len() as u64;
        self.ev(Ev::Talks(self.now + long));
        for n in 1..=words.len() {
            self.now += 170;
            self.panel(Mood::Listening, &words[..n].join(" "), "", None);
        }
        self.now += 300;
        self.ev(Ev::Key("F9", false));
    }
    /// One task, from the voice to the last word.
    pub fn task(&mut self, session: &mut Session, what: &str) {
        self.stopped = false;
        self.hears(what);
        let end = session.run(self, what);
        eprintln!("  {what}: {end:?}");
    }
    pub fn film(mut self, start: u64, rest: u64) -> Film {
        self.log.sort_by_key(|e| e.0);
        Film { events: self.log, start, end: self.now + rest }
    }
    fn act(&mut self) {
        if let Some((at, i)) = self.finger.clone().filter(|f| f.0 <= self.now) {
            self.finger = None;
            let was = self.now;
            self.now = at;
            self.ev(Ev::Click);
            self.ev(Ev::Tell(Who::Nobody, format!("You press {}.", i.name)));
            (self.pressed)(&mut self.screen, &i.name);
            self.changed();
            self.now = was;
        }
    }
}

impl Eyes for Pc {
    fn look(&mut self) -> Result<Screen, String> {
        self.act();
        Ok(self.screen.clone())
    }
    fn windows(&mut self) -> Vec<Listed> {
        self.now += 300;
        let all = [(Some(&self.screen), Stands::Front), (self.behind.as_ref(), Stands::InView)];
        all.into_iter().filter_map(|(s, stands)| Some(Listed { window: s?.window.clone(), stands, screen: (1, 1) })).collect()
    }
    fn peek(&mut self, w: &Window) -> Result<Screen, String> {
        self.now += 900;
        self.behind.clone().filter(|s| s.window.id == w.id).ok_or("it is gone".into())
    }
    fn picture(&mut self, _: &Screen) -> Result<Picture, String> {
        Err("this film has none".into())
    }
    fn begin(&mut self, c: &Check) -> Reading {
        if let Check::FileMoved { from, to } = c {
            self.moving = self.find_file(from, to).ok();
        }
        self.read(c)
    }
    fn read(&mut self, c: &Check) -> Reading {
        let is = match c {
            Check::FileSaved { .. } => self.saved,
            Check::TextShown { text } => self.screen.items.iter().any(|i| i.name.contains(text.as_str())),
            Check::FieldHolds { text, .. } => self.screen.items.iter().any(|i| i.value.as_deref().is_some_and(|v| v.contains(text.as_str()))),
            // The list on the pretend screen is the folder.
            Check::FileMoved { .. } => self.moving.as_ref().is_some_and(|m| self.screen.items.iter().any(|i| i.name == m.name() && i.area.0 > 500)),
            _ => return Reading::Unknown("this pretend PC doesn't know that".into()),
        };
        if is {
            Reading::Yes
        } else {
            Reading::No
        }
    }
}

impl Hands for Pc {
    fn press(&mut self, i: &Item) -> Result<(), Slip> {
        (self.pressed)(&mut self.screen, &i.name);
        self.saved |= i.name == "Save";
        self.changed();
        self.now += 250;
        Ok(())
    }
    fn type_text(&mut self, i: &Item, text: &str, _replace: bool) -> Result<(), Slip> {
        for (n, c) in text.chars().enumerate() {
            if self.esc_after == Some(n) {
                self.ev(Ev::Key("Esc", true));
                self.ev(Ev::Tell(Who::Nobody, "You press Esc.".into()));
                self.stopped = true;
                self.now += 60;
                return Err(Slip::Stopped);
            }
            if let Some(v) = self.screen.items.iter_mut().find(|x| x.key == i.key).and_then(|x| x.value.as_mut()) {
                v.push(c);
            }
            self.now += LETTER_MS;
            self.changed();
        }
        self.now += 300;
        Ok(())
    }
    fn take_out(&mut self, i: &Item, text: &str) -> Result<(), Slip> {
        let v = self.screen.items.iter_mut().find(|x| x.key == i.key).and_then(|x| x.value.as_mut()).ok_or(Slip::Changed)?;
        *v = v.strip_suffix(text).ok_or(Slip::Changed)?.to_string();
        self.changed();
        self.now += 500;
        Ok(())
    }
    fn keys(&mut self, _: u64, _: Option<&Item>, _: &str) -> Result<(), Slip> {
        Err(Slip::Failed("no keys here".into()))
    }
    fn scroll(&mut self, _: &Item, _: bool) -> Result<(), Slip> {
        Err(Slip::Failed("nothing to scroll here".into()))
    }
    fn open_app(&mut self, _: &str) -> Result<(), Slip> {
        Err(Slip::Failed("no programs here".into()))
    }
    fn open_page(&mut self, _: &str) -> Result<(), Slip> {
        Err(Slip::Failed("no pages here".into()))
    }
    fn bring(&mut self, _: &Window) -> Result<(), Slip> {
        Ok(())
    }
    fn find_file(&mut self, from: &str, to: &str) -> Result<Moved, String> {
        Ok(Moved { from: from.into(), to: format!("{to}\\{}", last_part(from)), size: 1, time: 1 })
    }
    fn move_file(&mut self, m: &Moved) -> Result<(), Slip> {
        (self.pressed)(&mut self.screen, m.name());
        self.changed();
        self.now += 300;
        Ok(())
    }
    fn volume(&mut self) -> Result<u8, Slip> {
        Ok(30)
    }
    fn set_volume(&mut self, _: u8) -> Result<(), Slip> {
        Ok(())
    }
    fn set_muted(&mut self, _: bool) -> Result<(), Slip> {
        Ok(())
    }
    fn dark(&mut self) -> Result<Dark, Slip> {
        Err(Slip::Failed("not in a picture".into()))
    }
    fn set_dark(&mut self, _: Dark) -> Result<(), Slip> {
        Ok(())
    }
    fn apps(&mut self) -> Vec<String> {
        vec![]
    }
}

impl Model for Pc {
    fn ask(&mut self, _: &str, _: &[Said]) -> Result<String, String> {
        self.now += THINK_MS;
        self.model.pop_front().map(String::from).ok_or("nothing more was written down".into())
    }
}

impl Human for Pc {
    fn show(&mut self, mood: Mood, words: &str) {
        let hint = match mood {
            Mood::Thinking | Mood::Pointing(..) => "Esc stops it",
            _ => "",
        };
        self.pointing = matches!(mood, Mood::Pointing(..));
        self.panel(mood, words, hint, None);
        if mood == Mood::Thinking {
            self.ev(Ev::Tell(Who::Nobody, String::new()));
        }
    }
    fn say(&mut self, words: &str) {
        self.ev(Ev::Talks(self.now + words.chars().count() as u64 * 45));
        self.ev(Ev::Tell(Who::Line, format!("\u{201c}{}\u{201d}", words)));
        // In Show me it points and says so. Then he moves his mouse there.
        let there = match self.log.iter().rev().find_map(|e| if let Ev::Panel { mood, .. } = &e.1 { Some(*mood) } else { None }) {
            Some(Mood::Pointing(x, y, w, h)) => self.screen.items.iter().find(|i| i.area == (x, y, w, h)).cloned(),
            _ => None,
        };
        if let Some(i) = there {
            let m = i.middle();
            let go = self.now + 650;
            self.log.push((go, Ev::Mouse((m.0 as f32, m.1 as f32 + 2.0))));
            self.finger = Some((go + MOUSE_MS + 150, i));
        }
    }
    fn hush(&mut self) {}
    fn may_i(&mut self, what: &str, why: &str, at: Option<(i32, i32, i32, i32)>) -> Answer {
        let words = format!("{what}?\n{}", first_up(why));
        self.panel(Mood::NeedsYou, &words, &format!("Hold {} until the bar is full: yes.   Tap it: no.   Esc: stop.", "F9"), at);
        let question = aloud(what, why, "F9");
        self.ev(Ev::Talks(self.now + question.chars().count() as u64 * 45));
        self.ev(Ev::Tell(Who::Line, format!("\u{201c}{question}\u{201d}")));
        self.now += 2300;
        self.ev(Ev::Key("F9", true));
        self.ev(Ev::Talks(self.now));
        self.ev(Ev::Tell(Who::Nobody, "You hold F9 until the bar is full.".into()));
        self.now += YES_MS + 60;
        self.ev(Ev::Key("F9", false));
        self.ev(Ev::Tell(Who::Nobody, "That is a yes.".into()));
        Answer::Yes(Consent::from_a_key())
    }
    fn my_turn(&mut self) -> bool {
        false
    }
    fn let_go(&mut self) -> bool {
        false
    }
    fn stopped(&mut self) -> bool {
        self.stopped
    }
}

impl Clock for Pc {
    fn wait(&mut self, ms: u32) {
        self.now += if self.pointing && ms == 350 { POINT_MS } else { ms as u64 };
        self.act();
    }
    fn now(&mut self) -> u64 {
        self.now
    }
    fn time_of_day(&mut self) -> String {
        "9:14 AM".into()
    }
}
impl Diary for Pc {
    fn note(&mut self, _: &str, _: &str) {}
}
