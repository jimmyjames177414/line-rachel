//! touches: nothing
//! One task from the sentence to the spoken result.
use crate::aloud::somebody;
use crate::commands::{self, Command};
use crate::deeds::{Deed, Setting, Stand, Typed};
use crate::gate::{eases, harmless, judge, leaves, other_tab, others_text, warning, Facts, Rule, Spot, Verdict};
use crate::prompt;
use crate::proof::{earlier, on_screen, settle, upper, Check, Outcome, Reading, HIDDEN};
use crate::reply::{self, Hint, Reply};
use crate::screen::{host_of, may_be_seen, place, Item, Listed, Place, Role, Screen, Window};
use crate::step::Step;
use crate::words::plain;
use crate::world::{folder_of, last_part, Answer, Crossing, Dark, Mood, Moved, Picture, Said, Slip, Viewer, World};

const MOST_ROUNDS: usize = 20;
const MOST_BAD_REPLIES: usize = 3;
/// What another program does here in one go, such as Claude Code. It looks and thinks by itself, so it may take its time.
const MOST_VISIT: usize = 1000;
/// So long his yes for a window counts after that program did something there.
const YES_MS: u64 = 600_000;
/// How long he sees the line around a button before it is pressed.
const POINT_MS: u32 = 350;
/// So long a window gets to change after a press, before the AI hears that nothing did.
const SLOW_MS: u32 = 700;
/// So long she waits before she asks an AI again that had too much to do.
const BUSY_MS: [u32; 2] = [8_000, 20_000];
const PROOF_TRIES: usize = 10;
const PROOF_WAIT_MS: u32 = 300;
/// A question stays open this long. After that, what he says is a new task.
const QUESTION_MS: u64 = 120_000;
/// While it only points, it looks this often whether he did it. After this long without any change it stops pointing.
const WATCH_MS: u32 = 700;
const QUIET_MS: u64 = 90_000;
/// So long the line stays around what he asked to see.
const CIRCLE_MS: u64 = 12_000;

/// He had the mouse or the keys in his hand, so he doesn't need to be told who stopped it, only that it did.
const TOOK_OVER: &str = "You took over, so I stopped.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    Checked(Outcome),
    Answered,
    Asked,
    /// It pointed, he pressed. Nothing was checked, so nothing is claimed.
    Shown,
    CannotDo,
    Stopped,
    SaidNo,
    Refused(Rule),
    Broke(String),
}

/// What is kept between two tasks: what the last one did, and a question that is still open.
#[derive(Default)]
pub struct Session {
    last: Vec<Deed>,
    open: Option<Open>,
    /// What comes now was said in another room. The question that is open on the other side waits there for its own answer.
    far: bool,
    other: Option<Open>,
    /// Where another program may act by his yes, and when it was here last.
    allowed: (Vec<Spot>, u64),
}

struct Open {
    at: u64,
    talk: Vec<Said>,
    trail: Trail,
    /// The question came while it only pointed. Then his answer goes back there.
    guide: bool,
}

/// What one task has behind it. The rules need it, and it outlives a question.
#[derive(Default)]
struct Trail {
    /// Everything he said in this task.
    said: String,
    read_in: Vec<Spot>,
    trusted: Vec<Spot>,
    /// The kinds of move he said yes to, since he last said something.
    moves: Vec<Crossing>,
    /// What he said yes to for a whole window, since he last said something.
    eased: Vec<(Rule, Spot)>,
    deeds: Vec<Deed>,
    /// Tick boxes it pressed, and how they are since then.
    turned: Vec<(String, bool)>,
    /// The other controls it pressed.
    pressed: Vec<String>,
    /// Those it had pressed when the check was not so. Maybe they worked, and only the words are different.
    doubted: Vec<String>,
    /// The words that stood somewhere before its last steps. They prove nothing.
    old_words: Vec<String>,
    /// It brought a window to the front.
    brought: bool,
    /// The steps come from another program and not from the AI of this app.
    guest: bool,
    /// When that program wanted something last.
    wished: u64,
    /// So many of its last steps are done, and so many there were. None once it knows how they went.
    steps: Option<(usize, usize)>,
}
impl Trail {
    /// The AI gets to read this. When somebody else may have written it, the rules have to know.
    fn reads(&mut self, s: &Screen) {
        if others_text(place(&s.window), s) {
            self.sees(s);
        }
    }
    /// The AI gets a picture of this. Whose words are in it, nobody can say.
    fn sees(&mut self, s: &Screen) {
        let here = Spot::of(&s.window);
        if !self.read_in.contains(&here) {
            self.read_in.push(here);
        }
    }
    fn forgets(&mut self) {
        // Of another program he knows from the start that anything may be behind it.
        if !self.guest {
            self.trusted.clear();
        }
    }
    /// It read in another window, or went there. If somebody else's words are behind it, they may have sent it there. Then what
    /// it takes from this window is no safer than those words, and an older yes didn't know of it.
    fn goes_to(&mut self, w: &Window) {
        self.forgets();
        let there = Spot::of(w);
        if !self.read_in.is_empty() && !self.read_in.contains(&there) {
            self.read_in.push(there);
        }
    }
    fn facts<'a>(&'a self, step: &'a Step, screen: &'a Screen) -> Facts<'a> {
        Facts { step, screen, place: place(&screen.window), read_in: &self.read_in, trusted: &self.trusted, moves: &self.moves, eased: &self.eased, said: &self.said, guest: self.guest }
    }
}

enum Did {
    Ok,
    /// This step was not done. Why: for the model, with the newest list.
    Tell(String),
    /// It went wrong on the way, so something may have happened. Why.
    Half(String),
    End(Ending),
}

/// How taking back one deed went.
enum Back {
    Done,
    /// The text went away without our doing. Nothing was touched, and where it went nobody can say.
    Gone,
    /// Nothing was touched. Why.
    No(String),
    /// Something was done, and it can't be seen that all is as before.
    Unsure(String),
    /// The same, and a second try could take away what isn't ours.
    Once(String),
    End(Ending),
}

impl Session {
    pub fn run(&mut self, w: &mut dyn World, said: &str) -> Ending {
        let said = said.trim();
        if said.is_empty() {
            w.show(Mood::Resting, "");
            return Ending::Answered;
        }
        let ending = match commands::read(said) {
            Some(c) => match self.quick(w, c) {
                Some(e) => e,
                None => self.plan(w, said),
            },
            None if commands::wants_to_be_shown(said) || self.fresh(w).is_some_and(|o| o.guide) => self.guide(w, said),
            None => self.plan(w, said),
        };
        w.note("end", &name(&ending));
        ending
    }

    /// Where the next words come from. An answer belongs to the question that was asked there.
    pub fn from_far(&mut self, far: bool) {
        if self.far != far {
            self.far = far;
            std::mem::swap(&mut self.open, &mut self.other);
        }
    }

    /// The question that is still open, if it isn't too old.
    fn fresh(&self, w: &mut dyn Viewer) -> Option<&Open> {
        let now = w.now();
        self.open.as_ref().filter(|o| now.saturating_sub(o.at) < QUESTION_MS)
    }

    // ---- without a model

    fn quick(&mut self, w: &mut dyn World, c: Command) -> Option<Ending> {
        w.note("quick", &format!("{c:?}").split(['(', ' ']).next().unwrap_or("").to_lowercase());
        match c {
            Command::Stop => {
                self.open = None;
                w.show(Mood::Resting, "");
                Some(Ending::Stopped)
            }
            Command::Time => {
                let t = w.time_of_day();
                tell(w, Mood::Speaking, &format!("It is {t}."));
                Some(Ending::Answered)
            }
            Command::Undo => Some(self.undo(w)),
            Command::Volume(p) => Some(self.set(w, Setting::Volume(p))),
            Command::VolumeBy(by) => Some(match w.volume() {
                Ok(v) => self.set(w, Setting::Volume((v as i16 + by as i16).clamp(0, 100) as u8)),
                Err(s) => slipped(w, s),
            }),
            Command::Mute(on) => Some(self.set(w, Setting::Muted(on))),
            Command::Dark(on) => Some(self.set(w, Setting::Dark(Dark { programs: on, taskbar: on }))),
            Command::Open(what) => self.open_named(w, &what),
        }
    }

    fn set(&mut self, w: &mut dyn World, to: Setting) -> Ending {
        let (check, was) = match to {
            Setting::Volume(p) => (Check::Volume { percent: p }, w.volume().ok().map(Setting::Volume)),
            Setting::Muted(on) => (Check::Muted { on }, Some(Setting::Muted(!on))),
            Setting::Dark(to) => (Check::DarkMode { on: to.programs }, w.dark().ok().map(Setting::Dark)),
        };
        let before = w.begin(&check);
        if before == Reading::Yes {
            return finish(w, &check, &before, false);
        }
        let r = match to {
            Setting::Volume(p) => w.set_volume(p),
            Setting::Muted(on) => w.set_muted(on),
            Setting::Dark(to) => w.set_dark(to),
        };
        if r != Err(Slip::Stopped) {
            // Only what was read counts as "before". A guess could set something he never had.
            let was = was.filter(|_| before == Reading::No).map(Deed::Set);
            self.last = vec![was.unwrap_or_else(|| Deed::Final(Deed::Set(to).words()))];
        }
        match r {
            Err(s) => slipped(w, s),
            Ok(()) => finish(w, &check, &before, true),
        }
    }

    // ---- taking back

    /// Takes back what the last task did, the newest deed first, up to the first one that can't be taken back.
    fn undo(&mut self, w: &mut dyn World) -> Ending {
        // An open question belongs to the task that is taken back now.
        self.open = None;
        if let [Deed::Set(was)] = self.last[..] {
            return self.set(w, was);
        }
        if self.last.is_empty() {
            tell(w, Mood::Failed, "There is nothing I can take back.");
            return Ending::CannotDo;
        }
        let mut trail = Trail::default();
        let mut took: Vec<String> = vec![];
        let mut cloud = false;
        while let Some(mut deed) = self.last.last().cloned() {
            let back = match &mut deed {
                Deed::Typed(t) => self.take_text(w, t, &mut trail),
                Deed::Moved(m) => self.take_file(w, m, &mut trail),
                Deed::Set(_) | Deed::Final(_) => Back::No(String::new()),
            };
            let what = deed.words();
            // The deed stays on the list until it is seen that it is taken back. Older ones wait behind it.
            if let Some(d) = self.last.last_mut() {
                *d = if matches!(back, Back::Once(_)) { Deed::Final("that text".into()) } else { deed.clone() };
            }
            let first = if took.is_empty() { String::new() } else { format!("I took back {}. ", list(&took)) };
            match back {
                Back::Done => {
                    self.last.pop();
                    cloud |= matches!(&deed, Deed::Moved(m) if Crossing::of(&m.from, folder_of(&m.to)) != Crossing::No);
                    if took.last() != Some(&what) {
                        took.push(what);
                    }
                }
                Back::Gone => {
                    self.last.pop();
                    tell(w, if took.is_empty() { Mood::Failed } else { Mood::Unsure }, &format!("{first}That text isn't in its field now. If it was sent, I can't take that back."));
                    return Ending::CannotDo;
                }
                Back::No(why) => {
                    let why = if why.is_empty() { why } else { format!(": {why}") };
                    tell(w, if took.is_empty() { Mood::Failed } else { Mood::Unsure }, &format!("{first}{} I can't take back{why}.", upper(&what)));
                    return Ending::CannotDo;
                }
                Back::Unsure(why) | Back::Once(why) => {
                    tell(w, Mood::Unsure, &format!("{first}I tried to take back {what}, but I could not confirm that it is as before: {why}."));
                    return Ending::Checked(Outcome::Unsure(why));
                }
                Back::End(e) => return e,
            }
        }
        // What OneDrive keeps about a file can't be read here, so nothing is claimed about it.
        let proof = if cloud { "every file is back in its folder. Sharing in OneDrive may be different now" } else { "it is as before" };
        tell(w, Mood::Done, &format!("I took back {}. I checked: {proof}.", list(&took)));
        Ending::Checked(Outcome::Done)
    }

    /// The text he had typed for him: only when it still stands exactly where it was put.
    fn take_text(&self, w: &mut dyn World, t: &mut Typed, trail: &mut Trail) -> Back {
        let mut asked: Option<Rule> = None;
        loop {
            if w.stopped() {
                return Back::End(stopped(w));
            }
            let now = match w.look() {
                Ok(s) => s,
                Err(e) => return Back::No(format!("I can't read the window in front, because {e}")),
            };
            if Spot::of(&now.window) != Spot::of(&t.window) {
                return Back::No(format!("bring \"{}\" to the front and say it again", prompt::clean(&t.window.title, 60)));
            }
            let Some(i) = now.items.iter().find(|i| same(i, &t.field)) else { return Back::No("its field is gone".into()) };
            let (text, sure) = match t.stands(i) {
                // He stopped it right after the hand had taken it back.
                Stand::AsBefore if t.begun || t.changed_nothing() => return Back::Done,
                Stand::AsBefore => return Back::Gone,
                Stand::No(why) => return Back::No(why.into()),
                Stand::Ours(text) => (text, true),
                Stand::Unseen(text) => (text, false),
            };
            // Through the same rules as every other step. What he is asked about is the text that will stand there again.
            let step = Step::Type { n: i.n, text: t.over().unwrap_or("").into(), replace: t.over().is_some() };
            let what = format!("Take back the text in \"{}\"", prompt::clean(&now.window.title, 60));
            match judge(&trail.facts(&step, &now)) {
                Verdict::Go => {}
                Verdict::Ask { rule, .. } if asked == Some(rule) => {}
                v => {
                    let rule = if let Verdict::Ask { rule, .. } = v { Some(rule) } else { None };
                    if let Some(e) = self.pass(w, v, &what, Some(i.area)) {
                        return Back::End(e);
                    }
                    asked = rule;
                    continue;
                }
            }
            if w.my_turn() {
                continue;
            }
            w.show(Mood::Pointing(i.area.0, i.area.1, i.area.2, i.area.3), &what);
            w.wait(POINT_MS);
            if w.stopped() {
                return Back::End(stopped(w));
            }
            let r = match t.over() {
                Some(old) => w.type_text(i, old, true),
                None => w.take_out(i, &text),
            };
            w.let_go();
            w.note("step", "take-back");
            let over = t.over().is_some();
            // Typing an old text takes a while and can end anywhere. Taking a text out is one key, and only "ok" says it went out.
            t.begun |= r.is_ok() || over && r != Err(Slip::Changed);
            match r {
                Err(Slip::Stopped) => return Back::End(stopped(w)),
                Err(Slip::Changed) => return Back::No("it was changed since".into()),
                // Whatever the hand says: what counts is what stands there now.
                Ok(()) | Err(Slip::Failed(_)) => {}
            }
            if !sure {
                return Back::Once("there is more text than I can read".into());
            }
            for n in 0..PROOF_TRIES {
                if n > 0 {
                    w.wait(PROOF_WAIT_MS);
                }
                if w.stopped() {
                    return Back::End(stopped(w));
                }
                let as_before = w.look().is_ok_and(|s| Spot::of(&s.window) == Spot::of(&t.window) && s.items.iter().any(|i| same(i, &t.field) && t.stands(i) == Stand::AsBefore));
                if as_before && t.astray {
                    return Back::Once("a part of it may have gone somewhere else".into());
                }
                if as_before {
                    return Back::Done;
                }
            }
            // The key did nothing. If the text goes away later, that was somebody else.
            t.begun = over;
            return Back::Unsure(if over { "the old text isn't all there. Say it again, and I'll write it once more" } else { "the field reads different" }.into());
        }
    }

    /// A file goes back only when it is still the same one and its old place is free.
    fn take_file(&self, w: &mut dyn World, m: &Moved, trail: &mut Trail) -> Back {
        let back = m.back();
        let (step, check) = (back.step(), back.check());
        let free = |w: &mut dyn World| w.find_file(&back.from, folder_of(&back.to)).as_ref() == Ok(&back);
        if !free(w) {
            return Back::No("it was changed or moved since, or something else lies in its old place".into());
        }
        if let Some(e) = self.pass(w, judge(&trail.facts(&step, &Screen::default())), &describe(&step, None, &Screen::default()), None) {
            return Back::End(e);
        }
        trail.moves.push(Crossing::of(&back.from, folder_of(&back.to)));
        let before = w.begin(&check);
        let r = w.move_file(&back);
        w.note("step", "take-back");
        match r {
            Err(Slip::Stopped) => return Back::End(stopped(w)),
            Err(Slip::Changed) => return Back::No("it was changed at the last moment".into()),
            Ok(()) | Err(Slip::Failed(_)) => {}
        }
        let after = read_for_a_while(w, &check, false);
        if w.stopped() {
            return Back::End(stopped(w));
        }
        match settle(&check, &before, &after, true) {
            Outcome::Done => Back::Done,
            _ => Back::Unsure(match r {
                Err(Slip::Failed(e)) => e,
                _ => "I can't see it in its old place".into(),
            }),
        }
    }

    // ---- opening something by its name

    fn open_named(&mut self, w: &mut dyn World, what: &str) -> Option<Ending> {
        let apps = w.apps();
        let (step, check) = match commands::pick(what, &apps) {
            Ok(a) => (Step::OpenApp { name: a.to_string() }, Check::InFront { name: a.to_string() }),
            Err(many) if many.len() > 1 => {
                let list = many.iter().take(3).copied().collect::<Vec<_>>().join(", or ");
                let q = format!("Which one: {list}?");
                tell(w, Mood::NeedsYou, &q);
                // The AI gets to know what the answer is about.
                let talk = vec![Said::new(false, format!("The person says: open {}", prompt::clean(what, 200))), Said::new(true, serde_json::json!({ "question": q }).to_string())];
                self.open = Some(Open { at: w.now(), talk, trail: Trail { said: format!(" open {what}"), ..Default::default() }, guide: false });
                return Some(Ending::Asked);
            }
            Err(_) => {
                let url = commands::site(what)?;
                (Step::OpenPage { url: url.to_string() }, Check::PageIs { starts: format!("https://{}", host_of(url)) })
            }
        };
        let doing = describe(&step, None, &Screen::default());
        if let Some(e) = self.pass(w, judge(&Trail::default().facts(&step, &Screen::default())), &doing, None) {
            return Some(e);
        }
        let before = w.begin(&check);
        let r = match &step {
            Step::OpenApp { name } => w.open_app(name),
            Step::OpenPage { url } => w.open_page(url),
            _ => Ok(()),
        };
        if r != Err(Slip::Stopped) {
            self.last = Deed::of(&step, None, &Screen::default(), None).into_iter().collect();
        }
        Some(match r {
            Err(s) => slipped(w, s),
            Ok(()) => finish(w, &check, &before, before != Reading::Yes),
        })
    }

    /// Asks when a rule says so. None: go on.
    fn pass(&self, w: &mut dyn World, verdict: Verdict, what: &str, at: Option<(i32, i32, i32, i32)>) -> Option<Ending> {
        match verdict {
            Verdict::Go => None,
            Verdict::Refuse { rule, why } => {
                w.note("refused", &rule.id());
                tell(w, Mood::Failed, &format!("I won't do that: {why}."));
                Some(Ending::Refused(rule))
            }
            Verdict::Ask { rule, why } => {
                w.note("asked", &rule.id());
                w.show(Mood::NeedsYou, what);
                match w.may_i(what, &why, at) {
                    Answer::Yes(_consent) => {
                        w.note("yes", &rule.id());
                        None
                    }
                    Answer::No => {
                        w.note("no", &rule.id());
                        tell(w, Mood::Resting, "All right, I left it.");
                        Some(Ending::SaidNo)
                    }
                    Answer::Stop => Some(stopped(w)),
                }
            }
        }
    }

    // ---- with a model

    fn plan(&mut self, w: &mut dyn World, said: &str) -> Ending {
        let old = self.fresh(w).is_some_and(|o| !o.guide);
        let (mut talk, mut trail) = self.open.take().filter(|_| old).map(|o| (o.talk, o.trail)).unwrap_or_default();
        trail.said += &format!(" {said}");
        // He was asked something else in between, so that yes is over.
        trail.moves.clear();
        trail.eased.clear();
        let first = format!("The person says: {}", prompt::clean(said, 1000));
        let end = self.rounds(w, said, first, &mut talk, &mut trail);
        self.keep(&trail);
        if end == Ending::Asked {
            self.open = Some(Open { at: w.now(), talk, trail, guide: false });
        }
        end
    }

    /// However it ended: what was done was done, and "undo that" is about this task now.
    fn keep(&mut self, t: &Trail) {
        if !t.deeds.is_empty() {
            self.last = t.deeds.clone();
        } else if t.brought {
            // Otherwise "undo that" would take back something from the task before.
            self.last = vec![Deed::Final("bringing that window to the front".into())];
        }
    }

    /// Another program works here, such as Claude Code. It stands where the AI stands otherwise: it gets the same lists, and
    /// what it wants goes through the same rules and one more. `same`: it is the one that was here before.
    /// Also gives back what became of its last steps, when the visit ended before it could be told.
    pub fn visit(&mut self, w: &mut dyn World, same: bool) -> (Ending, String) {
        let (spots, at) = std::mem::take(&mut self.allowed);
        let trusted = if same && w.now().saturating_sub(at) < YES_MS { spots } else { vec![] };
        let mut trail = Trail { guest: true, trusted, ..Default::default() };
        let end = self.rounds(w, "", "This is the window in front.".into(), &mut vec![], &mut trail);
        self.keep(&trail);
        // When he stopped it or said no, an older yes is over, too.
        if !matches!(end, Ending::Stopped | Ending::SaidNo) {
            self.allowed = (trail.trusted, trail.wished);
        }
        w.note("end", &name(&end));
        let so_far = match trail.steps {
            Some((done, all)) if done < all => format!("{}Step {} {}. ", were_done(done), done + 1, if end == Ending::Stopped { "may be half done" } else { "was not done" }),
            Some((done, _)) => were_done(done),
            None => String::new(),
        };
        (end, so_far)
    }

    /// `first`: what stands before the first list.
    fn rounds(&self, w: &mut dyn World, said: &str, first: String, talk: &mut Vec<Said>, trail: &mut Trail) -> Ending {
        let guest = trail.guest;
        // The AI of this app is given up on at some point. Another program is told, and decides for itself.
        let (most, most_bad) = if guest { (MOST_VISIT, usize::MAX) } else { (MOST_ROUNDS, MOST_BAD_REPLIES) };
        let circles = |seen: &mut Vec<String>, mark: String| !guest && circles(seen, mark);
        // Where the check was already read before anything was done there.
        let mut known: Vec<Spot> = vec![];
        let mut check: Option<(Check, Reading)> = None;
        // Checks that were so when a later one took over. They have to be so in the end, too.
        let mut passed: Vec<Check> = vec![];
        // The text stood in the field before it pressed on. A search or a saved form may empty the field again.
        let mut held = false;
        let mut acted = false;
        let mut bad = 0;
        let mut told_not_yet = false;
        let mut seen: Vec<String> = vec![];
        // How the window looked before its last steps, when they were all done and something should have come of them.
        let mut stood: Option<String> = None;
        // The newest list of windows the AI got. Its numbers belong to this list.
        let mut open: Vec<Listed> = vec![];
        // What the panel says while the AI thinks.
        let mut doing = said.to_string();
        let mut say_first = first;
        // It goes with the next question only.
        let mut picture: Option<Picture> = None;

        for _ in 0..most {
            if w.stopped() {
                return stopped(w);
            }
            w.show(Mood::Thinking, &doing);
            doing = said.into();
            let was = stood.take();
            let mut looked = w.look();
            if looked.as_ref().is_ok_and(|s| Some(outline(s)) == was) {
                // A slow page needs a moment.
                w.wait(SLOW_MS);
                looked = w.look();
            }
            let screen = match looked {
                Ok(s) => s,
                Err(e) => return broke(w, &format!("I can't read the window in front: {e}")),
            };
            let kind = place(&screen.window);
            let here = Spot::of(&screen.window);
            if !told_not_yet && !guest {
                trail.old_words.extend(screen.items.iter().filter_map(shows));
            }
            let shown = if kind == Place::Secret {
                "SCREEN\n(in front is what is or may be a bank, a payment page or a password manager; it is not shown to you)\nEND".to_string()
            } else {
                trail.reads(&screen);
                prompt::screen(&screen)
            };
            // Without this it takes "done" for "it worked", or tries the same again.
            if kind != Place::Secret && Some(outline(&screen)) == was {
                w.note("no-change", "");
                say_first += " Nothing on the list is different from before those steps. That can be right, such as after copying. If it isn't, don't give the same steps again: try another way, ask for a picture of window 0, or say that you cannot.";
            }
            trail.steps = None;
            let answer = match ask_quietly(w, prompt::SYSTEM, talk, format!("{say_first}\n{shown}"), picture.take()) {
                // It went away, or it wanted nothing more for a while.
                Ok(a) if guest && a.is_empty() => {
                    w.show(Mood::Resting, "");
                    return Ending::Answered;
                }
                Ok(a) => a,
                Err(Slip::Failed(e)) if acted => {
                    // Before, it said that everything was done, and the PC didn't see it yet. Maybe only the page was slow.
                    if let Some((c, before)) = check.as_ref().filter(|_| told_not_yet) {
                        let o = settle(c, before, &reading(w, c, guest, false), acted);
                        if o == Outcome::Done {
                            let o = still(w, c, &passed, o);
                            return conclude(w, c, o, None);
                        }
                    }
                    return broke(w, &format!("{e}. Some steps were done, so look whether it worked"));
                }
                Err(e) => return slipped(w, e),
            };
            trail.wished = w.now();
            let reply = match reply::read(&answer) {
                Ok(r) => r,
                Err(e) => {
                    bad += 1;
                    w.note("bad-reply", &bad.to_string());
                    if bad >= most_bad {
                        return broke(w, "the AI kept giving answers I can't use");
                    }
                    say_first = format!("Your answer was not used: {e}.");
                    continue;
                }
            };

            let (mut last, mut answer) = (false, None);
            match reply {
                Reply::Answer(a) if !acted => {
                    tell(w, Mood::Speaking, &a);
                    return Ending::Answered;
                }
                // After steps it may say "I did it". So the PC looks first, as always.
                Reply::Answer(a) => (last, answer) = (true, Some(a)),
                Reply::Question(q) => {
                    tell(w, Mood::NeedsYou, &q);
                    return Ending::Asked;
                }
                Reply::CannotDo(c) => {
                    tell(w, Mood::Failed, &c);
                    return Ending::CannotDo;
                }
                Reply::Circle { ns, say } => {
                    let Some(items) = ns.iter().map(|n| screen.item(*n)).collect::<Option<Vec<_>>>() else {
                        bad += 1;
                        if bad >= most_bad {
                            return broke(w, "the AI kept giving answers I can't use");
                        }
                        say_first = "One of those numbers isn't on the list. Use the numbers of the newest list.".into();
                        continue;
                    };
                    return circle(w, &screen, &items, &say);
                }
                Reply::Look => {
                    say_first = "This is the window in front.".into();
                    continue;
                }
                Reply::Windows => {
                    doing = "Looking at the open windows".into();
                    w.show(Mood::Thinking, &doing);
                    let all = w.windows();
                    let before = all.len();
                    open = all.into_iter().filter(|o| place(&o.window) != Place::Secret).collect();
                    // A title of a page is already a text by somebody else.
                    open.iter().for_each(|o| trail.reads(&Screen { window: o.window.clone(), ..Default::default() }));
                    w.note("windows", &open.len().to_string());
                    let list = prompt::windows(&open, before - open.len());
                    if circles(&mut seen, list.clone()) {
                        return broke(w, "I was going in circles");
                    }
                    forget(talk, "WINDOWS\n", "(an older list of windows)");
                    say_first = format!("These windows are open now.\n{list}");
                    continue;
                }
                Reply::Read(n) => {
                    say_first = match numbered(&open, n) {
                        None => format!("There is no window number {n} on your list. Ask for the list first."),
                        Some(o) => {
                            doing = format!("Reading \"{}\"", prompt::clean(&o.window.title, 60));
                            w.show(Mood::Thinking, &doing);
                            w.note("read-window", "");
                            match w.peek(&o.window) {
                                // Only now it is known which page is in it.
                                Ok(s) if place(&s.window) == Place::Secret => format!("Window {n} is or may be a bank, a payment page or a password manager. It is not shown to you."),
                                Ok(s) => {
                                    trail.reads(&s);
                                    trail.goes_to(&s.window);
                                    format!("This is in window {n}. It is not in front, so you can only read it.\n{}", prompt::text(&s))
                                }
                                Err(e) => format!("Window {n} can't be read: {}.", prompt::clean(&e, 200)),
                            }
                        }
                    };
                    if circles(&mut seen, say_first.clone()) {
                        return broke(w, "I was going in circles");
                    }
                    continue;
                }
                Reply::Picture(n) => {
                    let of = if n == 0 { Some(&screen.window) } else { numbered(&open, n).map(|o| &o.window) };
                    say_first = match of.map(|o| take_picture(w, o)) {
                        None => format!("There is no window number {n} on your list. Ask for the list first."),
                        Some(Ok((s, p))) => {
                            doing = format!("Looking at a picture of \"{}\"", prompt::clean(&s.window.title, 60));
                            w.note("picture", "");
                            trail.sees(&s);
                            if n != 0 {
                                trail.goes_to(&s.window);
                            }
                            let words = prompt::picture(&s, p.size);
                            picture = Some(p);
                            words
                        }
                        Some(Err(e)) => format!("There is no picture of that window: {}.", prompt::clean(&e, 200)),
                    };
                    if circles(&mut seen, format!("picture {n}|{say_first}")) {
                        return broke(w, "I was going in circles");
                    }
                    continue;
                }
                Reply::Finished => last = true,
                Reply::Shown(n) => {
                    let asked = told_not_yet && check.as_ref().is_some_and(|(c, _)| by_words(c, held));
                    let new = screen.item(n).filter(|i| asked && i.role != Role::Field).and_then(shows).filter(|t| !trail.old_words.contains(t) && !says_no(t));
                    let Some(shown) = new.map(|text| Check::TextShown { text }).filter(|c| !c.too_weak()) else {
                        bad += 1;
                        if bad >= most_bad {
                            return broke(w, "the AI kept giving answers I can't use");
                        }
                        say_first =
                            "That shows nothing: it must be a text that wasn't there before your last steps and that doesn't speak of a failure, and only after the PC said that the check is not so."
                                .into();
                        continue;
                    };
                    w.note("check", "shown");
                    check = Some((shown, Reading::No));
                    last = true;
                }
                Reply::Steps { check: c, steps, last: l } => {
                    // For another program a new check is a new job, and how things are now is what it begins with.
                    let new = |old: &Check| guest && c.as_ref().is_some_and(|c| c != old && !matches!(c, Check::CannotTell { .. }));
                    match (check.as_ref().is_none_or(|(old, _)| new(old)), c) {
                        (true, Some(c)) => {
                            (acted, told_not_yet) = (false, false);
                            known.clear();
                            let before = reading(w, &c, guest, true);
                            w.note("check", &serde_json::to_value(&c).ok().and_then(|v| v["kind"].as_str().map(String::from)).unwrap_or_default());
                            check = Some((c, before));
                            known.push(here.clone());
                        }
                        (true, None) => {
                            bad += 1;
                            if bad >= most_bad {
                                return broke(w, "the AI would not say how to check the result");
                            }
                            say_first = "Nothing was done: give a check with your first steps.".into();
                            continue;
                        }
                        // A later one is no way out of the first. But "the name is there" may be so already, and "saved" comes last.
                        (false, Some(c)) if acted && !guest && !matches!(c, Check::CannotTell { .. } | Check::FileSaved { .. } | Check::FileMoved { .. }) => {
                            if let Some((old, before)) = check.take() {
                                let better = c != old && reading(w, &old, guest, false) == Reading::Yes && reading(w, &c, guest, false) == Reading::No;
                                check = Some(if better {
                                    w.note("check", "later");
                                    passed.push(old);
                                    held = false;
                                    known = vec![here.clone()];
                                    (c, Reading::No)
                                } else {
                                    (old, before)
                                });
                            }
                        }
                        (false, _) => {}
                    }
                    // The same steps on the same screen for the third time: it goes in circles.
                    if circles(&mut seen, format!("{:?}|{}", steps, shown.len())) {
                        w.note("circles", "");
                        return broke(w, "I was going in circles");
                    }
                    say_first = "Those steps were done. This is the window now.".into();
                    for (k, step) in steps.iter().enumerate() {
                        trail.steps = Some((k, steps.len()));
                        // A window that came up since then may already look like that. Then it proves nothing.
                        if step.acts() && !known.contains(&here) {
                            known.push(here.clone());
                            if let Some((c, before)) = check.take() {
                                let now = if c.on_the_screen() { reading(w, &c, guest, false) } else { before.clone() };
                                check = Some((c, earlier(before, now)));
                            }
                        }
                        match self.one(w, step, &screen, &open, trail) {
                            Did::Ok => acted |= step.acts(),
                            Did::Half(t) => {
                                acted |= step.acts();
                                say_first = format!("{}Step {} failed: {t}. Look at the window before you try again.", were_done(k), k + 1);
                                last = false;
                                break;
                            }
                            Did::Tell(t) => {
                                say_first = format!("{}Step {} was not done: {t}.", were_done(k), k + 1);
                                last = false;
                                break;
                            }
                            Did::End(e) => return e,
                        }
                        last = l;
                        trail.steps = Some((k + 1, steps.len()));
                        if let (Step::Type { .. }, Some((c @ Check::FieldHolds { .. }, _)), true) = (step, &check, k + 1 < steps.len() && !guest) {
                            held = reading(w, c, guest, false) == Reading::Yes;
                        }
                    }
                    let all_done = trail.steps == Some((steps.len(), steps.len()));
                    stood = (all_done && should_show(&steps)).then(|| outline(&screen));
                }
            }

            if last {
                let Some((c, before)) = &check else {
                    bad += 1;
                    if bad >= most_bad {
                        return broke(w, "the AI would not say how to check the result");
                    }
                    say_first = "Nothing was done yet. Give steps with a check, or an answer.".into();
                    continue;
                };
                let after = read_for_a_while(w, c, guest);
                if w.stopped() {
                    return stopped(w);
                }
                if after == Reading::No && !told_not_yet {
                    told_not_yet = true;
                    say_first = format!("Not done yet: the PC looked, and {} is not so. ", c.words());
                    if !guest && by_words(c, held) {
                        trail.doubted = trail.pressed.clone();
                        say_first += "Read the list first. If it is done and only came in other words than you expected, give {\"shown\":n}, the number on the list that shows it, and don't do it a second time. ";
                    }
                    say_first += "If it isn't done, go on, or say why you can't.";
                    continue;
                }
                let o = still(w, c, &passed, settle(c, before, &after, acted));
                return conclude(w, c, o, answer);
            }
        }
        broke(w, "it took too many steps")
    }

    /// "Show me where ...": the line runs to the button, and he presses it. `w` has no hand here, so nothing can be pressed,
    /// whatever the model answers.
    fn guide(&mut self, w: &mut dyn Viewer, said: &str) -> Ending {
        let old = self.fresh(w).is_some_and(|o| o.guide);
        let mut talk = self.open.take().filter(|_| old).map(|o| o.talk).unwrap_or_default();
        let mut bad = 0;
        let mut say_first = format!("The person wants to be shown: {}", prompt::clean(said, 1000));
        for _ in 0..MOST_ROUNDS {
            if w.stopped() {
                return stopped(w);
            }
            w.show(Mood::Thinking, said);
            let screen = match w.look() {
                Ok(s) => s,
                Err(e) => return broke(w, &format!("I can't read the window in front: {e}")),
            };
            if place(&screen.window) == Place::Secret {
                w.note("refused", &Rule::SecretPlace.id());
                tell(w, Mood::Failed, "I can't help here: I don't look at banks, payment pages and password managers.");
                return Ending::Refused(Rule::SecretPlace);
            }
            let answer = match ask(w, prompt::SHOW, &mut talk, format!("{say_first}\n{}", prompt::screen(&screen)), None) {
                Ok(a) => a,
                Err(e) => return e,
            };
            let hint = reply::read_hint(&answer).and_then(|h| match h {
                Hint::Show { n: Some(n), .. } if screen.item(n).is_none() => Err(format!("there is no number {n}")),
                h => Ok(h),
            });
            let (n, say, last) = match hint {
                Ok(Hint::Show { n, say, last }) => (n, say, last),
                Ok(Hint::Answer(a)) => {
                    tell(w, Mood::Speaking, &a);
                    return Ending::Answered;
                }
                Ok(Hint::Question(q)) => {
                    tell(w, Mood::NeedsYou, &q);
                    self.open = Some(Open { at: w.now(), talk, trail: Trail::default(), guide: true });
                    return Ending::Asked;
                }
                Ok(Hint::CannotDo(c)) => {
                    tell(w, Mood::Failed, &c);
                    return Ending::CannotDo;
                }
                Err(e) => {
                    bad += 1;
                    w.note("bad-reply", &bad.to_string());
                    if bad >= MOST_BAD_REPLIES {
                        return broke(w, "the AI kept giving answers I can't use");
                    }
                    say_first = format!("Your answer was not used: {e}.");
                    continue;
                }
            };
            let button = n.and_then(|n| screen.item(n));
            // The words are the model's, and a page may have put them there. What the button itself says comes from the PC.
            let say = [Some(say), button.and_then(|b| warning(b, &screen))].into_iter().flatten().collect::<Vec<_>>().join(" ");
            match point(w, &screen, button, &say) {
                Watched::Stopped => return stopped(w),
                Watched::Quiet => {
                    tell(w, Mood::Speaking, "I'll stop pointing now. Ask again when you want to go on.");
                    return Ending::Shown;
                }
                Watched::Changed if last => {
                    tell(w, Mood::Speaking, "That was the last step.");
                    return Ending::Shown;
                }
                Watched::Changed => say_first = "They did it, or something else changed. This is the window now.".into(),
            }
        }
        broke(w, "it took too many steps")
    }

    /// One step: look again, find the same control again, ask if a rule says so, and only then do it.
    fn one(&self, w: &mut dyn World, step: &Step, planned: &Screen, open: &[Listed], trail: &mut Trail) -> Did {
        // The program's full name first: the rules and his yes are about what really starts, not about the model's word for it.
        let mut file: Option<Moved> = None;
        let mut other: Option<&Window> = None;
        let step = &match step {
            Step::Wait { ms } => {
                w.wait((*ms).min(5000));
                return if w.stopped() { Did::End(stopped(w)) } else { Did::Ok };
            }
            Step::OpenApp { name } => {
                let apps = w.apps();
                match commands::pick(name, &apps) {
                    Ok(a) => Step::OpenApp { name: a.to_string() },
                    Err(many) if many.is_empty() => return Did::Tell(format!("there is no program called {name} in the Start menu")),
                    Err(many) => return Did::Tell(format!("several programs fit: {}. Name one exactly", many.iter().take(6).copied().collect::<Vec<_>>().join(", "))),
                }
            }
            Step::Bring { window } => match numbered(open, *window) {
                Some(o) => {
                    other = Some(&o.window);
                    step.clone()
                }
                None => return Did::Tell(format!("there is no window number {window} on your list. Ask for the list first")),
            },
            Step::MoveFile { from, to } => match w.find_file(from, to) {
                Ok(m) => file.insert(m).step(),
                Err(e) => return Did::Tell(prompt::clean(&e, 400)),
            },
            s => s.clone(),
        };
        // What he said yes to: the rule, what he read, and for keys where the cursor was. Anything else needs a new yes.
        let mut asked: Option<(Rule, String, Option<String>)> = None;
        let agreed = |rule: Rule, step: &Step, item: Option<&Item>, now: &Screen| {
            // The title of a page may count unread mails or seconds, so there the address stands for it.
            let w = &now.window;
            let at = match &w.page {
                _ if eases(rule, now, place(w)) => host_of(w.page.as_deref().unwrap_or_default()),
                Some(p) => p.split(['?', '#']).next().unwrap_or_default().into(),
                None => w.title.clone(),
            };
            let bare = Screen { window: Window { title: String::new(), ..w.clone() }, ..Default::default() };
            let focus = matches!(step, Step::Keys { .. }).then(|| now.focus().map(|i| i.key.clone())).flatten();
            (rule, format!("{} {at}", describe(step, item, &bare)), focus)
        };
        loop {
            if w.stopped() {
                return Did::End(stopped(w));
            }
            let away = matches!(step, Step::OpenApp { .. } | Step::OpenPage { .. } | Step::MoveFile { .. } | Step::Bring { .. });
            let now = match w.look() {
                Ok(s) => s,
                Err(_) if away => Screen::default(),
                Err(e) => return Did::End(broke(w, &format!("I can't read the window in front: {e}"))),
            };
            if !away && now.window.id != planned.window.id {
                return Did::Tell("another window came to the front. This is the window now".into());
            }
            // The number belongs to the list the model saw. The control must still be that one.
            let item = match step.target() {
                None => None,
                Some(n) => match planned.item(n) {
                    None => return Did::Tell(format!("there is no number {n} on the list")),
                    Some(old) => match now.items.iter().find(|i| same(i, old)) {
                        None => return Did::Tell(format!("number {n} changed or went away before it was used. This is the window now")),
                        Some(i) => Some(i.clone()),
                    },
                },
            };
            // A second press takes the first one back. The AI hears that once, and then it may.
            let tick = item.as_ref().filter(|i| i.role == Role::Tick && matches!(step, Step::Press { .. })).and_then(|i| Some((i.key.clone(), i.on?)));
            if let Some(k) = tick.as_ref().and_then(|t| trail.turned.iter().position(|o| o == t && !trail.guest)) {
                let (_, on) = trail.turned.swap_remove(k);
                return Did::Tell(format!(
                    "it is {} by your own press, and another press takes that back. Give it again only when the person wants that",
                    if on { "ticked already" } else { "no longer ticked" }
                ));
            }
            // The same with a button that seems to have done its work: another press may put a second one into the basket.
            let button = item.as_ref().filter(|i| i.role != Role::Tick && matches!(step, Step::Press { .. })).map(|i| i.key.clone());
            if button.as_ref().is_some_and(|b| trail.doubted.contains(b)) && now.items.iter().filter_map(shows).any(|t| !trail.old_words.contains(&t)) {
                trail.doubted.clear();
                return Did::Tell("you pressed it already, and the window shows something new since then. Another press may do it twice. If it is done, give {\"shown\":n}. Press again only when the list shows that it did not work".into());
            }
            let step = renumber(step, item.as_ref());
            let what = describe(&step, item.as_ref(), &now);
            let at = item.as_ref().map(|i| i.area);
            match judge(&trail.facts(&step, &now)) {
                Verdict::Refuse { rule: Rule::NotThere | Rule::BadAddress | Rule::UnknownKeys, why } => {
                    w.note("refused", "soft");
                    return Did::Tell(why);
                }
                Verdict::Ask { rule, .. } if asked == Some(agreed(rule, &step, item.as_ref(), &now)) => {
                    // From the next step on. This one he saw and agreed to as it is.
                    if eases(rule, &now, place(&now.window)) {
                        trail.eased.push((rule, Spot::of(&now.window)));
                    }
                }
                Verdict::Go => {}
                Verdict::Ask { rule, why } => {
                    if let Some(e) = self.pass(w, Verdict::Ask { rule, why }, &what, at) {
                        return Did::End(e);
                    }
                    // One yes is enough for this window. Going on to the next one is asked again.
                    if matches!(rule, Rule::AfterReading | Rule::ForAProgram) && !leaves(&step, &now) {
                        trail.trusted.push(Spot::of(&now.window));
                    }
                    if let (Rule::MovesFile, Step::MoveFile { from, to }) = (rule, &step) {
                        trail.moves.push(Crossing::of(from, to));
                    }
                    // He may have taken a minute. Look again before anything is pressed.
                    asked = Some(agreed(rule, &step, item.as_ref(), &now));
                    continue;
                }
                refused => {
                    return match self.pass(w, refused, &what, at) {
                        Some(e) => Did::End(e),
                        None => Did::Tell("a rule is against it".into()),
                    }
                }
            }
            if w.my_turn() {
                continue;
            }
            if let Some(i) = &item {
                w.show(Mood::Pointing(i.area.0, i.area.1, i.area.2, i.area.3), &what);
                w.wait(POINT_MS);
                if w.stopped() {
                    return Did::End(stopped(w));
                }
            }
            let r = match (&step, &item) {
                (Step::Press { .. }, Some(i)) => w.press(i),
                (Step::Type { text, replace, .. }, Some(i)) => w.type_text(i, text, *replace),
                (Step::Scroll { down, .. }, Some(i)) => w.scroll(i, *down),
                (Step::Keys { keys }, _) => w.keys(now.window.id, now.focus(), keys),
                (Step::OpenApp { name }, _) => w.open_app(name),
                (Step::OpenPage { url }, _) => w.open_page(url),
                (Step::MoveFile { .. }, _) => file.as_ref().map(|m| w.move_file(m)).unwrap_or(Ok(())),
                (Step::Bring { .. }, _) => other.map(|o| w.bring(o)).unwrap_or(Ok(())),
                _ => Ok(()),
            };
            w.let_go();
            w.note("step", kind(&step));
            if r.is_ok() {
                trail.turned.extend(tick.map(|(key, on)| (key, !on)));
                trail.pressed.extend(button);
            }
            if let Some(o) = other.filter(|_| r.is_ok()) {
                trail.brought = true;
                trail.goes_to(o);
            }
            if other_tab(&step, &now) {
                trail.forgets();
            }
            let deed = Deed::of(&step, item.as_ref(), &now, file.as_ref());
            trail.deeds.extend(match &r {
                Ok(()) => deed,
                Err(Slip::Changed) => None,
                Err(s) => deed.and_then(|d| d.half(*s == Slip::Stopped)),
            });
            return match r {
                Ok(()) => Did::Ok,
                Err(Slip::Stopped) => Did::End(stopped(w)),
                Err(Slip::Changed) if other.is_some() => Did::Tell("that window is gone. Ask for the list again".into()),
                Err(Slip::Changed) if file.is_some() => Did::Tell("the file or the folder changed at the last moment".into()),
                Err(Slip::Changed) => Did::Tell("the control changed at the last moment. This is the window now".into()),
                Err(Slip::Failed(e)) => Did::Half(e),
            };
        }
    }
}

/// "the text, the move of a.pdf and the text"
fn list(words: &[String]) -> String {
    match words {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => words.join(""),
    }
}

/// Would one see it in the window when these steps worked? Not when a file was moved or something was copied.
fn should_show(steps: &[Step]) -> bool {
    let quiet = |s: &Step| matches!(s, Step::Scroll { .. } | Step::Wait { .. }) || matches!(s, Step::Keys { keys } if harmless(keys));
    let loud = |s: &Step| matches!(s, Step::Press { .. } | Step::Keys { .. }) && !quiet(s);
    steps.iter().any(loud) && steps.iter().all(|s| loud(s) || quiet(s))
}
/// What one sees of a window: everything but the places and the cursor.
fn outline(s: &Screen) -> String {
    let items: Vec<_> = s.items.iter().map(|i| (i.role, &i.name, &i.value, i.on, i.enabled)).collect();
    format!("{:?} {:?} {items:?}", s.window.title, s.window.page)
}

/// The same thing on the same screen for the third time.
fn circles(seen: &mut Vec<String>, mark: String) -> bool {
    let again = seen.iter().filter(|m| **m == mark).count() >= 2;
    seen.push(mark);
    again
}

fn numbered(open: &[Listed], n: u32) -> Option<&Listed> {
    open.get((n as usize).checked_sub(1)?)
}

/// Takes what is between this word and END out of what the AI was told before. Nothing on a screen can hold the word END.
fn forget(talk: &mut [Said], from: &str, instead: &str) {
    for s in talk.iter_mut().filter(|s| !s.model) {
        if let Some(a) = s.text.find(from) {
            if let Some(b) = s.text[a..].find("END") {
                s.text.replace_range(a..a + b + 3, instead);
            }
        }
    }
}

/// What is in the window is read first: only that tells whether it is private. Then no picture is taken at all.
fn take_picture(w: &mut dyn Viewer, of: &Window) -> Result<(Screen, Picture), String> {
    let s = w.peek(of)?;
    if !may_be_seen(&s.window) {
        return Err("it is or may be a bank, a payment page or a password manager".into());
    }
    let p = w.picture(&s)?;
    Ok((s, p))
}

/// Adds the newest list to the talk and asks. Old lists have wrong numbers and cost time, so they go. A picture is gone
/// after one question.
fn ask(w: &mut dyn Viewer, system: &str, talk: &mut Vec<Said>, text: String, picture: Option<Picture>) -> Result<String, Ending> {
    ask_quietly(w, system, talk, text, picture).map_err(|e| slipped(w, e))
}
/// The same, without a word to him when it goes wrong.
fn ask_quietly(w: &mut dyn Viewer, system: &str, talk: &mut Vec<Said>, text: String, picture: Option<Picture>) -> Result<String, Slip> {
    forget(talk, "SCREEN\n", "(an older screen)");
    talk.push(Said { picture, ..Said::new(false, text) });
    let mut answer = w.ask(system, talk);
    for ms in BUSY_MS {
        if w.stopped() || !answer.as_ref().is_err_and(|e| busy(e)) {
            break;
        }
        w.note("busy", "");
        w.show(Mood::Thinking, "The AI has too much to do right now. I ask again in a moment");
        w.wait(ms);
        if !w.stopped() {
            answer = w.ask(system, talk);
        }
    }
    talk.iter_mut().for_each(|s| s.picture = None);
    if w.stopped() {
        return Err(Slip::Stopped);
    }
    let answer = answer.map_err(|e| Slip::Failed(if busy(&e) { "the AI has too much to do right now. Try again in a minute".into() } else { format!("the AI did not answer: {e}") }))?;
    talk.push(Said::new(true, answer.clone()));
    Ok(answer)
}
/// Too many questions in a short time, by the words of the services. It passes by itself.
fn busy(e: &str) -> bool {
    let e = e.to_lowercase();
    ["429", "too many requests", "overloaded"].iter().any(|w| e.contains(w))
}
/// What the AI can point to as proof: the words of a control, as it got them.
fn shows(i: &Item) -> Option<String> {
    let t = Some(i.name.trim()).filter(|t| !t.is_empty()).or(i.value.as_deref().map(str::trim))?;
    (!i.password && t.chars().any(char::is_alphanumeric)).then(|| t.to_string())
}
/// Does this check hang on words that a page may say in another way? `held`: the field did hold them, before it was left.
fn by_words(c: &Check, held: bool) -> bool {
    matches!(c, Check::TextShown { .. } | Check::PageIs { .. } | Check::WindowOpen { open: true, .. }) || held && matches!(c, Check::FieldHolds { .. })
}
/// A text that speaks of a failure shows no success, whatever the AI makes of it.
fn says_no(t: &str) -> bool {
    const NO: [&str; 16] = ["not", "no", "never", "cannot", "can't", "couldn't", "didn't", "isn't", "wasn't", "unable", "error", "failed", "failure", "invalid", "denied", "wrong"];
    t.to_lowercase().replace('\u{2019}', "'").split(|c: char| !c.is_alphanumeric() && c != '\'').any(|w| NO.contains(&w))
}
/// Done counts only when what was so on the way is still so. And when only the later check isn't so, something was done all the same.
fn still(w: &mut dyn Viewer, c: &Check, passed: &[Check], o: Outcome) -> Outcome {
    let gone = passed.iter().find(|p| w.read(p) != Reading::Yes);
    match (&o, gone, passed.last()) {
        (Outcome::Done, Some(p), _) => Outcome::Unsure(format!("{} is so, but {} isn't any more", c.words(), p.words())),
        (Outcome::NotDone(_), None, Some(p)) => Outcome::Unsure(format!("{} is so, but I didn't see {}", p.words(), c.words())),
        _ => o,
    }
}

/// The box around all of these: x, y, width, height.
fn around(areas: &[(i32, i32, i32, i32)]) -> Option<(i32, i32, i32, i32)> {
    let (x, y) = (areas.iter().map(|a| a.0).min()?, areas.iter().map(|a| a.1).min()?);
    Some((x, y, areas.iter().map(|a| a.0 + a.2).max()? - x, areas.iter().map(|a| a.1 + a.3).max()? - y))
}

/// The line goes around a part of the window, follows it when it moves, and leaves with it. `w` has no hand here.
fn circle(w: &mut dyn Viewer, planned: &Screen, items: &[&Item], say: &str) -> Ending {
    let from = w.now();
    let mut ring = None;
    while w.now().saturating_sub(from) < CIRCLE_MS {
        let at = w.look().ok().filter(|s| Spot::of(&s.window) == Spot::of(&planned.window)).and_then(|s| {
            let there: Vec<_> = s.items.iter().filter(|i| items.iter().any(|o| same(i, o))).map(|i| i.area).collect();
            around(&there)
        });
        if w.stopped() {
            return stopped(w);
        }
        match at {
            Some(a) if ring != at => {
                w.show(Mood::Pointing(a.0, a.1, a.2, a.3), say);
                if ring.is_none() {
                    w.say(say);
                }
            }
            Some(_) => {}
            None if ring.is_some() => break,
            None => return broke(w, "it went away before I could draw around it"),
        }
        ring = at;
        w.wait(WATCH_MS);
        if w.stopped() {
            return stopped(w);
        }
    }
    w.show(Mood::Resting, "");
    Ending::Shown
}

enum Watched {
    Changed,
    Quiet,
    Stopped,
}

/// What has to change before the model is asked again: the window, the site, the title, or the button itself. Without a
/// button it is which controls there are, so that scrolling counts.
#[derive(PartialEq)]
struct Mark(Spot, String, Option<Item>, Vec<String>);
impl Mark {
    fn of(s: &Screen, button: Option<&Item>) -> Self {
        let it = button.and_then(|b| s.items.iter().find(|i| same(i, b))).map(|i| Item { n: 0, area: (0, 0, 0, 0), ..i.clone() });
        let all = if button.is_none() { s.items.iter().map(|i| i.key.clone()).collect() } else { vec![] };
        Mark(Spot::of(&s.window), s.window.title.clone(), it, all)
    }
}

/// Points at the button, follows it when it moves, and waits until something changed. A change counts when two looks in a
/// row are the same, so the model isn't asked at every letter he types.
fn point(w: &mut dyn Viewer, planned: &Screen, button: Option<&Item>, say: &str) -> Watched {
    let start = Mark::of(planned, button);
    let (mut before, mut ring, mut said) = (None, None, false);
    // Since when nothing changed, or since when it changes without a pause, as a clock in a title does.
    let (mut since, mut was_calm) = (w.now(), true);
    loop {
        if let Ok(now) = w.look() {
            if w.stopped() {
                return Watched::Stopped;
            }
            let mark = Mark::of(&now, button);
            let there = mark.0 == start.0;
            let at = button.filter(|_| there).and_then(|b| now.items.iter().find(|i| same(i, b))).map(|i| i.area);
            match at {
                Some(a) if ring != at => {
                    w.show(Mood::Pointing(a.0, a.1, a.2, a.3), say);
                    w.note("point", &format!("{} {} {} {}", a.0, a.1, a.2, a.3));
                }
                // The button is gone. A ring around nothing, or around something else, would be wrong.
                None if ring.is_some() => w.show(Mood::Thinking, ""),
                None if button.is_none() && there && !said => w.show(Mood::NeedsYou, say),
                _ => {}
            }
            ring = at;
            if !said && there && at.is_some() == button.is_some() {
                w.say(say);
                said = true;
            }
            let calm = before.as_ref() == Some(&mark);
            if calm && mark != start {
                return Watched::Changed;
            }
            if !calm && was_calm {
                since = w.now();
            }
            (before, was_calm) = (Some(mark), calm);
        }
        if w.now().saturating_sub(since) >= QUIET_MS {
            return Watched::Quiet;
        }
        w.wait(WATCH_MS);
        if w.stopped() {
            return Watched::Stopped;
        }
    }
}

fn same(a: &Item, b: &Item) -> bool {
    a.key == b.key && a.role == b.role && a.name == b.name && a.password == b.password
}

fn renumber(step: &Step, item: Option<&Item>) -> Step {
    let mut s = step.clone();
    if let (Step::Press { n } | Step::Type { n, .. } | Step::Scroll { n, .. }, Some(i)) = (&mut s, item) {
        *n = i.n;
    }
    s
}

/// What he reads and hears when he is asked. The words on the button come from the program, so they are cleaned and quoted.
fn describe(step: &Step, item: Option<&Item>, screen: &Screen) -> String {
    // The quotes around a name are ours. One in it could end it too soon.
    let quoted = |s: &str, most| prompt::clean(s, most).replace('"', "'");
    let name = item.map(|i| quoted(&i.name, 60)).filter(|n| !n.is_empty());
    let named = name.map(|n| format!("\"{n}\"")).unwrap_or_else(|| "a button without a name".into());
    let window = quoted(&screen.window.title, 60);
    let place = if window.is_empty() { String::new() } else { format!(" in \"{window}\"") };
    match step {
        Step::Press { .. } => format!("Press {named}{place}"),
        Step::Type { text, .. } => format!("Type \"{}\" into {}{place}", quoted(text, 120), if named.starts_with('a') { "a field without a name" } else { &named }),
        Step::Keys { keys } => format!("Press {}{place}", crate::step::normal_keys(keys).unwrap_or_default()),
        Step::Scroll { .. } => format!("Scroll{place}"),
        Step::OpenApp { name } => format!("Open {}", prompt::clean(name, 60)),
        Step::OpenPage { url } => format!("Open {}", prompt::clean(url, 120)),
        Step::MoveFile { from, to } => format!("Move \"{}\" from {} to {}", shorter(&quoted(last_part(from), 200)), near(folder_of(from)), near(to)),
        Step::Bring { .. } => "Bring a window to the front".into(),
        Step::Wait { .. } => "Wait".into(),
    }
}

/// The start and the end of a long file name, so that the ending can be seen and the reason still fits below.
fn shorter(name: &str) -> String {
    let all: Vec<char> = name.chars().collect();
    if all.len() <= 60 {
        return name.into();
    }
    all[..35].iter().chain(&['…']).chain(&all[all.len() - 24..]).collect()
}

/// A folder the way he knows it: what stands before his own folders says nothing to him.
fn near(folder: &str) -> String {
    let mut p = folder.splitn(4, '\\');
    let rest = p.nth(1).filter(|u| u.eq_ignore_ascii_case("users")).and_then(|_| p.nth(1));
    prompt::clean(rest.unwrap_or(folder), 120)
}

fn kind(s: &Step) -> &'static str {
    match s {
        Step::Press { .. } => "press",
        Step::Type { .. } => "type",
        Step::Keys { .. } => "keys",
        Step::Scroll { .. } => "scroll",
        Step::OpenApp { .. } => "open-app",
        Step::OpenPage { .. } => "open-page",
        Step::MoveFile { .. } => "move-file",
        Step::Bring { .. } => "bring",
        Step::Wait { .. } => "wait",
    }
}

/// "Steps 1 to 3 were done. "
fn were_done(k: usize) -> String {
    match k {
        0 => String::new(),
        1 => "Step 1 was done. ".into(),
        _ => format!("Steps 1 to {k} were done. "),
    }
}

/// Reads a check. Another program hears no more through it than it gets to see. Otherwise it could guess what is hidden from it,
/// letter by letter, and the answers would say when it is right.
fn reading(w: &mut dyn Viewer, c: &Check, guest: bool, first: bool) -> Reading {
    if !guest {
        return if first { w.begin(c) } else { w.read(c) };
    }
    let mut c = c.clone();
    if let Some(t) = c.words_mut() {
        match prompt::can_show(t) {
            Some(all) => *t = all,
            None => return Reading::Unknown("a part of those words is hidden from you".into()),
        }
    }
    match &c {
        Check::TextShown { .. } | Check::FieldHolds { .. } | Check::SwitchIs { .. } | Check::PageIs { .. } | Check::InFront { .. } => match w.look() {
            Err(e) => Reading::Unknown(e),
            Ok(s) if place(&s.window) == Place::Secret => Reading::Unknown(HIDDEN.into()),
            Ok(s) => on_screen(&c, &prompt::as_shown(s)),
        },
        Check::WindowOpen { title, open } => {
            let is = w.windows().iter().filter(|o| place(&o.window) != Place::Secret).any(|o| plain(&prompt::shown(&o.window.title)).contains(&plain(title)));
            if is == *open {
                Reading::Yes
            } else {
                Reading::No
            }
        }
        c if first => w.begin(c),
        c => w.read(c),
    }
}

fn read_for_a_while(w: &mut dyn Viewer, c: &Check, guest: bool) -> Reading {
    let mut r = reading(w, c, guest, false);
    for _ in 1..PROOF_TRIES {
        if r == Reading::Yes || matches!(c, Check::CannotTell { .. }) || w.stopped() {
            break;
        }
        w.wait(PROOF_WAIT_MS);
        r = reading(w, c, guest, false);
    }
    r
}

fn finish(w: &mut dyn Viewer, c: &Check, before: &Reading, acted: bool) -> Ending {
    let after = read_for_a_while(w, c, false);
    if w.stopped() {
        return stopped(w);
    }
    conclude(w, c, settle(c, before, &after, acted), None)
}

/// `answer`: what the AI had to say after its steps. When it is seen that they didn't work, it isn't passed on.
fn conclude(w: &mut dyn Viewer, c: &Check, o: Outcome, answer: Option<String>) -> Ending {
    let mood = match o {
        Outcome::Done | Outcome::AlreadySo => Mood::Done,
        Outcome::NotDone(_) => Mood::Failed,
        Outcome::Unsure(_) => Mood::Unsure,
    };
    let at = w.time_of_day();
    let words = o.say(c, &at);
    let first = answer.filter(|_| !matches!(o, Outcome::NotDone(_))).map(|a| a + " ").unwrap_or_default();
    w.show(mood, &format!("{first}{words}"));
    // On the panel it is short. Aloud there is somebody who did it.
    w.say(&format!("{first}{}", if o == Outcome::Done { somebody(&words) } else { words }));
    Ending::Checked(o)
}

fn tell(w: &mut dyn Viewer, mood: Mood, words: &str) {
    w.show(mood, words);
    w.say(words);
}

fn stopped(w: &mut dyn Viewer) -> Ending {
    w.hush();
    if w.let_go() {
        tell(w, Mood::Unsure, TOOK_OVER);
    } else {
        w.show(Mood::Resting, "Stopped");
    }
    Ending::Stopped
}

fn slipped(w: &mut dyn Viewer, s: Slip) -> Ending {
    match s {
        Slip::Stopped => stopped(w),
        Slip::Changed => broke(w, "something changed at the last moment, so I did nothing"),
        Slip::Failed(e) => broke(w, &e),
    }
}

fn broke(w: &mut dyn Viewer, why: &str) -> Ending {
    tell(w, Mood::Failed, &format!("That did not work: {why}."));
    Ending::Broke(why.to_string())
}

fn name(e: &Ending) -> String {
    match e {
        Ending::Checked(o) => o.word().into(),
        Ending::Answered => "answered".into(),
        Ending::Asked => "asked".into(),
        Ending::Shown => "shown".into(),
        Ending::CannotDo => "cannot".into(),
        Ending::Stopped => "stopped".into(),
        Ending::SaidNo => "said-no".into(),
        Ending::Refused(r) => format!("refused {}", r.id()),
        Ending::Broke(_) => "broke".into(),
    }
}
