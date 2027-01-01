//! touches: nothing
//! What one task really did, written down after each hand came back and never from the model's words. "Undo that" reads it.
//! The text that was typed and the text that was there before are in it. So it lives in memory only, and it can't be printed.
use crate::prompt::clean;
use crate::screen::{host_of, Item, Role, Screen, Window};
use crate::step::Step;
use crate::world::{Dark, Moved};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Volume(u8),
    Muted(bool),
    Dark(Dark),
}

#[derive(Clone)]
pub enum Deed {
    /// How the setting was before.
    Set(Setting),
    Typed(Typed),
    Moved(Moved),
    /// It can't be taken back. In words: "the press on Save".
    Final(String),
}

#[derive(Clone)]
pub struct Typed {
    pub window: Window,
    /// The field as it was right before, with what stood in it.
    pub field: Item,
    pub text: String,
    pub replace: bool,
    /// It ended on the way, so maybe only the first part is there.
    pub part: bool,
    /// It ended because the cursor went somewhere else, so a few letters may stand there.
    pub astray: bool,
    /// The hand has begun to take it back. An old text that is only half there again is our doing then, and not his.
    pub begun: bool,
}

/// What stands in the field now, seen from what was typed there.
#[derive(Clone, PartialEq, Eq)]
pub enum Stand {
    AsBefore,
    /// Exactly this part of it was typed by us.
    Ours(String),
    /// The field is too long to read all of it. The hand has to compare the end, and nobody can confirm it afterwards.
    Unseen(String),
    /// Leave it alone. Why.
    No(&'static str),
}

impl Deed {
    /// The deed of a step that was just done. None: it changed nothing.
    pub fn of(step: &Step, item: Option<&Item>, screen: &Screen, file: Option<&Moved>) -> Option<Self> {
        Some(match (step, item) {
            // That only puts the cursor there.
            (Step::Press { .. }, Some(i)) if i.role == Role::Field => return None,
            (Step::Press { .. }, i) => {
                let name = i.map(|i| clean(&i.name, 40)).filter(|n| !n.is_empty());
                Deed::Final(format!("the press on {}", name.unwrap_or("a button without a name".into())))
            }
            (Step::Type { text, replace, .. }, Some(i)) => {
                Deed::Typed(Typed { window: screen.window.clone(), field: i.clone(), text: text.clone(), replace: *replace, part: false, astray: false, begun: false })
            }
            (Step::Keys { keys }, _) => Deed::Final(format!("the keys {}", crate::step::normal_keys(keys)?)),
            (Step::OpenApp { name }, _) => Deed::Final(format!("opening {}", clean(name, 40))),
            (Step::OpenPage { url }, _) => Deed::Final(format!("opening {}", host_of(url))),
            (Step::MoveFile { .. }, _) => Deed::Moved(file?.clone()),
            _ => return None,
        })
    }
    /// The same step, when he stopped it or when it went wrong on the way.
    pub fn half(self, stopped: bool) -> Option<Self> {
        match self {
            // The text that was written over must not get lost, whatever went wrong.
            Deed::Typed(t) if stopped || t.over().is_some() => Some(Deed::Typed(Typed { part: true, astray: !stopped, ..t })),
            // The cursor went somewhere else, so part of the text may stand where nobody looks.
            Deed::Typed(_) => Some(Deed::Final("that text".into())),
            // Everything else is done in one go. A stop comes before it or after it.
            _ if stopped => None,
            Deed::Moved(m) => Some(Deed::Moved(m)),
            d => Some(d),
        }
    }
    pub fn words(&self) -> String {
        match self {
            Deed::Set(Setting::Volume(_)) => "the volume".into(),
            Deed::Set(Setting::Muted(_)) => "the sound".into(),
            Deed::Set(Setting::Dark(_)) => "dark mode".into(),
            Deed::Typed(_) => "the text".into(),
            Deed::Moved(m) => format!("the move of {}", clean(m.name(), 60)),
            Deed::Final(w) => w.clone(),
        }
    }
}

impl Typed {
    /// Something was written over, so taking it back means writing the old text again.
    pub fn over(&self) -> Option<&str> {
        let was = self.field.value.as_deref().unwrap_or("");
        Some(was).filter(|w| self.replace && !(w.is_empty() || self.field.rich && flat(w) == "\n"))
    }

    /// The same text again, or no text at all. Then "as before" says nothing about where it went.
    pub fn changed_nothing(&self) -> bool {
        flat(self.over().unwrap_or("")) == flat(&self.text)
    }

    pub fn stands(&self, now: &Item) -> Stand {
        if self.field.value.is_none() || now.value.is_none() {
            return Stand::No("I can't read that field");
        }
        let text = flat(&self.text);
        let (Some(was), Some(is)) = (self.field.whole(), now.whole()) else {
            return if self.over().is_some() || self.part { Stand::No("there is more text than I can read") } else { Stand::Unseen(text) };
        };
        let (was, is) = (flat(was), flat(is));
        // Fields with formatting end with a line break that nobody typed.
        let inner = was.strip_suffix('\n').zip(is.strip_suffix('\n')).filter(|_| self.field.rich);
        for (was, is) in [Some((was.as_str(), is.as_str())), inner].into_iter().flatten() {
            if is == was {
                return Stand::AsBefore;
            }
            if self.begun && self.over().is_some() && was.starts_with(is) {
                return Stand::Ours(is.into());
            }
            let Some(ours) = (if self.over().is_some() { Some(is) } else { is.strip_prefix(was) }) else { continue };
            if ours == text || self.part && !ours.is_empty() && text.starts_with(ours) {
                if self.over().is_some() && self.field.rich {
                    return Stand::No("the old text may have had formatting, and I can't bring that back");
                }
                return Stand::Ours(ours.into());
            }
        }
        Stand::No("it was changed since")
    }
}

/// Windows has three ways to end a line.
pub fn flat(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{MOST_VALUE, WINDOWS_CUTS};
    fn field(value: Option<&str>, rich: bool) -> Item {
        Item {
            n: 1,
            key: "k".into(),
            role: Role::Field,
            name: "Name".into(),
            value: value.map(Into::into),
            on: None,
            enabled: true,
            focused: false,
            password: false,
            multiline: true,
            rich,
            area: (0, 0, 9, 9),
        }
    }
    fn stand(was: Option<&str>, text: &str, replace: bool, part: bool, rich: bool, is: Option<&str>) -> &'static str {
        let t = Typed { window: Window::default(), field: field(was, rich), text: text.into(), replace, part, astray: false, begun: false };
        match t.stands(&field(is, rich)) {
            Stand::AsBefore => "as before",
            Stand::Ours(o) => Box::leak(format!("ours {o}").into_boxed_str()),
            Stand::Unseen(_) => "unseen",
            Stand::No(_) => "no",
        }
    }
    #[test]
    fn only_the_exact_text_is_ours() {
        assert_eq!(stand(Some("a "), "b", false, false, false, Some("a b")), "ours b");
        assert_eq!(stand(Some("a "), "b", false, false, false, Some("a ")), "as before");
        for changed in ["a bc", "a c", "xa b", "", "b", "a B"] {
            assert_eq!(stand(Some("a "), "b", false, false, false, Some(changed)), "no", "{changed}");
        }
        assert_eq!(stand(Some("a"), "\nb\nc", false, false, false, Some("a\r\nb\r\nc")), "ours \nb\nc", "every way to end a line");
        assert_eq!(stand(None, "b", false, false, false, Some("b")), "no", "it was never read");
        assert_eq!(stand(Some("a"), "b", false, false, false, None), "no");
    }
    #[test]
    fn a_part_counts_only_after_a_stop() {
        assert_eq!(stand(Some("a "), "hello", false, true, false, Some("a hel")), "ours hel");
        assert_eq!(stand(Some("a "), "hello", false, false, false, Some("a hel")), "no");
        assert_eq!(stand(Some("a "), "hello", false, true, false, Some("a hex")), "no");
        assert_eq!(stand(Some("old"), "hello", true, true, false, Some("hel")), "ours hel");
    }
    #[test]
    fn half_of_the_old_text_is_ours_only_once_the_way_back_has_begun() {
        let t = |begun, replace| Typed { window: Window::default(), field: field(Some("old text"), false), text: "new".into(), replace, part: false, astray: false, begun };
        for is in ["", "o", "old tex"] {
            assert!(t(true, true).stands(&field(Some(is), false)) == Stand::Ours(is.into()), "{is}");
            assert!(matches!(t(false, true).stands(&field(Some(is), false)), Stand::No(_)), "{is}");
            assert!(matches!(t(true, false).stands(&field(Some(is), false)), Stand::No(_)), "{is}: nothing was written over");
        }
        assert!(matches!(t(true, true).stands(&field(Some("old his"), false)), Stand::No(_)));
        assert!(t(true, true).stands(&field(Some("new"), false)) == Stand::Ours("new".into()), "the hand had done nothing yet");
    }
    #[test]
    fn what_was_written_over() {
        assert_eq!(stand(Some("old"), "new", true, false, false, Some("new")), "ours new");
        assert_eq!(stand(Some("old"), "new", true, false, false, Some("newer")), "no");
        assert_eq!(stand(Some("old\r"), "new", true, false, true, Some("new\r")), "no", "formatting can't be brought back");
        assert_eq!(stand(Some("\r"), "new", true, false, true, Some("new\r")), "ours new", "there was nothing to write over");
        assert_eq!(stand(Some("old\r"), " new", false, false, true, Some("old new\r")), "ours  new");
    }
    #[test]
    fn a_text_that_was_not_read_whole_is_never_compared() {
        let long = "x".repeat(MOST_VALUE);
        assert_eq!(stand(Some(&long), "b", false, false, false, Some(&long)), "unseen", "it looks the same, and that says nothing");
        assert_eq!(stand(Some(&long), "b", true, false, false, Some("b")), "no");
        assert_eq!(stand(Some(&long), "b", false, true, false, Some(&long)), "no");
        assert_eq!(stand(Some(&long[1..]), "b", true, false, false, Some("b")).len(), "ours b".len());
        // Windows counts an emoji as two, so a text that was cut has fewer letters than the limit.
        let cut = format!("😀{}", &long[2..]);
        assert_eq!(stand(Some(&cut), "b", false, false, false, Some(&cut)), "unseen");
        // Where Windows cuts by itself, too.
        let cut = &long[..WINDOWS_CUTS];
        assert_eq!(stand(Some(cut), "b", true, false, false, Some("b")), "no");
        assert_eq!(stand(Some(&cut[1..]), "b", true, false, false, Some("b")), "ours b");
    }
}
