//! touches: nothing
//! Waits for "Hey Rachel", while that is switched on. The microphone is open all the time then, and its sound goes nowhere:
//! a few seconds of it are kept in memory, so that the words right behind her name aren't lost. What happens when somebody
//! calls her is decided in `app`, and a yes to a question is never given this way.
use crate::lookout::{keep, locked};
use crate::win::mic::{self, RATE};
use crate::win::now_ms;
use crate::win::speak::talking;
use crate::win::spotter::Spotter;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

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

pub struct Caller(Arc<AtomicBool>);
impl Caller {
    pub fn start(voice: PathBuf, on: bool, to: Sender<Called>) -> Self {
        let wanted = Arc::new(AtomicBool::new(on));
        let on = wanted.clone();
        std::thread::spawn(move || {
            let mut spotter = None;
            let (off, trouble) = (to.clone(), to.clone());
            keep(
                &on,
                |works| one(&voice, &mut spotter, &on, &to, works),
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
fn one(voice: &Path, spotter: &mut Option<Spotter>, on: &AtomicBool, to: &Sender<Called>, works: &mut bool) -> Result<(), String> {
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
            w.sound(f, talking(), s, |rx| {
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
    to: Option<Sender<Vec<f32>>>,
    spoke: bool,
}
impl Waiting {
    /// `talks`: her own voice is coming out of the speaker right now.
    fn sound(&mut self, f: &[f32], talks: bool, s: &mut impl Hears, called: impl FnOnce(Receiver<Vec<f32>>)) {
        if let Some(t) = &self.to {
            if t.send(f.to_vec()).is_ok() {
                return;
            }
            self.to = None;
            self.fresh(s);
        }
        // She may say her own name.
        if talks {
            self.spoke = true;
            return;
        }
        if std::mem::take(&mut self.spoke) {
            self.fresh(s);
        }
        self.kept.extend(f);
        let much = self.kept.len().saturating_sub(BEFORE);
        self.kept.drain(..much);
        if s.sound(f) {
            let (tx, rx) = channel();
            let _ = tx.send(self.kept.drain(..).collect());
            self.to = Some(tx);
            called(rx);
        }
    }
    fn fresh(&mut self, s: &mut impl Hears) {
        self.kept.clear();
        s.forget();
    }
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
        w.sound(&low, false, &mut s, |_| panic!("nobody called"));
        assert_eq!((w.kept.len(), s.0), (800, 1), "what was before her own voice is forgotten");
        w.sound(&high, false, &mut s, |rx| got = Some(rx));
        w.sound(&high, false, &mut s, |_| panic!("she listens already"));
        let rx = got.unwrap();
        assert_eq!(rx.try_iter().map(|b| b.len()).collect::<Vec<_>>(), [1600, 800]);
        drop(rx);
        w.sound(&low, false, &mut s, |_| panic!("nobody called"));
        assert_eq!((w.kept.len(), w.to.is_none(), s.0), (800, true, 2), "and from there on it is as before");
    }
}
