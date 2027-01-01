//! touches: windows, requests
//! The door for requests from another room. It is a named pipe that only this Windows user can open, and only from this PC:
//! nothing is on the network. `talk-it-done-desktop from-echo` is the other side of it. One line comes in, and lines go back
//! until one of them is the last. What may come in stands in `line_core::echo`, and there is no "yes" among it.
use super::eyes::path_of;
use super::tray::{app_runs, PRACTICE};
use super::{text, wide, Owned};
use crate::settings::Settings;
use line_core::echo::{self, back, Back, Before, State, Wish, LONGEST_LINE};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::core::PWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::*;
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// So many can be at the door at once. A task keeps its place until it is over, and "stop" needs one beside it.
const PLACES: u32 = 8;
const ROOM: u32 = 64 * 1024;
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

struct Pipe(Owned);
impl Pipe {
    fn write(&self, line: &str) {
        unsafe {
            let _ = WriteFile(self.0 .0, Some(line.as_bytes()), None, None);
        }
    }
    /// Something has come, or the other side is gone: a read comes back at once.
    fn waits_for(&self, ms: u64) -> bool {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            let mut there = 0u32;
            if unsafe { PeekNamedPipe(self.0 .0, None, 0, None, Some(&mut there), None) }.is_err() || there > 0 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }
    /// The first line that comes in. Somebody who says nothing holds up nobody.
    fn line(&self) -> Option<String> {
        let mut all = vec![];
        while self.waits_for(WAIT_MS) {
            all.extend(self.read()?);
            if let Some(n) = all.iter().position(|b| *b == b'\n') {
                return String::from_utf8(all[..n].to_vec()).ok();
            }
            if all.len() > LONGEST_LINE {
                return None;
            }
        }
        None
    }
    fn read(&self) -> Option<Vec<u8>> {
        let (mut b, mut n) = (vec![0u8; 4096], 0u32);
        unsafe { ReadFile(self.0 .0, Some(&mut b), Some(&mut n), None) }.ok()?;
        b.truncate(n as usize);
        (n > 0).then_some(b)
    }
}

/// This Windows user, as Windows writes it: "S-1-5-21-...".
fn me() -> windows::core::Result<String> {
    unsafe {
        let mut t = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t)?;
        let t = Owned(t);
        // Words of eight bytes, because a pointer stands at the beginning.
        let (mut b, mut n) = ([0u64; 64], 0u32);
        GetTokenInformation(t.0, TokenUser, Some(b.as_mut_ptr() as *mut _), std::mem::size_of_val(&b) as u32, &mut n)?;
        let mut s = PWSTR::null();
        ConvertSidToStringSidW((*(b.as_ptr() as *const TOKEN_USER)).User.Sid, &mut s)?;
        let name = s.to_string();
        LocalFree(Some(HLOCAL(s.0 as *mut _)));
        Ok(name?)
    }
}
fn name(user: &str) -> String {
    format!("\\\\.\\pipe\\talk-it-done-desktop-echo-{user}{PRACTICE}")
}

/// One place at the door. `first`: nobody else may have a door of this name already.
fn place(user: &str, first: bool) -> windows::core::Result<Pipe> {
    unsafe {
        let mut d = PSECURITY_DESCRIPTOR::default();
        // Nothing is inherited, and this user is the only one on the list.
        ConvertStringSecurityDescriptorToSecurityDescriptorW(wide(&format!("D:P(A;;GA;;;{user})")).ptr(), SDDL_REVISION_1, &mut d, None)?;
        let a = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: d.0, bInheritHandle: false.into() };
        let how = if first { PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE } else { PIPE_ACCESS_DUPLEX };
        let h = CreateNamedPipeW(wide(&name(user)).ptr(), how, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, PLACES, ROOM, ROOM, 0, Some(&a));
        let e = windows::core::Error::from_thread();
        LocalFree(Some(HLOCAL(d.0)));
        if h.is_invalid() {
            return Err(e);
        }
        Ok(Pipe(Owned(h)))
    }
}

/// Once open it stays until the app ends. Switched off it answers "off" and does nothing.
pub struct Door(Arc<AtomicBool>);
impl Door {
    pub fn open(desk: Arc<dyn Desk>) -> Result<Self, String> {
        let said = |e: windows::core::Error| format!("the door for the Echo doesn't open: {}", e.message());
        let user = me().map_err(said)?;
        let mut next = place(&user, true).map_err(said)?;
        let on = Arc::new(AtomicBool::new(true));
        let (open, before) = (on.clone(), Arc::new(Mutex::new(Before::default())));
        std::thread::spawn(move || loop {
            let came = match unsafe { ConnectNamedPipe(next.0 .0, None) } {
                Ok(()) => true,
                // Somebody was quicker than this call. One who is gone again leaves nothing to do.
                Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
            };
            if came {
                let (here, desk, on, before) = (Arc::new(next), desk.clone(), open.clone(), before.clone());
                std::thread::spawn(move || serve(here, &*desk, &on, &before));
            }
            // All places may be taken. Then the next one has to wait, and not the one who is here.
            next = loop {
                match place(&user, false) {
                    Ok(p) => break p,
                    Err(_) => std::thread::sleep(Duration::from_millis(200)),
                }
            };
        });
        Ok(Door(on))
    }
    pub fn set(&self, on: bool) {
        self.0.store(on, SeqCst);
    }
}

fn serve(pipe: Arc<Pipe>, desk: &dyn Desk, on: &AtomicBool, before: &Mutex<Before>) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let line = pipe.line().unwrap_or_default();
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
    let pipe = match knock() {
        Ok(p) => p,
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
    let (mut all, mut last, mut taken) = (vec![], false, false);
    while let Some(b) = pipe.read() {
        all.extend(b);
        while let Some(n) = all.iter().position(|b| *b == b'\n') {
            let l = String::from_utf8_lossy(&all.drain(..=n).collect::<Vec<u8>>()).into_owned();
            let state = serde_json::from_str::<Back>(&l).map(|b| b.state);
            last |= state.as_ref().is_ok_and(|s| s.is_last());
            // A task that failed was heard before. Only what was refused fails right away.
            taken |= state.is_ok_and(|s| s != State::Failed);
            out(&l);
        }
    }
    if !last {
        out(&back(&id, State::Failed, "Talk It Done Desktop closed before it was finished."));
    }
    taken
}

/// The same file can have a short name, "JAMES~1", and a long one.
fn whole(path: &str) -> String {
    let mut b = [0u16; 1024];
    let n = unsafe { GetLongPathNameW(wide(path).ptr(), Some(&mut b)) } as usize;
    text(&b[..n.min(b.len())]).to_lowercase()
}

fn knock() -> Result<Pipe, (State, String)> {
    let failed = |e: windows::core::Error| (State::Failed, format!("I can't reach Talk It Done Desktop: {}", e.message()));
    let user = me().map_err(failed)?;
    let (name, end) = (wide(&name(&user)), Instant::now() + Duration::from_millis(WAIT_MS));
    unsafe {
        let h = loop {
            // Whoever is behind the door learns who knocks, and can't act in that name.
            match CreateFileW(name.ptr(), (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_NONE, None, OPEN_EXISTING, SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, None) {
                Ok(h) => break h,
                Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() && Instant::now() < end => {
                    let _ = WaitNamedPipeW(name.ptr(), 500);
                }
                Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => {
                    if !app_runs() {
                        return Err((State::Off, "Talk It Done Desktop isn't running on the PC.".into()));
                    }
                    if !Settings::load().is_ok_and(|s| s.from_echo) {
                        return Err((State::Off, OFF.into()));
                    }
                    if Instant::now() > end {
                        return Err((State::Busy, "Talk It Done Desktop is just starting. Try again in a moment. If this goes on, start it again.".into()));
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(failed(e)),
            }
        };
        let p = Pipe(Owned(h));
        // Another program could have put up a door of this name.
        let mut pid = 0;
        let ours = whole(&path_of(std::process::id()));
        if GetNamedPipeServerProcessId(p.0 .0, &mut pid).is_err() || ours.is_empty() || ours != whole(&path_of(pid)) {
            return Err((State::Failed, "Another program answers in the place of Talk It Done Desktop.".into()));
        }
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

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

        // On its list stands this user and nobody else.
        let user = me().unwrap();
        let p = place(&user, true).unwrap();
        unsafe {
            let (mut d, mut s, mut acl) = (PSECURITY_DESCRIPTOR::default(), PWSTR::null(), std::ptr::null_mut());
            assert_eq!(GetSecurityInfo(p.0 .0, SE_KERNEL_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(&mut acl), None, Some(&mut d)), ERROR_SUCCESS);
            ConvertSecurityDescriptorToStringSecurityDescriptorW(d, SDDL_REVISION_1, DACL_SECURITY_INFORMATION, &mut s, None).unwrap();
            let list = s.to_string().unwrap();
            assert!(list.starts_with("D:P(A;") && list.matches('(').count() == 1, "{list}");
            // Who stands there is not read from the text: Windows shortens some users, "LA" for its own administrator.
            let (mut entry, mut mine) = (std::ptr::null_mut(), PSID::default());
            GetAce(acl, 0, &mut entry).unwrap();
            ConvertStringSidToSidW(wide(&user).ptr(), &mut mine).unwrap();
            let there = PSID(&raw mut (*(entry as *mut ACCESS_ALLOWED_ACE)).SidStart as *mut _);
            assert!(EqualSid(there, mine).is_ok(), "{list} {user}");
        }
        drop(p);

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
        let silent: Vec<Pipe> = (0..PLACES).map(|_| knock().unwrap()).collect();
        std::thread::sleep(Duration::from_millis(WAIT_MS + 300));
        assert_eq!(states(&ask("request-8", "state", "")), [State::Ready]);
        drop(silent);

        door.set(false);
        assert_eq!(states(&ask("request-9", "task", "x")), [State::Off]);
        door.set(true);
        assert_eq!((states(&ask("request-10", "state", "")), desk.tasks.load(SeqCst)), (vec![State::Ready], 2));
    }
}
