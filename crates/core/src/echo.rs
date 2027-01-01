//! touches: nothing
//! A request from another room: somebody said it to an Echo, and Talk It Done handed it over. This file says what such a
//! request has to look like and what goes back. The words in it count as spoken words, no more. There is no "yes" in it.
use crate::aloud::spoken;
use crate::proof::Outcome;
use crate::session::Ending;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// A longer line isn't read at all.
pub const LONGEST_LINE: usize = 8000;
const LONGEST_TEXT: usize = 1000;
/// An older one was meant for a moment that is over.
const AGE_MS: u64 = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wish {
    Task(String),
    Stop,
    State,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub id: String,
    pub wish: Wish,
}
/// Why it isn't taken, and its number if that could be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub id: String,
    pub why: &'static str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    v: u32,
    id: String,
    at: u64,
    #[serde(rename = "do")]
    what: String,
    #[serde(default)]
    text: String,
}

/// `now`: milliseconds since 1970, as in the request.
pub fn read(line: &str, now: u64) -> Result<Request, Refused> {
    let l: Line = serde_json::from_str(line.trim()).map_err(|_| Refused { id: String::new(), why: "I can't read that request." })?;
    let good = (8..=64).contains(&l.id.len()) && l.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    let no = |why| Err(Refused { id: if good { l.id.clone() } else { String::new() }, why });
    if !good || l.v != 1 {
        return no("I can't read that request.");
    }
    if now.abs_diff(l.at) > AGE_MS {
        return no("That request is too old, or the clock on the other side is wrong.");
    }
    let text: String = l.text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let text = text.trim();
    let wish = match l.what.as_str() {
        "task" if text.is_empty() => return no("There is nothing in that request."),
        "task" if text.chars().count() > LONGEST_TEXT => return no("That request is too long."),
        "task" => Wish::Task(text.into()),
        "stop" => Wish::Stop,
        "state" => Wish::State,
        _ => return no("I can't read that request."),
    };
    Ok(Request { id: l.id, wish })
}

/// The numbers of the last requests. One that comes again isn't done again.
#[derive(Default)]
pub struct Before(VecDeque<String>);
impl Before {
    pub fn new_one(&mut self, id: &str) -> bool {
        if self.0.iter().any(|i| i == id) {
            return false;
        }
        // Many more than can come while a request is young enough to be taken.
        if self.0.len() >= 1000 {
            self.0.pop_front();
        }
        self.0.push_back(id.into());
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// The app has it.
    Heard,
    /// She waits for a finger on the key.
    Asks,
    // ---- and the last one is one of these
    /// Done, and a check has read it.
    Done,
    /// She said something. There was nothing to check.
    Answered,
    /// She needs to know more. The next request answers it.
    Question,
    Unsure,
    Failed,
    /// He said no, or nobody came.
    No,
    Stopped,
    Busy,
    Off,
    Locked,
    Ready,
}
impl State {
    pub fn is_last(self) -> bool {
        !matches!(self, State::Heard | State::Asks)
    }
    pub fn of(e: &Ending) -> Self {
        match e {
            Ending::Checked(Outcome::Done | Outcome::AlreadySo) => State::Done,
            Ending::Checked(Outcome::Unsure(_)) => State::Unsure,
            Ending::Checked(Outcome::NotDone(_)) | Ending::CannotDo | Ending::Refused(_) | Ending::Broke(_) => State::Failed,
            Ending::Answered | Ending::Shown => State::Answered,
            Ending::Asked => State::Question,
            Ending::SaidNo => State::No,
            Ending::Stopped => State::Stopped,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Back {
    pub id: String,
    pub state: State,
    #[serde(default)]
    pub text: String,
}
/// Nobody listens to more than this.
const LONGEST_ANSWER: usize = 2000;
/// One line that goes back. The words are written the way they are said.
pub fn back(id: &str, state: State, words: &str) -> String {
    serde_json::to_string(&Back { id: id.into(), state, text: spoken(words).chars().take(LONGEST_ANSWER).collect() }).unwrap_or_default() + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: u64 = 1_800_000_000_000;
    fn line(at: u64, what: &str, text: &str) -> String {
        serde_json::json!({"v": 1, "id": "abcd-1234_x", "at": at, "do": what, "text": text}).to_string()
    }
    fn why(l: &str) -> &'static str {
        read(l, NOW).unwrap_err().why
    }

    #[test]
    fn a_good_request() {
        let r = read(&line(NOW - 9_000, "task", " Turn on dark mode,\nplease "), NOW).unwrap();
        assert_eq!(r, Request { id: "abcd-1234_x".into(), wish: Wish::Task("Turn on dark mode, please".into()) });
        assert_eq!(read(&line(NOW, "stop", ""), NOW).unwrap().wish, Wish::Stop);
        assert_eq!(read(&line(NOW + 3_000, "state", ""), NOW).unwrap().wish, Wish::State);
    }
    #[test]
    fn what_is_not_taken() {
        assert!(why(&line(NOW - 10_001, "task", "x")).contains("too old") && why(&line(NOW + 60_000, "task", "x")).contains("too old"));
        assert!(why(&line(NOW, "task", " \n ")).contains("nothing"));
        assert!(why(&line(NOW, "task", &"ä".repeat(1001))).contains("too long") && read(&line(NOW, "task", &"ä".repeat(1000)), NOW).is_ok());
        for l in [
            "",
            "hello",
            "[]",
            r#"{"v":2,"id":"abcd1234","at":1800000000000,"do":"stop"}"#,
            r#"{"v":1,"id":"short","at":1800000000000,"do":"stop"}"#,
            r#"{"v":1,"id":"abcd 1234","at":1800000000000,"do":"stop"}"#,
            r#"{"v":1,"id":"abcd1234","at":1800000000000,"do":"yes"}"#,
            r#"{"v":1,"id":"abcd1234","at":1800000000000,"do":"task","text":"x","yes":true}"#,
        ] {
            assert!(why(l).contains("can't read"), "{l}");
        }
        assert_eq!(read(&line(1, "stop", ""), NOW).unwrap_err().id, "abcd-1234_x", "so that the other side knows which one");
    }
    #[test]
    fn nothing_is_done_twice() {
        let mut b = Before::default();
        assert!(b.new_one("abcd1234") && !b.new_one("abcd1234") && b.new_one("abcd1235"));
        (0..5000).for_each(|n| assert!(b.new_one(&format!("number-{n}"))));
        assert!(b.0.len() <= 1000);
    }
    #[test]
    fn done_only_when_a_check_read_it() {
        let all = [
            (Ending::Checked(Outcome::Done), State::Done),
            (Ending::Checked(Outcome::AlreadySo), State::Done),
            (Ending::Checked(Outcome::Unsure(String::new())), State::Unsure),
            (Ending::Checked(Outcome::NotDone(String::new())), State::Failed),
            (Ending::Answered, State::Answered),
            (Ending::Shown, State::Answered),
            (Ending::Asked, State::Question),
            (Ending::CannotDo, State::Failed),
            (Ending::Broke(String::new()), State::Failed),
            (Ending::SaidNo, State::No),
            (Ending::Stopped, State::Stopped),
        ];
        for (e, s) in all {
            assert!(State::of(&e) == s && s.is_last(), "{e:?}");
        }
        assert!(!State::Heard.is_last() && !State::Asks.is_last());
    }
    #[test]
    fn a_line_goes_back() {
        assert_eq!(back("abcd1234", State::Done, "I saved \"a.docx\".\nIt cost $5."), "{\"id\":\"abcd1234\",\"state\":\"done\",\"text\":\"I saved a dot docx. It cost 5 dollars.\"}\n");
    }
}
