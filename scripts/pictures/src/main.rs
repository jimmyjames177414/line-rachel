//! Makes the moving pictures in docs/pictures: scripts/pictures/make.sh
//!
//! The app's window is left out of every picture of the screen on purpose, so it can't be filmed. Instead the app's own
//! thinking part (crates/core) does each task on a pretend PC, and its own drawing (src/win/paint.rs, see build.rs) paints the
//! line. So every word in the panel is one the app really says. Made up are the windows, the voice, what the AI answers, and
//! the pace: the AI answers at once, and typing and pointing are slower, so that an eye can follow.
//!
//!   pictures <name>             writes the frames to the output, as raw RGBA. Without a name: says which there are.
mod draw;
mod pc;
mod stories;

use draw::{font, spread, Paper};
use line_core::aloud::question;
use line_core::look::{Dot, Look, Signals, BASE, H, W};
use line_core::world::Mood;
use pc::Film;
use std::io::Write;
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

// The app's own drawing. It stands here at the top, where the other files can see it.
include!(concat!(env!("OUT_DIR"), "/app.rs"));

/// The pretend screen, and below it the strip that tells what is heard and pressed.
pub const WIDE: f32 = 1040.0;
pub const HIGH: f32 = 640.0;
pub const STRIP: f32 = 58.0;
/// Width of the picture in real dots.
const DOTS: f32 = 960.0;
/// One picture every so many milliseconds. A GIF counts in hundredths of a second.
const EVERY_MS: u64 = 60;
const STEP_MS: u64 = 20;

fn main() {
    let name = std::env::args().nth(1).unwrap_or_default();
    let Some((_, story)) = stories::ALL.iter().find(|s| s.0 == name) else {
        for s in stories::ALL {
            println!("{}", s.0);
        }
        return;
    };
    show(&story());
}

fn show(film: &Film) {
    let k = DOTS / WIDE;
    // As in `place` and `paint` of the app: in the middle, at the lower edge.
    let origin = ((WIDE - W) / 2.0, HIGH - H - 10.0);
    let mut look = Look::default();
    let mut canvas = Canvas::default();
    let mut now = pc::Now::default();
    let mut events = film.events.iter().peekable();
    let (mut alpha, mut t) = (0.0f32, 0u64);
    let mut out = std::io::stdout().lock();
    while t < film.end {
        while let Some((_, e)) = events.next_if(|e| e.0 <= t) {
            now.take(e, t);
        }
        let dt = STEP_MS as f32 / 1000.0;
        let talking = t < now.talks_until;
        let mood = now.wish.mood;
        let idle = mood == Mood::Resting || matches!(mood, Mood::Done | Mood::Unsure | Mood::Failed | Mood::Speaking) && !talking;
        let read_ms = FADE_AFTER_MS + now.wish.words.chars().count() as u64 * 45;
        let away = !now.called || idle && t.saturating_sub(now.wish.at) > if mood == Mood::Resting { 500 } else { read_ms };
        alpha += ((if away { 0.0 } else { 1.0 }) - alpha) * (1.0 - (-dt * 12.0).exp());
        let target = match mood {
            Mood::Pointing(x, y, w, h) => Some((x as f32 - origin.0, y as f32 - origin.1, w as f32, h as f32)),
            _ => None,
        };
        let s = t as f32 / 1000.0;
        let loud = if talking { (s * 14.0).sin().abs() * (0.4 + 0.6 * (s * 3.7).sin().abs()) } else { 0.0 };
        look.set(mood);
        look.talk(if mood == Mood::Listening { 0.0 } else { loud });
        let dots = look.frame(dt, Signals { loud, target }).to_vec();
        now.wish.held = now.held(t);
        if t % EVERY_MS == 0 && t >= film.start {
            let mut p = Paper::new(WIDE, HIGH + STRIP, k);
            stories::desk(&mut p, &now);
            if alpha > 0.03 {
                let ring = now.wish.ring.map(|(x, y, w, h)| (x as f32 - origin.0 - 6.0, y as f32 - origin.1 - 6.0, w as f32 + 12.0, h as f32 + 12.0));
                if let Some((q, at)) = unsafe { canvas.picture(&dots, k, &now.wish, ring, alpha) } {
                    p.lay(&q, (origin.0 * k) as i32 + at.0, (origin.1 * k) as i32 + at.1);
                }
            }
            stories::over(&mut p, &now, t);
            out.write_all(p.bytes()).expect("nobody takes the frames");
        }
        t += STEP_MS;
    }
}

impl Wish {
    pub fn new(mood: Mood, words: &str, hint: &str, ring: Option<(i32, i32, i32, i32)>, at: u64) -> Self {
        Wish { mood, words: words.into(), hint: hint.into(), ring, held: 0.0, at, quit: false }
    }
}

/// As `cover` in paint.rs: the same places, sizes and line breaks.
unsafe fn cover(words: &str, hint: &str, w: i32, h: i32, k: f32) -> Option<Vec<u8>> {
    let mut out = vec![0u8; (w * h) as usize];
    let mut line = |t: &str, size: f32, top: f32, bottom: f32, middle: bool, grey: f32| {
        let f = font(size * k, false);
        let tall = f.high();
        let rows = spread(&f, t, w as f32);
        let room = ((bottom - top) / tall).floor().max(1.0) as usize;
        let y0 = if middle { top + (bottom - top - tall) / 2.0 } else { top };
        for (i, row) in rows.iter().take(room).enumerate() {
            f.write(row, 0.0, y0 + i as f32 * tall, |x, y, a| {
                if (0..w).contains(&x) && (0..h).contains(&y) {
                    let o = &mut out[(y * w + x) as usize];
                    *o = (*o).max((a * grey) as u8);
                }
            });
        }
    };
    line(words, 21.0, 0.0, (WORDS_END - TOP) * k, false, 255.0);
    line(hint, 15.0, (HINT_TOP - TOP) * k, h as f32, true, 200.0);
    Some(out)
}
