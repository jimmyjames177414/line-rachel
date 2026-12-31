//! touches: windows, speaker
//! Says short answers aloud: with Line Rachel's own voice when it is installed, else with the voice Windows has.
use super::voice::{self, is_over, newest, next_turn, Player, Voice};
use line_core::aloud::{her_letters, spoken};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::Win32::Media::Speech::{ISpVoice, SpVoice, SPEAKFLAGS, SPF_ASYNC, SPF_IS_NOT_XML, SPF_PURGEBEFORESPEAK, SPVOICESTATUS};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

/// The number of the last thing that was said to its end or called off.
static DONE: AtomicU64 = AtomicU64::new(0);
static WINDOWS_TALKS: AtomicBool = AtomicBool::new(false);
/// From the moment it was told to say something until the last word is out. One number is compared, so nothing can fall in
/// between two settings.
pub fn talking() -> bool {
    DONE.load(SeqCst) < newest()
}
/// How far her mouth is open, 0 to 1. `t`: the time in seconds.
pub fn loud(t: f32) -> f32 {
    if WINDOWS_TALKS.load(SeqCst) {
        // Windows doesn't say how loud its voice is, so the mouth moves at the speed of talking.
        return (t * 14.0).sin().abs() * (0.4 + 0.6 * (t * 3.7).sin().abs());
    }
    voice::loud().unwrap_or(0.0)
}

/// Words to say, with their number. None: be quiet.
type Word = Option<(u64, String)>;
pub struct Mouth(Sender<Word>);

/// So long the first words wait for her voice. Then the one Windows has says them.
const LOAD_MS: u64 = 8000;
/// When she lets him wait this long twice in a row, Windows' voice takes over until the next start.
const SLOW_MS: u128 = 4000;

enum Hers {
    Loading(Receiver<Option<Voice>>, Instant),
    There(Voice),
    No,
}
impl Hers {
    fn load(folder: PathBuf) -> Self {
        let (tx, rx) = channel();
        std::thread::spawn(move || tx.send(Voice::ready(&folder).ok()));
        Hers::Loading(rx, Instant::now())
    }
    fn there(&mut self) -> Option<&Voice> {
        if let Hers::Loading(rx, since) = self {
            let left = Duration::from_millis(LOAD_MS).saturating_sub(since.elapsed());
            match rx.recv_timeout(left) {
                Ok(Some(v)) => *self = Hers::There(v),
                // Not yet. The next words look again.
                Err(RecvTimeoutError::Timeout) => {}
                Ok(None) | Err(RecvTimeoutError::Disconnected) => *self = Hers::No,
            }
        }
        if let Hers::There(v) = self {
            Some(v)
        } else {
            None
        }
    }
}

impl Mouth {
    /// `folder`: where the voice pack is. Nothing is loaded before the first word.
    pub fn new(folder: PathBuf) -> Self {
        let (tx, rx) = channel::<Word>();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let (mut hers, mut windows, mut slow) = (None, None, 0);
            let mut next: Option<Word> = None;
            while let Some(word) = next.take().or_else(|| rx.recv().ok()) {
                let Some((turn, w)) = word.filter(|w| !is_over(w.0)) else { continue };
                let w = spoken(&w);
                let hers = hers.get_or_insert_with(|| Hers::load(folder.clone()));
                let said = if her_letters(&w) { hers.there().and_then(|v| say(v, &w, turn)) } else { None };
                match said {
                    Some(ms) => {
                        slow = if ms > SLOW_MS { slow + 1 } else { 0 };
                        if slow == 2 {
                            *hers = Hers::No;
                        }
                    }
                    None if !is_over(turn) => next = windows.get_or_insert_with(Plain::new).say(&w, &rx),
                    None => {}
                }
                DONE.fetch_max(turn, SeqCst);
            }
        });
        Mouth(tx)
    }
    pub fn say(&self, words: &str) {
        let _ = self.0.send(Some((next_turn(), words.to_string())));
    }
    /// At once, also while the next piece of sound is still being made: he may be about to talk himself.
    pub fn hush(&self) {
        DONE.fetch_max(next_turn(), SeqCst);
        let _ = self.0.send(None);
    }
}

/// Says it to the end, or until something newer comes. How long the first sound took. None: not a sound came out.
fn say(v: &Voice, words: &str, turn: u64) -> Option<u128> {
    let mut p = Player::new(v.rate, turn)?;
    let (from, mut first, mut sound) = (Instant::now(), None, 0);
    // She may never find the end of a strange word. Nobody talks slower than this.
    let most = (words.chars().count() as f32 * 0.15 + 4.0) * v.rate as f32;
    v.make(words, |f| {
        sound += f.len();
        let ok = p.add(f);
        if ok {
            first.get_or_insert(from.elapsed().as_millis());
        }
        ok && (sound as f32) < most
    });
    while !is_over(turn) && !p.silent() {
        std::thread::sleep(Duration::from_millis(20));
    }
    first
}

/// The voice Windows has.
struct Plain(Option<ISpVoice>);
impl Plain {
    fn new() -> Self {
        Plain(unsafe { CoCreateInstance::<_, ISpVoice>(&SpVoice, None, CLSCTX_ALL) }.ok())
    }
    fn say(&self, words: &str, rx: &Receiver<Word>) -> Option<Word> {
        let v = self.0.as_ref()?;
        let speak = |w: &str| unsafe { v.Speak(super::wide(w).ptr(), (SPEAKFLAGS(0).0 | SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0 | SPF_IS_NOT_XML.0) as u32, None) };
        WINDOWS_TALKS.store(true, SeqCst);
        let _ = speak(words);
        let next = loop {
            match rx.recv_timeout(Duration::from_millis(60)) {
                Ok(n) => break Some(n),
                Err(RecvTimeoutError::Disconnected) => break None,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let mut s = SPVOICESTATUS::default();
            let there = unsafe { v.GetStatus(&mut s, std::ptr::null_mut()) }.is_ok();
            // 1 is "finished". Before the first word it is 0.
            if !there || s.dwRunningState == 1 {
                break None;
            }
        };
        if next.is_some() {
            let _ = speak("");
        }
        WINDOWS_TALKS.store(false, SeqCst);
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Only with a voice pack and a speaker: TALK_IT_DONE_VOICE is the folder of the pack. It makes no noise.
    #[test]
    fn she_is_quiet_at_once() {
        let Ok(folder) = std::env::var("TALK_IT_DONE_VOICE") else { return };
        let wait = |what: &str, ok: &dyn Fn() -> bool| {
            let from = Instant::now();
            while !ok() {
                assert!(from.elapsed() < Duration::from_secs(20), "waited too long for {what}");
                std::thread::sleep(Duration::from_millis(5));
            }
            from.elapsed().as_millis()
        };
        let m = Mouth::new(folder.into());
        let long = "I looked at all of your windows. There are six of them, and one is a letter. The letter ends in the middle of a sentence. Shall I go on with it now?";
        m.say(long);
        println!("the first words after {} ms", wait("the first sound", &|| voice::handed().is_some_and(|n| n > 0)));
        assert!(!WINDOWS_TALKS.load(SeqCst), "it is her own voice");
        for pause in [100, 700, 1500, 2600] {
            m.say(long);
            println!("then after {} ms", wait("the next sound", &|| voice::handed().is_some_and(|n| n > 0)));
            std::thread::sleep(Duration::from_millis(pause));
            assert!(talking());
            let at = Instant::now();
            m.hush();
            let took = at.elapsed().as_millis();
            assert!(!talking() && took < 60, "{took} ms");
            // Whatever is still being made stays silent.
            let n = voice::handed();
            for _ in 0..60 {
                std::thread::sleep(Duration::from_millis(50));
                assert!(voice::handed().is_none_or(|x| Some(x) == n), "a piece came after the stop");
                assert!(!talking());
            }
        }
        // New words cut off the old ones, and they are said to their end.
        m.say(long);
        std::thread::sleep(Duration::from_millis(1200));
        m.say("All done.");
        assert!(talking());
        println!("the new words were out after {} ms", wait("the end of the new words", &|| !talking()));
    }
}
