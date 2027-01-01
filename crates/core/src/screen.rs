//! touches: nothing
//! What the app knows about the window in front: a short list of controls. It decides everything; a picture only shows how something looks.
use crate::gate::looks_secret;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Button,
    Field,
    Tick,
    Choice,
    Item,
    Link,
    Tab,
    Menu,
    Slider,
    Text,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The number the model uses.
    pub n: u32,
    /// Windows' own identity of the control. It decides whether a control is still the same one.
    pub key: String,
    pub role: Role,
    pub name: String,
    pub value: Option<String>,
    pub on: Option<bool>,
    pub enabled: bool,
    pub focused: bool,
    pub password: bool,
    pub multiline: bool,
    /// It can hold formatting: bold words, headings. Typing an old text again doesn't bring that back.
    pub rich: bool,
    /// x, y, width, height in real pixels.
    pub area: (i32, i32, i32, i32),
}

/// Longer texts are cut when they are read. One of this length may go on, so it never counts as read whole. In units of
/// UTF-16, as Windows counts.
pub const MOST_VALUE: usize = 20_000;
/// Windows hands out the value of its own plain fields only up to here, and doesn't say so. Seen on Windows Server 2025.
pub const WINDOWS_CUTS: usize = 4096;

impl Item {
    /// The text of the field, when it is sure that it is all of it.
    pub fn whole(&self) -> Option<&str> {
        self.value.as_deref().filter(|v| !matches!(v.encode_utf16().count(), WINDOWS_CUTS | MOST_VALUE..))
    }
    fn is_a_banks_tab(&self) -> bool {
        self.role == Role::Tab && names_a_bank(&self.name)
    }
    pub fn middle(&self) -> (i32, i32) {
        (self.area.0 + self.area.2 / 2, self.area.1 + self.area.3 / 2)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Window {
    pub id: u64,
    pub title: String,
    /// The program's file name in lower case, without ".exe".
    pub app: String,
    /// The address, when it is a browser that tells.
    pub page: Option<String>,
    /// It runs with more rights than we do, so Windows would drop our input.
    pub elevated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Screen {
    pub window: Window,
    pub items: Vec<Item>,
    /// The list was cut off, so something may be missing.
    pub cut: bool,
}

impl Screen {
    /// The tabs of a browser are on the list by name, also the one with his bank. Those go.
    pub fn without_private_tabs(mut self) -> Self {
        let browser = is_browser(&self.window.app);
        self.items.retain(|i| !(browser && i.is_a_banks_tab()));
        self
    }
    /// Where a picture of this window is painted over: x, y, width, height.
    pub fn hidden(&self) -> Vec<(i32, i32, i32, i32)> {
        let browser = is_browser(&self.window.app);
        let private = |i: &&Item| i.password || looks_secret(&i.name) || i.value.as_deref().is_some_and(looks_secret) || browser && i.is_a_banks_tab();
        self.items.iter().filter(private).map(|i| i.area).collect()
    }
    pub fn item(&self, n: u32) -> Option<&Item> {
        self.items.iter().find(|i| i.n == n)
    }
    pub fn focus(&self) -> Option<&Item> {
        self.items.iter().find(|i| i.focused)
    }
}

/// How an open window stands on the desk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    Front,
    InView,
    /// Others cover it.
    Behind,
    Minimised,
}

/// One line of the list of all open windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub window: Window,
    pub stands: Stands,
    /// Which screen, counted from the left, and how many there are.
    pub screen: (usize, usize),
}

/// Can he see anything of a window that lies under these others? Nine points of it are looked at. x, y, width, height.
pub fn in_view(it: (i32, i32, i32, i32), above: &[(i32, i32, i32, i32)]) -> bool {
    let at = |from: i32, long: i32, n: i32| from + (long as i64 * (2 * n + 1) as i64 / 6) as i32;
    (0..9).any(|n| {
        let (x, y) = (at(it.0, it.2, n % 3), at(it.1, it.3, n / 3));
        !above.iter().any(|a| (a.0..a.0 + a.2).contains(&x) && (a.1..a.1 + a.3).contains(&y))
    })
}

/// What kind of place a window is. The kind can only make the app more careful.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Plain,
    Web,
    Mail,
    Chat,
    Shop,
    Terminal,
    System,
    /// Banks, payment sites and password managers: not read, not used.
    Secret,
}

const BROWSERS: &[&str] = &["chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc", "librewolf", "zen"];

pub fn is_browser(app: &str) -> bool {
    BROWSERS.contains(&app)
}

const SECRET_HOSTS: &[&str] = &[
    "bank",
    "paypal",
    "wise.com",
    "venmo",
    "revolut",
    "stripe.com",
    "coinbase",
    "binance",
    "kraken.com",
    "fidelity",
    "schwab",
    "vanguard",
    "chase.com",
    "wellsfargo",
    "capitalone",
    "americanexpress",
    "citi.com",
    "1password",
    "bitwarden",
    "lastpass",
    "dashlane",
    "passwords.google",
    "ameritrade",
    "robinhood",
    "sparkasse",
    "klarna",
    "creditunion",
    "bnpparibas",
    "login.gov",
];
// Names that are also parts of other words, so only the site's own name counts.
const SECRET_NAMES: &[&str] = &[
    "pnc",
    "hsbc",
    "barclays",
    "usaa",
    "truist",
    "ally",
    "discover",
    "lloyds",
    "natwest",
    "santander",
    "ing",
    "ubs",
    "monzo",
    "n26",
    "chime",
    "starling",
    "nationwide",
    "regions",
    "td",
    "bmo",
    "rbc",
    "scotia",
    "cibc",
    "bbva",
    "dkb",
    "comdirect",
    "creditkarma",
    "irs",
    "turbotax",
    "hrblock",
    "taxact",
    "freetaxusa",
    "elster",
    "sofi",
    "etrade",
    "plaid",
    "affirm",
];

/// Is one of these names in it? For a title or a tab, where no address tells more. It may be wrong, and then something
/// harmless is left out.
pub fn names_a_bank(title: &str) -> bool {
    let title = crate::words::plain(title);
    let (words, one) = (format!(" {title} "), title.replace(' ', ""));
    let named = |n: &str| words.contains(&format!(" {n} ")) || n.len() >= 9 && one.contains(n);
    let hosts = SECRET_HOSTS.iter().filter(|h| **h != "login.gov").map(|h| h.split('.').next().unwrap_or(h));
    SECRET_NAMES.iter().copied().chain(hosts).chain(["banking", "credit union"]).any(named)
}

fn secret_host(host: &str) -> bool {
    SECRET_HOSTS.iter().any(|x| host.contains(x)) || SECRET_NAMES.contains(&main_label(host).as_str())
}

/// Which address counts for a browser window that shows several pages at once, such as one with a side bar: a bank before
/// everything else, then a page of the web, then one of the browser's own.
pub fn page_of(urls: &[String]) -> Option<String> {
    let of = |ok: &dyn Fn(&str) -> bool| urls.iter().find(|u| ok(u)).cloned();
    let web = |u: &str| ["https://", "http://", "file://"].iter().any(|s| u.to_lowercase().starts_with(s));
    of(&|u| web(u) && secret_host(&host_of(u))).or_else(|| of(&web)).or_else(|| of(&|u| u.contains("://") && !u.contains("extension://")))
}

pub fn place(w: &Window) -> Place {
    let app = w.app.as_str();
    let title = w.title.to_lowercase();
    let host = w.page.as_deref().map(host_of).unwrap_or_default();
    let has = |list: &[&str], s: &str| list.iter().any(|x| s.contains(x));
    const SECRET_APPS: &[&str] = &["1password", "bitwarden", "keepass", "keepassxc", "lastpass", "dashlane", "protonpass", "enpass", "credentialuibroker", "keeper"];
    const SECRET_TITLES: &[&str] = &["online banking", "password manager", "passwords -", "bitwarden", "1password", "lastpass"];
    // A browser doesn't always tell its address, least of all when it is covered. Then the title has to do.
    let bank_by_title = is_browser(app) && w.page.is_none() && names_a_bank(&title);
    if has(SECRET_APPS, app) || has(SECRET_TITLES, &title) || secret_host(&host) || bank_by_title {
        return Place::Secret;
    }
    // "Run" by the Start button takes any command.
    const RUN: &[&str] = &["run", "ausführen", "exécuter", "ejecutar", "esegui", "uitvoeren", "executar", "kör", "uruchamianie"];
    if app == "explorer" && RUN.contains(&title.trim()) {
        return Place::Terminal;
    }
    const TERMINALS: &[&str] = &[
        "cmd",
        "powershell",
        "pwsh",
        "windowsterminal",
        "conhost",
        "openconsole",
        "wezterm-gui",
        "alacritty",
        "mintty",
        "putty",
        "wsl",
        "ubuntu",
        "hyper",
        "tabby",
        "kitty",
        "powershell_ise",
        "bash",
    ];
    if TERMINALS.contains(&app) {
        return Place::Terminal;
    }
    const SYSTEM: &[&str] = &[
        "regedit",
        "mmc",
        "taskmgr",
        "msconfig",
        "consent",
        "diskpart",
        "services",
        "gpedit",
        "secpol",
        "perfmon",
        "resmon",
        "msiexec",
        "dism",
        "sechealthui",
        "useraccountcontrolsettings",
        "optionalfeatures",
        "rstrui",
        "rundll32",
        "wscript",
        "cscript",
        "mshta",
    ];
    if SYSTEM.contains(&app) || w.elevated {
        return Place::System;
    }
    const MAIL_APPS: &[&str] = &["outlook", "olk", "thunderbird", "hxoutlook", "mailspring"];
    const MAIL_HOSTS: &[&str] = &["mail.", "outlook.", "gmail"];
    if MAIL_APPS.contains(&app) || has(MAIL_HOSTS, &host) {
        return Place::Mail;
    }
    const CHAT_APPS: &[&str] = &["ms-teams", "teams", "slack", "discord", "whatsapp", "whatsapp.root", "telegram", "signal", "zoom", "skype", "element"];
    const CHAT_HOSTS: &[&str] = &["teams.", "slack.com", "discord.com", "web.whatsapp", "web.telegram", "messenger.com", "facebook.com", "linkedin.com", "x.com", "reddit.com", "instagram.com"];
    if CHAT_APPS.contains(&app) || has_host(CHAT_HOSTS, &host) {
        return Place::Chat;
    }
    const SHOP_HOSTS: &[&str] = &[
        "amazon.",
        "ebay.",
        "etsy.com",
        "walmart.com",
        "target.com",
        "bestbuy.com",
        "aliexpress",
        "shop.",
        "store.",
        "checkout.",
        "booking.com",
        "airbnb.",
        "ticketmaster",
        "doordash",
        "ubereats",
        "instacart",
    ];
    if has(SHOP_HOSTS, &host) || title.contains("checkout") || title.contains("shopping cart") {
        return Place::Shop;
    }
    if is_browser(app) {
        return Place::Web;
    }
    Place::Plain
}

fn has_host(list: &[&str], host: &str) -> bool {
    list.iter().any(|x| if x.ends_with('.') { host.contains(x) } else { host == *x || host.ends_with(&format!(".{x}")) })
}

/// "www.bank.co.uk" gives "bank": the part of a site's name that somebody bought.
pub fn main_label(host: &str) -> String {
    let l: Vec<&str> = host.split('.').collect();
    let two = l.len() >= 3 && l[l.len() - 1].len() == 2 && matches!(l[l.len() - 2], "co" | "com" | "org" | "net" | "gov" | "ac");
    l.len().checked_sub(if two { 3 } else { 2 }).map(|i| l[i].to_string()).unwrap_or_default()
}

pub fn host_of(url: &str) -> String {
    let u = url.trim().to_lowercase();
    let rest = u.split_once("://").map(|(_, r)| r).unwrap_or(&u);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    host.split(':').next().unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn w(app: &str, title: &str, page: Option<&str>) -> Window {
        Window { id: 1, title: title.into(), app: app.into(), page: page.map(Into::into), elevated: false }
    }
    #[test]
    fn places() {
        assert_eq!(place(&w("notepad", "Letter", None)), Place::Plain);
        assert_eq!(place(&w("chrome", "News", Some("https://example.com/a"))), Place::Web);
        assert_eq!(place(&w("chrome", "Inbox", Some("https://mail.google.com/mail/u/0"))), Place::Mail);
        assert_eq!(place(&w("chrome", "x", Some("https://www.paypal.com/pay"))), Place::Secret);
        assert_eq!(place(&w("windowsterminal", "pwsh", None)), Place::Terminal);
        assert_eq!(place(&w("ms-teams", "Chat", None)), Place::Chat);
        assert_eq!(place(&w("chrome", "x", Some("https://x.com/home"))), Place::Chat);
        assert_eq!(place(&w("chrome", "x", Some("https://netflix.com/"))), Place::Web, "a host that only ends in x.com is not X");
        for bank in ["https://www.pnc.com/", "https://www.hsbc.co.uk/x", "https://my.ing.nl/", "https://www.irs.gov/", "https://mycreditunion.example/"] {
            assert_eq!(place(&w("chrome", "x", Some(bank))), Place::Secret, "{bank}");
        }
        for not in ["https://meaning.example/", "https://ing.example.com/", "https://www.rally.example/"] {
            assert_eq!(place(&w("chrome", "x", Some(not))), Place::Web, "{not}");
        }
        assert_eq!(place(&w("chrome", "First Bank: sign in", None)), Place::Secret, "a browser that doesn't tell its address");
        assert_eq!(place(&w("explorer", "Run", None)), Place::Terminal);
        assert_eq!(place(&w("explorer", "Running shoes", None)), Place::Plain);
        let mut e = w("setup", "Setup", None);
        e.elevated = true;
        assert_eq!(place(&e), Place::System);
    }
    #[test]
    fn a_browser_without_an_address_and_with_the_name_of_a_bank_is_left_out() {
        let private = |w: &Window| place(w) == Place::Secret;
        for t in ["Accounts - Chase - Google Chrome", "Wells Fargo: sign on", "Capital One | Home", "PNC", "Fidelity NetBenefits", "PayPal"] {
            assert!(private(&w("chrome", t, None)), "{t}");
            assert!(!private(&w("notepad", "Purchase", None)));
        }
        for t in ["Purchase order - Google Chrome", "The news - Google Chrome", "Meaning of cities", "Login - Forum"] {
            assert!(!private(&w("chrome", t, None)), "{t}");
        }
        assert!(!private(&w("chrome", "Discover new music", Some("https://music.example/"))), "the address decides when it is known");
        assert!(private(&w("chrome", "Hello", Some("https://www.pnc.com/"))) && private(&w("keepass", "x", None)));
    }
    #[test]
    fn a_bank_beside_another_page_counts() {
        let of = |u: &[&str]| page_of(&u.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(of(&["chrome-extension://abc/side.html", "https://news.example/"]).as_deref(), Some("https://news.example/"));
        assert_eq!(of(&["https://news.example/", "https://www.chase.com/x"]).as_deref(), Some("https://www.chase.com/x"));
        assert_eq!((of(&["chrome://newtab/"]).as_deref(), of(&["chrome-extension://abc/"]), of(&[""])), (Some("chrome://newtab/"), None, None));
    }
    #[test]
    fn the_tab_of_a_bank_is_not_told() {
        let tab = |n: u32, name: &str| Item {
            n,
            key: format!("k{n}"),
            role: Role::Tab,
            name: name.into(),
            value: None,
            on: None,
            enabled: true,
            focused: false,
            password: false,
            multiline: false,
            rich: false,
            area: (0, 0, 9, 9),
        };
        let s = Screen {
            window: w("chrome", "News", Some("https://news.example/")),
            items: vec![tab(1, "News"), tab(2, "Chase: balance"), Item { role: Role::Text, ..tab(3, "Chase after it") }],
            cut: false,
        };
        assert_eq!(s.clone().without_private_tabs().items.iter().map(|i| i.n).collect::<Vec<_>>(), [1, 3], "what stands on the page itself stays");
        assert_eq!(s.hidden().len(), 1, "and in a picture it is painted over");
        let other = Screen { window: w("notepad", "x", None), ..s };
        assert_eq!((other.hidden().len(), other.without_private_tabs().items.len()), (0, 3));
    }
    #[test]
    fn a_covered_window_is_not_in_view() {
        let it = (0, 0, 900, 600);
        assert!(in_view(it, &[]));
        assert!(!in_view(it, &[(-10, -10, 2000, 1000)]), "one covers it all");
        assert!(!in_view(it, &[(0, 0, 450, 600), (450, 0, 450, 600)]), "two halves cover it together");
        assert!(in_view(it, &[(0, 0, 450, 600)]) && in_view(it, &[(2000, 0, 900, 600)]));
    }
    #[test]
    fn a_name_before_the_at_sign_is_not_the_host() {
        assert_eq!(host_of("https://mail.google.com@evil.example/x"), "evil.example");
    }
}
