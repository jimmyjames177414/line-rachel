//! touches: programs
//! The app while it runs: the talk key, the microphone, one task at a time.
use crate::caller::{Called, Caller};
use crate::guest::{self, Guest, Host, THINKS};
use crate::lookout::{Lookout, Seen};
use crate::pc::{first_up, For, Pc, ASKING, FAR, THINKING};
use crate::releases::{self, Releases};
use crate::settings::{self, Settings};
use crate::win::camera;
use crate::win::door::{say_state, Desk, Door, Reply};
use crate::win::keys::{self, Talk};
use crate::win::mic::{self, Ear};
use crate::win::paint::Line;
use crate::win::sound::{self, Beat, Tone};
use crate::win::speak::{talking, Mouth};
use crate::win::stop::Stops;
use crate::win::tray::{only_copy, Pick, Tray};
use crate::win::{grip, now_ms, system, typebox};
use line_core::called::{after, Call, Now};
use line_core::commands::wants_to_be_shown;
use line_core::echo::State;
use line_core::proof::Outcome;
use line_core::raise::{Hand, LONGEST_MS};
use line_core::session::{Ending, Session};
use line_core::world::{Human, Mood};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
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
    /// The last one that came from another room, and the last one of another program.
    far: AtomicU64,
    guest: AtomicU64,
    /// Goes up when a yes that another program got no longer counts: he switched that off, or the PC was locked.
    yes: AtomicU64,
    /// Until then no other program may come, because he has just stopped one or said no.
    quiet: AtomicU64,
}
impl Tickets {
    fn next(&self) -> u64 {
        self.given.fetch_add(1, SeqCst) + 1
    }
    fn next_far(&self) -> u64 {
        let n = self.next();
        self.far.store(n, SeqCst);
        n
    }
    fn next_guest(&self) -> u64 {
        let n = self.next();
        self.guest.store(n, SeqCst);
        n
    }
    /// What runs or waits came from another room.
    fn is_far(&self) -> bool {
        self.busy() && self.far.load(SeqCst) == self.given.load(SeqCst)
    }
    /// It is the visit of another program.
    fn is_guest(&self) -> bool {
        self.busy() && self.guest.load(SeqCst) == self.given.load(SeqCst)
    }
    /// Somebody is at work. Another program that only thinks is in nobody's way: whoever comes now ends its visit.
    fn at_work(&self) -> bool {
        self.busy() && !(self.is_guest() && THINKS.load(SeqCst))
    }
    fn drop_all(&self) {
        // Two may do this at once. The number never goes back.
        self.off.fetch_max(self.given.load(SeqCst), SeqCst);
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

enum Work {
    /// What he said or typed.
    His(String),
    /// What came from another room. The answers go back there.
    Echo(String, Reply),
    /// Another program wants to look and to work here for a while.
    Visit(Guest),
}
type Task = (u64, Work);

/// He is using the app right now without a task: the microphone or the box to type in is open.
static IN_USE: AtomicBool = AtomicBool::new(false);

/// Somebody at a door, handed to the loop that gives out all tasks. Whoever sets `taken` first has it: that loop, or the one
/// who waited in vain for it.
struct Knock {
    work: Work,
    taken: Arc<AtomicBool>,
}
struct Room {
    tickets: Arc<Tickets>,
    stops: Arc<Stops>,
    knocks: Mutex<Sender<Knock>>,
}
/// After a no or a stop, other programs leave him alone for so long. Otherwise one that asks again at once would keep the talk
/// key from him.
const QUIET_MS: u64 = 10_000;
/// So long the loop may be held up. After that it counts as busy.
const KNOCK_MS: u64 = 2000;
/// Is there room for somebody at a door? In this order: a shut door says nothing about the PC.
fn may_come(open: bool, locked: bool, busy: bool) -> State {
    match (open, locked, busy) {
        (false, ..) => State::Off,
        (_, true, _) => State::Locked,
        (.., true) => State::Busy,
        _ => State::Ready,
    }
}
/// When Windows doesn't tell, it counts as locked: nobody else should do anything then.
fn locked() -> bool {
    camera::locked() != Some(false)
}
fn halt(tickets: &Tickets, stops: &Stops) {
    if tickets.busy() {
        tickets.drop_all();
        stops.stop_now();
    }
}
impl Room {
    /// False: the loop was held up, and nobody took it.
    fn hand_in(&self, work: Work) -> bool {
        let taken = Arc::new(AtomicBool::new(false));
        let sent = self.knocks.lock().is_ok_and(|k| k.send(Knock { work, taken: taken.clone() }).is_ok());
        let end = now_ms() + KNOCK_MS;
        while sent && now_ms() < end {
            if taken.load(SeqCst) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        taken.swap(true, SeqCst)
    }
}
impl Host for Room {
    fn visit(&self, g: Guest) -> bool {
        self.hand_in(Work::Visit(g))
    }
    fn gone(&self, n: u64) {
        // Without a number it hasn't begun, and then it doesn't.
        if n > 0 {
            self.tickets.off.fetch_max(n, SeqCst);
            self.stops.stop_now();
        }
    }
}
impl Desk for Room {
    fn state(&self) -> State {
        may_come(true, locked(), self.tickets.at_work() || IN_USE.load(SeqCst))
    }
    fn stop(&self) -> State {
        if !self.tickets.busy() {
            return State::Ready;
        }
        if !self.tickets.is_far() {
            return State::Busy;
        }
        halt(&self.tickets, &self.stops);
        State::Stopped
    }
    fn task(&self, text: String, to: Reply) -> bool {
        self.hand_in(Work::Echo(text, to))
    }
}

/// One task for another room. Nobody there sees the screen.
fn far(session: &mut Session, pc: &mut Pc, task: &str, to: Reply) -> Ending {
    if wants_to_be_shown(task) {
        to.send(State::Failed, "I can only show that at the PC.");
        return Ending::CannotDo;
    }
    pc.answer_to(Some(For::Echo(to.clone())));
    let end = session.run(pc, task);
    match &end {
        Ending::Stopped if locked() => to.send(State::Locked, "The PC was locked, so I stopped."),
        Ending::Stopped if pc.stops.taken() => to.send(State::Stopped, "Somebody is using the PC, so I stopped."),
        Ending::Stopped => to.send(State::Stopped, "Stopped."),
        Ending::Shown => to.send(State::Answered, "I showed it on the screen of the PC."),
        _ => to.send(State::of(&end), pc.said()),
    }
    pc.answer_to(None);
    end
}

/// Another program looks and works here until it has enough, he wants the PC, or something ends it. `alive`: nobody came who
/// goes first.
fn visit(session: &mut Session, pc: &mut Pc, g: Guest, same: bool, alive: impl Fn() -> bool) -> Ending {
    pc.answer_to(Some(For::Program(g)));
    let (end, steps) = session.visit(pc, same);
    const ASK_HIM: &str = "Ask them before you go on.";
    let (words, bad) = match &end {
        Ending::Stopped if locked() => (format!("The PC was locked, so this stopped. {steps}"), true),
        Ending::Stopped if pc.stops.taken() => (format!("The person took the mouse or the keys, so this stopped. {steps}{ASK_HIM}"), true),
        Ending::Stopped if !alive() => (format!("The person or another program uses the app now, so this ended. {steps}Look again before you go on."), true),
        Ending::Stopped => (format!("The person stopped this. {steps}{ASK_HIM}"), true),
        Ending::SaidNo => (format!("The person said no, or nobody was there to answer. {steps}Ask them in your own words before you try it again or in another way."), true),
        Ending::Checked(Outcome::Done | Outcome::AlreadySo | Outcome::Unsure(_)) => (pc.said().into(), false),
        Ending::Checked(_) => (pc.said().into(), true),
        _ => (format!("{steps}{}", pc.said()), true),
    };
    if let Some(For::Program(g)) = pc.answer_to(None) {
        g.end(words.trim(), bad, end == Ending::Stopped);
    }
    end
}

/// What opened the microphone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    Key,
    Hand,
    Name,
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
/// Somebody wants to talk without touching anything: a hand went up, or her name was said. `at`: when.
fn opens(at: u64, now: u64, open: Option<By>, busy: bool, taken: impl FnOnce() -> Option<String>) -> Act {
    // One from a while ago, when he was typing into the box, would stop the task he gave there.
    if now.saturating_sub(at) > STALE_MS || open.is_some() || busy {
        return Act::Nothing;
    }
    taken().map(Act::Leave).unwrap_or(Act::Listen)
}
/// He has finished. A call may have begun in the meantime.
fn closes(taken: impl FnOnce() -> Option<String>) -> Act {
    taken().map(|p| Act::Forget(format!("{p} is using the microphone, too."))).unwrap_or(Act::Finish)
}
/// What a hand in front of the camera changes. While a task is at work it changes nothing, and so never stops one or answers
/// its question: that takes the key.
fn by_hand(e: &Seen, now: u64, open: Option<By>, busy: bool, taken: impl FnOnce() -> Option<String>) -> Act {
    match e {
        Seen::Hand(Hand::Up, at) => opens(*at, now, open, busy, taken),
        Seen::Hand(Hand::Down, _) if open == Some(By::Hand) => closes(taken),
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

/// Somebody said her name. The sound comes from the one who heard it, and this ends by itself when he has finished. An empty
/// text: nothing is to be done, and he was told why if there was something to tell.
fn called(ears: Ears, line: Line, on: Arc<AtomicBool>, sound: Receiver<Vec<f32>>, tone: bool) -> JoinHandle<Result<String, String>> {
    const HINT: &str = "Stop talking when you are done";
    let nothing = || Ok(String::new());
    std::thread::spawn(move || {
        let ear = ears.wait().as_ref().map_err(Clone::clone)?;
        let (mut h, mut call, mut sure, mut last) = (ear.listen(), Call::new(now_ms()), false, String::new());
        while on.load(SeqCst) {
            match sound.recv_timeout(Duration::from_millis(100)) {
                Ok(f) => h.sound(&f),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    if sure {
                        line.show(Mood::Unsure, "The microphone is off, so I stopped listening. I did nothing.", "");
                    }
                    return nothing();
                }
            }
            sound.try_iter().for_each(|f| h.sound(&f));
            let heard = h.words();
            match call.look(now_ms(), &heard) {
                Now::Unsure => {}
                Now::Listen => {
                    let words = after(&heard).unwrap_or_default();
                    if !std::mem::replace(&mut sure, true) {
                        line.show(Mood::Listening, &words, HINT);
                        if tone {
                            sound::play(Tone::Listening);
                        }
                    } else if words != last {
                        line.show(Mood::Listening, &words, HINT);
                    }
                    last = words;
                }
                Now::Done => return Ok(after(&h.finish()).unwrap_or_default()),
                Now::Silence => {
                    line.show(Mood::Unsure, "I heard nothing after my name.", "");
                    return nothing();
                }
                Now::Never => {
                    if sure {
                        line.show(Mood::Unsure, "That went on and on, so I did nothing.", "");
                    }
                    return nothing();
                }
            }
        }
        nothing()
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
    // The camera and the microphone: which of them is on all the time.
    let mut open = (false, false);
    let tip = |open: (bool, bool)| {
        let on = match open {
            (true, true) => ". The camera and the microphone are on",
            (true, false) => ". The camera is on",
            (false, true) => ". The microphone is on",
            (false, false) => "",
        };
        format!("Talk It Done Desktop: hold {} to talk, tap it to type{on}", s.talk_key)
    };
    let tray = Tray::start(tip(open), pick_tx);
    let (hand_tx, hands) = channel();
    let lookout = Lookout::start(s.camera.clone(), s.voice_folder(), s.raise_hand, hand_tx);
    let (name_tx, names) = channel();
    let caller = Caller::start(s.voice_folder(), s.hey_rachel, name_tx);
    let (news_tx, versions) = channel();
    let releases = Releases::start(s.new_versions, news_tx);
    let tickets = Arc::new(Tickets::default());
    let (knock_tx, knocks) = channel();
    let room = Arc::new(Room { tickets: tickets.clone(), stops: stops.clone(), knocks: Mutex::new(knock_tx) });
    let (mut door, mut echo) = (None, false);
    let (mut claudes, mut claude) = (None, false);

    let (tasks, inbox) = channel::<Task>();
    {
        let (stops, line, mouth, tickets, s) = (stops.clone(), line.clone(), mouth.clone(), tickets.clone(), s.clone());
        std::thread::spawn(move || {
            let mut pc = Pc::new(&s, stops.clone(), line, mouth);
            let mut session = Session::default();
            // The program that was here last, and whether a yes it got can still count.
            let mut who = (None, 0);
            for (n, work) in inbox {
                let his = matches!(work, Work::His(_));
                session.from_far(matches!(work, Work::Echo(..)));
                // First the signal goes down, then the number is looked at. A stop does it the other way round, so none is lost.
                let end = if stops.arm() && tickets.alive(n) {
                    grip::look(s.let_go);
                    match work {
                        Work::His(task) => session.run(&mut pc, &task),
                        Work::Echo(task, to) => far(&mut session, &mut pc, &task, to),
                        Work::Visit(g) => {
                            let now = (g.who, tickets.yes.load(SeqCst));
                            let same = now.0.is_some() && std::mem::replace(&mut who, now) == now;
                            let end = visit(&mut session, &mut pc, g, same, || tickets.alive(n));
                            if end == Ending::SaidNo || end == Ending::Stopped && tickets.alive(n) {
                                tickets.quiet.store(now_ms() + QUIET_MS, SeqCst);
                            }
                            end
                        }
                    }
                } else {
                    pc.show(Mood::Resting, "Stopped");
                    match work {
                        Work::His(_) => {}
                        Work::Echo(_, to) => to.send(State::Stopped, "Stopped."),
                        Work::Visit(g) => g.end("Nothing was done: the person stopped it.", true, true),
                    }
                    Ending::Stopped
                };
                // A task that a new one replaced says nothing more: by then the talk key has had its own tone.
                if s.speak && his && end == Ending::Stopped && tickets.alive(n) && !stops.taken() {
                    sound::play(Tone::Stopped);
                }
                grip::look(false);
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
    // With a camera or an open microphone it waits until that works, or can't be opened.
    let mut greeted = !s.raise_hand && !s.hey_rachel;
    if greeted {
        tell(Mood::Speaking, &format!("Hold {} and talk, or tap it and type.", s.talk_key), "Esc stops a task");
    }

    let halt = || halt(&tickets, &stops);
    let give = |t: String| {
        if t.trim().is_empty() {
            line.show(Mood::Resting, "", "");
        } else {
            halt();
            let n = tickets.next();
            stops.expect();
            let _ = tasks.send((n, Work::His(t)));
        }
    };
    let write = || {
        line.show(Mood::Resting, "", "");
        IN_USE.store(true, SeqCst);
        let typed = typebox::ask();
        IN_USE.store(false, SeqCst);
        if let Some(t) = typed {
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
    // The words are there.
    let done = |((on, thread), by): (Hearing, By)| {
        on.store(false, SeqCst);
        match thread.join() {
            Ok(Ok(t)) if t.trim().is_empty() => match by {
                // He held it, so he waits for an answer.
                By::Key => tell(Mood::Unsure, &format!("I heard nothing. Hold {} while you talk.", s.talk_key), ""),
                By::Hand => line.show(Mood::Unsure, "I heard nothing. Talk while your hand is up.", ""),
                By::Name => {}
            },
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
    // The program that had the microphone when he raised his hand or said her name, so that he is told once and not at every move
    // in a call.
    let mut left = None;
    // What the camera has to say: mood, words, hint, and whether it is said aloud. It waits until nobody needs the panel.
    let mut news: Option<(Mood, String, String, bool)> = None;
    const ESC: u32 = 0x1B;
    if let Err(e) = grip::watch(vec![key, ESC], stops.clone()) {
        news = Some((Mood::Failed, format!("I can't notice when you take the mouse: {e}. Esc stops me."), String::new(), false));
    }
    if s.from_echo {
        match Door::open(room.clone()) {
            Ok(d) => (door, echo) = (Some(d), true),
            Err(e) => news = Some((Mood::Failed, first_up(&e), String::new(), true)),
        }
    }
    if s.claude_code {
        match guest::Door::open(room.clone()) {
            Ok(d) => (claudes, claude) = (Some(d), true),
            Err(e) => news = Some((Mood::Failed, first_up(&e), String::new(), true)),
        }
    }
    for (what, on) in [(Pick::Hand, s.raise_hand), (Pick::Name, s.hey_rachel), (Pick::Echo, echo), (Pick::Claude, claude), (Pick::Versions, s.new_versions)] {
        tray.mark(what, on);
    }
    // The version he was told about, and whether he waits for an answer because he has just switched it on.
    let (mut offered, mut curious) = (String::new(), false);
    let mut watched = true;
    let mut looked = 0;
    let mut beat = Beat::default();
    loop {
        IN_USE.store(hearing.is_some(), SeqCst);
        if beat.due(THINKING.load(SeqCst) && !FAR.load(SeqCst), now_ms()) && s.speak {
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
                    let kept = Settings::change(|s| s.raise_hand = on);
                    // Off is off, also when it can't be written down.
                    if kept.is_ok() || !on {
                        lookout.set(on);
                        greeted = false;
                    }
                    if let Err(e) = kept {
                        news = Some((Mood::Failed, not_kept(on, &e), String::new(), true));
                    }
                    tray.mark(p, lookout.on());
                }
                Pick::Name => {
                    let on = !caller.on();
                    let kept = Settings::change(|s| s.hey_rachel = on);
                    if kept.is_ok() || !on {
                        caller.set(on);
                        greeted = false;
                    }
                    if let Err(e) = kept {
                        news = Some((Mood::Failed, not_kept(on, &e), String::new(), true));
                    }
                    tray.mark(p, caller.on());
                }
                Pick::Versions => {
                    let on = !releases.on();
                    let kept = Settings::change(|s| s.new_versions = on);
                    if kept.is_ok() || !on {
                        releases.set(on);
                        curious = on;
                    }
                    news = match kept {
                        Err(e) => Some((Mood::Failed, not_kept(on, &e), String::new(), true)),
                        Ok(()) if on => news,
                        Ok(()) => Some((Mood::Speaking, "I don't ask for new versions any more.".into(), String::new(), true)),
                    };
                    tray.mark(p, releases.on());
                }
                Pick::Get => {
                    if system::open_page(releases::PAGE).is_err() {
                        news = Some((Mood::Failed, "The page with the new version didn't open.".into(), releases::PAGE.into(), true));
                    }
                }
                Pick::Echo => {
                    let on = !echo;
                    let opened = match &door {
                        None if on => Door::open(room.clone()).map(|d| door = Some(d)),
                        _ => Ok(()),
                    };
                    let kept = opened.and_then(|_| Settings::change(|s| s.from_echo = on));
                    echo = on && kept.is_ok();
                    door.iter().for_each(|d| d.set(echo));
                    if !echo && tickets.is_far() {
                        halt();
                    }
                    news = Some(match kept {
                        Ok(()) => (Mood::Speaking, if on { "I take requests from your Echo now." } else { "I take no more requests from your Echo." }.into(), String::new(), true),
                        Err(e) => (Mood::Failed, not_kept(on, &e), String::new(), true),
                    });
                    tray.mark(p, echo);
                }
                Pick::Claude => {
                    let on = !claude;
                    let opened = match &claudes {
                        None if on => guest::Door::open(room.clone()).map(|d| claudes = Some(d)),
                        _ => Ok(()),
                    };
                    let kept = opened.and_then(|_| Settings::change(|s| s.claude_code = on));
                    claude = on && kept.is_ok();
                    claudes.iter().for_each(|d| d.set(claude));
                    if !claude {
                        tickets.yes.fetch_add(1, SeqCst);
                        if tickets.is_guest() {
                            halt();
                        }
                    }
                    news = Some(match kept {
                        Ok(()) if on => {
                            (Mood::Speaking, "Claude Code can look at your windows now. Before it does something in one, I ask you.".into(), "Banks and password managers stay hidden".into(), true)
                        }
                        Ok(()) => (Mood::Speaking, "Claude Code can't use this PC any more.".into(), String::new(), true),
                        Err(e) => (Mood::Failed, not_kept(on, &e), String::new(), true),
                    });
                    tray.mark(p, claude);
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
            match by_hand(&e, now_ms(), by, tickets.at_work(), || mic::taken_by(&s.no_call)) {
                Act::Listen => {
                    (left, hand_since) = (None, now_ms());
                    hearing = Some((hear("Lower your hand when you are done"), By::Hand));
                }
                Act::Finish => hearing.take().into_iter().for_each(done),
                Act::Forget(why) => {
                    hearing.take().into_iter().for_each(|h| forget(h.0));
                    line.show(Mood::Unsure, &format!("{why} I did nothing."), "");
                }
                Act::Leave(p) if left.as_ref() != Some(&p) => {
                    line.show(Mood::Unsure, &leave(&p, "to your hand", &s.talk_key), NO_CALL);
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
                open.0 = !n.2.is_empty();
                tray.say(&tip(open));
                news = Some(n);
            }
        }
        if by == Some(By::Name) && hearing.as_ref().is_some_and(|h| h.0 .1.is_finished()) {
            match closes(|| mic::taken_by(&s.no_call)) {
                Act::Forget(why) => {
                    // Without words there is nothing to tell.
                    if hearing.take().and_then(|h| h.0 .1.join().ok()).is_some_and(|t| t.is_ok_and(|t| !t.is_empty())) {
                        line.show(Mood::Unsure, &format!("{why} I did nothing."), "");
                    }
                }
                _ => hearing.take().into_iter().for_each(done),
            }
        }
        if let Ok(c) = names.try_recv() {
            let told = match c {
                Called::Name(sound, at) => {
                    match opens(at, now_ms(), hearing.as_ref().map(|h| h.1), tickets.at_work(), || mic::taken_by(&s.no_call)) {
                        Act::Listen => {
                            left = None;
                            let on = Arc::new(AtomicBool::new(true));
                            hearing = Some(((on.clone(), called(ears.clone(), line.clone(), on, sound, s.speak)), By::Name));
                        }
                        Act::Leave(p) if left.as_ref() != Some(&p) => {
                            line.show(Mood::Unsure, &leave(&p, "for my name", &s.talk_key), NO_CALL);
                            left = Some(p);
                        }
                        _ => {}
                    }
                    None
                }
                Called::Listening => {
                    let hint = "The microphone is on. Its sound stays on this PC";
                    Some((Mood::Speaking, format!("Say \"Hey Rachel\" or hold {}, and talk.", s.talk_key), hint.into(), !std::mem::replace(&mut greeted, true)))
                }
                Called::Trouble(why) => {
                    greeted = true;
                    Some((Mood::Failed, format!("I can't listen for my name: {why}. Hold {} instead.", s.talk_key), String::new(), true))
                }
                Called::Off => Some((Mood::Speaking, "I don't listen for my name any more.".into(), String::new(), true)),
            };
            if let Some(n) = told {
                open.1 = !n.2.is_empty();
                tray.say(&tip(open));
                news = Some(n);
            }
        }
        if let Ok(a) = versions.try_recv() {
            let asked = std::mem::take(&mut curious);
            match a {
                Ok(Some(v)) if asked || v != offered => {
                    tray.offer(&v);
                    let words = format!("There is a newer version of me, {v}. You have {}.", releases::OURS);
                    news = Some((Mood::Speaking, words, format!("Click the icon by the clock: Get version {v}"), true));
                    offered = v;
                }
                Ok(None) if asked => news = Some((Mood::Speaking, format!("You have the newest version, {}. I ask GitHub once a day.", releases::OURS), String::new(), true)),
                Err(e) if asked => news = Some((Mood::Failed, format!("I can't ask for a newer version: {e}. I try again in an hour."), String::new(), true)),
                _ => {}
            }
        }
        if let Some((mood, words, hint, aloud)) = news.take_if(|_| hearing.is_none() && !tickets.at_work()) {
            if aloud {
                tell(mood, &words, &hint);
            } else {
                line.show(mood, &words, &hint);
            }
        }
        if let Ok(k) = knocks.try_recv() {
            if !k.taken.swap(true, SeqCst) {
                // Here, where all tasks are given out, nobody can come in between.
                let open = if matches!(k.work, Work::Visit(_)) { claude } else { echo };
                let n = match (may_come(open, locked(), hearing.is_some() || tickets.at_work()), &k.work) {
                    (State::Ready, Work::Echo(_, to)) => {
                        // There may be another program that only thinks.
                        halt();
                        to.send(State::Heard, "");
                        Ok(tickets.next_far())
                    }
                    (State::Ready, Work::Visit(_)) if now_ms() < tickets.quiet.load(SeqCst) => Err((State::Busy, guest::JUST_STOPPED)),
                    (State::Ready, Work::Visit(g)) => {
                        halt();
                        let n = tickets.next_guest();
                        g.comes_in(n);
                        Ok(n)
                    }
                    (s, _) => Err((s, guest::why_not(s))),
                };
                match (n, k.work) {
                    (Ok(n), work) => {
                        stops.expect();
                        let _ = tasks.send((n, work));
                    }
                    (Err((s, _)), Work::Echo(_, to)) => say_state(&to, s),
                    (Err((_, why)), Work::Visit(g)) => g.refuse(why),
                    (Err(_), Work::His(_)) => {}
                }
            }
        }
        if now_ms().saturating_sub(looked) > 1000 {
            looked = now_ms();
            if (claude || tickets.is_far()) && locked() {
                tickets.yes.fetch_add(1, SeqCst);
                if tickets.is_far() || tickets.is_guest() {
                    halt();
                }
            }
        }
        match talk.recv_timeout(Duration::from_millis(60)) {
            Ok(Talk::Down) => {
                // While a question is open the key means yes. `may_i` watches it.
                if ASKING.load(SeqCst) {
                    continue;
                }
                let h = match hearing.take() {
                    // With a hand up she listens already. From here on the key says how long.
                    Some((h, By::Key | By::Hand)) => h,
                    // After her name she decides by herself when he is done. So this begins anew, and a tap ends it.
                    Some((h, By::Name)) => {
                        forget(h);
                        hear("")
                    }
                    None => hear(""),
                };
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
                done((h, By::Key));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
    }
    stops.stop_now();
    line.close();
    Ok(())
}

const NO_CALL: &str = "Not a call? Add it to \"no_call\" in the settings";
/// `what`: what she doesn't listen to, or for.
fn leave(program: &str, what: &str, key: &str) -> String {
    format!("{program} is using the microphone, so I don't listen {what}. Hold {key} instead.")
}
fn not_kept(on: bool, why: &str) -> String {
    if on {
        format!("I can't switch that on: {why}")
    } else {
        format!("It is off, but only until I am started again: {why}")
    }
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
        // Her name opens the microphone in the same cases, and never while the hand or the key has it.
        assert_eq!(opens(5000, 5060, None, false, free), Act::Listen);
        assert_eq!(opens(5000, 5060, None, false, call), Act::Leave("ms-teams".into()));
        for (open, busy, now) in [(None, true, 5060), (Some(By::Hand), false, 5060), (Some(By::Key), false, 5060), (Some(By::Name), false, 5060), (None, false, 9000)] {
            assert_eq!(opens(5000, now, open, busy, free), Act::Nothing);
        }
        for e in [&up, &down, &long, &Seen::Lost] {
            assert_eq!(by_hand(e, Some(By::Name), false, free), Act::Nothing);
        }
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
    #[test]
    fn another_room_stops_only_its_own() {
        let t = Tickets::default();
        assert!(!t.is_far(), "nothing runs");
        t.next_far();
        assert!(t.is_far());
        // He gives one at the PC, and that replaces it.
        t.drop_all();
        let mine = t.next();
        assert!(!t.is_far() && t.alive(mine));
        t.end();
        t.end();
        assert!(!t.is_far());
        t.next_far();
        t.end();
        assert!(!t.is_far(), "it is over");
    }
    #[test]
    fn who_may_come() {
        for locked in [true, false] {
            for busy in [true, false] {
                assert_eq!(may_come(false, locked, busy), State::Off);
            }
            assert_eq!(may_come(true, true, locked), State::Locked);
        }
        assert_eq!((may_come(true, false, true), may_come(true, false, false)), (State::Busy, State::Ready));
    }
}
