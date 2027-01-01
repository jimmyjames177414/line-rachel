//! touches: programs
//! The app while it runs: the talk key, the microphone, one task at a time.
use crate::lookout::{Lookout, Seen};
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
use line_core::raise::{Hand, LONGEST_MS};
use line_core::session::{Ending, Session};
use line_core::world::{Human, Mood};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, TryRecvError};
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

/// What opened the microphone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    Key,
    Hand,
}
#[derive(Debug, PartialEq, Eq)]
enum Act {
    Listen,
    /// He is done: do what he said.
    Finish,
    /// Stop listening, and do nothing with what was heard. Why.
    Forget(String),
    /// Another program has the microphone. He may be talking to somebody else.
    Leave(String),
    Nothing,
}
const STALE_MS: u64 = 1000;
/// The one who watches the camera ends this after a minute. When that fails, it ends here.
const HAND_MS: u64 = LONGEST_MS + 5000;
/// What a hand in front of the camera changes. While a task is at work it changes nothing, and so never stops one or answers
/// its question: that takes the key.
fn by_hand(e: &Seen, now: u64, open: Option<By>, busy: bool, taken: impl FnOnce() -> Option<String>) -> Act {
    match e {
        // One from a while ago, when he was typing into the box, would stop the task he gave there.
        Seen::Hand(Hand::Up, at) if now.saturating_sub(*at) > STALE_MS => Act::Nothing,
        Seen::Hand(Hand::Up, _) if open.is_none() && !busy => taken().map(Act::Leave).unwrap_or(Act::Listen),
        // A call may have begun while the hand was up.
        Seen::Hand(Hand::Down, _) if open == Some(By::Hand) => taken().map(|p| Act::Forget(format!("{p} is using the microphone, too."))).unwrap_or(Act::Finish),
        Seen::Hand(Hand::TooLong, _) if open == Some(By::Hand) => Act::Forget("Your hand was up for a minute, so I stopped listening.".into()),
        Seen::Lost if open == Some(By::Hand) => Act::Forget("The camera is off, so I stopped listening.".into()),
        _ => Act::Nothing,
    }
}

/// The switch that ends the recording, and the thread that brings the words.
type Hearing = (Arc<AtomicBool>, JoinHandle<Result<String, String>>);
type Ears = Arc<OnceLock<Result<Ear, String>>>;

fn listen(ears: Ears, line: Line, on: Arc<AtomicBool>, hint: &'static str) -> JoinHandle<Result<String, String>> {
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
                    line.show(Mood::Listening, &now, hint);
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
    let tip = |camera: bool| format!("Talk It Done Desktop: hold {} to talk, tap it to type{}", s.talk_key, if camera { ". The camera is on" } else { "" });
    let tray = Tray::start(tip(false), pick_tx);
    let (hand_tx, hands) = channel();
    let lookout = Lookout::start(s.camera.clone(), s.voice_folder(), s.raise_hand, hand_tx);
    tray.say(&tip(false), s.raise_hand);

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
    let tell = |mood, words: &str, hint: &str| {
        line.show(mood, words, hint);
        if s.speak {
            mouth.say(words);
        }
    };
    // With a camera it waits until that is open, or can't be opened.
    let mut greeted = !s.raise_hand;
    if greeted {
        tell(Mood::Speaking, &format!("Hold {} and talk, or tap it and type.", s.talk_key), "Esc stops a task");
    }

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
    let hear = |hint| {
        // The task first: otherwise it could still say its last sentence, into the open microphone.
        halt();
        mouth.hush();
        line.show(Mood::Listening, "", hint);
        if s.speak {
            sound::play(Tone::Listening);
        }
        let on = Arc::new(AtomicBool::new(true));
        (on.clone(), listen(ears.clone(), line.clone(), on, hint))
    };
    // The words are there. `aloud`: he held the key, so he waits for an answer also when there are none.
    let done = |(on, thread): Hearing, aloud: bool| {
        on.store(false, SeqCst);
        match thread.join() {
            Ok(Ok(t)) if t.trim().is_empty() && aloud => tell(Mood::Unsure, &format!("I heard nothing. Hold {} while you talk.", s.talk_key), ""),
            Ok(Ok(t)) if t.trim().is_empty() => line.show(Mood::Unsure, "I heard nothing. Talk while your hand is up.", ""),
            Ok(Ok(t)) => give(t),
            Ok(Err(e)) => tell(Mood::Failed, &format!("I can't hear you: {e}. Tap {} to type instead.", s.talk_key), ""),
            Err(_) => tell(Mood::Failed, "The microphone part broke. Try again.", ""),
        }
    };
    // Ends the recording, and nothing is done with it. It waits, because a word may just be on its way to the panel.
    let forget = |(on, thread): Hearing| {
        on.store(false, SeqCst);
        let _ = thread.join();
    };
    let mut hearing: Option<(Hearing, By)> = None;
    let mut hand_since = 0;
    // The program that had the microphone when he raised his hand, so that he is told once and not at every move in a call.
    let mut left = None;
    // What the camera has to say: mood, words, hint, and whether it is said aloud. It waits until nobody needs the panel.
    let mut news: Option<(Mood, String, String, bool)> = None;
    let mut watched = true;
    let mut beat = Beat::default();
    loop {
        if beat.due(THINKING.load(SeqCst), now_ms()) && s.speak {
            sound::play(Tone::Working);
        }
        if let Ok(p) = picks.try_recv() {
            match p {
                Pick::Type => {
                    // While the box is open nobody would see the hand go down.
                    hearing.take().into_iter().for_each(|h| forget(h.0));
                    write();
                }
                Pick::Hand => {
                    let on = !lookout.on();
                    match Settings::keep_raise_hand(on) {
                        Ok(()) => {
                            lookout.set(on);
                            greeted = false;
                            tray.say(&tip(false), on);
                        }
                        Err(e) => news = Some((Mood::Failed, format!("I can't switch that: {e}"), String::new(), true)),
                    }
                }
                Pick::Settings => {
                    let _ = std::process::Command::new("notepad.exe").arg(settings::file()).spawn();
                }
                Pick::Quit => break,
            }
        }
        let by = hearing.as_ref().map(|h| h.1);
        let seen = match hands.try_recv() {
            // The one who watches says nothing more: it broke, it hangs, or it was just switched off.
            _ if by == Some(By::Hand) && (!lookout.on() || now_ms().saturating_sub(hand_since) > HAND_MS) => Some(Seen::Lost),
            Ok(e) => Some(e),
            Err(TryRecvError::Disconnected) if std::mem::take(&mut watched) => {
                news = Some((Mood::Failed, format!("The part that watches the camera broke. Hold {} instead.", s.talk_key), String::new(), true));
                Some(Seen::Lost)
            }
            Err(_) => None,
        };
        if let Some(e) = seen {
            match by_hand(&e, now_ms(), by, tickets.busy(), mic::taken_by) {
                Act::Listen => {
                    (left, hand_since) = (None, now_ms());
                    hearing = Some((hear("Lower your hand when you are done"), By::Hand));
                }
                Act::Finish => hearing.take().into_iter().for_each(|h| done(h.0, false)),
                Act::Forget(why) => {
                    hearing.take().into_iter().for_each(|h| forget(h.0));
                    line.show(Mood::Unsure, &format!("{why} I did nothing."), "");
                }
                Act::Leave(p) if left.as_ref() != Some(&p) => {
                    line.show(Mood::Unsure, &format!("{p} is using the microphone, so I don't listen to your hand. Hold {} instead.", s.talk_key), "");
                    left = Some(p);
                }
                Act::Leave(_) | Act::Nothing => {}
            }
            let camera = match e {
                Seen::Watching(name) => {
                    let hint = format!("{name} is on. Its pictures stay on this PC");
                    Some((Mood::Speaking, format!("Raise a hand or hold {}, and talk.", s.talk_key), hint, !std::mem::replace(&mut greeted, true)))
                }
                Seen::Trouble(why) => {
                    greeted = true;
                    Some((Mood::Failed, format!("I can't see a raised hand: {why}. Hold {} instead.", s.talk_key), String::new(), true))
                }
                Seen::Off => Some((Mood::Speaking, "The camera is off.".into(), String::new(), true)),
                Seen::Hand(..) | Seen::Lost => None,
            };
            if let Some(n) = camera {
                // Only when it works there is a hint, and then the camera is on.
                tray.say(&tip(!n.2.is_empty()), lookout.on());
                news = Some(n);
            }
        }
        if let Some((mood, words, hint, aloud)) = news.take_if(|_| hearing.is_none() && !tickets.busy()) {
            if aloud {
                tell(mood, &words, &hint);
            } else {
                line.show(mood, &words, &hint);
            }
        }
        match talk.recv_timeout(Duration::from_millis(60)) {
            Ok(Talk::Down) => {
                // While a question is open the key means yes. `may_i` watches it.
                if ASKING.load(SeqCst) {
                    continue;
                }
                // With a hand up she listens already. From here on the key says how long.
                let h = hearing.take().map(|h| h.0).unwrap_or_else(|| hear(""));
                hearing = Some((h, By::Key));
            }
            Ok(Talk::Up(ms)) => {
                // A hand may be up that the key has nothing to do with.
                let Some((h, _)) = hearing.take_if(|h| h.1 == By::Key) else { continue };
                if ms < TAP_MS {
                    forget(h);
                    write();
                    continue;
                }
                done(h, true);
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
    fn what_a_raised_hand_does() {
        let (up, down, long) = (Seen::Hand(Hand::Up, 5000), Seen::Hand(Hand::Down, 5000), Seen::Hand(Hand::TooLong, 5000));
        let by_hand = |e: &Seen, open, busy, taken: fn() -> Option<String>| by_hand(e, 5060, open, busy, taken);
        let free = || None;
        let call = || Some("ms-teams".to_string());
        assert_eq!(by_hand(&up, None, false, free), Act::Listen);
        assert_eq!(by_hand(&up, None, false, call), Act::Leave("ms-teams".into()));
        assert_eq!(by_hand(&down, Some(By::Hand), false, free), Act::Finish);
        for (e, taken) in [(&long, free as fn() -> Option<String>), (&Seen::Lost, free), (&down, call)] {
            assert!(matches!(by_hand(e, Some(By::Hand), false, taken), Act::Forget(_)), "{e:?}");
        }
        assert_eq!(super::by_hand(&up, 9000, None, false, free), Act::Nothing, "he was typing when it went up");
        // A task is at work, or its question is open: no yes, no no, no stop, and no microphone.
        for e in [&up, &down, &long, &Seen::Lost] {
            assert_eq!(by_hand(e, None, true, free), Act::Nothing);
        }
        // The key is down: then the key alone says how long.
        for e in [&up, &down, &long, &Seen::Lost] {
            assert_eq!(by_hand(e, Some(By::Key), false, free), Act::Nothing);
        }
        for e in [Seen::Watching(String::new()), Seen::Trouble(String::new()), Seen::Off] {
            assert_eq!(by_hand(&e, Some(By::Hand), false, free), Act::Nothing);
        }
    }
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
