//! touches: nothing
//! `talk-it-done-desktop mcp`: Claude Code starts this and talks to it, one line of JSON at a time. It looks at nothing and
//! presses nothing by itself. It only carries wishes to the app that runs, and answers back.
use crate::guest::{DOOR, OFF};
use crate::win::now_ms;
use crate::win::pipe::{self, Came, Lines, Pipe};
use line_core::guest::{answer, Back, Line, Talk, Todo, Wish};
use serde_json::Value;
use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

/// An answer can carry a picture.
const LONGEST_ANSWER: usize = 32 << 20;
const UNCLEAR: &str = "The app ended this in the same moment. I can't tell whether anything was done, so look before you go on.";

pub fn run() {
    let (tx, lines) = channel();
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(l).is_err() {
                return;
            }
        }
    });
    let talk = Talk { version: env!("CARGO_PKG_VERSION"), ..Default::default() };
    Mcp { lines, talk, who: format!("{}-{}", std::process::id(), now_ms()), waiting: VecDeque::new(), app: None }.run()
}

struct Mcp {
    lines: Receiver<String>,
    talk: Talk,
    who: String,
    /// Calls that came while another one was at work. They go one after the other: there is one mouse.
    waiting: VecDeque<(Value, Wish)>,
    /// The visit that goes on.
    app: Option<(Arc<Pipe>, Lines)>,
}
impl Mcp {
    /// Until the one who started this closes its side.
    fn run(mut self) {
        loop {
            while let Some((id, wish)) = self.waiting.pop_front() {
                let Ok(back) = self.carry(&id, wish) else { return };
                back.into_iter().for_each(|b| print(&answer(id.clone(), &b)));
            }
            let Ok(l) = self.lines.recv() else { return };
            self.heard(&l);
        }
    }
    /// The number of a call that nobody waits for any more.
    fn heard(&mut self, l: &str) -> Option<Value> {
        match self.talk.heard(l) {
            Todo::Nothing => {}
            Todo::Say(v) => print(&v),
            Todo::Call { id, wish } => self.waiting.push_back((id, wish)),
            Todo::Cancel(id) => {
                self.waiting.retain(|w| w.0 != id);
                return Some(id);
            }
        }
        None
    }
    /// Nothing: it was called off. An error: the one who started this is gone.
    fn carry(&mut self, id: &Value, wish: Wish) -> Result<Option<Back>, ()> {
        let bad = |text: &str| Ok(Some(Back { text: text.into(), bad: true, ..Default::default() }));
        // Why the last visit ended may still lie in the pipe. Then that comes first, and this wish isn't done.
        match self.app.as_mut().map(|a| a.1.next(0)) {
            None | Some(Came::Nothing) => {}
            Some(Came::Gone) => self.app = None,
            Some(Came::Line(l)) => {
                self.app = None;
                let why = serde_json::from_str::<Back>(&l).map(|b| b.text).unwrap_or_default();
                return bad(&format!("Nothing was done with this call. {why}"));
            }
        }
        if self.app.is_none() {
            match pipe::knock(DOOR, |s| s.claude_code, OFF) {
                Ok(p) => {
                    let p = Arc::new(p);
                    self.app = Some((p.clone(), Lines::new(p, LONGEST_ANSWER)));
                }
                Err((_, why)) => return bad(&format!("Nothing was done: {why}")),
            }
        }
        let l = Line { v: 1, who: self.who.clone(), name: self.talk.name.clone(), wish };
        if let Some((pipe, _)) = &self.app {
            pipe.write(&(serde_json::to_string(&l).unwrap_or_default() + "\n"));
        }
        loop {
            match self.app.as_mut().map(|a| a.1.next(20)).unwrap_or(Came::Gone) {
                Came::Nothing => {}
                Came::Line(l) => {
                    let Ok(b) = serde_json::from_str::<Back>(&l) else { return bad(UNCLEAR) };
                    if b.over {
                        self.app = None;
                    }
                    return Ok(Some(b));
                }
                Came::Gone => {
                    self.app = None;
                    return bad(UNCLEAR);
                }
            }
            loop {
                match self.lines.try_recv() {
                    Ok(l) => {
                        if self.heard(&l).as_ref() == Some(id) {
                            // With the pipe closed the app stops what it is doing.
                            self.app = None;
                            return Ok(None);
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(_) => return Err(()),
                }
            }
        }
    }
}

fn print(v: &Value) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{v}").and_then(|_| o.flush());
}
