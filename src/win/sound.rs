//! touches: windows, speaker
//! Four short, soft tones for whoever doesn't look at the screen. They are made here, so there is no sound file.
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Two notes up: it listens.
    Listening,
    /// One low, very soft note: still working.
    Working,
    /// One high note: the yes was taken.
    Yes,
    /// Two notes down: stopped.
    Stopped,
}
const ALL: [Tone; 4] = [Tone::Listening, Tone::Working, Tone::Yes, Tone::Stopped];
const RATE: u32 = 22_050;

/// Pitch, length in milliseconds, and how loud it is from 0 to 1.
fn notes(t: Tone) -> &'static [(f32, u32, f32)] {
    match t {
        Tone::Listening => &[(587.0, 70, 0.14), (880.0, 90, 0.14)],
        Tone::Working => &[(330.0, 90, 0.07)],
        Tone::Yes => &[(1175.0, 160, 0.14)],
        Tone::Stopped => &[(587.0, 80, 0.14), (392.0, 130, 0.14)],
    }
}

/// A whole WAV file in memory: one channel, 16 bit.
fn wave(t: Tone) -> Vec<u8> {
    let mut s: Vec<i16> = vec![];
    for (hz, ms, loud) in notes(t) {
        let n = RATE * ms / 1000;
        for i in 0..n {
            // It swells up and dies away. A note that begins or ends at once would click.
            let edge = (i.min(n - i) as f32 / (RATE as f32 * 0.02)).min(1.0);
            s.push(((i as f32 / RATE as f32 * hz * std::f32::consts::TAU).sin() * loud * edge * 32767.0) as i16);
        }
    }
    wav(RATE, &s.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())
}

/// A WAV file with one channel of 16 bit.
pub fn wav(rate: u32, bytes: &[u8]) -> Vec<u8> {
    let data = bytes.len() as u32;
    let mut w = b"RIFF".to_vec();
    w.extend((36 + data).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    for x in [1u16, 1] {
        w.extend(x.to_le_bytes());
    }
    w.extend(rate.to_le_bytes());
    w.extend((rate * 2).to_le_bytes());
    for x in [2u16, 16] {
        w.extend(x.to_le_bytes());
    }
    w.extend(b"data");
    w.extend(data.to_le_bytes());
    w.extend(bytes);
    w
}

/// Plays it and comes back at once.
pub fn play(t: Tone) {
    // Windows reads the sound while it plays, so it has to stay where it is.
    static WAVES: OnceLock<[Vec<u8>; 4]> = OnceLock::new();
    let w = WAVES.get_or_init(|| ALL.map(wave));
    if let Some(i) = ALL.iter().position(|x| *x == t) {
        unsafe {
            let _ = PlaySoundW(PCWSTR(w[i].as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
        }
    }
}

/// Says when it is time for the next "still working": after a while of thinking, and then again and again.
#[derive(Default)]
pub struct Beat(Option<u64>);
const EVERY_MS: u64 = 4000;
impl Beat {
    pub fn due(&mut self, thinking: bool, now: u64) -> bool {
        if !thinking {
            self.0 = None;
            return false;
        }
        let since = *self.0.get_or_insert(now);
        let due = now.saturating_sub(since) >= EVERY_MS;
        if due {
            self.0 = Some(now);
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn four_tones_that_differ_and_are_soft() {
        for (i, a) in ALL.iter().enumerate() {
            let w = wave(*a);
            assert_eq!((&w[..4], &w[36..40], w.len()), (&b"RIFF"[..], &b"data"[..], 44 + u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize));
            let s: Vec<i16> = w[44..].as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect();
            let top = s.iter().map(|x| x.abs()).max().unwrap();
            assert!((1500..5000).contains(&top), "{a:?}: {top}");
            assert!(s[0].abs() < 50 && s[s.len() - 1].abs() < 200, "{a:?} clicks");
            assert!(s.windows(2).all(|p| (p[1] as i32 - p[0] as i32).abs() < 2000), "{a:?} jumps");
            assert!((80..400).contains(&(s.len() as u32 * 1000 / RATE)), "{a:?} is short");
            assert!(ALL[i + 1..].iter().all(|b| wave(*b) != w));
        }
    }
    #[test]
    fn it_ticks_only_while_it_thinks() {
        let mut b = Beat::default();
        let mut run = |thinking, from: u64, to: u64| (from..to).step_by(60).filter(|t| b.due(thinking, *t)).count();
        assert_eq!(run(true, 0, 3900), 0, "a quick answer stays quiet");
        assert_eq!(run(true, 3900, 13_000), 3);
        assert_eq!(run(false, 13_000, 60_000), 0);
        assert_eq!(run(true, 60_000, 63_900), 0, "and it begins again from the start");
    }
}
