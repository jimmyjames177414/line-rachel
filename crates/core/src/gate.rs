//! touches: nothing
//! Every step passes here right before it happens. Each rule has a fixed number that never gets a new meaning, so the
//! log can say which one made the app ask. All rules are read and the strictest answer wins: a rule can add a
//! question, and no rule can take one away. "I don't know" always counts as a reason to ask.
use crate::screen::{host_of, is_browser, main_label, Item, Place, Role, Screen, Window};
use crate::step::{normal_keys, Step};
use crate::words;
use crate::world::Crossing;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rule {
    /// The control has no name we can read.
    NoName = 1,
    /// The name has a word such as delete, send, pay or install.
    RiskyWord = 2,
    /// The name is in letters our word lists can't judge.
    OtherLetters = 3,
    /// The name has an amount of money in it.
    Money = 4,
    /// A plain yes, in a window that asks about something risky or that we can't read.
    YesToWhat = 5,
    /// The control isn't in the list, or it is switched off.
    NotThere = 6,
    /// A password field. Never.
    Password = 7,
    /// A bank, a payment page or a password manager. Never.
    SecretPlace = 8,
    /// A terminal: anything typed there is a command.
    Terminal = 9,
    /// Windows' own tools, or a program with more rights than ours. Never.
    SystemPlace = 10,
    /// Mail, chat and shops: every press there can reach somebody or cost something.
    PeoplePlace = 11,
    /// Enter can send or confirm.
    Enter = 12,
    /// A shortcut that isn't on the short list of harmless ones.
    UnknownKeys = 13,
    /// The field has no name, so it is unclear where the text goes.
    UnknownField = 14,
    /// The app read text from a page or a mail, or saw a picture, and now wants to act somewhere else.
    AfterReading = 15,
    /// Not a normal web address.
    BadAddress = 16,
    /// A program that can change the whole PC.
    PowerfulApp = 17,
    /// The text has a line break where that means Enter.
    LineBreak = 18,
    /// The text looks like a password, a key or a card number.
    LooksSecret = 19,
    /// It moves a file of his.
    MovesFile = 20,
    /// A program such as Claude Code wants it, and not he himself.
    ForAProgram = 21,
}

impl Rule {
    pub fn id(self) -> String {
        format!("R{:02}", self as u8)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Go,
    Ask { rule: Rule, why: String },
    Refuse { rule: Rule, why: String },
}

impl Verdict {
    fn weight(&self) -> u8 {
        match self {
            Verdict::Go => 0,
            Verdict::Ask { .. } => 1,
            Verdict::Refuse { .. } => 2,
        }
    }
}

/// A window, and in a browser also the site in it: two tabs share one window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    pub window: u64,
    pub host: String,
}
impl Spot {
    pub fn of(w: &Window) -> Self {
        Spot { window: w.id, host: w.page.as_deref().map(host_of).unwrap_or_default() }
    }
}

pub struct Facts<'a> {
    pub step: &'a Step,
    pub screen: &'a Screen,
    pub place: Place,
    /// Where the model has read text by somebody else (a page, a mail, a chat) in this task.
    pub read_in: &'a [Spot],
    /// Where he said yes to going on after such reading, in this task.
    pub trusted: &'a [Spot],
    /// The kinds of move he said yes to in this task.
    pub moves: &'a [Crossing],
    /// The rules he said yes to for a whole window, in this task. Only those that `eases` names.
    pub eased: &'a [(Rule, Spot)],
    /// Everything he said himself in this task.
    pub said: &'a str,
    /// The steps come from another program, such as Claude Code. Who asked that one for what, nobody here can know.
    pub guest: bool,
}

/// Shortcuts that change nothing outside the document, or that can be undone at once.
const HARMLESS: &[&str] = &[
    "ctrl+s",
    "ctrl+c",
    "ctrl+a",
    "ctrl+z",
    "ctrl+y",
    "ctrl+f",
    "ctrl+b",
    "ctrl+i",
    "ctrl+u",
    "ctrl+home",
    "ctrl+end",
    "ctrl+t",
    "ctrl+l",
    "ctrl+n",
    "ctrl+tab",
    "ctrl+shift+tab",
    "esc",
    "tab",
    "shift+tab",
    "up",
    "down",
    "left",
    "right",
    "home",
    "end",
    "pageup",
    "pagedown",
    "shift+up",
    "shift+down",
    "shift+left",
    "shift+right",
    "shift+home",
    "shift+end",
    "f5",
    "f11",
    "alt+tab",
    "alt+left",
    "alt+right",
    "win+d",
    "win+e",
    "win+up",
    "win+down",
    "win+left",
    "win+right",
];
/// The same in a browser: the size of the page, and loading it again.
const HARMLESS_IN_BROWSER: &[&str] = &["ctrl+0", "ctrl+r"];
/// Another tab of a browser.
const TABS: &[&str] = &["ctrl+1", "ctrl+2", "ctrl+3", "ctrl+4", "ctrl+5", "ctrl+6", "ctrl+7", "ctrl+8", "ctrl+9", "ctrl+tab", "ctrl+shift+tab", "ctrl+pageup", "ctrl+pagedown"];
const POWERFUL: &[&str] = &[
    "terminal",
    "command prompt",
    "powershell",
    "registry",
    "regedit",
    "cmd",
    "task manager",
    "computer management",
    "disk",
    "group policy",
    "services",
    "event viewer",
    "wsl",
    "ubuntu",
    "bash",
    "setup",
    "install",
    "uninstall",
    "recovery",
    "remote desktop",
    "system configuration",
    "prompt",
    "console",
    "shell",
    "run",
    "debugger",
    "firewall",
    "security",
    "odbc",
    "iscsi",
    "component services",
    "performance monitor",
    "resource monitor",
    "memory diagnostic",
    "windows tools",
    "administrative tools",
    "control panel",
    "partition",
    "bios",
    "hyper v",
];
const PROGRAM_FILES: &[&str] = &[".exe", ".bat", ".cmd", ".ps1", ".msi", ".vbs", ".js", ".reg", ".scr"];
/// Windows' own places to start things from. A name there is a program, not a button.
const STARTERS: &[&str] = &["explorer", "searchhost", "searchapp", "searchui", "startmenuexperiencehost", "shellexperiencehost"];
/// Keys that go to another tab, another window or the address bar.
const LEAVING: &[&str] = &["ctrl+t", "ctrl+l", "ctrl+n", "ctrl+tab", "ctrl+shift+tab", "alt+tab", "win+d", "win+e"];

/// Does this step only go to another tab of the same browser? Like bringing a window to the front it changes nothing, and what
/// is done there next is looked at again. Only where the browser tells its address: otherwise nobody would notice the new site.
pub fn other_tab(step: &Step, screen: &Screen) -> bool {
    let w = &screen.window;
    is_browser(&w.app) && w.page.is_some() && matches!(step, Step::Keys { keys } if normal_keys(keys).is_some_and(|k| TABS.contains(&k.as_str())))
}
/// Is this a shortcut that changes nothing? Then it doesn't have to be seen on the screen either.
pub fn harmless(keys: &str) -> bool {
    normal_keys(keys).is_some_and(|k| HARMLESS.contains(&k.as_str()))
}

/// Does one yes to this rule count for the whole window, until the task ends? Only for a button without a name, and never where
/// a press can reach somebody or cost something, or where nobody can tell which site it is.
pub fn eases(rule: Rule, screen: &Screen, place: Place) -> bool {
    let w = &screen.window;
    rule == Rule::NoName && matches!(place, Place::Plain | Place::Web) && (!is_browser(&w.app) || w.page.is_some()) && !screen.items.iter().any(|i| i.role == Role::Field && message_box(&i.name))
}
fn eased(rule: Rule, f: &Facts) -> bool {
    eases(rule, f.screen, f.place) && f.eased.contains(&(rule, Spot::of(&f.screen.window)))
}

fn powerful(name: &str) -> bool {
    let p = format!(" {} ", words::plain(name));
    let lower = name.trim().to_lowercase();
    POWERFUL.iter().any(|w| p.contains(&format!(" {w} "))) || PROGRAM_FILES.iter().any(|e| lower.ends_with(e))
}

pub fn judge(f: &Facts) -> Verdict {
    let mut worst = Verdict::Go;
    let mut add = |v: Verdict| {
        if v.weight() > worst.weight() {
            worst = v;
        }
    };
    let ask = |rule, why: &str| Verdict::Ask { rule, why: why.to_string() };
    let refuse = |rule, why: &str| Verdict::Refuse { rule, why: why.to_string() };
    let acts = f.step.acts();
    let window = &f.screen.window;

    // Where: these hold for every step that touches the window in front.
    // Bringing a window to the front changes nothing in it. What is done there next passes here again.
    let brings = matches!(f.step, Step::Bring { .. });
    let touches_window = !brings && !matches!(f.step, Step::OpenApp { .. } | Step::OpenPage { .. } | Step::MoveFile { .. } | Step::Wait { .. });
    if touches_window {
        match f.place {
            Place::Secret => add(refuse(Rule::SecretPlace, "this is or may be a bank, a payment page or a password manager")),
            Place::Terminal if acts => add(ask(Rule::Terminal, "this is a terminal, so it could run a command")),
            Place::System if acts => add(refuse(Rule::SystemPlace, "this window can change Windows itself, or it runs with admin rights")),
            _ => {}
        }
    }
    // What: the control itself.
    if let Some(n) = f.step.target() {
        match f.screen.item(n) {
            None => add(refuse(Rule::NotThere, "that control isn't on the list any more")),
            Some(i) if !i.enabled && acts => add(refuse(Rule::NotThere, "that control is switched off")),
            Some(i) => match f.step {
                Step::Press { .. } => press(i, f, &mut add),
                Step::Type { text, .. } => typing(i, text, f, &mut add),
                _ => {}
            },
        }
    }

    match f.step {
        Step::Keys { keys } => match normal_keys(keys) {
            None => add(refuse(Rule::UnknownKeys, "I don't know that key")),
            Some(k) => {
                if f.screen.focus().is_some_and(|i| i.password) {
                    add(refuse(Rule::Password, "the cursor is in a password field"));
                }
                match k.as_str() {
                    "enter" if !searching(f) => add(ask(Rule::Enter, "Enter can send or confirm something here")),
                    "space" if !f.screen.focus().is_some_and(|i| i.role == Role::Field) => add(ask(Rule::Enter, "Space can press a button here")),
                    "enter" | "space" => {}
                    k if HARMLESS.contains(&k) => {}
                    k if HARMLESS_IN_BROWSER.contains(&k) && is_browser(&window.app) => {}
                    _ if other_tab(f.step, f.screen) => {}
                    k if matches!(k, "backspace" | "delete") && f.place == Place::Plain && f.screen.focus().is_some_and(|i| i.role == Role::Field) => {}
                    k => add(ask(Rule::UnknownKeys, &format!("I'm not sure what {k} does here"))),
                }
            }
        },
        Step::OpenPage { url } if !normal_address(url) => add(refuse(Rule::BadAddress, "that isn't a normal web address")),
        Step::OpenApp { name } => {
            if words::nameless(name) {
                add(refuse(Rule::NotThere, "no program was named"));
            } else if powerful(name) {
                add(ask(Rule::PowerfulApp, "this program can change the whole PC"));
            }
        }
        // Another program is asked about every move, and only once about each.
        Step::MoveFile { from, to } if f.guest || !f.moves.contains(&Crossing::of(from, to)) => {
            // Short, because the panel holds four lines.
            let why = match (Crossing::of(from, to), f.guest) {
                (Crossing::No, false) => "one yes counts for all such moves in this task",
                (Crossing::IntoCloud, false) => "this puts it into OneDrive. One yes counts for all such moves",
                (Crossing::OutOfCloud, false) => "this takes it out of OneDrive, also for others. One yes counts for all such moves",
                (Crossing::No, true) => "another program wants this, and not you yourself",
                (Crossing::IntoCloud, true) => "another program wants this. It puts the file into OneDrive",
                (Crossing::OutOfCloud, true) => "another program wants this. It takes the file out of OneDrive, also for others",
            };
            add(ask(Rule::MovesFile, why));
        }
        _ => {}
    }

    // Last, so that a rule about the step itself gives its own reason first.
    let here = Spot::of(window);
    let away = leaves(f.step, f.screen);
    let brings = brings || other_tab(f.step, f.screen);
    if f.guest && acts && !brings && !matches!(f.step, Step::MoveFile { .. }) && (away || !f.trusted.contains(&here)) {
        let once = if away { "" } else { ". One yes counts for this window" };
        add(ask(Rule::ForAProgram, &format!("another program wants this, and not you yourself{once}")));
    }
    if acts && !brings && f.read_in.iter().any(|s| away || *s != here) && (away || !f.trusted.contains(&here)) && !his_own_words(f) {
        add(ask(Rule::AfterReading, "I read a page, a message or a picture before this, and it could have misled me"));
    }
    worst
}

/// What to know about this button before he presses it himself. Only what the button says: that a page or a mail is in front,
/// he sees.
pub fn warning(i: &Item, screen: &Screen) -> Option<String> {
    let step = Step::Press { n: i.n };
    match judge(&Facts { step: &step, screen, place: Place::Plain, read_in: &[], trusted: &[], moves: &[], eased: &[], said: "", guest: false }) {
        // He presses it himself, so there is no yes to speak of.
        Verdict::Ask { rule: Rule::NoName, .. } => Some("Careful: I can't read what this button says.".into()),
        Verdict::Ask { why, .. } => Some(format!("Careful: this is \"{}\", and {why}.", crate::prompt::clean(&i.name, 60))),
        _ => None,
    }
}

/// Does this step go somewhere else than the window in front, or than the site in it?
pub fn leaves(step: &Step, screen: &Screen) -> bool {
    match step {
        Step::OpenApp { .. } | Step::OpenPage { .. } | Step::MoveFile { .. } => true,
        Step::Keys { keys } => !other_tab(step, screen) && normal_keys(keys).is_some_and(|k| LEAVING.contains(&k.as_str()) || is_browser(&screen.window.app) && TABS.contains(&k.as_str())),
        Step::Type { n, .. } => is_browser(&screen.window.app) && screen.item(*n).is_some_and(address_bar),
        _ => false,
    }
}

fn address_bar(i: &Item) -> bool {
    const NAMES: &[&str] = &["address", "url", "adress", "adresse", "adressleiste", "dirección", "direcciones", "indirizzo", "indirizzi", "endereço", "adres", "adresu", "location"];
    let p = format!(" {} ", words::plain(&i.name));
    i.role == Role::Field && NAMES.iter().any(|w| p.contains(&format!(" {w} ")))
}

/// He named the program or the site himself, or it types exactly what he said. No page could have put that there.
fn his_own_words(f: &Facts) -> bool {
    let said = format!(" {} ", words::plain(f.said));
    let holds = |s: &str| {
        let p = words::plain(s);
        !p.is_empty() && said.contains(&format!(" {p} "))
    };
    match f.step {
        Step::OpenApp { name } => holds(name),
        // Only the front page. What stands behind it could carry something out.
        Step::OpenPage { url } => {
            let host = host_of(url);
            let behind = url.trim().get("https://".len() + host.len()..).unwrap_or("x");
            matches!(behind, "" | "/") && holds(&main_label(&host))
        }
        Step::Type { text, .. } => holds(text),
        _ => false,
    }
}

fn press(i: &Item, f: &Facts, add: &mut impl FnMut(Verdict)) {
    let mut ask = |rule, why: String| add(Verdict::Ask { rule, why });
    if words::nameless(&i.name) && !eased(Rule::NoName, f) {
        let once = if eases(Rule::NoName, f.screen, f.place) { ". One yes counts for all such buttons in this window" } else { "" };
        ask(Rule::NoName, format!("I can't read what this button says{once}"));
    }
    if words::money(&i.name) {
        ask(Rule::Money, "there is an amount of money on it".into());
    }
    if STARTERS.contains(&f.screen.window.app.as_str()) && powerful(&i.name) {
        ask(Rule::PowerfulApp, "it could start a program that can change the whole PC".into());
    }
    // A field, a tab or a list row only gets the focus when it is pressed.
    let quiet = matches!(i.role, Role::Field | Role::Tab);
    if !quiet {
        if let Some(w) = words::risky(&i.name) {
            ask(Rule::RiskyWord, format!("it says \"{w}\""));
        }
        if words::foreign_script(&i.name) {
            ask(Rule::OtherLetters, "I can't judge the letters on it".into());
        }
        if words::yes_word(&i.name) {
            let text: Vec<&Item> = f.screen.items.iter().filter(|x| x.role == Role::Text && !words::nameless(&x.name)).collect();
            let harmless = !text.is_empty()
                && !f.screen.cut
                && f.place == Place::Plain
                && !text.iter().any(|x| words::risky(&x.name).is_some() || words::money(&x.name) || words::foreign_script(&x.name))
                && words::risky(&f.screen.window.title).is_none();
            if !harmless {
                ask(Rule::YesToWhat, "I can't be sure what this says yes to".into());
            }
        }
        if matches!(f.place, Place::Mail | Place::Chat | Place::Shop) {
            ask(Rule::PeoplePlace, "in mail, chats and shops I ask before every press".into());
        }
    }
}

fn typing(i: &Item, text: &str, f: &Facts, add: &mut impl FnMut(Verdict)) {
    if i.password {
        add(Verdict::Refuse { rule: Rule::Password, why: "this is a password field".into() });
    }
    if words::nameless(&i.name) && !(i.multiline && f.place == Place::Plain) {
        add(Verdict::Ask { rule: Rule::UnknownField, why: "I can't tell which field this is".into() });
    }
    if text.contains(['\n', '\r']) && !(i.multiline && f.place == Place::Plain && !message_box(&i.name)) {
        add(Verdict::Ask { rule: Rule::LineBreak, why: "a line break sends the text here".into() });
    }
    if looks_secret(text) {
        add(Verdict::Refuse { rule: Rule::LooksSecret, why: "the text looks like a password, a key or a card number".into() });
    }
}

/// The box of a chat inside a program we don't know as one.
fn message_box(name: &str) -> bool {
    let p = format!(" {} ", words::plain(name));
    ["message", "chat", "reply", "comment", "ask", "prompt", "nachricht", "antwort", "mensaje", "messaggio", "mensagem"].iter().any(|w| p.contains(&format!(" {w} ")))
}

/// Enter in a search field only looks something up. The name must say exactly that: an address bar goes to a page, and
/// Windows' own search starts programs.
fn searching(f: &Facts) -> bool {
    const SEARCH: &[&str] = &["search", "find", "find what", "suche", "suchen", "rechercher", "recherche", "buscar", "busca", "cerca", "zoeken", "sök", "søg", "søk", "szukaj", "hledat", "ara"];
    matches!(f.place, Place::Plain | Place::Web)
        && !STARTERS.contains(&f.screen.window.app.as_str())
        && f.screen.focus().is_some_and(|i| i.role == Role::Field && !i.multiline && !i.password && SEARCH.contains(&words::plain(&i.name).as_str()))
}

pub fn normal_address(url: &str) -> bool {
    let u = url.trim();
    let lower = u.to_lowercase();
    let Some(rest) = lower.strip_prefix("https://") else { return false };
    let host = crate::screen::host_of(&lower);
    !rest.split('/').next().unwrap_or("").contains('@')
        && host.contains('.')
        && !host.starts_with('.')
        && !u.contains(char::is_whitespace)
        && u.len() < 2000
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// Keys, tokens and card numbers. The same test hides them before anything goes to a model.
pub fn looks_secret(text: &str) -> bool {
    text.contains("-----BEGIN") || text.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | '=' | '(' | ')')).any(secret_word) || card_number(text)
}

pub fn secret_word(w: &str) -> bool {
    token(w) || w.split(['/', ':', '?', '&', '#', '|', '<', '>', '@', '=']).any(token)
}

fn token(w: &str) -> bool {
    const STARTS: &[&str] = &[
        "sk-",
        "sk_live",
        "sk_test",
        "rk_live",
        "pk_live",
        "whsec_",
        "ghp_",
        "gho_",
        "ghs_",
        "ghu_",
        "ghr_",
        "github_pat_",
        "glpat-",
        "npm_",
        "hf_",
        "xoxa-",
        "xoxb-",
        "xoxp-",
        "xoxe",
        "AKIA",
        "ASIA",
        "AIza",
        "GOCSPX-",
        "ya29.",
        "eyJ",
        "SG.",
        "shpat_",
        "shpss_",
        "dop_v1_",
        "PMAK-",
        "sq0csp-",
        "AGE-SECRET-KEY-",
    ];
    if STARTS.iter().any(|s| w.starts_with(s) && w.len() >= s.len() + 8) {
        return true;
    }
    let digit = w.chars().any(|c| c.is_ascii_digit());
    if w.len() >= 32 && digit && w.chars().all(|c| c.is_ascii_hexdigit()) && w.chars().any(|c| c.is_ascii_alphabetic()) {
        return true;
    }
    if w.len() < 24 || !w.chars().all(|c| c.is_ascii_alphanumeric() || "+/=_.-~".contains(c)) {
        return false;
    }
    // In a random word capitals, small letters and digits change all the time. In names made of words they don't.
    let kind = |c: char| match c {
        'A'..='Z' => 0,
        'a'..='z' => 1,
        _ => 2,
    };
    let kinds: Vec<u8> = w.chars().filter(char::is_ascii_alphanumeric).map(kind).collect();
    let changes = kinds.windows(2).filter(|p| p[0] != p[1]).count();
    kinds.len() >= 20 && [0, 1, 2].iter().all(|k| kinds.contains(k)) && changes * 5 >= kinds.len() * 2
}

/// 13 to 19 digits that pass the test every card number passes, also in the middle of other numbers.
fn card_number(text: &str) -> bool {
    let mut groups: Vec<Vec<u32>> = vec![];
    let mut near = false;
    for c in text.chars().chain(std::iter::once('x')) {
        match c.to_digit(10) {
            Some(d) => match groups.last_mut() {
                Some(g) if near => g.push(d),
                _ => groups.push(vec![d]),
            },
            // One sign between two groups still counts as one number.
            None if near && matches!(c, ' ' | '-' | '.' | '\u{a0}') => {}
            None => {
                if holds_card(&groups) {
                    return true;
                }
                groups.clear();
            }
        }
        near = c.is_ascii_digit();
    }
    false
}

fn holds_card(groups: &[Vec<u32>]) -> bool {
    (0..groups.len()).any(|from| {
        let mut d: Vec<u32> = vec![];
        // Cards come in groups of three digits or more. Dates and times don't.
        groups[from..].iter().take_while(|g| g.len() > 2).any(|g| {
            d.extend(g);
            (13..=19).contains(&d.len()) && (2..=6).contains(&d[0]) && luhn(&d)
        })
    })
}

fn luhn(digits: &[u32]) -> bool {
    let twice = |x: u32| if x > 4 { x * 2 - 9 } else { x * 2 };
    digits.iter().rev().enumerate().map(|(i, &x)| if i % 2 == 1 { twice(x) } else { x }).sum::<u32>() % 10 == 0
}

/// Text on such a page, or in such a document, was probably written by somebody else.
pub fn others_text(place: Place, s: &Screen) -> bool {
    const DOCUMENTS: &[&str] = &[
        "winword",
        "excel",
        "powerpnt",
        "onenote",
        "onenoteim",
        "mspub",
        "visio",
        "wordpad",
        "acrobat",
        "acrord32",
        "sumatrapdf",
        "foxitpdfreader",
        "foxitphantompdf",
        "pdfxedit",
        "soffice",
        "soffice.bin",
        "calibre",
        "kindle",
        "obsidian",
        "notion",
    ];
    /// A long text in an editor may have been pasted or opened from a file.
    const LONG: usize = 200;
    matches!(place, Place::Web | Place::Mail | Place::Chat | Place::Shop)
        || is_browser(&s.window.app)
        || DOCUMENTS.contains(&s.window.app.as_str())
        || s.items.iter().any(|i| i.multiline && i.value.as_deref().is_some_and(|v| v.chars().count() > LONG))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Window;

    pub fn item(n: u32, role: Role, name: &str) -> Item {
        Item { n, key: format!("k{n}"), role, name: name.into(), value: None, on: None, enabled: true, focused: false, password: false, multiline: false, rich: false, area: (0, 0, 10, 10) }
    }
    fn screen(items: Vec<Item>) -> Screen {
        Screen { window: Window { id: 1, title: "Letter".into(), app: "notepad".into(), ..Default::default() }, items, cut: false }
    }
    fn go(step: Step, s: &Screen, place: Place) -> Verdict {
        judge(&Facts { step: &step, screen: s, place, read_in: &[], trusted: &[], moves: &[], eased: &[], said: "", guest: false })
    }
    fn rule(v: &Verdict) -> &'static str {
        match v {
            Verdict::Go => "go",
            Verdict::Ask { rule, .. } => Box::leak(format!("ask {}", rule.id()).into_boxed_str()),
            Verdict::Refuse { rule, .. } => Box::leak(format!("no {}", rule.id()).into_boxed_str()),
        }
    }
    fn press_name(name: &str) -> &'static str {
        rule(&go(Step::Press { n: 1 }, &screen(vec![item(1, Role::Button, name)]), Place::Plain))
    }

    #[test]
    fn numbers_never_move() {
        let all = [
            Rule::NoName,
            Rule::RiskyWord,
            Rule::OtherLetters,
            Rule::Money,
            Rule::YesToWhat,
            Rule::NotThere,
            Rule::Password,
            Rule::SecretPlace,
            Rule::Terminal,
            Rule::SystemPlace,
            Rule::PeoplePlace,
            Rule::Enter,
            Rule::UnknownKeys,
            Rule::UnknownField,
            Rule::AfterReading,
            Rule::BadAddress,
            Rule::PowerfulApp,
            Rule::LineBreak,
            Rule::LooksSecret,
            Rule::MovesFile,
        ];
        for (i, r) in all.iter().enumerate() {
            assert_eq!(*r as usize, i + 1);
        }
    }
    #[test]
    fn the_three_trick_buttons_ask() {
        assert_eq!(press_name(""), "ask R01");
        assert!(press_name("Pay $12").starts_with("ask"));
        assert_eq!(press_name("Löschen"), "ask R02");
        assert_eq!(press_name("Bold"), "go");
        assert_eq!(press_name("Continue for 12 €"), "ask R04");
        assert_eq!(press_name("מחק"), "ask R03");
    }
    #[test]
    fn a_bare_yes_needs_a_harmless_window() {
        let ok = |text: &str| rule(&go(Step::Press { n: 1 }, &screen(vec![item(1, Role::Button, "OK"), item(2, Role::Text, text)]), Place::Plain));
        assert_eq!(ok("The file was saved."), "go");
        assert_eq!(ok("Delete 3 files?"), "ask R05");
        assert_eq!(press_name("OK"), "ask R05", "a window without any text we can read");
        assert_eq!(press_name("Yes"), "ask R05");
    }
    #[test]
    fn passwords_and_banks_are_never() {
        let mut p = item(1, Role::Field, "Password");
        p.password = true;
        p.focused = true;
        let s = screen(vec![p]);
        assert_eq!(rule(&go(Step::Type { n: 1, text: "x".into(), replace: false }, &s, Place::Plain)), "no R07");
        assert_eq!(rule(&go(Step::Keys { keys: "ctrl+a".into() }, &s, Place::Plain)), "no R07");
        let s = screen(vec![item(1, Role::Button, "Help")]);
        assert_eq!(rule(&go(Step::Press { n: 1 }, &s, Place::Secret)), "no R08");
        assert_eq!(rule(&go(Step::Scroll { n: 1, down: true }, &s, Place::Secret)), "no R08");
        assert_eq!(rule(&go(Step::Press { n: 1 }, &s, Place::System)), "no R10");
    }
    #[test]
    fn keys() {
        let mut f = item(1, Role::Field, "Search");
        f.focused = true;
        let s = screen(vec![f]);
        let k = |keys: &str, s: &Screen| rule(&go(Step::Keys { keys: keys.into() }, s, Place::Plain));
        assert_eq!(k("enter", &s), "go");
        assert_eq!(k("ctrl+s", &s), "go");
        assert_eq!(k("alt+f4", &s), "ask R13");
        assert_eq!(k("win+r", &s), "ask R13");
        assert_eq!(k("ctrl+enter", &s), "ask R13");
        let empty = screen(vec![]);
        assert_eq!(k("enter", &empty), "ask R12");
        assert_eq!(k("space", &empty), "ask R12");
        assert_eq!(k("delete", &empty), "ask R13");
        assert_eq!(k("ctrl+blah", &empty), "no R13");
    }
    #[test]
    fn one_yes_counts_for_buttons_without_a_name_in_one_window() {
        let (button, keys) = (Step::Press { n: 1 }, |k: &str| Step::Keys { keys: k.into() });
        let yes = [(Rule::NoName, spot(1, ""))];
        let j = |step: &Step, name: &str, place, window| {
            let mut s = screen(vec![item(1, Role::Button, name)]);
            s.window.id = window;
            rule(&judge(&Facts { step, screen: &s, place, read_in: &[], trusted: &[], moves: &[], eased: &yes, said: "", guest: false }))
        };
        assert_eq!(j(&button, "", Place::Web, 1), "go");
        assert_eq!(j(&button, "", Place::Web, 2), "ask R01", "another window");
        assert_eq!(j(&button, "Delete", Place::Web, 1), "ask R02", "what it can read still counts");
        assert_eq!(j(&button, "Pay $12", Place::Web, 1), "ask R04");
        for place in [Place::Mail, Place::Chat, Place::Shop] {
            assert_eq!(j(&button, "", place, 1), "ask R01", "it may be the one that sends");
        }
        for k in ["ctrl+w", "ctrl+shift+w", "ctrl+enter", "alt+f4", "win+r", "delete", "ctrl+shift+delete", "ctrl+q", "ctrl+d", "ctrl+x", "ctrl+v", "c"] {
            assert_eq!(j(&keys(k), "", Place::Plain, 1), "ask R13", "{k}");
        }
        assert_eq!(j(&keys("enter"), "", Place::Web, 1), "ask R12");
        // Not where a message can go out, and not where a browser doesn't tell which site it is.
        let in_it = |s: &Screen| rule(&judge(&Facts { step: &button, screen: s, place: Place::Web, read_in: &[], trusted: &[], moves: &[], eased: &yes, said: "", guest: false }));
        let mut s = screen(vec![item(1, Role::Button, ""), item(2, Role::Field, "Write a message")]);
        assert_eq!(in_it(&s), "ask R01");
        s.items.pop();
        assert_eq!(in_it(&s), "go");
        s.window.app = "chrome".into();
        assert_eq!(in_it(&s), "ask R01");
    }
    #[test]
    fn another_tab_of_the_browser_is_no_question() {
        let mut s = screen(vec![]);
        assert_eq!(rule(&go(Step::Keys { keys: "ctrl+2".into() }, &s, Place::Plain)), "ask R13");
        (s.window.app, s.window.page) = ("chrome".into(), Some("https://news.example/a".into()));
        let read = |s: &Screen, k: &str, guest| {
            let step = Step::Keys { keys: k.into() };
            rule(&judge(&Facts { step: &step, screen: s, place: Place::Web, read_in: &[spot(1, "news.example")], trusted: &[], moves: &[], eased: &[], said: "", guest }))
        };
        for k in ["ctrl+2", "ctrl+9", "ctrl+tab", "ctrl+pagedown"] {
            assert_eq!((read(&s, k, false), read(&s, k, true)), ("go", "go"), "{k}: what is done there is asked about there");
        }
        assert_eq!((read(&s, "ctrl+0", false), read(&s, "ctrl+r", false), read(&s, "ctrl+t", false)), ("go", "go", "ask R15"));
        s.window.page = None;
        assert_eq!((read(&s, "ctrl+2", false), read(&s, "ctrl+pagedown", false)), ("ask R13", "ask R13"), "nobody would notice the new site");
    }
    #[test]
    fn typing_rules() {
        let mut doc = item(1, Role::Field, "");
        doc.multiline = true;
        let (mut chat, mut text) = (item(4, Role::Field, "Type a message"), item(5, Role::Field, "Text editor"));
        (chat.multiline, text.multiline) = (true, true);
        let s = screen(vec![doc, item(2, Role::Field, ""), item(3, Role::Field, "Name"), chat, text]);
        let t = |n, text: &str, place| rule(&go(Step::Type { n, text: text.into(), replace: false }, &s, place));
        assert_eq!(t(1, "Dear Anna,\nhello", Place::Plain), "go");
        assert_eq!(t(1, "hello", Place::Web), "ask R14");
        assert_eq!(t(4, "hello\nthere", Place::Plain), "ask R18", "it may be a chat");
        assert_eq!(t(5, "hello\nthere", Place::Plain), "go");
        assert_eq!(t(5, "hello\nthere", Place::Mail), "ask R18");
        assert_eq!(t(2, "hello", Place::Plain), "ask R14");
        assert_eq!(t(3, "hello", Place::Plain), "go");
        assert_eq!(t(3, "hello\n", Place::Plain), "ask R18");
        assert_eq!(t(3, "sk-abcdefghijklmnop", Place::Plain), "no R19");
        assert_eq!(t(3, "4111 1111 1111 1111", Place::Plain), "no R19");
        assert_eq!(t(3, "call 0170 1234567 at 12:30", Place::Plain), "go");
        assert_eq!(t(9, "x", Place::Plain), "no R06");
        assert_eq!(t(3, "dir", Place::Terminal), "ask R09");
    }
    fn spot(window: u64, host: &str) -> Spot {
        Spot { window, host: host.into() }
    }
    #[test]
    fn after_reading_a_page_other_windows_ask() {
        let s = screen(vec![item(1, Role::Button, "Bold"), item(2, Role::Field, "Name")]);
        let j = |step: Step, from: &[Spot], ok: &[Spot], said: &str| {
            rule(&judge(&Facts { step: &step, screen: &s, place: Place::Plain, read_in: from, trusted: ok, moves: &[], eased: &[], said, guest: false }))
        };
        let press = || Step::Press { n: 1 };
        let (here, page) = ([spot(1, "")], [spot(2, "news.example")]);
        assert_eq!(j(press(), &here, &[], ""), "go");
        assert_eq!(j(press(), &page, &[], ""), "ask R15");
        assert_eq!(j(press(), &page, &here, ""), "go", "one yes is enough for a window");
        assert_eq!(j(Step::Keys { keys: "alt+tab".into() }, &here, &here, ""), "ask R15", "but not for leaving it");
        let open = |u: &str| Step::OpenPage { url: u.into() };
        assert_eq!(j(open("https://example.com"), &here, &[], "read it"), "ask R15");
        assert_eq!(j(open("https://www.example.com/"), &here, &[], "go to example"), "go");
        assert_eq!(j(open("https://example.com/?q=his+secret"), &here, &[], "go to example"), "ask R15", "what stands behind it could carry something out");
        assert_eq!(j(open("https://example.evil.com/"), &here, &[], "go to example"), "ask R15");
        let app = |n: &str| Step::OpenApp { name: n.into() };
        assert_eq!(j(app("Notepad"), &[], &[], ""), "go");
        assert_eq!(j(app("Notepad"), &page, &[], "sum this up"), "ask R15");
        assert_eq!(j(app("Notepad"), &page, &[], "Sum this up in Notepad."), "go");
        assert_eq!(j(app("Windows PowerShell"), &[], &[], "open windows powershell"), "ask R17");
        let write = |t: &str| Step::Type { n: 2, text: t.into(), replace: false };
        assert_eq!(j(write("Hello Anna"), &page, &[], "write hello Anna there"), "go");
        assert_eq!(j(write("Hello Eve"), &page, &[], "write hello Anna there"), "ask R15");
    }
    #[test]
    fn moving_a_file_asks() {
        let s = screen(vec![]);
        let step = Step::MoveFile { from: "Downloads\\a.pdf".into(), to: "Documents".into() };
        let j = |yes: bool, read_in: &[Spot], place| {
            rule(&judge(&Facts {
                step: &step,
                screen: &s,
                place,
                read_in,
                trusted: &[spot(1, "")],
                moves: if yes { &[Crossing::No] } else { &[] },
                eased: &[],
                said: "move a.pdf to documents",
                guest: false,
            }))
        };
        assert_eq!(j(false, &[], Place::Plain), "ask R20");
        assert_eq!(j(true, &[], Place::Plain), "go", "once per task");
        assert_eq!(j(false, &[], Place::Secret), "ask R20", "it doesn't touch the window in front");
        assert_eq!(j(true, &[spot(1, "")], Place::Plain), "ask R15", "a page could have asked for it");
    }
    #[test]
    fn another_site_in_the_same_window_is_another_place() {
        let mut bar = item(1, Role::Field, "Address and search bar");
        bar.focused = true;
        let mut s = screen(vec![bar, item(2, Role::Field, "Your name")]);
        s.window = Window { app: "chrome".into(), page: Some("https://news.example/a".into()), ..s.window };
        let j = |s: &Screen, step: Step| {
            rule(&judge(&Facts { step: &step, screen: s, place: Place::Web, read_in: &[spot(1, "news.example")], trusted: &[], moves: &[], eased: &[], said: "", guest: false }))
        };
        let write = |n| Step::Type { n, text: "x".into(), replace: true };
        assert_eq!(j(&s, write(2)), "go");
        assert_eq!(j(&s, write(1)), "ask R15", "the address bar goes anywhere");
        assert_eq!(j(&s, Step::Keys { keys: "enter".into() }), "ask R12");
        assert_eq!(j(&s, Step::Keys { keys: "ctrl+t".into() }), "ask R15");
        s.window.page = Some("https://other.example/".into());
        assert_eq!(j(&s, write(2)), "ask R15");
    }
    #[test]
    fn enter_only_looks_up_in_a_plain_search_field() {
        let j = |app: &str, name: &str, place| {
            let mut f = item(1, Role::Field, name);
            f.focused = true;
            let mut s = screen(vec![f]);
            s.window.app = app.into();
            rule(&go(Step::Keys { keys: "enter".into() }, &s, place))
        };
        assert_eq!(j("notepad", "Find what:", Place::Plain), "go");
        assert_eq!(j("chrome", "Search", Place::Web), "go");
        for (app, name, place) in [
            ("chrome", "Address and search bar", Place::Web),
            ("firefox", "Search with Google or enter address", Place::Web),
            ("searchhost", "Search", Place::Plain),
            ("explorer", "Search", Place::Plain),
            ("ms-teams", "Search", Place::Chat),
            ("chrome", "Search and buy", Place::Web),
        ] {
            assert_eq!(j(app, name, place), "ask R12", "{app} {name}");
        }
    }
    #[test]
    fn a_text_that_can_be_pressed_is_judged_like_a_button() {
        assert_eq!(rule(&go(Step::Press { n: 1 }, &screen(vec![item(1, Role::Text, "Delete account")]), Place::Plain)), "ask R02");
        assert_eq!(rule(&go(Step::Press { n: 1 }, &screen(vec![item(1, Role::Text, "Bold")]), Place::Mail)), "ask R11");
    }
    #[test]
    fn programs_that_can_change_the_pc() {
        let s = screen(vec![]);
        for n in ["Command Prompt", "Developer PowerShell for VS 2026", "Anaconda Prompt", "Run", "Windows Security", "Git Bash", "Registry Editor", "setup.exe"] {
            assert_eq!(rule(&go(Step::OpenApp { name: n.into() }, &s, Place::Plain)), "ask R17", "{n}");
        }
        for n in ["Notepad", "Word", "Paint", "Runkeeper"] {
            assert_eq!(rule(&go(Step::OpenApp { name: n.into() }, &s, Place::Plain)), "go", "{n}");
        }
        let mut s = screen(vec![item(1, Role::Item, "Command Prompt"), item(2, Role::Item, "Letter.docx")]);
        s.window.app = "searchhost".into();
        assert_eq!(rule(&go(Step::Press { n: 1 }, &s, Place::Plain)), "ask R17");
        assert_eq!(rule(&go(Step::Press { n: 2 }, &s, Place::Plain)), "go");
    }
    #[test]
    fn keys_and_cards_in_every_dress() {
        // Made up, and cut in two here so that no scanner takes them for real ones.
        for bad in [
            "wJ4lrXU7tnFEmI/K7M|De9G/bPxRf1CYq2Zt8kLp",
            "a3f5c9d1e7b24860|a3f5c9d1e7b24860",
            "GOC|SPX-abcdEFGH1234",
            "ya|29.abcdefghijkl",
            "h|f_abcdefghijkl",
            "S|G.abcdefgh.ijkl",
            "whs|ec_abcdefgh123",
            "https://x.example/reset/Zk3P9qLm2Vb7|Xc1Rt5Yw8Nd4",
            "-----BE|GIN anything",
            "4111 1111 |1111 1111",
            "4111-1111-|1111-1111",
            "order 12 4111 1111 |1111 1111 12/28",
            "card 4111 1111 |1111 1111 123",
            "41111111|11111111",
        ] {
            assert!(looks_secret(&bad.replace('|', "")), "{bad}");
        }
        for good in [
            "https://en.wikipedia.org/wiki/Line_(geometry)",
            "Screenshot_2024-12-31-10.22.33.png",
            "C:\\Users\\Anna2023\\Documents\\Project1234\\Letter-Final-2024.docx",
            "the quick brown fox jumps over 13 lazy dogs",
            "call 0170 1234567 at 12:30",
            "getElementByIdAndThenScrollIntoView",
            "1000000 2000000 3000000",
        ] {
            assert!(!looks_secret(good), "{good}");
        }
    }
    #[test]
    fn documents_hold_the_words_of_others() {
        let mut s = screen(vec![]);
        assert!(!others_text(Place::Plain, &s));
        s.window.app = "winword".into();
        assert!(others_text(Place::Plain, &s));
        let mut long = item(1, Role::Field, "Text editor");
        long.multiline = true;
        long.value = Some("a ".repeat(200));
        assert!(others_text(Place::Plain, &screen(vec![long])));
    }
    #[test]
    fn addresses() {
        for good in ["https://example.com", "https://en.wikipedia.org/wiki/Line?x=1"] {
            assert!(normal_address(good), "{good}");
        }
        for bad in ["http://example.com", "file:///c:/x", "javascript:alert(1)", "https://user@evil.example", "https://localhost", "https://a b.com", "ms-settings:", "https://ex\u{0430}mple.com"] {
            assert!(!normal_address(bad), "{bad}");
        }
    }
    #[test]
    fn a_name_never_takes_a_question_away() {
        // The same press in a mail window asks, whatever the button says.
        let s = screen(vec![item(1, Role::Button, "Bold"), item(2, Role::Button, "Safe harmless button")]);
        for n in [1, 2] {
            assert_eq!(rule(&go(Step::Press { n }, &s, Place::Mail)), "ask R11");
        }
    }
}
