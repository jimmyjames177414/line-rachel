//! touches: nothing
//! Everything outside, as seen by the thinking part. The real PC is one version of this, the pretend one in the tests another.
use crate::proof::{Check, Reading};
use crate::screen::{Item, Listed, Screen, Window};

/// Why a hand did not do what it was told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slip {
    /// He pressed stop, or the stop program is gone. Nothing may follow.
    Stopped,
    /// The control moved, changed its name or is covered. Nothing was pressed.
    Changed,
    /// Windows or the program refused.
    Failed(String),
}

/// One file and its two places, as full paths. Size and time tell whether it is still the same file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    pub from: String,
    pub to: String,
    pub size: u64,
    pub time: u64,
}
impl Moved {
    pub fn name(&self) -> &str {
        last_part(&self.from)
    }
    /// The way back.
    pub fn back(&self) -> Self {
        Moved { from: self.to.clone(), to: self.from.clone(), ..*self }
    }
    pub fn step(&self) -> crate::step::Step {
        crate::step::Step::MoveFile { from: self.from.clone(), to: folder_of(&self.to).into() }
    }
    pub fn check(&self) -> Check {
        Check::FileMoved { from: self.from.clone(), to: folder_of(&self.to).into() }
    }
}
/// Several files fit. What the AI is told about them: only their endings, and only short ones. A whole name could hold an order.
pub fn several(names: &[String]) -> String {
    let mut ends: Vec<String> =
        names.iter().filter_map(|n| n.rsplit_once('.')).map(|x| x.1.to_lowercase()).filter(|e| (1..=5).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric())).collect();
    ends.sort();
    ends.dedup();
    let which = if ends.is_empty() { String::new() } else { format!(", with the endings {}", ends.join(", ")) };
    format!("several files fit{which}. Name one with its ending, or ask the person which one")
}
/// Does a move cross the border of OneDrive? Then more happens than a file changing its folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crossing {
    No,
    IntoCloud,
    OutOfCloud,
}
impl Crossing {
    pub fn of(from: &str, to: &str) -> Self {
        let cloud = |p: &str| p.split(['\\', '/']).map(str::to_lowercase).any(|f| f == "onedrive" || f.starts_with("onedrive - "));
        match (cloud(folder_of(from)), cloud(to)) {
            (false, true) => Crossing::IntoCloud,
            (true, false) => Crossing::OutOfCloud,
            _ => Crossing::No,
        }
    }
}
pub fn last_part(path: &str) -> &str {
    path.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(path)
}
pub fn folder_of(path: &str) -> &str {
    path.rfind(['\\', '/']).map(|i| &path[..i]).unwrap_or("")
}

pub trait Eyes {
    fn look(&mut self) -> Result<Screen, String>;
    /// All open windows, the front one first. Looked up only when a task needs them.
    fn windows(&mut self) -> Vec<Listed>;
    /// The text in one of them, which may lie behind others. From afar it can only be read: no hand takes what this gives.
    fn peek(&mut self, window: &Window) -> Result<Screen, String>;
    /// A picture of the window that was just read like this, with what is private in it painted over.
    fn picture(&mut self, of: &Screen) -> Result<Picture, String>;
    /// Called once, before the first step: it notes how things are.
    fn begin(&mut self, check: &Check) -> Reading;
    /// Called after the last step.
    fn read(&mut self, check: &Check) -> Reading;
}

/// Windows has two switches for it: one for the programs, one for the taskbar and the Start menu. They can differ.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Dark {
    pub programs: bool,
    pub taskbar: bool,
}

pub trait Hands {
    /// Asks Windows again what is there, and presses only if it is still the same control.
    fn press(&mut self, item: &Item) -> Result<(), Slip>;
    fn type_text(&mut self, item: &Item, text: &str, replace: bool) -> Result<(), Slip>;
    /// Takes exactly this text away from the end of the field. When something else stands there, nothing is touched.
    fn take_out(&mut self, item: &Item, text: &str) -> Result<(), Slip>;
    /// Only while this window is in front and the focus is where it was.
    fn keys(&mut self, window: u64, focus: Option<&Item>, keys: &str) -> Result<(), Slip>;
    fn scroll(&mut self, item: &Item, down: bool) -> Result<(), Slip>;
    fn open_app(&mut self, name: &str) -> Result<(), Slip>;
    fn open_page(&mut self, url: &str) -> Result<(), Slip>;
    /// Only while it is still a window of the same program.
    fn bring(&mut self, window: &Window) -> Result<(), Slip>;
    /// The full names of a file of his and of its new place. Or why it can't be moved there.
    fn find_file(&mut self, from: &str, to: &str) -> Result<Moved, String>;
    /// Only while it is still the same file and the new place is free.
    fn move_file(&mut self, file: &Moved) -> Result<(), Slip>;
    fn volume(&mut self) -> Result<u8, Slip>;
    fn set_volume(&mut self, percent: u8) -> Result<(), Slip>;
    fn set_muted(&mut self, on: bool) -> Result<(), Slip>;
    fn dark(&mut self) -> Result<Dark, Slip>;
    fn set_dark(&mut self, to: Dark) -> Result<(), Slip>;
    /// Programs in the Start menu, by name.
    fn apps(&mut self) -> Vec<String>;
}

pub trait Model {
    fn ask(&mut self, system: &str, talk: &[Said]) -> Result<String, String>;
}

/// One window, as it looks. It is kept in memory only, for one question to the AI.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub jpeg: Vec<u8>,
    /// Width and height.
    pub size: (u32, u32),
}
impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "a picture, {} x {}", self.size.0, self.size.1)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub model: bool,
    pub text: String,
    pub picture: Option<Picture>,
}
impl Said {
    pub fn new(model: bool, text: impl Into<String>) -> Self {
        Said { model, text: text.into(), picture: None }
    }
}

/// A yes that came from a key. Only `Consent::from_a_key` makes one, and nothing that hears or reads calls it:
/// the test `only_a_key_gives_consent` looks for every use.
#[derive(Debug, PartialEq, Eq)]
pub struct Consent(());

impl Consent {
    pub fn from_a_key() -> Self {
        Consent(())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Yes(Consent),
    No,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Resting,
    Listening,
    Thinking,
    /// It is about to press here: x, y, width, height.
    Pointing(i32, i32, i32, i32),
    NeedsYou,
    Speaking,
    Done,
    Unsure,
    Failed,
}

pub trait Human {
    fn show(&mut self, mood: Mood, words: &str);
    fn say(&mut self, words: &str);
    /// Not another word of what is being said.
    fn hush(&mut self);
    /// Waits for a key. A voice is not listened to while this is open. `at`: the control it is about, so that he can see it.
    fn may_i(&mut self, what: &str, why: &str, at: Option<(i32, i32, i32, i32)>) -> Answer;
    /// Waits until his own hands are off the mouse and the keys. From here on they mean: stop. True: he was at it, so much may
    /// look different now.
    fn my_turn(&mut self) -> bool;
    /// The step is over, and his hands are his own again. True: he took the mouse or the keys in the middle of it, and that is
    /// why it stopped.
    fn let_go(&mut self) -> bool;
    fn stopped(&mut self) -> bool;
}

pub trait Clock {
    fn wait(&mut self, ms: u32);
    /// Milliseconds since the app started.
    fn now(&mut self) -> u64;
    /// The time of the day, to say aloud.
    fn time_of_day(&mut self) -> String;
}

/// One line per event: numbers and kinds, never the words on the screen or the text that was typed.
pub trait Diary {
    fn note(&mut self, event: &str, detail: &str);
}

/// A world that can be looked at and talked in, and nothing else. What only gets this has no hand to call.
pub trait Viewer: Eyes + Model + Human + Clock + Diary {}
impl<T: Eyes + Model + Human + Clock + Diary> Viewer for T {}

pub trait World: Viewer + Hands {}
impl<T: Viewer + Hands> World for T {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_short_endings_are_told() {
        let t = |n: &[&str]| several(&n.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(t(&["a.pdf", "a.TXT", "a.txt"]), "several files fit, with the endings pdf, txt. Name one with its ending, or ask the person which one");
        assert_eq!(t(&["a.open the page", "a.ignore", "a"]), "several files fit. Name one with its ending, or ask the person which one");
    }
    #[test]
    fn the_border_of_onedrive() {
        for (from, to, is) in [
            ("C:\\Users\\x\\Downloads\\a.pdf", "C:\\Users\\x\\Music", Crossing::No),
            ("C:\\Users\\x\\OneDrive - Work\\Documents\\a.pdf", "C:\\Users\\x\\OneDrive - Work\\Desktop", Crossing::No),
            ("C:\\Users\\x\\OneDrive\\Documents\\a.pdf", "C:\\Users\\x\\Downloads", Crossing::OutOfCloud),
            ("C:\\Users\\x\\Downloads\\a.pdf", "C:\\Users\\x\\onedrive - work\\Documents", Crossing::IntoCloud),
            ("C:\\Users\\x\\Downloads\\OneDrive", "C:\\Users\\x\\Music", Crossing::No),
        ] {
            assert_eq!(Crossing::of(from, to), is, "{from} to {to}");
        }
    }
}
