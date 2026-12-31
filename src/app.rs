//! touches: programs
//! The app while it runs: the talk key, the microphone, one task at a time.
use crate::pc::{Pc, ASKING, THINKING};
use crate::settings::{self, Settings};
use crate::win::keys::{self, Talk};
use crate::win::mic::{self, Ear};
use crate::win::paint::Line;
use crate::win::sound::{self, Beat, Tone};
use crate::win::speak::{talking, Mouth};
use crate::win::stop::Stops;
use crate::win::tray::{only_copy, Pick, Tray};
use crate::win::{now_ms, typebox};
use line_core::session::{Ending, Session};
use line_core::world::{Human, Mood};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::channel;
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

/// Shorter than this is a tap: he wants to type.
const TAP_MS: u64 = 300;

/// Every task gets a number. A new one replaces what runs or waits, so at most one task is alive.
#[derive(Default)]
struct Tickets {
    given: AtomicU64,
    /// Tasks with a number up to this one are off.
    off: AtomicU64,
    ended: AtomicU64,
}
impl Tickets {
    fn next(&self) -> u64 {
        self.given.fetch_add(1, SeqCst) + 1
    }
    fn drop_all(&self) {
        self.off.store(self.given.load(SeqCst), SeqCst);
    }
    fn alive(&self, n: u64) -> bool {
        n > self.off.load(SeqCst)
    }
    fn end(&self) {
        self.ended.fetch_add(1, SeqCst);
    }
    fn busy(&self) -> bool {
        self.ended.load(SeqCst) < self.given.load(SeqCst)
    }
}

/// The switch that ends the recording, and the thread that brings the words.
type Hearing = (Arc<AtomicBool>, JoinHandle<Result<String, String>>);
type Ears = Arc<OnceLock<Result<Ear, String>>>;

fn listen(ears: Ears, line: Line, on: Arc<AtomicBool>) -> JoinHandle<Result<String, String>> {
    std::thread::spawn(move || {
        let ear = match ears.wait() {
            Ok(e) => e,
            Err(e) => return Err(e.clone()),
        };
        let mut h = ear.listen();
        let mut last = String::new();
        mic::record(
            || on.load(SeqCst),
            |f| {
                h.sound(f);
                let now = h.words();
                if now != last {
                    line.show(Mood::Listening, &now, "");
                    last = now;
                }
            },
        )?;
        Ok(h.finish())
    })
}

/// One task from the command line: no talk key, no icon. Used by the tests.
pub fn once(task: &str) -> Result<Ending, String> {
    let s = Settings::load()?;
    let stops = Arc::new(Stops::start()?);
    let line = Line::start(s.rachel);
    let mut pc = Pc::new(&s, stops.clone(), line.clone(), Arc::new(Mouth::new(s.voice_folder())));
    stops.arm();
    let e = Session::default().run(&mut pc, task);
    stops.disarm();
    // The last sentence is finished before the program ends.
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(200));
        if !talking() {
            break;
        }
    }
    line.close();
    Ok(e)
}

pub fn run() -> Result<(), String> {
    let s = Settings::load()?;
    if !only_copy() {
        return Err(format!("It is running already. Hold {} and talk, or tap it and type.", s.talk_key));
    }
    let key = keys::code_of(&s.talk_key).ok_or_else(|| format!("settings.json: \"{}\" can't be the talk key", s.talk_key))?;
    let stops = Arc::new(Stops::start()?);
    let line = Line::start(s.rachel);
    let mouth = Arc::new(Mouth::new(s.voice_folder()));
    let ears: Ears = Arc::new(OnceLock::new());
    {
        let (ears, folder) = (ears.clone(), s.voice_folder());
        std::thread::spawn(move || {
            let _ = ears.set(Ear::new(&folder));
        });
    }
    let (talk_tx, talk) = channel();
    keys::watch(key, talk_tx)?;
    let (pick_tx, picks) = channel();
    let _tray = Tray::start(format!("Talk It Done Desktop: hold {} to talk, tap it to type", s.talk_key), pick_tx);

    let tickets = Arc::new(Tickets::default());
    let (tasks, inbox) = channel::<(u64, String)>();
    {
        let (stops, line, mouth, tickets, s) = (stops.clone(), line.clone(), mouth.clone(), tickets.clone(), s.clone());
        std::thread::spawn(move || {
            let mut pc = Pc::new(&s, stops.clone(), line, mouth);
            let mut session = Session::default();
            for (n, task) in inbox {
                // First the signal goes down, then the number is looked at. A stop does it the other way round, so none is lost.
                let end = if stops.arm() && tickets.alive(n) {
                    session.run(&mut pc, &task)
                } else {
                    pc.show(Mood::Resting, "Stopped");
                    Ending::Stopped
                };
                // A task that a new one replaced says nothing more: by then the talk key has had its own tone.
                if s.speak && end == Ending::Stopped && tickets.alive(n) {
                    sound::play(Tone::Stopped);
                }
                tickets.end();
                if !tickets.busy() {
                    stops.disarm();
                }
            }
        });
    }
    // What is shown here is said too, for whoever doesn't see it.
    let tell = |mood, words: &str, hint| {
        line.show(mood, words, hint);
        if s.speak {
            mouth.say(words);
        }
    };
    tell(Mood::Speaking, &format!("Hold {} and talk, or tap it and type.", s.talk_key), "Esc stops a task");

    let halt = || {
        if tickets.busy() {
            tickets.drop_all();
            stops.stop_now();
        }
    };
    let give = |t: String| {
        if t.trim().is_empty() {
            line.show(Mood::Resting, "", "");
        } else {
            halt();
            let n = tickets.next();
            stops.expect();
            let _ = tasks.send((n, t));
        }
    };
    let write = || {
        line.show(Mood::Resting, "", "");
        if let Some(t) = typebox::ask() {
            // The window he worked in needs a moment to come back.
            std::thread::sleep(Duration::from_millis(150));
            give(t);
        }
    };
    let mut hearing: Option<Hearing> = None;
    let mut beat = Beat::default();
    loop {
        if beat.due(THINKING.load(SeqCst), now_ms()) && s.speak {
            sound::play(Tone::Working);
        }
        if let Ok(p) = picks.try_recv() {
            match p {
                Pick::Type => write(),
                Pick::Settings => {
                    let _ = std::process::Command::new("notepad.exe").arg(settings::file()).spawn();
                }
                Pick::Quit => break,
            }
        }
        match talk.recv_timeout(Duration::from_millis(60)) {
            Ok(Talk::Down) => {
                // While a question is open the key means yes. `may_i` watches it.
                if ASKING.load(SeqCst) {
                    continue;
                }
                // The task first: otherwise it could still say its last sentence, into the open microphone.
                halt();
                mouth.hush();
                line.show(Mood::Listening, "", "");
                if s.speak {
                    sound::play(Tone::Listening);
                }
                let on = Arc::new(AtomicBool::new(true));
                hearing = Some((on.clone(), listen(ears.clone(), line.clone(), on)));
            }
            Ok(Talk::Up(ms)) => {
                let Some((on, thread)) = hearing.take() else { continue };
                on.store(false, SeqCst);
                if ms < TAP_MS {
                    write();
                    continue;
                }
                match thread.join() {
                    Ok(Ok(t)) if t.trim().is_empty() => tell(Mood::Unsure, &format!("I heard nothing. Hold {} while you talk.", s.talk_key), ""),
                    Ok(Ok(t)) => give(t),
                    Ok(Err(e)) => tell(Mood::Failed, &format!("I can't hear you: {e}. Tap {} to type instead.", s.talk_key), ""),
                    Err(_) => tell(Mood::Failed, "The microphone part broke. Try again.", ""),
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
    }
    stops.stop_now();
    line.close();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_new_task_replaces_the_old_ones() {
        let t = Tickets::default();
        assert!(!t.busy());
        let (a, b) = (t.next(), t.next());
        assert!(t.busy() && t.alive(a) && t.alive(b));
        t.drop_all();
        let c = t.next();
        assert!(!t.alive(a) && !t.alive(b) && t.alive(c));
        t.end();
        t.end();
        assert!(t.busy(), "the last one still runs");
        t.end();
        assert!(!t.busy());
    }
}
