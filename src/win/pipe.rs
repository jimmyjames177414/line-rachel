//! touches: windows, requests
//! Doors into the app that runs. Each is a named pipe that only this Windows user can open, and only from this PC: nothing is
//! on the network. What comes in and what goes back are lines of text. This program is on both sides of a door: once as the app,
//! and once as the small helper that somebody else starts.
use super::eyes::path_of;
use super::tray::{app_runs, PRACTICE};
use super::{text, wide, Owned};
use crate::settings::Settings;
use line_core::echo::State;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::PWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::*;
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThreadId, GetProcessTimes, OpenProcess, OpenProcessToken, OpenThread, PROCESS_QUERY_LIMITED_INFORMATION, THREAD_TERMINATE};
use windows::Win32::System::IO::CancelSynchronousIo;

/// So many can be at one door at once.
pub const PLACES: u32 = 8;
const ROOM: u32 = 64 * 1024;
/// So long somebody waits for a place, or for an app that is just starting.
const WAIT_MS: u64 = 3000;

/// Somebody who doesn't read what comes back for so long is sent away. Otherwise one could keep a place for ever.
const READS_MS: u64 = if cfg!(test) { 700 } else { 5000 };
/// Handed over in pieces, so that a long answer to a slow reader isn't taken for one that nobody reads.
const PIECE: usize = 16 * 1024;

fn break_off(thread: &Owned) {
    unsafe {
        let _ = CancelSynchronousIo(thread.0);
    }
}

/// The pipe, and whether the other side has stopped reading.
pub struct Pipe(Owned, AtomicBool);
impl Pipe {
    fn of(h: HANDLE) -> Self {
        Pipe(Owned(h), AtomicBool::new(false))
    }
    pub fn write(&self, line: &str) {
        // Windows waits without an end for room in the pipe. A second thread breaks that off.
        let Ok(me) = (unsafe { OpenThread(THREAD_TERMINATE, false, GetCurrentThreadId()) }).map(Owned) else {
            self.1.store(true, SeqCst);
            return;
        };
        let (tell, told) = channel::<()>();
        std::thread::scope(|s| {
            s.spawn(move || loop {
                match told.recv_timeout(Duration::from_millis(READS_MS)) {
                    Ok(()) => {}
                    Err(RecvTimeoutError::Timeout) => break_off(&me),
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            });
            for piece in line.as_bytes().chunks(PIECE) {
                if self.1.load(SeqCst) || unsafe { WriteFile(self.0 .0, Some(piece), None, None) }.is_err() {
                    self.1.store(true, SeqCst);
                    break;
                }
                let _ = tell.send(());
            }
            drop(tell);
        });
    }
    /// Which program came through the door, as Windows says and not as it says itself: its number, and when it was started,
    /// because numbers are used again.
    pub fn whose(&self) -> Option<(u32, u64)> {
        unsafe {
            let (mut pid, mut t) = (0, [FILETIME::default(); 4]);
            GetNamedPipeClientProcessId(self.0 .0, &mut pid).ok()?;
            let p = Owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
            let [begun, ended, kernel, user] = &mut t;
            GetProcessTimes(p.0, begun, ended, kernel, user).ok()?;
            Some((pid, (begun.dwHighDateTime as u64) << 32 | begun.dwLowDateTime as u64))
        }
    }
    /// Something has come, or the other side is gone: a read comes back at once.
    pub fn waits_for(&self, ms: u64) -> bool {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            let mut there = 0u32;
            if self.1.load(SeqCst) {
                return true;
            }
            if unsafe { PeekNamedPipe(self.0 .0, None, 0, None, Some(&mut there), None) }.is_err() || there > 0 {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn read(&self) -> Option<Vec<u8>> {
        if self.1.load(SeqCst) {
            return None;
        }
        let (mut b, mut n) = (vec![0u8; 64 * 1024], 0u32);
        unsafe { ReadFile(self.0 .0, Some(&mut b), Some(&mut n), None) }.ok()?;
        b.truncate(n as usize);
        (n > 0).then_some(b)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Came {
    Line(String),
    /// Not within that time.
    Nothing,
    /// The other side is gone, or it sends what is no line.
    Gone,
}
/// What comes through a pipe, line by line.
pub struct Lines {
    pipe: Arc<Pipe>,
    all: Vec<u8>,
    longest: usize,
}
impl Lines {
    pub fn new(pipe: Arc<Pipe>, longest: usize) -> Self {
        Lines { pipe, all: vec![], longest }
    }
    /// Within this time. Half a line doesn't make it longer.
    pub fn next(&mut self, ms: u64) -> Came {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            if let Some(n) = self.all.iter().position(|b| *b == b'\n') {
                let l: Vec<u8> = self.all.drain(..=n).collect();
                return String::from_utf8(l).map(|l| Came::Line(l.trim_end().into())).unwrap_or(Came::Gone);
            }
            if self.all.len() > self.longest {
                return Came::Gone;
            }
            if !self.pipe.waits_for(end.saturating_duration_since(Instant::now()).as_millis() as u64) {
                return Came::Nothing;
            }
            match self.pipe.read() {
                Some(b) => self.all.extend(b),
                None => return Came::Gone,
            }
        }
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
fn name(door: &str, user: &str) -> String {
    format!("\\\\.\\pipe\\talk-it-done-desktop-{door}-{user}{PRACTICE}")
}

/// One place at a door. `first`: nobody else may have a door of this name already.
fn place(door: &str, user: &str, first: bool) -> windows::core::Result<Pipe> {
    unsafe {
        let mut d = PSECURITY_DESCRIPTOR::default();
        // Nothing is inherited, and this user is the only one on the list.
        ConvertStringSecurityDescriptorToSecurityDescriptorW(wide(&format!("D:P(A;;GA;;;{user})")).ptr(), SDDL_REVISION_1, &mut d, None)?;
        let a = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: d.0, bInheritHandle: false.into() };
        let how = if first { PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE } else { PIPE_ACCESS_DUPLEX };
        let h = CreateNamedPipeW(wide(&name(door, user)).ptr(), how, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, PLACES, ROOM, ROOM, 0, Some(&a));
        let e = windows::core::Error::from_thread();
        LocalFree(Some(HLOCAL(d.0)));
        if h.is_invalid() {
            return Err(e);
        }
        Ok(Pipe::of(h))
    }
}

/// Opens a door. It stays until the app ends. Everybody who comes is served on a thread of its own.
pub fn open(door: &'static str, serve: impl Fn(Arc<Pipe>) + Send + Sync + 'static) -> Result<(), String> {
    let said = |e: windows::core::Error| e.message().to_string();
    let user = me().map_err(said)?;
    let mut next = place(door, &user, true).map_err(said)?;
    let serve = Arc::new(serve);
    std::thread::spawn(move || loop {
        let came = match unsafe { ConnectNamedPipe(next.0 .0, None) } {
            Ok(()) => true,
            // Somebody was quicker than this call. One who is gone again leaves nothing to do.
            Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
        };
        if came {
            let (here, serve) = (Arc::new(next), serve.clone());
            std::thread::spawn(move || serve(here));
        }
        // All places may be taken. Then the next one has to wait, and not the one who is here.
        next = loop {
            match place(door, &user, false) {
                Ok(p) => break p,
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        };
    });
    Ok(())
}

/// The same file can have a short name, "JAMES~1", and a long one.
fn whole(path: &str) -> String {
    let mut b = [0u16; 1024];
    let n = unsafe { GetLongPathNameW(wide(path).ptr(), Some(&mut b)) } as usize;
    text(&b[..n.min(b.len())]).to_lowercase()
}

/// The other side: goes to a door of the app that runs. `on`: is it switched on in the settings, and `off`: what to say if not.
pub fn knock(door: &str, on: impl Fn(&Settings) -> bool, off: &str) -> Result<Pipe, (State, String)> {
    let failed = |e: windows::core::Error| (State::Failed, format!("I can't reach Talk It Done Desktop: {}", e.message()));
    let user = me().map_err(failed)?;
    let (name, end) = (wide(&name(door, &user)), Instant::now() + Duration::from_millis(WAIT_MS));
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
                    if !Settings::load().is_ok_and(|s| on(&s)) {
                        return Err((State::Off, off.into()));
                    }
                    if Instant::now() > end {
                        return Err((State::Busy, "Talk It Done Desktop is just starting. Try again in a moment. If this goes on, start it again.".into()));
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(failed(e)),
            }
        };
        let p = Pipe::of(h);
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
    #[test]
    fn only_this_user_stands_on_the_list() {
        let user = me().unwrap();
        let p = place("list", &user, true).unwrap();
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
    }
    #[test]
    fn who_never_reads_is_sent_away() {
        let (tell, told) = channel();
        let tell = std::sync::Mutex::new(tell);
        open("stuck", move |p| {
            let from = Instant::now();
            p.write(&"x".repeat(4 * ROOM as usize));
            let after = Lines::new(p, 100).next(5000);
            let _ = tell.lock().unwrap().send((from.elapsed(), after));
        })
        .unwrap();
        let all: Vec<Pipe> = (0..PLACES).map(|_| knock("stuck", |_| true, "").unwrap()).collect();
        for _ in 0..PLACES {
            let (time, after) = told.recv_timeout(Duration::from_secs(10)).expect("it waits for ever");
            assert!(time >= Duration::from_millis(READS_MS) && time < Duration::from_secs(4), "{time:?}");
            assert_eq!(after, Came::Gone);
        }
        // All of them are still here, and there is room for the next one, a fifth of a second later.
        std::thread::sleep(Duration::from_millis(500));
        let p = Arc::new(knock("stuck", |_| true, "").unwrap());
        // Who reads slowly gets everything.
        let (mut got, from) = (0, Instant::now());
        while got < 4 * ROOM as usize {
            std::thread::sleep(Duration::from_millis(250));
            got += p.read().expect("it was sent away").len();
        }
        assert!(from.elapsed() > Duration::from_millis(READS_MS), "all of it together takes longer than one piece may");
        drop(all);
    }
    #[test]
    fn lines_come_whole() {
        open("lines", |p| {
            assert_eq!(p.whose().map(|w| w.0), Some(std::process::id()));
            let mut l = Lines::new(p.clone(), 100);
            while let Came::Line(t) = l.next(2000) {
                p.write(&format!("{t}!\n"));
            }
        })
        .unwrap();
        assert!(open("lines", |_| {}).is_err(), "nobody else can put up the same door");
        let p = Arc::new(knock("lines", |_| true, "").unwrap());
        let mut l = Lines::new(p.clone(), 1000);
        assert_eq!(l.next(0), Came::Nothing);
        p.write("Grü");
        std::thread::sleep(Duration::from_millis(50));
        p.write("ße\nand more\nhalf");
        assert_eq!((l.next(2000), l.next(2000), l.next(100)), (Came::Line("Grüße!".into()), Came::Line("and more!".into()), Came::Nothing));
        // One letter at a time doesn't hold anybody up.
        let (slow, from) = (p.clone(), Instant::now());
        let t = std::thread::spawn(move || (0..10).for_each(|_| (slow.write("."), std::thread::sleep(Duration::from_millis(50))).1));
        assert_eq!(l.next(200), Came::Nothing);
        assert!(from.elapsed() < Duration::from_millis(450));
        t.join().unwrap();
        p.write(&"x".repeat(200));
        assert_eq!(l.next(3000), Came::Gone, "too long for a line");
    }
}
