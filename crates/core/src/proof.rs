//! touches: nothing
//! How the app knows that something really happened. The check is chosen before the first step and read by plain code,
//! never by the model. There are three answers, and "I don't know" is never a yes.
use crate::prompt::clean;
use crate::screen::{host_of, is_browser, Item, Role, Screen};
use crate::words::plain;
use crate::world::last_part;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Check {
    /// A control or a text with these words is in the window in front.
    TextShown {
        text: String,
    },
    /// The field with this name holds this text.
    FieldHolds {
        name: String,
        text: String,
    },
    /// The switch or tick box with this name is on or off.
    SwitchIs {
        name: String,
        on: bool,
    },
    /// A window with these words in its title is open, or no longer open.
    WindowOpen {
        title: String,
        open: bool,
    },
    /// The program with this name is the one in front.
    InFront {
        name: String,
    },
    /// The browser shows an address that starts like this.
    PageIs {
        starts: String,
    },
    /// This file was made or changed after the task began.
    FileSaved {
        path: String,
    },
    /// This file is in that folder now, the same as it was, and no longer where it was.
    FileMoved {
        from: String,
        to: String,
    },
    DarkMode {
        on: bool,
    },
    Volume {
        percent: u8,
    },
    Muted {
        on: bool,
    },
    /// Nothing the PC can tell. The answer is then always "I could not confirm it".
    CannotTell {
        why: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reading {
    Yes,
    No,
    Unknown(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It is so now, and it was not so before.
    Done,
    /// It was so before anything was done.
    AlreadySo,
    NotDone(String),
    Unsure(String),
}

/// Two readings from before the work: a yes anywhere means it proves nothing later, and a no is worth more than no answer.
pub fn earlier(a: Reading, b: Reading) -> Reading {
    match (a, b) {
        (Reading::Yes, _) | (_, Reading::Yes) => Reading::Yes,
        (Reading::No, _) | (_, Reading::No) => Reading::No,
        (a, _) => a,
    }
}

pub fn settle(check: &Check, before: &Reading, after: &Reading, acted: bool) -> Outcome {
    if let Check::CannotTell { why } = check {
        return Outcome::Unsure(why.clone());
    }
    match (before, after) {
        (_, Reading::Unknown(why)) => Outcome::Unsure(why.clone()),
        (_, Reading::No) => Outcome::NotDone(format!("I looked, and {} is not so", check.words())),
        (Reading::No, Reading::Yes) => Outcome::Done,
        (Reading::Yes, Reading::Yes) if !acted => Outcome::AlreadySo,
        // It was true all along, so it says nothing about the steps.
        (Reading::Yes, Reading::Yes) => Outcome::Unsure("it already looked that way before I started".into()),
        (Reading::Unknown(_), Reading::Yes) => Outcome::Unsure("I couldn't see how it was before I started".into()),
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

/// Why nothing in such a window is read, not even for a check: the answer would tell what stands there.
pub const HIDDEN: &str = "I don't look at banks, payment pages and password managers";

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
        Check::InFront { name } if goes_by(name, &s.window.title, &s.window.app) => Reading::Yes,
        Check::InFront { .. } => Reading::No,
        _ => Reading::Unknown("I can't read that on the screen".into()),
    }
}

impl Check {
    /// Read from the list of controls, so a window that comes up later can already look like that.
    pub fn on_the_screen(&self) -> bool {
        matches!(self, Check::TextShown { .. } | Check::FieldHolds { .. } | Check::SwitchIs { .. })
    }
    /// The words in it that are looked for.
    pub fn words_mut(&mut self) -> Option<&mut String> {
        match self {
            Check::TextShown { text } | Check::FieldHolds { text, .. } => Some(text),
            Check::WindowOpen { title, .. } => Some(title),
            Check::PageIs { starts } => Some(starts),
            _ => None,
        }
    }
    /// Too little to prove anything: one or two letters are on every screen.
    pub fn too_weak(&self) -> bool {
        let short = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).count() < 3;
        match self {
            Check::TextShown { text } => short(text),
            Check::FieldHolds { text, .. } => text.trim().is_empty(),
            Check::WindowOpen { title, .. } => short(title),
            Check::InFront { name } => name.trim().is_empty(),
            Check::PageIs { starts } => !crate::gate::normal_address(starts),
            Check::FileSaved { path } => short(path),
            Check::FileMoved { from, to } => last_part(from).trim().is_empty() || last_part(to).trim().is_empty(),
            Check::Volume { percent } => *percent > 100,
            _ => false,
        }
    }
    /// What the check is about. The words come from the model and from the screen, so they are cleaned.
    pub fn words(&self) -> String {
        match self {
            Check::TextShown { text } => format!("\"{}\" on the screen", clean(text, 40)),
            Check::FieldHolds { name, text } => format!("\"{}\" in {}", clean(text, 40), field(name)),
            Check::SwitchIs { name, on } => format!("{} {}", clean(name, 40), if *on { "on" } else { "off" }),
            Check::WindowOpen { title, open: true } => format!("a window called \"{}\"", clean(title, 40)),
            Check::WindowOpen { title, open: false } => format!("\"{}\" closed", clean(title, 40)),
            Check::InFront { name } => format!("{} in front", clean(name, 40)),
            Check::PageIs { starts } => format!("the page {}", host_of(starts)),
            Check::FileSaved { path } => format!("the file {}", clean(last_part(path), 60)),
            Check::FileMoved { from, to } => format!("{} in {}", clean(last_part(from), 60), clean(last_part(to), 40)),
            Check::DarkMode { on } => format!("{} mode", if *on { "dark" } else { "light" }),
            Check::Volume { percent } => format!("the volume at {percent} percent"),
            Check::Muted { on } => format!("the sound {}", if *on { "off" } else { "on" }),
            Check::CannotTell { why } => clean(why, 200),
        }
    }
    /// The receipt: what is so now, when, and where that was read. Only `Outcome::Done` may say it.
    fn receipt(&self, at: &str) -> String {
        match self {
            Check::TextShown { text } => format!("Done at {at}. I checked the screen: it shows \"{}\".", clean(text, 40)),
            Check::FieldHolds { name, text } => format!("Done at {at}. I checked {}: it holds \"{}\".", field(name), clean(text, 40)),
            Check::SwitchIs { name, on } => format!("Turned {} {} at {at}. I checked the switch.", if *on { "on" } else { "off" }, clean(name, 40)),
            Check::WindowOpen { title, open } => format!("{} \"{}\" at {at}. I checked the windows.", if *open { "Opened" } else { "Closed" }, clean(title, 40)),
            Check::InFront { name } => format!("Brought {} to the front at {at}. I checked the window.", clean(name, 40)),
            Check::PageIs { starts } => format!("Opened {} at {at}. I checked the address.", host_of(starts)),
            Check::FileSaved { path } => format!("Saved {} at {at}. I checked the file.", clean(last_part(path), 60)),
            Check::FileMoved { from, to } => format!("Moved {} to {} at {at}. I checked both places.", clean(last_part(from), 60), clean(last_part(to), 40)),
            Check::DarkMode { on } => format!("Turned on {} mode at {at}. I checked the setting.", if *on { "dark" } else { "light" }),
            Check::Volume { percent } => format!("Set the volume to {percent} percent at {at}. I checked the speaker."),
            Check::Muted { on } => format!("Turned the sound {} at {at}. I checked the speaker.", if *on { "off" } else { "on" }),
            // Never reached: nothing was read, so it is never done.
            Check::CannotTell { why } => format!("I could not confirm it: {}.", clean(why, 200)),
        }
    }
}

fn field(name: &str) -> String {
    Some(clean(name, 40)).filter(|n| !n.is_empty()).unwrap_or("the text".into())
}

impl Outcome {
    /// What is said aloud. Short, and never more than was seen. "I checked" is only in it when it is done.
    pub fn say(&self, check: &Check, at: &str) -> String {
        match self {
            Outcome::Done => check.receipt(at),
            Outcome::AlreadySo => format!("That was already so: {}.", check.words()),
            Outcome::NotDone(why) => format!("That did not work. {}.", upper(&clean(why, 200))),
            Outcome::Unsure(why) => format!("I could not confirm it: {}.", clean(why, 200)),
        }
    }
    pub fn word(&self) -> &'static str {
        match self {
            Outcome::Done => "done",
            Outcome::AlreadySo => "already",
            Outcome::NotDone(_) => "not-done",
            Outcome::Unsure(_) => "unsure",
        }
    }
}

pub fn upper(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_one_of_all_cases_is_done() {
        let c = Check::DarkMode { on: true };
        let unknown = Reading::Unknown("no answer".into());
        let all = [Reading::Yes, Reading::No, unknown];
        let mut done = vec![];
        for b in &all {
            for a in &all {
                for acted in [true, false] {
                    if settle(&c, b, a, acted) == Outcome::Done {
                        done.push((b.clone(), a.clone()));
                    }
                }
            }
        }
        assert!(done.iter().all(|d| *d == (Reading::No, Reading::Yes)) && !done.is_empty());
    }
    #[test]
    fn cannot_tell_is_never_done() {
        let c = Check::CannotTell { why: "a message can't be read back".into() };
        assert!(matches!(settle(&c, &Reading::No, &Reading::Yes, true), Outcome::Unsure(_)));
    }
    /// One of every kind, with this text in every place that holds words.
    fn every(t: &str) -> Vec<Check> {
        let t = || t.to_string();
        vec![
            Check::TextShown { text: t() },
            Check::FieldHolds { name: t(), text: t() },
            Check::SwitchIs { name: t(), on: true },
            Check::WindowOpen { title: t(), open: true },
            Check::WindowOpen { title: t(), open: false },
            Check::InFront { name: t() },
            Check::PageIs { starts: format!("https://a.example/{}", t()) },
            Check::FileSaved { path: format!("Documents\\{}", t()) },
            Check::FileMoved { from: format!("Downloads\\{}", t()), to: format!("Documents\\{}", t()) },
            Check::DarkMode { on: true },
            Check::Volume { percent: 40 },
            Check::Muted { on: true },
            Check::CannotTell { why: t() },
        ]
    }
    #[test]
    fn a_receipt_names_the_thing_the_time_and_what_was_read() {
        let say: Vec<String> = every("letter.docx").iter().map(|c| Outcome::Done.say(c, "9:14")).collect();
        assert_eq!(
            say,
            [
                "Done at 9:14. I checked the screen: it shows \"letter.docx\".",
                "Done at 9:14. I checked letter.docx: it holds \"letter.docx\".",
                "Turned on letter.docx at 9:14. I checked the switch.",
                "Opened \"letter.docx\" at 9:14. I checked the windows.",
                "Closed \"letter.docx\" at 9:14. I checked the windows.",
                "Brought letter.docx to the front at 9:14. I checked the window.",
                "Opened a.example at 9:14. I checked the address.",
                "Saved letter.docx at 9:14. I checked the file.",
                "Moved letter.docx to letter.docx at 9:14. I checked both places.",
                "Turned on dark mode at 9:14. I checked the setting.",
                "Set the volume to 40 percent at 9:14. I checked the speaker.",
                "Turned the sound off at 9:14. I checked the speaker.",
                "I could not confirm it: letter.docx.",
            ]
        );
        assert_eq!(Outcome::Done.say(&Check::FieldHolds { name: " ".into(), text: "hi".into() }, "9:14"), "Done at 9:14. I checked the text: it holds \"hi\".");
    }
    #[test]
    fn what_is_not_done_never_reads_like_a_receipt() {
        for c in every("letter.docx") {
            for (o, start) in [
                (Outcome::AlreadySo, "That was already so: "),
                (Outcome::NotDone(format!("I looked, and {} is not so", c.words())), "That did not work. I looked, and "),
                (Outcome::Unsure("the window did not answer".into()), "I could not confirm it: "),
            ] {
                let t = o.say(&c, "9:14");
                assert!(t.starts_with(start) && !t.contains("I checked") && !t.contains("9:14"), "{t}");
            }
        }
    }
    #[test]
    fn no_secret_is_read_aloud() {
        for secret in ["4111 1111 |1111 1111", "gh|p_abcdefgh12345678"].map(|s| s.replace('|', "")) {
            for c in every(&secret) {
                for o in [Outcome::Done, Outcome::AlreadySo, Outcome::NotDone(c.words()), Outcome::Unsure(format!("{secret} isn't there"))] {
                    let t = o.say(&c, "9:14");
                    assert!(!t.contains(&secret), "{t}");
                }
            }
        }
        // Signs that turn the reading direction around can dress up a file name.
        let c = Check::FileSaved { path: "Documents\\letter\u{202e}cod.exe".into() };
        assert_eq!(Outcome::Done.say(&c, "9:14"), "Saved lettercod.exe at 9:14. I checked the file.");
    }
    #[test]
    fn weak_checks_are_named() {
        assert!(Check::TextShown { text: "a".into() }.too_weak());
        assert!(Check::TextShown { text: "...".into() }.too_weak());
        assert!(!Check::TextShown { text: "Saved".into() }.too_weak());
        assert!(Check::PageIs { starts: "http".into() }.too_weak());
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
