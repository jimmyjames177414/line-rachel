//! touches: files, camera
//! Watches the camera for a raised hand, while that is switched on. It only says "up" and "down"; what happens then is
//! decided in `app`, and a yes to a question is never given this way.
use crate::win::camera::{self, Camera, Source};
use crate::win::finder::Finder;
use crate::win::now_ms;
use line_core::raise::{Frame, Hand, Watch};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// What the hand did, and when.
    Hand(Hand, u64),
    /// The camera works, or works again. Its name.
    Watching(String),
    /// It doesn't, and why. Said once, not at every try.
    Trouble(String),
    /// It is switched off, and the camera is let go.
    Off,
    /// The camera went away, or somebody locked the PC, while the hand was up. What was said until then may be half of it.
    Lost,
}

/// From one look to the next: seldom while nothing is there, and quicker as soon as a palm points up.
const IDLE_MS: u64 = 200;
const LOOK_MS: u64 = 100;
/// So long it stays quick after the last palm.
const QUICK_MS: u64 = 1000;
/// So many pictures, and the camera works. One that gives a single picture and stops again would be announced for ever.
const WORKS: u32 = 5;
const AGAIN_MS: u64 = 5000;

pub struct Lookout(Arc<AtomicBool>);
impl Lookout {
    pub fn start(camera: String, voice: PathBuf, on: bool, to: Sender<Seen>) -> Self {
        let wanted = Arc::new(AtomicBool::new(on));
        let on = wanted.clone();
        std::thread::spawn(move || {
            let mut finder = None;
            let tell = |e| {
                let _ = to.send(e);
            };
            keep(&on, |works| one(&camera, &voice, &mut finder, &on, &to, works), || tell(Seen::Off), |e| tell(Seen::Trouble(e)))
        });
        Lookout(wanted)
    }
    pub fn set(&self, on: bool) {
        self.0.store(on, SeqCst);
    }
    pub fn on(&self) -> bool {
        self.0.load(SeqCst)
    }
}
/// Does `one` again and again, for as long as it is switched on and the PC isn't locked. `one` says in between that it works.
/// `off`: it was on, and isn't any more. `trouble`: why it doesn't work, once and not at every try.
pub(crate) fn keep(on: &AtomicBool, mut one: impl FnMut(&mut bool) -> Result<(), String>, off: impl Fn(), trouble: impl Fn(String)) -> ! {
    let (mut said, mut was) = (None, false);
    loop {
        if !on.load(SeqCst) {
            if std::mem::take(&mut was) {
                said = None;
                off();
            }
            nap(300);
            continue;
        }
        was = true;
        let mut works = false;
        let end = if locked() { Ok(()) } else { one(&mut works) };
        if works {
            said = None;
        }
        match end {
            Ok(()) => nap(500),
            Err(e) => {
                if said.as_ref() != Some(&e) {
                    trouble(e.clone());
                    said = Some(e);
                }
                (0..AGAIN_MS / 300).take_while(|_| on.load(SeqCst)).for_each(|_| nap(300));
            }
        }
    }
}
/// Then the camera and the microphone are let go. When Windows doesn't tell, it counts as not locked.
pub(crate) fn locked() -> bool {
    camera::locked() == Some(true)
}
fn nap(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Opens the camera and watches. When this comes back the camera is let go, and its light is out.
fn one(camera: &str, voice: &Path, finder: &mut Option<Finder>, on: &AtomicBool, to: &Sender<Seen>, works: &mut bool) -> Result<(), String> {
    if finder.is_none() {
        *finder = Some(Finder::new(voice)?);
    }
    let Some(f) = finder.as_ref() else { return Ok(()) };
    let mut c = open(camera)?;
    let mut asked = now_ms();
    let go_on = || {
        if now_ms().saturating_sub(asked) > 1000 {
            asked = now_ms();
            if locked() {
                return false;
            }
        }
        on.load(SeqCst)
    };
    let tell = |e| {
        if matches!(e, Seen::Watching(_)) {
            *works = true;
        }
        let _ = to.send(e);
    };
    watch(&mut *c, |p, kept| f.raised(p, kept), go_on, tell)
}

fn open(camera: &str) -> Result<Box<dyn Source>, String> {
    #[cfg(feature = "practice")]
    if let Ok(folder) = std::env::var("TALK_IT_DONE_CAMERA") {
        return Ok(Box::new(camera::Pretend::new(in_folder(folder.as_ref())?.iter().map(|p| p.to_string_lossy().into()).collect())));
    }
    Ok(Box::new(Camera::open(camera)?))
}
fn in_folder(p: &Path) -> Result<Vec<PathBuf>, String> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(p).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).collect();
    all.sort();
    Ok(all)
}

/// Until `go_on` says no: it was switched off, or the PC is locked. `look` says if there is a raised hand in a picture.
fn watch(c: &mut dyn Source, look: impl Fn(&Frame, bool) -> Result<Option<bool>, String>, mut go_on: impl FnMut() -> bool, mut tell: impl FnMut(Seen)) -> Result<(), String> {
    let (mut w, mut pictures, mut palm_at) = (Watch::default(), 0u32, None);
    let end = loop {
        let begun = now_ms();
        if !go_on() {
            break Ok(());
        }
        match c.newest().and_then(|s| s.map(|s| look(&s.frame(), w.kept())).transpose()) {
            Ok(Some(palm)) => {
                pictures = pictures.saturating_add(1);
                if pictures == WORKS {
                    tell(Seen::Watching(c.name().to_string()));
                }
                if let Some(h) = w.look(now_ms(), palm == Some(true)) {
                    tell(Seen::Hand(h, now_ms()));
                }
                if palm.is_some() {
                    palm_at = Some(begun);
                }
            }
            Ok(None) => {}
            Err(e) => break Err(e),
        }
        let quick = w.up() || palm_at.is_some_and(|t| begun.saturating_sub(t) < QUICK_MS);
        nap(if quick { LOOK_MS } else { IDLE_MS }.saturating_sub(now_ms().saturating_sub(begun)).max(10));
    };
    if w.up() {
        tell(Seen::Lost);
    }
    end
}

/// Everything is there, and the camera gives pictures. Says which one, and if a program is in the way right now.
pub fn ready(camera: &str, voice: &Path, no_call: &[String]) -> Result<String, String> {
    Finder::new(voice)?;
    let mut c = Camera::open(camera)?;
    while c.newest()?.is_none() {
        nap(50);
    }
    Ok(match crate::win::mic::taken_by(no_call) {
        Some(p) => format!("{} is ready, but {p} is using the microphone. As long as it does, a raised hand does nothing", c.name()),
        None => format!("ready, with {}", c.name()),
    })
}

/// For the terminal: what it sees in a picture or in a folder of pictures. Without one it watches the camera for 15 seconds.
pub fn report(camera: &str, voice: &Path, path: &str, no_call: &[String]) -> Result<String, String> {
    let f = Finder::new(voice)?;
    let word = |up| if up == Some(true) { "a raised hand" } else { "no raised hand" };
    if !path.is_empty() {
        let p = Path::new(path);
        let files = if p.is_dir() { in_folder(p)? } else { vec![p.into()] };
        return Ok(files
            .iter()
            .map(|p| {
                let seen = camera::from_file(&p.to_string_lossy()).and_then(|s| f.raised(&s.frame(), false));
                format!("{}: {}", p.file_name().unwrap_or_default().to_string_lossy(), seen.map(|u| word(u).to_string()).unwrap_or_else(|e| e))
            })
            .collect::<Vec<_>>()
            .join("\n"));
    }
    if let Some(p) = crate::win::mic::taken_by(no_call) {
        println!("{p} is using the microphone. As long as it does, a raised hand does nothing.");
    }
    let begun = now_ms();
    let mut c = Camera::open(camera)?;
    println!("{} opened after {} ms. I look for 15 seconds.", c.name(), now_ms() - begun);
    let (looks, work, ups) = (Cell::new(0u64), Cell::new(0u64), Cell::new(0u64));
    let look = |p: &Frame, kept| {
        let t = now_ms();
        let palm = f.raised(p, kept);
        looks.set(looks.get() + 1);
        work.set(work.get() + now_ms() - t);
        ups.set(ups.get() + (palm == Ok(Some(true))) as u64);
        palm
    };
    watch(
        &mut c,
        look,
        || now_ms() - begun < 15_000,
        |e| {
            let what = match e {
                Seen::Hand(Hand::Up, _) => "the hand is up, the microphone would open",
                Seen::Hand(Hand::Down, _) => "the hand is down, the microphone would close",
                Seen::Hand(Hand::TooLong, _) => "it was up for too long",
                _ => return,
            };
            println!("{:.1} s: {what}", (now_ms() - begun) as f32 / 1000.0);
        },
    )?;
    Ok(format!("{} looks, {} ms each, {} with a raised hand", looks.get(), work.get() / looks.get().max(1), ups.get()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::camera::Shot;

    /// Gives one grey dot after the other. Dark: no hand, light: a hand. After the last one it is gone.
    struct Fake(Vec<(u64, u8)>, u64);
    impl Source for Fake {
        fn name(&self) -> &str {
            "Fake"
        }
        fn newest(&mut self) -> Result<Option<Shot>, String> {
            let mut left = now_ms() - self.1;
            for (ms, grey) in &self.0 {
                if left < *ms {
                    return Ok(Some(Shot::of(1, 1, vec![*grey; 4])));
                }
                left -= ms;
            }
            Err("gone".into())
        }
    }
    fn run(all: &[(u64, u8)], stop_after: u64) -> (Vec<Seen>, Result<(), String>) {
        let (mut out, t) = (vec![], now_ms());
        let end = watch(&mut Fake(all.to_vec(), t), |f, _| Ok(Some(f.dots[0] > 100)), || now_ms() - t < stop_after, |e| out.push(e));
        (out, end)
    }
    fn hands(v: &[Seen]) -> Vec<Option<Hand>> {
        v.iter().map(|e| if let Seen::Hand(h, _) = e { Some(*h) } else { None }).collect()
    }

    #[test]
    fn a_hand_goes_up_and_down() {
        let (e, end) = run(&[(1500, 0), (3000, 200), (1500, 0)], 5800);
        assert_eq!((e[0].clone(), &hands(&e)[1..], end), (Seen::Watching("Fake".into()), &[Some(Hand::Up), Some(Hand::Down)][..], Ok(())));
    }
    #[test]
    fn when_the_camera_goes_the_hand_is_lost() {
        let (e, end) = run(&[(1500, 0), (3000, 200)], 9000);
        assert_eq!((e.last(), end), (Some(&Seen::Lost), Err("gone".into())));
        let (e, _) = run(&[(1500, 0)], 9000);
        assert_eq!(e, [Seen::Watching("Fake".into())], "no hand was up, so nothing is lost");
        let (e, end) = run(&[(150, 0)], 9000);
        assert_eq!((e, end), (vec![], Err("gone".into())), "one picture is no camera that works");
    }
    #[test]
    fn switched_off_with_the_hand_up() {
        let (e, end) = run(&[(1500, 0), (9000, 200)], 4400);
        assert_eq!((e.last(), end), (Some(&Seen::Lost), Ok(())));
    }
}
