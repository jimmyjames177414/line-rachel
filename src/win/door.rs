//! touches: nothing
//! The door for requests from another room. `talk-it-done-desktop from-echo` is the other side of it. One line comes in, and
//! lines go back until one of them is the last. What may come in stands in `line_core::echo`, and there is no "yes" among it.
//! A task keeps its place at the door until it is over, and "stop" takes one beside it.
use super::pipe::{self, Came, Lines, Pipe};
use line_core::echo::{self, back, Back, Before, State, Wish, LONGEST_LINE};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const DOOR: &str = "echo";
/// A request has to be there this soon after somebody came.
const WAIT_MS: u64 = 3000;
const ANSWER_MS: u64 = 6000;

/// What the app does for somebody at the door. Every call comes on a thread of its own.
pub trait Desk: Send + Sync {
    /// Ready, busy or locked.
    fn state(&self) -> State;
    /// What Esc does, for a task that came through the door. "Ready": nothing was running. "Busy": what runs was started at the PC.
    fn stop(&self) -> State;
    /// Hands over a task. False: the app is busy after all.
    fn task(&self, text: String, to: Reply) -> bool;
}

/// Where the answers to one request go. Whoever is gone gets none, and the task goes on.
#[derive(Clone)]
pub struct Reply {
    id: String,
    pipe: Arc<Pipe>,
}
impl Reply {
    pub fn send(&self, s: State, words: &str) {
        self.pipe.write(&back(&self.id, s, words));
    }
}

/// Once open it stays until the app ends. Switched off it answers "off" and does nothing.
pub struct Door(Arc<AtomicBool>);
impl Door {
    pub fn open(desk: Arc<dyn Desk>) -> Result<Self, String> {
        let on = Arc::new(AtomicBool::new(true));
        let (open, before) = (on.clone(), Mutex::new(Before::default()));
        pipe::open(DOOR, move |p| serve(p, &*desk, &open, &before)).map_err(|e| format!("the door for the Echo doesn't open: {e}"))?;
        Ok(Door(on))
    }
    pub fn set(&self, on: bool) {
        self.0.store(on, SeqCst);
    }
}

fn serve(pipe: Arc<Pipe>, desk: &dyn Desk, on: &AtomicBool, before: &Mutex<Before>) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    // Somebody who says nothing holds up nobody.
    let line = if let Came::Line(l) = Lines::new(pipe.clone(), LONGEST_LINE).next(WAIT_MS) { l } else { String::new() };
    let r = match echo::read(&line, now) {
        Ok(r) => r,
        Err(no) => return pipe.write(&back(&no.id, State::Failed, no.why)),
    };
    let to = Reply { id: r.id, pipe };
    if !on.load(SeqCst) {
        return to.send(State::Off, OFF);
    }
    if !before.lock().is_ok_and(|mut b| b.new_one(&to.id)) {
        return to.send(State::Failed, "I have had that request already.");
    }
    match r.wish {
        Wish::Stop => match desk.stop() {
            State::Busy => to.send(State::Busy, "That was started at the PC. Only Esc stops it there."),
            State::Ready => to.send(State::Stopped, "Nothing was running."),
            _ => to.send(State::Stopped, "Stopped."),
        },
        Wish::State => say_state(&to, desk.state()),
        Wish::Task(t) => match desk.state() {
            State::Ready if desk.task(t, to.clone()) => {}
            State::Ready => say_state(&to, State::Busy),
            s => say_state(&to, s),
        },
    }
}
pub fn say_state(to: &Reply, s: State) {
    let words = match s {
        State::Busy => "I am busy at the PC. Try again in a moment.",
        State::Locked => "The PC is locked.",
        State::Off => OFF,
        _ => "I am ready.",
    };
    to.send(s, words);
}
const OFF: &str = "Requests from an Echo are switched off in Talk It Done Desktop.";

// ---- the other side: the small program that Talk It Done starts

/// Hands over one line, and `out` gets every line that comes back. True: the request was taken, whatever came of it.
pub fn hand_over(line: &str, mut out: impl FnMut(&str)) -> bool {
    let id = serde_json::from_str::<serde_json::Value>(line).ok().and_then(|v| v["id"].as_str().map(String::from)).unwrap_or_default();
    let pipe = match pipe::knock(DOOR, |s| s.from_echo, OFF) {
        Ok(p) => Arc::new(p),
        Err((s, why)) => {
            out(&back(&id, s, &why));
            return s != State::Failed;
        }
    };
    pipe.write(&format!("{}\n", line.trim()));
    // The first answer comes at once. A hanging app must not hold up the other side as well.
    if !pipe.waits_for(ANSWER_MS) {
        out(&back(&id, State::Failed, "Talk It Done Desktop doesn't answer."));
        return false;
    }
    let (mut lines, mut last, mut taken) = (Lines::new(pipe, 8 * LONGEST_LINE), false, false);
    loop {
        let l = match lines.next(1000) {
            Came::Line(l) => l,
            Came::Nothing => continue,
            Came::Gone => break,
        };
        let state = serde_json::from_str::<Back>(&l).map(|b| b.state);
        last |= state.as_ref().is_ok_and(|s| s.is_last());
        // A task that failed was heard before. Only what was refused fails right away.
        taken |= state.is_ok_and(|s| s != State::Failed);
        out(&(l + "\n"));
    }
    if !last {
        out(&back(&id, State::Failed, "Talk It Done Desktop closed before it was finished."));
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    /// Takes one task and holds on to it until it is stopped.
    #[derive(Default)]
    struct Fake {
        running: Mutex<Option<Reply>>,
        tasks: AtomicUsize,
    }
    impl Desk for Fake {
        fn state(&self) -> State {
            if self.running.lock().unwrap().is_some() {
                State::Busy
            } else {
                State::Ready
            }
        }
        fn stop(&self) -> State {
            self.running.lock().unwrap().take().map(|r| r.send(State::Stopped, "Stopped.")).map_or(State::Ready, |_| State::Stopped)
        }
        fn task(&self, text: String, to: Reply) -> bool {
            self.tasks.fetch_add(1, SeqCst);
            to.send(State::Heard, "");
            if text == "wait" {
                to.send(State::Asks, "Shall I press \"Delete\"?");
                *self.running.lock().unwrap() = Some(to);
            } else {
                to.send(State::Answered, &format!("You said {text}."));
            }
            true
        }
    }
    fn ask(id: &str, what: &str, text: &str) -> (Vec<(State, String)>, bool) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
        give(&serde_json::json!({"v": 1, "id": id, "at": now, "do": what, "text": text}).to_string())
    }
    fn give(line: &str) -> (Vec<(State, String)>, bool) {
        let mut all = vec![];
        let ok = hand_over(line, |l| {
            let b: Back = serde_json::from_str(l).unwrap();
            all.push((b.state, b.text));
        });
        (all, ok)
    }
    fn states(a: &(Vec<(State, String)>, bool)) -> Vec<State> {
        a.0.iter().map(|x| x.0).collect()
    }

    /// One test, because there is only one door of this name.
    #[test]
    fn the_door() {
        let shut = ask("closed-door", "state", "");
        assert_eq!((states(&shut), shut.1), (vec![State::Off], true), "{shut:?}");

        let desk = Arc::new(Fake::default());
        let door = Door::open(desk.clone()).unwrap();
        assert!(Door::open(desk.clone()).is_err(), "nobody else can put up the same door");

        assert_eq!(states(&ask("request-1", "state", "")), [State::Ready]);
        let a = ask("request-2", "task", "Grüße an Åse");
        assert_eq!((a.0.clone(), a.1), (vec![(State::Heard, "".into()), (State::Answered, "You said Grüße an Åse.".into())], true));
        // The same one again, one that is old, and one that is no request.
        let again = ask("request-2", "task", "x");
        assert_eq!((states(&again), again.1), (vec![State::Failed], false));
        for l in [r#"{"v":1,"id":"request-3","at":5,"do":"task","text":"x"}"#, "hello", ""] {
            let a = give(l);
            assert_eq!((states(&a), a.1), (vec![State::Failed], false), "{l}");
        }
        assert_eq!(desk.tasks.load(SeqCst), 1);

        // While one waits for him, others hear that she is busy, and one can stop it.
        let waits = std::thread::spawn(|| ask("request-4", "task", "wait"));
        while desk.state() != State::Busy {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(states(&ask("request-5", "task", "x")), [State::Busy]);
        assert_eq!(states(&ask("request-6", "state", "")), [State::Busy]);
        assert_eq!(states(&ask("request-7", "stop", "")), [State::Stopped]);
        let w = waits.join().unwrap();
        assert_eq!(states(&w), [State::Heard, State::Asks, State::Stopped], "{w:?}");

        // Somebody who comes and says nothing is sent away after a while, also when that takes all places.
        let silent: Vec<Pipe> = (0..pipe::PLACES).map(|_| pipe::knock(DOOR, |_| true, "").unwrap()).collect();
        std::thread::sleep(Duration::from_millis(WAIT_MS + 300));
        assert_eq!(states(&ask("request-8", "state", "")), [State::Ready]);
        drop(silent);

        door.set(false);
        assert_eq!(states(&ask("request-9", "task", "x")), [State::Off]);
        door.set(true);
        assert_eq!((states(&ask("request-10", "state", "")), desk.tasks.load(SeqCst)), (vec![State::Ready], 2));
    }
}
