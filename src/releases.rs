//! touches: internet
//! Asks GitHub if there is a newer version of this app, at the start and then once a day, while that is switched on. Nothing is fetched and nothing is
//! installed: he is told, and a click opens the page.
use crate::win::{net, now_ms};
use line_core::newer::newer;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

/// Where a person gets it. This address is fixed, and never taken from an answer.
pub const PAGE: &str = "https://github.com/jimmyjames177414/talk-it-done-desktop/releases/latest";
const ASK: &str = "https://api.github.com/repos/jimmyjames177414/talk-it-done-desktop/releases/latest";
pub const OURS: &str = env!("CARGO_PKG_VERSION");
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
const AGAIN_MS: u64 = 60 * 60 * 1000;

/// The newer version, or None: this is the newest.
pub type Answer = Result<Option<String>, String>;

pub struct Releases(Arc<AtomicBool>);
impl Releases {
    pub fn start(on: bool, to: Sender<Answer>) -> Self {
        let wanted = Arc::new(AtomicBool::new(on));
        let on = wanted.clone();
        std::thread::spawn(move || {
            let mut next = 0;
            loop {
                if !on.load(SeqCst) {
                    next = 0;
                } else if now_ms() >= next {
                    let a = ask();
                    next = now_ms() + if a.is_ok() { DAY_MS } else { AGAIN_MS };
                    if on.load(SeqCst) && to.send(a).is_err() {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        });
        Releases(wanted)
    }
    pub fn set(&self, on: bool) {
        self.0.store(on, SeqCst);
    }
    pub fn on(&self) -> bool {
        self.0.load(SeqCst)
    }
}

pub fn ask() -> Answer {
    #[cfg(feature = "practice")]
    let own = std::env::var("TALK_IT_DONE_RELEASES").unwrap_or(ASK.into());
    #[cfg(feature = "practice")]
    let at = own.as_str();
    #[cfg(not(feature = "practice"))]
    let at = ASK;
    let v: serde_json::Value = serde_json::from_str(&net::get(at, 20)?).map_err(|_| "GitHub gave an answer I can't read")?;
    newer(v["tag_name"].as_str().ok_or("GitHub gave an answer without a version")?, OURS)
}
