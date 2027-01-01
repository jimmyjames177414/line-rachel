//! touches: nothing
//! Waits for "Hey Rachel", while that is switched on. The microphone is open all the time then, and its sound goes nowhere:
//! a few seconds of it are kept in memory, so that the words right behind her name aren't lost. What happens when somebody
//! calls her is decided in `app`, and a yes to a question is never given this way.
use crate::lookout::{keep, locked};
use crate::win::mic::{self, RATE};
use crate::win::now_ms;
use crate::win::speak::talking;
use crate::win::spotter::Spotter;
use line_core::called::{after, Call, Now};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{sync_channel, Receiver, Sender, SyncSender};
use std::sync::Arc;
use std::time::Duration;

pub enum Called {
    /// Somebody said her name, and when. The sound begins a little before it and goes on for as long as somebody takes it.
    Name(Receiver<Vec<f32>>, u64),
    /// The microphone works, or works again.
    Listening,
    /// It doesn't, and why. Said once, not at every try.
    Trouble(String),
    /// It is switched off, and the microphone is let go.
    Off,
}
/// So much sound before the moment in which her name was noticed. The name itself is in it.
const BEFORE: usize = RATE as usize * 5 / 2;
/// So many pieces of 50 ms may wait for the one who takes them. More, and nobody is there, or the PC is far too slow.
const WAITING: usize = 100;
/// No sound at all for so long: the microphone is gone. Silence is sound, too.
const LOST_MS: u64 = 1000;

pub struct Caller(Arc<AtomicBool>);
impl Caller {
    /// `free`: nobody types or talks to her right now. Otherwise her name means nothing.
    pub fn start(voice: PathBuf, on: bool, free: impl Fn() -> bool + Send + 'static, to: Sender<Called>) -> Self {
        let wanted = Arc::new(AtomicBool::new(on));
        let on = wanted.clone();
        std::thread::spawn(move || {
            let mut spotter = None;
            let (off, trouble) = (to.clone(), to.clone());
            keep(
                &on,
                |works| one(&voice, &mut spotter, &on, &free, &to, works),
                || {
                    let _ = off.send(Called::Off);
                },
                |e| {
                    let _ = trouble.send(Called::Trouble(e));
                },
            )
        });
        Caller(wanted)
    }
    pub fn set(&self, on: bool) {
        self.0.store(on, SeqCst);
    }
    pub fn on(&self) -> bool {
        self.0.load(SeqCst)
    }
}

/// Opens the microphone and listens. When this comes back the microphone is let go.
fn one(voice: &Path, spotter: &mut Option<Spotter>, on: &AtomicBool, free: &impl Fn() -> bool, to: &Sender<Called>, works: &mut bool) -> Result<(), String> {
    if spotter.is_none() {
        *spotter = Some(Spotter::new(voice)?);
    }
    let Some(s) = spotter.as_mut() else { return Ok(()) };
    s.forget();
    let mut w = Waiting::default();
    let (mut asked, mut shut, mut said) = (now_ms(), false, false);
    mic::record(
        || {
            if now_ms().saturating_sub(asked) > 1000 {
                asked = now_ms();
                shut = locked();
            }
            on.load(SeqCst) && !shut
        },
        |f| {
            if !std::mem::replace(&mut said, true) {
                *works = true;
                let _ = to.send(Called::Listening);
            }
            w.sound(f, talking() || !free(), s, |rx| {
                let _ = to.send(Called::Name(rx, now_ms()));
            });
        },
    )?;
    // It ends by itself only when the microphone goes away.
    if on.load(SeqCst) && !locked() {
        return Err("the microphone is gone".into());
    }
    Ok(())
}

/// What tells the name from everything else.
trait Hears {
    fn sound(&mut self, f: &[f32]) -> bool;
    fn forget(&mut self);
}
impl Hears for Spotter {
    fn sound(&mut self, f: &[f32]) -> bool {
        Spotter::sound(self, f)
    }
    fn forget(&mut self) {
        Spotter::forget(self)
    }
}
#[derive(Default)]
struct Waiting {
    kept: VecDeque<f32>,
    /// Somebody was called, and still takes the sound.
    to: Option<SyncSender<Vec<f32>>>,
    passed: bool,
}
impl Waiting {
    /// `pass`: her own voice is coming out of the speaker right now, or nobody would take it.
    fn sound(&mut self, f: &[f32], pass: bool, s: &mut impl Hears, called: impl FnOnce(Receiver<Vec<f32>>)) {
        if let Some(t) = &self.to {
            if t.try_send(f.to_vec()).is_ok() {
                return;
            }
            self.to = None;
            self.fresh(s);
        }
        // She may say her own name.
        if pass {
            self.passed = true;
            self.kept.clear();
            return;
        }
        if std::mem::take(&mut self.passed) {
            self.fresh(s);
        }
        self.kept.extend(f);
        let much = self.kept.len().saturating_sub(BEFORE);
        self.kept.drain(..much);
        if s.sound(f) {
            let (tx, rx) = sync_channel(WAITING);
            let _ = tx.try_send(self.kept.drain(..).collect());
            self.to = Some(tx);
            called(rx);
        }
    }
    fn fresh(&mut self, s: &mut impl Hears) {
        self.kept.clear();
        s.forget();
    }
}

/// What turns the sound into words.
pub trait Words {
    fn sound(&mut self, f: &[f32]);
    fn words(&self) -> String;
    fn finish(self) -> String;
}
impl Words for mic::Hearing<'_> {
    fn sound(&mut self, f: &[f32]) {
        mic::Hearing::sound(self, f)
    }
    fn words(&self) -> String {
        mic::Hearing::words(self)
    }
    fn finish(self) -> String {
        mic::Hearing::finish(self)
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum End {
    /// What he wants.
    Task(String),
    /// Nothing came after her name.
    Silence,
    /// It went on and on.
    TooLong,
    /// The sound broke off. What was said until then may be half of it.
    Lost,
    /// It wasn't her name, or somebody else needs her. There is nothing to tell.
    Nothing,
}
/// Listens to somebody who said her name, until he is done. `begin`: now it is sure that it was her name; false ends it.
/// `show`: the words so far. How long he has been silent is counted in sound and not by the clock: when the microphone goes
/// away in the middle of a sentence, that is no silence.
pub fn follow(mut ear: impl Words, sound: &Receiver<Vec<f32>>, on: impl Fn() -> bool, begin: impl FnOnce() -> bool, mut show: impl FnMut(&str)) -> End {
    let (mut call, mut begin, mut last, mut ms) = (None, Some(begin), String::new(), 0);
    while on() {
        let Ok(first) = sound.recv_timeout(Duration::from_millis(LOST_MS)) else {
            return if begin.is_none() { End::Lost } else { End::Nothing };
        };
        for f in std::iter::once(first).chain(sound.try_iter()) {
            ms += f.len() as u64 * 1000 / RATE as u64;
            ear.sound(&f);
        }
        let heard = ear.words();
        match call.get_or_insert_with(|| Call::new(ms)).look(ms, &heard) {
            Now::Unsure => {}
            Now::Listen => {
                let words = after(&heard).unwrap_or_default();
                let now = begin.take();
                let sure = now.is_some();
                if now.is_some_and(|b| !b()) {
                    return End::Nothing;
                }
                if sure || words != last {
                    show(&words);
                }
                last = words;
            }
            // With the last sound her name can get lost in the text.
            Now::Done => return End::Task(after(&ear.finish()).filter(|w| !w.is_empty()).unwrap_or(last)),
            Now::Silence => return End::Silence,
            Now::Never => return if begin.is_none() { End::TooLong } else { End::Nothing },
        }
    }
    End::Nothing
}

/// For the terminal: where her name is in a WAV file, and what comes after it.
pub fn report(voice: &Path, file: &str) -> Result<String, String> {
    let all = mic::from_file(file)?;
    let (mut s, ear) = (Spotter::new(voice)?, mic::Ear::new(voice)?);
    let begun = now_ms();
    let (mut w, mut out) = (Waiting::default(), vec![]);
    for (i, f) in all.chunks(RATE as usize / 20).chain([&[0.0; RATE as usize / 2][..]]).enumerate() {
        let mut sound = None;
        w.sound(f, false, &mut s, |rx| sound = Some(rx));
        if let Some(rx) = sound {
            w.to = None;
            s.forget();
            let mut h = ear.listen();
            rx.try_iter().for_each(|b| h.sound(&b));
            let rest = ((i + 1) * RATE as usize / 20).min(all.len());
            h.sound(&all[rest..]);
            let words = h.finish();
            out.push(format!("{:.1} s: {}", i as f32 / 20.0, line_core::called::after(&words).map(|t| format!("her name, and then: {t}")).unwrap_or(format!("not her name, but: {words}"))));
        }
    }
    let found = if out.is_empty() { "her name isn't in it".into() } else { out.join("\n") };
    Ok(format!("{found}\n({:.1} s of sound, {} ms of work)", all.len() as f32 / RATE as f32, now_ms() - begun))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A loud piece is her name.
    #[derive(Default)]
    struct Fake(usize);
    impl Hears for Fake {
        fn sound(&mut self, f: &[f32]) -> bool {
            f[0] > 0.5
        }
        fn forget(&mut self) {
            self.0 += 1;
        }
    }
    #[test]
    fn the_sound_goes_to_who_was_called() {
        let (mut w, mut s, mut got) = (Waiting::default(), Fake::default(), None);
        let (low, high) = ([0.1f32; 800], [0.9f32; 800]);
        for _ in 0..200 {
            w.sound(&low, false, &mut s, |_| panic!("nobody called"));
        }
        assert_eq!(w.kept.len(), BEFORE, "no more than that is kept");
        w.sound(&high, true, &mut s, |_| panic!("that was her own voice"));
        assert_eq!(w.kept.len(), 0, "and while he types nothing is kept at all");
        w.sound(&low, false, &mut s, |_| panic!("nobody called"));
        assert_eq!((w.kept.len(), s.0), (800, 1), "what was before her own voice is forgotten");
        w.sound(&high, false, &mut s, |rx| got = Some(rx));
        w.sound(&high, false, &mut s, |_| panic!("she listens already"));
        let rx = got.take().unwrap();
        assert_eq!(rx.try_iter().map(|b| b.len()).collect::<Vec<_>>(), [1600, 800]);
        drop(rx);
        w.sound(&low, false, &mut s, |_| panic!("nobody called"));
        assert_eq!((w.kept.len(), w.to.is_none(), s.0), (800, true, 2), "and from there on it is as before");
        // Somebody was called and never comes: the sound doesn't pile up.
        w.sound(&high, false, &mut s, |rx| got = Some(rx));
        for _ in 0..WAITING + 10 {
            w.sound(&low, false, &mut s, |_| panic!("nobody called"));
        }
        assert!(w.to.is_none() && got.unwrap().try_iter().count() == WAITING);
    }

    /// Every piece of sound carries the number of words that can be heard by then.
    struct Ear(Vec<&'static str>, usize);
    impl Words for Ear {
        fn sound(&mut self, f: &[f32]) {
            self.1 = f[0] as usize;
        }
        fn words(&self) -> String {
            self.0[..self.1].join(" ")
        }
        fn finish(self) -> String {
            self.words()
        }
    }
    /// So many pieces with so many words, and then the microphone is gone. Also gives what was shown.
    fn say(words: &[&'static str], pieces: &[(usize, usize)], on: impl Fn() -> bool, begin: bool) -> (End, Vec<String>) {
        let (tx, rx) = sync_channel(1000);
        for (n, heard) in pieces {
            (0..*n).for_each(|_| tx.send(vec![*heard as f32; 800]).unwrap());
        }
        drop(tx);
        let (mut shown, calls) = (vec![], std::cell::Cell::new(0));
        // One piece at a time, as it comes from a microphone.
        let (one, next) = sync_channel(0);
        std::thread::spawn(move || rx.iter().all(|f| one.send(f).is_ok()));
        let end = follow(Ear(words.to_vec(), 0), &next, on, || (calls.set(calls.get() + 1), begin).1, |w| shown.push(w.to_string()));
        assert!(calls.get() <= 1);
        (end, shown)
    }
    #[test]
    fn he_talks_until_he_is_done() {
        let hey = ["Hey Rachel,", "open", "the calculator"];
        let task = |t: &str| End::Task(t.into());
        let (end, shown) = say(&hey, &[(1, 1), (10, 2), (60, 3)], || true, true);
        assert_eq!((end, shown.last().unwrap().as_str()), (task("open the calculator"), "open the calculator"));
        assert!(shown.len() <= 3, "only what is new is shown: {shown:?}");
        assert_eq!(say(&hey, &[(1, 1), (10, 2), (20, 3)], || true, true).0, End::Lost, "the microphone went away: that is no silence");
        assert_eq!(say(&hey, &[(200, 1)], || true, true).0, End::Silence);
        assert_eq!(say(&hey, &[(1, 1), (60, 3)], || true, false), (End::Nothing, vec![]), "somebody is at work by now");
        assert_eq!(say(&hey, &[(1, 1), (60, 3)], || false, true), (End::Nothing, vec![]), "it was ended");
        assert_eq!(say(&["how he", "writes all"], &[(1, 1), (60, 2)], || true, true), (End::Nothing, vec![]), "it wasn't her name");
    }
}
