//! touches: nothing
//! Somebody said her name. A small model hears it in the sound; here it is looked for a second time, in the words, and here it
//! is decided when he has finished talking. Like a raised hand it only opens the microphone.

/// So long she waits for the first word behind her name.
const FIRST_MS: u64 = 6_000;
/// And so long after the last one. He may stop to think in the middle of a sentence.
const QUIET_MS: u64 = 1_500;
/// Nobody gives her a task that long. Somebody else may be talking, or a television.
const LONGEST_MS: u64 = 30_000;
/// The words come a little behind the sound.
const LATE_MS: u64 = 800;

const NAMES: [&str; 5] = ["rachel", "rachael", "racheal", "rachelle", "rachels"];

fn is_hey(w: &str) -> bool {
    matches!(w, "hey" | "hay" | "hei" | "hi")
}
/// What stands behind her name, without the comma. None: her name isn't there.
pub fn after(heard: &str) -> Option<String> {
    let mut words: Vec<(usize, usize, String)> = vec![];
    let mut at = 0;
    for w in heard.split_whitespace() {
        let from = at + heard[at..].find(w)?;
        at = from + w.len();
        words.push((from, at, w.chars().filter(|c| c.is_alphabetic()).collect::<String>().to_lowercase()));
    }
    let is_name = |i: &usize| NAMES.contains(&words[*i].2.as_str());
    let all: Vec<usize> = (0..words.len()).filter(is_name).collect();
    // "I told Rachel about it. Hey Rachel, ...": the one that was called counts.
    let called = all.iter().find(|i| **i > 0 && is_hey(&words[**i - 1].2));
    let mut i = *called.or(all.first())?;
    // "Hey Rachel. Hey Rachel, ...": he called twice.
    while let Some(next) = all.iter().find(|n| **n == i + 1 || **n == i + 2 && is_hey(&words[i + 1].2)) {
        i = *next;
    }
    Some(heard[words[i].1..].trim_start_matches(|c: char| !c.is_alphanumeric()).trim_end().to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Now {
    /// Nobody knows yet if it was her name.
    Unsure,
    /// It was. Go on listening.
    Listen,
    /// He is done: do what he said.
    Done,
    /// It was her name, and nothing came after it.
    Silence,
    /// It wasn't her name, or it goes on and on.
    Never,
}

/// From the moment the small model heard her name.
pub struct Call {
    since: u64,
    last: String,
    /// When the last new word came.
    new: u64,
}
impl Call {
    pub fn new(now: u64) -> Self {
        Call { since: now, last: String::new(), new: now }
    }
    /// `heard`: all words so far, her name among them.
    pub fn look(&mut self, now: u64, heard: &str) -> Now {
        let age = now.saturating_sub(self.since);
        let Some(words) = after(heard) else {
            return if age < LATE_MS { Now::Unsure } else { Now::Never };
        };
        if words != self.last {
            self.last = words;
            self.new = now;
        }
        match now.saturating_sub(self.new) {
            _ if age >= LONGEST_MS => Now::Never,
            quiet if self.last.is_empty() && quiet >= FIRST_MS => Now::Silence,
            quiet if !self.last.is_empty() && quiet >= QUIET_MS => Now::Done,
            _ => Now::Listen,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_words_behind_her_name() {
        for (heard, want) in [
            ("Hey rachel, open the calculator", "open the calculator"),
            ("Hey Rachel opened the calculator.", "opened the calculator."),
            ("Hey, rachel! What time is it?", "What time is it?"),
            ("Pay rachel", ""),
            ("Hey Rachel", ""),
            ("so I said. Hey Rachael, tell Rachel hello", "tell Rachel hello"),
            ("I told Rachel about it. Hey Rachel, mute the sound", "mute the sound"),
            ("Hey rachel. Hey Rachel, what time is it", "what time is it"),
            ("Hey Rachel, Rachel, stop the music", "stop the music"),
            ("Hey Rachel, Größe ändern – bitte", "Größe ändern – bitte"),
        ] {
            assert_eq!(after(heard).as_deref(), Some(want), "{heard}");
        }
        for no in ["", "Hey Richard, open the door", "How he writes all", "they reached out", "hey"] {
            assert_eq!(after(no), None, "{no}");
        }
    }

    /// Words with the time they come at, looked at twenty times a second. Gives the answer that ended it, and when.
    fn run(words: &[(u64, &str)]) -> (Now, u64) {
        let mut c = Call::new(1000);
        for now in (1000..60_000).step_by(50) {
            let heard: Vec<&str> = words.iter().filter(|w| w.0 <= now - 1000).map(|w| w.1).collect();
            match c.look(now, &heard.join(" ")) {
                Now::Unsure | Now::Listen => {}
                end => return (end, now - 1000),
            }
        }
        panic!("it never ended")
    }
    #[test]
    fn when_he_has_finished() {
        assert_eq!(run(&[(0, "Hey Rachel,"), (300, "open"), (700, "the"), (1000, "calculator")]), (Now::Done, 1000 + QUIET_MS));
        assert_eq!(run(&[(0, "Hey Rachel"), (5000, "mute"), (6000, "the sound")]), (Now::Done, 6000 + QUIET_MS), "he thought about it first");
        assert_eq!(run(&[(0, "Hey Rachel")]), (Now::Silence, FIRST_MS));
        assert_eq!(run(&[(0, "how he writes all")]), (Now::Never, LATE_MS), "the small model was wrong");
        assert_eq!(run(&[(400, "Hey Rachel"), (900, "stop")]), (Now::Done, 900 + QUIET_MS), "the words come late");
        let on_and_on: Vec<(u64, &str)> = std::iter::once((0, "Hey Rachel")).chain((1..100).map(|i| (i * 1000, "and"))).collect();
        assert_eq!(run(&on_and_on), (Now::Never, LONGEST_MS));
    }
}
