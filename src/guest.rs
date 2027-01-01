//! touches: nothing
//! Another program works on the PC through this app, such as Claude Code. This is the app's side: a door of its own, and the one
//! who came through it. It stands where the AI stands otherwise, so what it wants goes through the same rules. The other side is
//! `mcp`, and what the two say to each other stands in `line_core::guest`.
use crate::win::now_ms;
use crate::win::pipe::{self, Came, Lines, Pipe};
use crate::win::stop::Stops;
use line_core::echo::State;
use line_core::guest::{called, line, Back, Wish, LONGEST_LINE};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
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

/// It is here and thinks. Nothing is at work on the PC.
pub static THINKS: AtomicBool = AtomicBool::new(false);

/// What the app does for it. Every call comes on a thread of its own.
pub trait Host: Send + Sync {
    /// False: the app was held up, and nobody took it in.
    fn visit(&self, g: Guest) -> bool;
    /// It went away in the middle of something.
    fn gone(&self);
}

pub struct Guest {
    pub name: String,
    /// The same as long as it is the same program.
    pub who: String,
    /// What it wants right now, for the panel.
    pub why: String,
    /// The wish it came with.
    first: Option<Wish>,
    wishes: Receiver<Wish>,
    out: Sender<Back>,
    /// It waits for an answer.
    waits: bool,
    over: Arc<Mutex<bool>>,
}
impl Guest {
    fn answer(&mut self, text: &str, picture: Option<String>, bad: bool, over: bool) {
        self.waits = false;
        let _ = self.out.send(Back { text: text.into(), picture, bad, over });
    }
    /// It can't come in now. Why.
    pub fn refuse(mut self, s: State) {
        self.answer(why_not(s), None, true, true);
    }
    /// Gives it what its last wish brought, and waits for the next one. Nothing: it is gone, or it wants nothing more.
    /// `rest` is called once when it takes its time.
    pub fn ask(&mut self, text: &str, picture: Option<String>, stops: &Stops, rest: impl FnOnce()) -> Result<String, String> {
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
        *self.over.lock().unwrap_or_else(|e| e.into_inner()) = true;
        if self.waits || he_did {
            self.answer(text, None, bad, true);
        }
    }
}

fn why_not(s: State) -> &'static str {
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
    let ((wish, wishes), (out, outs), over) = (channel(), channel(), Arc::new(Mutex::new(false)));
    let who = l.who;
    let guest = Guest { name: called(&l.name), who: who.clone(), why: l.wish.why.clone(), first: Some(l.wish), wishes, out, waits: true, over: over.clone() };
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
        match lines.next(10) {
            Came::Nothing => {}
            Came::Line(l) => match line(&l).filter(|l| l.who == who) {
                Some(l) => drop(wish.send(l.wish)),
                None => no("Nothing was done: I can't read that."),
            },
            Came::Gone => {
                // Held until it is stopped, so that this can't hit a task that came after it.
                if let Ok(false) = over.lock().as_deref() {
                    host.gone();
                }
                return;
            }
        }
    }
}
