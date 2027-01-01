//! touches: nothing
//! What the model may answer. Anything else is an error, and an error is never carried out.
use crate::proof::Check;
use crate::step::Step;
use serde::Deserialize;
use serde_json::Value;

pub const MOST_STEPS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// The check comes with the first plan. A later one counts only when the first is so already, and then as a second one.
    /// `last`: with these steps the task should be done.
    Steps {
        check: Option<Check>,
        steps: Vec<Step>,
        last: bool,
    },
    Finished,
    /// The check expected other words than the ones that came. This number on the list shows it.
    Shown(u32),
    /// It needs to know something first.
    Question(String),
    CannotDo(String),
    /// An answer in words, when nothing has to be done on the PC.
    Answer(String),
    /// The line goes around these controls, and nothing else happens. For "circle the total".
    Circle {
        ns: Vec<u32>,
        say: String,
    },
    /// Nothing but the newest list, please. The AI gets that anyway, so this is for a program such as Claude Code.
    Look,
    /// It wants to know which windows are open.
    Windows,
    /// It wants to read the window with this number on that list.
    Read(u32),
    /// It wants to see how that window looks. 0 is the one in front.
    Picture(u32),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(default)]
    circle: Option<Vec<u32>>,
    #[serde(default)]
    say: Option<String>,
    #[serde(default)]
    look: Option<bool>,
    #[serde(default)]
    windows: Option<bool>,
    #[serde(default)]
    read: Option<u32>,
    #[serde(default)]
    picture: Option<u32>,
    #[serde(default)]
    check: Option<Check>,
    #[serde(default)]
    steps: Option<Vec<Step>>,
    #[serde(default)]
    last: bool,
    #[serde(default)]
    finished: Option<bool>,
    #[serde(default)]
    shown: Option<u32>,
    #[serde(default)]
    question: Option<String>,
    #[serde(default)]
    cannot: Option<String>,
    #[serde(default)]
    answer: Option<String>,
}

/// Models like to write {"press":{"n":3}} for {"do":"press","n":3}. That says the same, so it is put in order first.
/// The fields are read as strictly as before.
fn in_order(v: &mut Value, tag: &str) {
    let Some(o) = v.as_object_mut() else { return };
    if o.contains_key(tag) || o.len() != 1 {
        return;
    }
    let Some((name, Value::Object(mut inner))) = std::mem::take(o).into_iter().next() else { return };
    if !inner.contains_key(tag) {
        inner.insert(tag.into(), Value::String(name));
        *o = inner;
    }
}

pub fn read(text: &str) -> Result<Reply, String> {
    let mut v = json(text)?;
    if let Some(c) = v.get_mut("check") {
        in_order(c, "kind");
    }
    for s in v.get_mut("steps").and_then(Value::as_array_mut).into_iter().flatten() {
        in_order(s, "do");
    }
    let raw: Raw = serde_json::from_value(v).map_err(not_json)?;
    let (question, cannot, answer) = (set(raw.question), set(raw.cannot), set(raw.answer));
    let steps = raw.steps.unwrap_or_default();
    let finished = raw.finished.unwrap_or(false);
    let (look, windows) = (raw.look.unwrap_or(false), raw.windows.unwrap_or(false));
    let kinds =
        [!steps.is_empty(), finished, question.is_some(), cannot.is_some(), answer.is_some(), look, windows, raw.read.is_some(), raw.picture.is_some(), raw.circle.is_some(), raw.shown.is_some()]
            .iter()
            .filter(|x| **x)
            .count();
    if kinds != 1 {
        return Err("give exactly one of steps, finished, question, cannot, answer, windows, read, picture or circle".into());
    }
    if let Some(ns) = raw.circle {
        if ns.is_empty() {
            return Err("\"circle\" needs at least one number".into());
        }
        return Ok(Reply::Circle { ns, say: short(set(raw.say).unwrap_or("Here it is.".into())) });
    }
    if raw.say.is_some() {
        return Err("\"say\" only goes with \"circle\"".into());
    }
    if look {
        return Ok(Reply::Look);
    }
    if windows {
        return Ok(Reply::Windows);
    }
    if let Some(n) = raw.shown {
        return Ok(Reply::Shown(n));
    }
    if let Some(n) = raw.read {
        return Ok(Reply::Read(n));
    }
    if let Some(n) = raw.picture {
        return Ok(Reply::Picture(n));
    }
    if let Some(q) = question {
        return Ok(Reply::Question(short(q)));
    }
    if let Some(c) = cannot {
        return Ok(Reply::CannotDo(short(c)));
    }
    if let Some(a) = answer {
        return Ok(Reply::Answer(short(a)));
    }
    if finished {
        return Ok(Reply::Finished);
    }
    if steps.len() > MOST_STEPS {
        return Err(format!("at most {MOST_STEPS} steps at a time"));
    }
    if let Some(c) = &raw.check {
        if c.too_weak() {
            return Err("that check proves nothing; pick one that is only true once the task is done".into());
        }
    }
    Ok(Reply::Steps { check: raw.check, steps, last: raw.last })
}

/// What the model may answer while it only shows the way. There are no steps here: he presses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hint {
    /// `n` is missing when the control isn't on the list yet. Then only the words are said.
    Show {
        n: Option<u32>,
        say: String,
        last: bool,
    },
    Question(String),
    CannotDo(String),
    Answer(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawShow {
    #[serde(default)]
    n: Option<u32>,
    say: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawHint {
    #[serde(default)]
    show: Option<RawShow>,
    #[serde(default)]
    last: bool,
    #[serde(default)]
    question: Option<String>,
    #[serde(default)]
    cannot: Option<String>,
    #[serde(default)]
    answer: Option<String>,
}

pub fn read_hint(text: &str) -> Result<Hint, String> {
    let raw: RawHint = serde_json::from_value(json(text)?).map_err(not_json)?;
    let show = match raw.show {
        Some(s) => Some((s.n, set(Some(s.say)).ok_or("\"say\" is empty")?)),
        None => None,
    };
    match (show, set(raw.question), set(raw.cannot), set(raw.answer)) {
        (Some((n, say)), None, None, None) => Ok(Hint::Show { n, say: short(say), last: raw.last }),
        (None, Some(q), None, None) => Ok(Hint::Question(short(q))),
        (None, None, Some(c), None) => Ok(Hint::CannotDo(short(c))),
        (None, None, None, Some(a)) => Ok(Hint::Answer(short(a))),
        _ => Err("give exactly one of show, question, cannot or answer".into()),
    }
}

fn not_json(e: serde_json::Error) -> String {
    format!("not the JSON I asked for: {e}")
}
fn json(text: &str) -> Result<Value, String> {
    let t = text.trim();
    // Some models wrap JSON in a code fence. Nothing else around it is accepted.
    let t = t.strip_prefix("```json").or_else(|| t.strip_prefix("```")).map(|r| r.trim_end().strip_suffix("```").unwrap_or(r)).unwrap_or(t);
    serde_json::from_str(t.trim()).map_err(not_json)
}
fn set(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn short(s: String) -> String {
    if s.chars().count() > 600 {
        s.chars().take(599).chain(['…']).collect()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_a_plan() {
        let r = read(r#"{"check":{"kind":"text_shown","text":"Saved"},"steps":[{"do":"press","n":3},{"do":"type","n":4,"text":"hi"}]}"#).unwrap();
        assert_eq!(read(r#"{"check":{"text_shown":{"text":"Saved"}},"steps":[{"press":{"n":3}},{"type":{"n":4,"text":"hi"}}]}"#).unwrap(), r, "the other way to write it");
        assert!(matches!(r, Reply::Steps { check: Some(Check::TextShown { .. }), steps, last: false } if steps.len() == 2));
        assert_eq!(read("```json\n{\"finished\":true}\n```").unwrap(), Reply::Finished);
        assert_eq!(read(r#"{"circle":[3,4],"say":"The total."}"#), Ok(Reply::Circle { ns: vec![3, 4], say: "The total.".into() }));
        assert_eq!((read(r#"{"windows":true}"#), read(r#"{"read":2}"#)), (Ok(Reply::Windows), Ok(Reply::Read(2))));
        assert_eq!(read(r#"{"picture":0}"#), Ok(Reply::Picture(0)));
    }
    #[test]
    fn refuses_everything_else() {
        for bad in [
            "",
            "sure!",
            "{}",
            r#"{"finished":true,"answer":"x"}"#,
            r#"{"windows":false}"#,
            r#"{"circle":[]}"#,
            r#"{"circle":[3],"steps":[{"do":"press","n":3}]}"#,
            r#"{"say":"x","steps":[{"do":"press","n":3}]}"#,
            r#"{"windows":true,"read":2}"#,
            r#"{"read":2,"steps":[{"do":"press","n":3}]}"#,
            r#"{"read":"mail"}"#,
            r#"{"picture":0,"answer":"x"}"#,
            r#"{"picture":true}"#,
            r#"{"steps":[{"do":"bring","n":1}]}"#,
            r#"{"steps":[{"do":"run","cmd":"x"}]}"#,
            r#"{"steps":[{"do":"press","n":1,"x":2}]}"#,
            r#"{"steps":[{"do":"press","n":-1}]}"#,
            r#"{"approve":true,"finished":true}"#,
            r#"{"check":{"kind":"text_shown","text":"a"},"steps":[{"do":"press","n":3}]}"#,
            r#"{"steps":[{"run":{"cmd":"x"}}]}"#,
            r#"{"steps":[{"press":{"n":1,"x":2}}]}"#,
            r#"{"steps":[{"press":{"n":1},"type":{"n":1,"text":"x"}}]}"#,
            r#"{"steps":[{"press":3}]}"#,
            r#"Here: {"finished":true}"#,
            r#"{"steps":[{"do":"wait","ms":1},{"do":"wait","ms":1},{"do":"wait","ms":1},{"do":"wait","ms":1},{"do":"wait","ms":1}]}"#,
        ] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn showing_and_doing_never_mix() {
        let show = r#"{"show":{"n":3,"say":"Press Display."},"last":true}"#;
        assert_eq!(read_hint(show), Ok(Hint::Show { n: Some(3), say: "Press Display.".into(), last: true }));
        assert_eq!(read_hint(r#"{"show":{"say":" Scroll down first. "}}"#), Ok(Hint::Show { n: None, say: "Scroll down first.".into(), last: false }));
        assert_eq!(read_hint(r#"{"answer":"It is here."}"#), Ok(Hint::Answer("It is here.".into())));
        assert!(read(show).is_err(), "the usual way never shows");
        for bad in [
            r#"{"steps":[{"do":"press","n":3}],"last":true}"#,
            r#"{"show":{"n":3,"say":"x"},"steps":[{"do":"press","n":3}]}"#,
            r#"{"show":{"n":3}}"#,
            r#"{"show":{"n":3,"say":"  "}}"#,
            r#"{"show":{"n":3,"say":"x","do":"press"}}"#,
            r#"{"show":{"n":3,"say":"x"},"answer":"y"}"#,
            r#"{"finished":true}"#,
            "{}",
            "",
        ] {
            assert!(read_hint(bad).is_err(), "{bad}");
        }
    }
}
