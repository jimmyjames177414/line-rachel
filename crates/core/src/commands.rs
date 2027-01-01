//! touches: nothing
//! Things said so often that no model is needed. One command per sentence: with an "and" or a "then" the model plans it.
use crate::words::plain;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Volume(u8),
    VolumeBy(i8),
    Mute(bool),
    Dark(bool),
    Open(String),
    Time,
    Undo,
    Stop,
}

const SITES: &[(&str, &str)] = &[
    ("youtube", "https://www.youtube.com/"),
    ("google", "https://www.google.com/"),
    ("gmail", "https://mail.google.com/"),
    ("wikipedia", "https://en.wikipedia.org/"),
    ("github", "https://github.com/"),
    ("google maps", "https://www.google.com/maps"),
    ("maps", "https://www.google.com/maps"),
    ("netflix", "https://www.netflix.com/"),
    ("reddit", "https://www.reddit.com/"),
    ("chatgpt", "https://chatgpt.com/"),
    ("claude", "https://claude.ai/"),
];

pub fn site(name: &str) -> Option<&'static str> {
    let p = plain(name);
    SITES.iter().find(|(n, _)| *n == p).map(|(_, u)| *u)
}

/// Without the "please" and the "can you" around it.
fn bare(said: &str) -> String {
    let mut p = plain(said);
    for lead in ["hey rachel ", "rachel ", "line rachel ", "hey line ", "please ", "can you ", "could you ", "would you ", "please "] {
        if let Some(r) = p.strip_prefix(lead) {
            p = r.to_string();
        }
    }
    for tail in [" please", " right now", " for me", " now", " thanks", " thank you"] {
        if let Some(r) = p.strip_suffix(tail) {
            p = r.to_string();
        }
    }
    p
}

/// He wants to do it himself and asks where to press. Anything else goes the usual way: "show me my downloads" means open them.
pub fn wants_to_be_shown(said: &str) -> bool {
    const ASKS: &[&str] = &["show me how", "show me where", "where is", "where's", "where are", "where do i", "where can i", "how do i", "how can i", "point to", "point at"];
    let p = bare(said) + " ";
    ASKS.iter().any(|a| p.starts_with(&format!("{a} ")))
}

pub fn read(said: &str) -> Option<Command> {
    let p = bare(said);
    let p = p.as_str();
    match p {
        "stop" | "cancel" | "never mind" | "nevermind" => return Some(Command::Stop),
        "undo" | "undo that" | "undo it" | "take that back" => return Some(Command::Undo),
        // "Ask the desktop app what time it is", said to an Echo, comes here as "what time it is".
        "what time is it" | "what time it is" | "what's the time" | "whats the time" | "what is the time" | "what the time is" | "tell me the time" | "tell me what time it is" => {
            return Some(Command::Time)
        }
        "mute" | "mute the sound" | "mute the pc" | "sound off" | "turn off the sound" | "turn the sound off" => return Some(Command::Mute(true)),
        "unmute" | "unmute the sound" | "unmute the pc" | "sound on" | "turn on the sound" | "turn the sound on" => return Some(Command::Mute(false)),
        "louder" | "volume up" | "turn it up" | "turn up the volume" | "turn the volume up" => return Some(Command::VolumeBy(10)),
        "quieter" | "volume down" | "turn it down" | "turn down the volume" | "turn the volume down" => return Some(Command::VolumeBy(-10)),
        "dark mode" | "turn on dark mode" | "turn dark mode on" | "switch to dark mode" | "dark mode on" | "turn off light mode" => return Some(Command::Dark(true)),
        "light mode" | "turn on light mode" | "turn light mode on" | "switch to light mode" | "turn off dark mode" | "turn dark mode off" | "dark mode off" => return Some(Command::Dark(false)),
        _ => {}
    }
    for lead in ["set the volume to ", "set volume to ", "volume to ", "turn the volume to ", "volume "] {
        if let Some(r) = p.strip_prefix(lead) {
            let r = r.strip_suffix(" percent").unwrap_or(r);
            return number(r).filter(|n| *n <= 100).map(Command::Volume);
        }
    }
    for lead in ["open ", "start ", "launch "] {
        if let Some(r) = p.strip_prefix(lead) {
            let r = r.strip_prefix("the ").unwrap_or(r);
            let r = r.strip_suffix(" app").unwrap_or(r);
            let joined = [" and ", " then ", " in ", " on ", " with ", " to "].iter().any(|w| format!(" {r} ").contains(w));
            if !joined && !r.is_empty() && r.split(' ').count() <= 4 {
                return Some(Command::Open(r.to_string()));
            }
        }
    }
    None
}

fn number(s: &str) -> Option<u8> {
    if let Ok(n) = s.parse() {
        return Some(n);
    }
    const ONES: &[&str] =
        &["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const TENS: &[&str] = &["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    if s == "a hundred" || s == "one hundred" || s == "full" || s == "maximum" {
        return Some(100);
    }
    if s == "half" {
        return Some(50);
    }
    let w: Vec<&str> = s.split(' ').collect();
    let find = |list: &[&str], x: &str| list.iter().position(|y| *y == x && !x.is_empty()).map(|i| i as u8);
    match w.as_slice() {
        [a] => find(ONES, a).or_else(|| find(TENS, a).map(|t| t * 10)),
        [a, b] => Some(find(TENS, a)? * 10 + find(ONES, b).filter(|n| (1..10).contains(n))?),
        _ => None,
    }
}

/// The program he means, if exactly one fits best. Two that fit equally well are a question, not a guess.
pub fn pick<'a>(said: &str, apps: &'a [String]) -> Result<&'a str, Vec<&'a str>> {
    let p = plain(said);
    let squash = |s: &str| plain(s).replace(' ', "");
    let mut same: Vec<&str> = apps.iter().filter(|a| plain(a) == p || squash(a) == squash(&p)).map(String::as_str).collect();
    if same.is_empty() {
        same = apps.iter().filter(|a| format!(" {} ", plain(a)).contains(&format!(" {p} "))).map(String::as_str).collect();
        same.retain(|a| !["uninstall", "help", "readme", "release notes", "documentation", "website"].iter().any(|w| plain(a).contains(w)));
    }
    same.sort_by_key(|a| (a.len(), a.to_string()));
    same.dedup_by_key(|a| plain(a));
    match same.len() {
        1 => Ok(same[0]),
        _ => Err(same),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_what_people_say() {
        for (s, c) in [
            ("Turn on dark mode, please.", Command::Dark(true)),
            ("Hey Line, mute", Command::Mute(true)),
            ("Set the volume to forty percent.", Command::Volume(40)),
            ("volume 35", Command::Volume(35)),
            ("Volume twenty five", Command::Volume(25)),
            ("Open the Calculator app.", Command::Open("calculator".into())),
            ("Stop!", Command::Stop),
            ("What time is it right now?", Command::Time),
            ("what time it is", Command::Time),
            ("Undo that.", Command::Undo),
            ("can you please open Notepad", Command::Open("notepad".into())),
        ] {
            assert_eq!(read(s), Some(c), "{s}");
        }
    }
    #[test]
    fn leaves_the_rest_to_the_model() {
        for s in ["Open Notepad and write hello", "open the letter in Word", "set the volume to 400", "delete my mail", "don't stop", "", "open", "what does dark mode do"] {
            assert_eq!(read(s), None, "{s}");
        }
    }
    #[test]
    fn hears_when_he_wants_to_be_shown() {
        for s in [
            "Show me how to change this",
            "Where do I change this?",
            "where's the save button",
            "Can you show me where the fonts are?",
            "How do I print this, please?",
            "Point at the save button",
            "where is it",
        ] {
            assert!(wants_to_be_shown(s), "{s}");
        }
        for s in ["Show me my downloads", "show me", "open the page where I print", "nowhere is it", "Save this where I can find it", "point", "", "however"] {
            assert!(!wants_to_be_shown(s), "{s}");
        }
    }
    #[test]
    fn two_that_fit_are_a_question() {
        let apps: Vec<String> = ["Outlook", "Outlook (classic)", "Word", "Uninstall Word", "Visual Studio Code"].map(String::from).to_vec();
        assert_eq!(pick("outlook", &apps), Ok("Outlook"));
        assert_eq!(pick("word", &apps), Ok("Word"));
        assert_eq!(pick("code", &apps), Ok("Visual Studio Code"));
        let two: Vec<String> = ["Paint 3D", "Paint Classic"].map(String::from).to_vec();
        assert_eq!(pick("paint", &two).unwrap_err().len(), 2);
        assert!(pick("nothing like it", &apps).unwrap_err().is_empty());
    }
}
