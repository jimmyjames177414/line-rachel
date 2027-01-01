//! touches: nothing
//! Another program works on the PC through this app, such as Claude Code. This is the app's side: a door of its own, and the one
//! who came through it. It stands where the AI stands otherwise, so what it wants goes through the same rules. The other side is
//! `mcp`, and what the two say to each other stands in `line_core::guest`.
use crate::win::now_ms;
use crate::win::pipe::{self, Came, Lines, Pipe};
use crate::win::stop::Stops;
use line_core::echo::State;
use line_core::guest::{called, line, Back, Wish, LONGEST_LINE};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, Sender, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const DOOR: &str = "claude";
pub const OFF: &str = "The person has not let other programs use this PC. They can do that in the menu of the Talk It Done Desktop icon by the clock: \"Let Claude Code use this PC\".";
/// The first wish has to be there this soon after somebody came.
const WAIT_MS: u64 = 3000;
/// So long it may think until its next wish. Meanwhile it is in nobody's way: he, a raised hand and the Echo go first.
const IDLE_MS: u64 = 120_000;
/// After this much of it the panel goes away.
const REST_MS: u64 = 3000;

/// So many wishes may wait. `mcp` sends the next one only when it has the answer to the last.
const MOST_WISHES: usize = 4;
pub const JUST_STOPPED: &str = "Nothing was done: the person has just said no, or stopped you. Ask them in your own words before you try again.";

/// It is here and thinks. Nothing is at work on the PC.
pub static THINKS: AtomicBool = AtomicBool::new(false);

/// What the app does for it. Every call comes on a thread of its own.
pub trait Host: Send + Sync {
    /// False: the app was held up, and nobody took it in.
    fn visit(&self, g: Guest) -> bool;
    /// It went away in the middle of something. `n`: the number its visit got, or 0.
    fn gone(&self, n: u64);
}

/// What the thread at the door and the one that works know of each other.
#[derive(Default)]
struct Both {
    /// The visit has ended here. Held while it is stopped from the door, so that this can't hit a task that came after it.
    over: Mutex<bool>,
    left: AtomicBool,
    number: AtomicU64,
}

pub struct Guest {
    pub name: String,
    /// Which program it is, as far as Windows can tell.
    pub who: Option<(u32, u64)>,
    /// What it wants right now, for the panel.
    pub why: String,
    /// The wish it came with.
    first: Option<Wish>,
    wishes: Receiver<Wish>,
    out: Sender<Back>,
    /// It waits for an answer.
    waits: bool,
    both: Arc<Both>,
}
impl Guest {
    fn answer(&mut self, text: &str, picture: Option<String>, bad: bool, over: bool) {
        self.waits = false;
        let _ = self.out.send(Back { text: text.into(), picture, bad, over });
    }
    /// It comes in, and its visit has this number.
    pub fn comes_in(&self, n: u64) {
        self.both.number.store(n, SeqCst);
    }
    /// It can't come in now.
    pub fn refuse(self, why: &str) {
        self.end(why, true, true);
    }
    /// Gives it what its last wish brought, and waits for the next one. Nothing: it is gone, or it wants nothing more.
    /// `rest` is called once when it takes its time.
    pub fn ask(&mut self, text: &str, picture: Option<String>, stops: &Stops, rest: impl FnOnce()) -> Result<String, String> {
        if self.both.left.load(SeqCst) {
            return Ok(String::new());
        }
        if let Some(w) = self.first.take() {
            if !w.by_number() {
                return Ok(w.reply);
            }
            self.answer(&format!("Nothing was done: the numbers you used are from an older list. Use these.\n{text}"), picture, true, false);
        } else {
            self.answer(text, picture, false, false);
        }
        // Until it wants something, Esc belongs to the window he works in.
        stops.disarm();
        THINKS.store(true, SeqCst);
        let (from, mut rest) = (now_ms(), Some(rest));
        let next = loop {
            if stops.stopped() {
                break Err("it was stopped".into());
            }
            match self.wishes.recv_timeout(Duration::from_millis(20)) {
                Ok(w) => {
                    stops.rearm();
                    (self.why, self.waits) = (w.why, true);
                    break Ok(w.reply);
                }
                Err(RecvTimeoutError::Timeout) if now_ms() - from < IDLE_MS => {}
                Err(_) => break Ok(String::new()),
            }
            if now_ms() - from > REST_MS {
                rest.take().into_iter().for_each(|r| r());
            }
        };
        THINKS.store(false, SeqCst);
        next
    }
    /// The visit is over. When it waits for an answer it gets this one. When not, it finds it with its next wish, but only when
    /// he ended the visit: that it must know.
    pub fn end(mut self, text: &str, bad: bool, he_did: bool) {
        *self.both.over.lock().unwrap_or_else(|e| e.into_inner()) = true;
        if self.waits || he_did {
            self.answer(text, None, bad, true);
        }
    }
}

pub fn why_not(s: State) -> &'static str {
    match s {
        State::Off => OFF,
        State::Locked => "Nothing was done: the PC is locked.",
        _ => "Nothing was done: the person or another program is using the app right now. Try again in a moment.",
    }
}

/// Once open it stays until the app ends. Switched off it says so and lets nobody in.
pub struct Door(Arc<AtomicBool>);
impl Door {
    pub fn open(host: Arc<dyn Host>) -> Result<Self, String> {
        let on = Arc::new(AtomicBool::new(true));
        let open = on.clone();
        pipe::open(DOOR, move |p| serve(p, &*host, &open)).map_err(|e| format!("the door for Claude Code doesn't open: {e}"))?;
        Ok(Door(on))
    }
    pub fn set(&self, on: bool) {
        self.0.store(on, SeqCst);
    }
}

fn put(pipe: &Pipe, b: &Back) {
    pipe.write(&(serde_json::to_string(b).unwrap_or_default() + "\n"));
}
/// One visit. Only this thread reads and writes, so a program that doesn't listen holds up nobody else.
fn serve(pipe: Arc<Pipe>, host: &dyn Host, on: &AtomicBool) {
    let no = |text: &str| put(&pipe, &Back { text: text.into(), bad: true, over: true, ..Default::default() });
    let mut lines = Lines::new(pipe.clone(), LONGEST_LINE);
    let Came::Line(l) = lines.next(WAIT_MS) else { return };
    let Some(l) = line(&l) else { return no("Nothing was done: this app is of another version. Start Claude Code again.") };
    if !on.load(SeqCst) {
        return no(OFF);
    }
    let ((wish, wishes), (out, outs), both) = (sync_channel(MOST_WISHES), channel(), Arc::new(Both::default()));
    let guest = Guest { name: called(&l.name), who: pipe.whose(), why: l.wish.why.clone(), first: Some(l.wish), wishes, out, waits: true, both: both.clone() };
    if !host.visit(guest) {
        return no(why_not(State::Busy));
    }
    loop {
        match outs.try_recv() {
            Ok(b) => {
                put(&pipe, &b);
                if b.over {
                    return;
                }
                continue;
            }
            Err(TryRecvError::Disconnected) => return,
            Err(TryRecvError::Empty) => {}
        }
        let fine = match lines.next(10) {
            Came::Nothing => true,
            // When the visit has just ended, why it did is on its way.
            Came::Line(l) => line(&l).is_some_and(|l| !matches!(wish.try_send(l.wish), Err(TrySendError::Full(_)))),
            Came::Gone => false,
        };
        if !fine {
            if let Ok(false) = both.over.lock().as_deref() {
                both.left.store(true, SeqCst);
                host.gone(both.number.load(SeqCst));
            }
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::pipe::knock;

    struct Desk(Mutex<Sender<Guest>>, Mutex<Sender<u64>>);
    impl Host for Desk {
        fn visit(&self, g: Guest) -> bool {
            self.0.lock().unwrap().send(g).is_ok()
        }
        fn gone(&self, n: u64) {
            self.1.lock().unwrap().send(n).unwrap();
        }
    }
    #[test]
    fn who_leaves_or_floods_is_let_go_and_who_was_refused_ends_nothing() {
        let ((came, guests), (left, gone)) = (channel(), channel());
        let host = Desk(Mutex::new(came), Mutex::new(left));
        pipe::open("guest", move |p| serve(p, &host, &AtomicBool::new(true))).unwrap();
        let come = || knock("guest", |_| true, "").unwrap();
        let wish = "{\"v\":1,\"name\":\"claude-code\",\"wish\":{\"why\":\"x\",\"reply\":\"{}\"}}\n";
        let within = Duration::from_secs(3);

        let p = come();
        p.write(wish);
        let g = guests.recv_timeout(within).unwrap();
        assert_eq!((g.name.as_str(), g.who.map(|w| w.0)), ("Claude Code", Some(std::process::id())));
        g.comes_in(7);
        drop(p);
        assert_eq!(gone.recv_timeout(within), Ok(7));
        assert!(g.both.left.load(SeqCst));

        let p = come();
        p.write(wish);
        let g = guests.recv_timeout(within).unwrap();
        g.comes_in(8);
        (0..10).for_each(|_| p.write(wish));
        assert_eq!(gone.recv_timeout(within), Ok(8), "too many wishes at once");

        let p = come();
        p.write(wish);
        let g = guests.recv_timeout(within).unwrap();
        g.comes_in(9);
        g.refuse("not now");
        drop(p);
        assert!(gone.recv_timeout(Duration::from_millis(500)).is_err(), "his own task may run by then");
    }
}
