//! touches: windows, programs
//! Stop, seen from the app. A small second program watches for Esc and owns the stop: it works when this one hangs.
//!
//! Five signals are shared. `stop`: nothing may be sent any more. `armed`: a task runs, so Esc belongs to us.
//! `busy`: keys or mouse are being sent at this very moment. The app raises `busy` and then looks at `stop`; the stop
//! program raises `stop` and then looks at `busy`. So one of the two always sees the other. `esc`: Esc was pressed since the
//! last task was given. It stays up when a new task lowers `stop`. `work`: look at `busy` now, somebody wants an end to it.
use super::{now_ms, wide, Owned};
use line_core::world::Slip;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, OpenEventW, ResetEvent, SetEvent, WaitForSingleObject, EVENT_ALL_ACCESS};

pub struct Signal(Owned);
impl Signal {
    fn name(token: &str, what: &str) -> super::Wide {
        wide(&format!("Local\\talk-it-done-desktop-{token}-{what}"))
    }
    pub fn make(token: &str, what: &str) -> windows::core::Result<Self> {
        unsafe { Ok(Signal(Owned(CreateEventW(None, true, false, Self::name(token, what).ptr())?))) }
    }
    pub fn open(token: &str, what: &str) -> windows::core::Result<Self> {
        unsafe { Ok(Signal(Owned(OpenEventW(EVENT_ALL_ACCESS, false, Self::name(token, what).ptr())?))) }
    }
    pub fn raise(&self) {
        unsafe {
            let _ = SetEvent(self.0 .0);
        }
    }
    pub fn lower(&self) {
        unsafe {
            let _ = ResetEvent(self.0 .0);
        }
    }
    pub fn up(&self) -> bool {
        self.wait(0)
    }
    pub fn wait(&self, ms: u32) -> bool {
        unsafe { WaitForSingleObject(self.0 .0, ms) == WAIT_OBJECT_0 }
    }
    pub fn handle(&self) -> HANDLE {
        self.0 .0
    }
}

pub struct Stops {
    stop: Signal,
    armed: Signal,
    busy: Signal,
    esc: Signal,
    work: Signal,
    /// He took the mouse or the keys, and that is why `stop` went up.
    taken: AtomicBool,
    keeper: Mutex<Child>,
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

impl Stops {
    /// Starts the stop program and waits until it listens. Without it the app does nothing at all.
    pub fn start() -> Result<Self, String> {
        let token = format!("{}-{}", std::process::id(), now_ms());
        let make = |w| Signal::make(&token, w).map_err(|e| format!("the stop signal could not be made: {e}"));
        let (stop, armed, busy, ready) = (make("stop")?, make("armed")?, make("busy")?, make("ready")?);
        let (esc, work) = (make("esc")?, make("work")?);
        let exe = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("talk-it-done-desktop-stop.exe");
        let mut c = Command::new(&exe);
        c.arg(std::process::id().to_string()).arg(&token).creation_flags(CREATE_NO_WINDOW);
        let mut keeper = c.spawn().map_err(|e| format!("the stop program {} did not start: {e}", exe.display()))?;
        if !ready.wait(8000) {
            let _ = keeper.kill();
            return Err("the stop program did not answer".into());
        }
        Ok(Stops { stop, armed, busy, esc, work, taken: AtomicBool::new(false), keeper: Mutex::new(keeper) })
    }
    /// The stop program is gone: that counts as a stop, because nobody could stop us.
    fn alone(&self) -> bool {
        self.keeper.lock().map(|k| unsafe { WaitForSingleObject(HANDLE(k.as_raw_handle()), 0) == WAIT_OBJECT_0 }).unwrap_or(true)
    }
    pub fn stopped(&self) -> bool {
        self.stop.up() || self.alone()
    }
    pub fn stop_now(&self) {
        self.stop.raise();
        // The stop program closes us if a part of us hangs in the middle of sending.
        self.work.raise();
    }
    /// He took the mouse or the keys while she was using them.
    pub fn take_over(&self) {
        self.taken.store(true, SeqCst);
        self.stop_now();
    }
    pub fn taken(&self) -> bool {
        self.taken.load(SeqCst)
    }
    /// A new task was given. From here on Esc is about that one.
    pub fn expect(&self) {
        self.esc.lower();
        self.armed.raise();
    }
    /// Begins the task that was given. False: he pressed Esc in the meantime.
    pub fn arm(&self) -> bool {
        self.taken.store(false, SeqCst);
        self.stop.lower();
        self.armed.raise();
        !self.esc.up()
    }
    /// The same task goes on after a pause in which Esc wasn't ours.
    pub fn rearm(&self) {
        self.armed.raise();
    }
    pub fn disarm(&self) {
        self.armed.lower();
    }
    /// Every key and every click goes through here.
    pub fn send<T>(&self, f: impl FnOnce() -> T) -> Result<T, Slip> {
        self.busy.raise();
        let r = if self.stopped() { Err(Slip::Stopped) } else { Ok(f()) };
        self.busy.lower();
        r
    }
}
impl Drop for Stops {
    fn drop(&mut self) {
        if let Ok(mut k) = self.keeper.lock() {
            let _ = k.kill();
        }
    }
}
