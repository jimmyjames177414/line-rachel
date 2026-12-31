//! touches: windows, speaker
//! Line Rachel's own voice, made on this PC. It is nobody's voice: ten seconds of sound that were once made up from a
//! description lie in `look/line-voice.pcm`, and a small model (Pocket TTS) reads every sentence the way they sound.
use super::mic::{call, engine, folder_with, Any, P};
use std::ffi::{c_void, CString};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::s;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::{MMTIME, TIME_SAMPLES};

/// What stands in the layouts below is that of sherpa-onnx 2.0.4 and no other. `engine` checks the version first. Only the
/// part called "pocket" is filled in; the others are kinds of voices that aren't used here.
#[repr(C)]
struct Vits([P; 4], [f32; 3], P);
#[repr(C)]
struct Matcha([P; 5], [f32; 2], P);
#[repr(C)]
struct Kokoro([P; 4], f32, [P; 3]);
#[repr(C)]
struct Kitten([P; 4], f32, P);
#[repr(C)]
struct Zipvoice([P; 6], [f32; 4]);
#[repr(C)]
struct Pocket {
    /// lm_flow, lm_main, encoder, decoder, text_conditioner, vocab, token scores
    files: [P; 7],
    voices_kept: i32,
}
#[repr(C)]
struct Config {
    vits: Vits,
    num_threads: i32,
    debug: i32,
    provider: P,
    matcha: Matcha,
    kokoro: Kokoro,
    kitten: Kitten,
    zipvoice: Zipvoice,
    pocket: Pocket,
    supertonic: [P; 7],
    rule_fsts: P,
    max_num_sentences: i32,
    rule_fars: P,
    silence_scale: f32,
}
#[repr(C)]
struct How {
    silence_scale: f32,
    speed: f32,
    sid: i32,
    sample: *const f32,
    sample_len: i32,
    sample_rate: i32,
    sample_text: P,
    num_steps: i32,
    extra: P,
    codepoints: [*const i32; 2],
    codepoints_sentences: i32,
    tokens: *const P,
    tokens_lens: *const i32,
    tokens_sentences: i32,
}
type Each = unsafe extern "C" fn(*const f32, i32, f32, *mut c_void) -> i32;

const FILES: [&str; 7] = ["lm_flow.int8.onnx", "lm_main.int8.onnx", "encoder.onnx", "decoder.int8.onnx", "text_conditioner.onnx", "vocab.json", "token_scores.json"];
const SAMPLE_RATE: i32 = 24_000;
/// Always the same dice, so a sentence sounds the same every time. Of the settings tried, these were understood best.
const EXTRA: &std::ffi::CStr = c"{\"seed\":1,\"temperature\":0.3,\"chunk_size\":5,\"frames_after_eos\":5}";
const STEPS: i32 = 4;

pub struct Voice {
    drop: unsafe extern "C" fn(Any),
    make: unsafe extern "C" fn(Any, P, *const How, Each, *mut c_void) -> Any,
    sound_drop: unsafe extern "C" fn(Any),
    it: Any,
    pub rate: u32,
    sample: Vec<f32>,
}
unsafe impl Send for Voice {}

/// A PC that needs longer for the first sound of a short word would let him wait in silence.
const QUICK_MS: u128 = 2500;

impl Voice {
    /// Loaded, warmed up and quick enough to talk with. The first words take longest: that is when she learns how to sound.
    pub fn ready(folder: &Path) -> Result<Self, String> {
        let v = Self::new(folder)?;
        v.first_sound("Hello.");
        match v.first_sound("Hello.") {
            Some(ms) if ms <= QUICK_MS => Ok(v),
            Some(_) => Err("this PC is too slow for her voice, so Windows' own voice speaks".into()),
            None => Err("her voice makes no sound, so Windows' own voice speaks".into()),
        }
    }
    /// How long it takes until something could be heard, in milliseconds.
    fn first_sound(&self, words: &str) -> Option<u128> {
        let (from, mut first) = (Instant::now(), None);
        self.make(words, |_| {
            first = Some(from.elapsed().as_millis());
            false
        });
        first
    }

    pub fn new(folder: &Path) -> Result<Self, String> {
        let model = folder_with(folder, FILES[1], 4).ok_or("her voice isn't installed, so Windows' own voice speaks")?;
        let m = engine(folder)?;
        let files = FILES.iter().map(|f| CString::new(model.join(f).to_string_lossy().as_bytes()).map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
        let sample = include_bytes!("../../look/line-voice.pcm").as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32768.0).collect();
        unsafe {
            let make: unsafe extern "C" fn(*const Config) -> Any = call(m, s!("SherpaOnnxCreateOfflineTts"))?;
            let rate: unsafe extern "C" fn(Any) -> i32 = call(m, s!("SherpaOnnxOfflineTtsSampleRate"))?;
            let mut c: Config = std::mem::zeroed();
            for (to, f) in c.pocket.files.iter_mut().zip(&files) {
                *to = f.as_ptr();
            }
            c.pocket.voices_kept = 2;
            c.num_threads = 4;
            c.provider = c"cpu".as_ptr();
            c.max_num_sentences = 1;
            c.silence_scale = 0.2;
            let (drop, say, sound_drop) =
                (call(m, s!("SherpaOnnxDestroyOfflineTts"))?, call(m, s!("SherpaOnnxOfflineTtsGenerateWithConfig"))?, call(m, s!("SherpaOnnxDestroyOfflineTtsGeneratedAudio"))?);
            let it = make(&c);
            if it.is_null() {
                return Err("her voice did not load".into());
            }
            Ok(Voice { drop, make: say, sound_drop, it, rate: rate(it).max(8000) as u32, sample })
        }
    }

    /// Makes the sound of these words. Each piece is handed on as soon as it is there; "false" ends it.
    pub fn make(&self, words: &str, mut each: impl FnMut(&[f32]) -> bool) {
        unsafe extern "C" fn piece<F: FnMut(&[f32]) -> bool>(f: *const f32, n: i32, _: f32, to: *mut c_void) -> i32 {
            if f.is_null() || n <= 0 {
                return 1;
            }
            (*(to as *mut F))(std::slice::from_raw_parts(f, n as usize)) as i32
        }
        fn of<F: FnMut(&[f32]) -> bool>(_: &F) -> Each {
            piece::<F>
        }
        let Ok(words) = CString::new(words.replace('\0', "")) else { return };
        unsafe {
            let mut h: How = std::mem::zeroed();
            h.silence_scale = 0.2;
            h.speed = 1.0;
            h.sample = self.sample.as_ptr();
            h.sample_len = self.sample.len() as i32;
            h.sample_rate = SAMPLE_RATE;
            h.sample_text = c"".as_ptr();
            h.num_steps = STEPS;
            h.extra = EXTRA.as_ptr();
            let call = of(&each);
            let all = (self.make)(self.it, words.as_ptr(), &h, call, &mut each as *mut _ as *mut c_void);
            if !all.is_null() {
                (self.sound_drop)(all);
            }
        }
    }
}
impl Drop for Voice {
    fn drop(&mut self) {
        unsafe { (self.drop)(self.it) }
    }
}

// ---- the speaker

/// Everything that is to be said has a number. What has an older one than this is over.
static TURN: AtomicU64 = AtomicU64::new(0);
pub fn next_turn() -> u64 {
    let n = TURN.fetch_add(1, SeqCst) + 1;
    // Behind the number, and under the same lock as `add`: no piece can come in between.
    if let Ok(g) = NOW.lock() {
        if let Some((h, _, _)) = g.as_ref() {
            unsafe { waveOutReset(HWAVEOUT(*h as *mut c_void)) };
        }
    }
    n
}
pub fn newest() -> u64 {
    TURN.load(SeqCst)
}
pub fn is_over(turn: u64) -> bool {
    turn < TURN.load(SeqCst)
}

/// What is playing now: the speaker, and how loud it is at every fiftieth of a second.
static NOW: Mutex<Option<(isize, u32, Vec<u8>)>> = Mutex::new(None);
const PER_SECOND: u32 = 50;
/// The model goes a little over the top now and then. In our own tests nothing is heard.
const GAIN: f32 = if cfg!(test) { 0.0 } else { 0.9 };

/// How loud her voice is at this moment, 0 to 1. None: she isn't speaking.
pub fn loud() -> Option<f32> {
    let g = NOW.lock().ok()?;
    let (h, rate, all) = g.as_ref()?;
    let mut t = MMTIME { wType: TIME_SAMPLES, ..Default::default() };
    unsafe {
        waveOutGetPosition(HWAVEOUT(*h as *mut c_void), &mut t, std::mem::size_of::<MMTIME>() as u32);
        Some(all.get((t.u.sample / (rate / PER_SECOND)) as usize).copied().unwrap_or(0) as f32 / 255.0)
    }
}

/// So much sound was handed to the speaker since it was opened, in fiftieths of a second. For the test.
#[cfg(test)]
pub fn handed() -> Option<usize> {
    NOW.lock().ok()?.as_ref().map(|n| n.2.len())
}

pub struct Player {
    h: HWAVEOUT,
    rate: u32,
    turn: u64,
    /// When the last piece should be out.
    end: Option<Instant>,
    parts: Vec<(Box<WAVEHDR>, Vec<i16>)>,
}
const HEAD: u32 = std::mem::size_of::<WAVEHDR>() as u32;

impl Player {
    pub fn new(rate: u32, turn: u64) -> Option<Self> {
        let f = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
        let mut h = HWAVEOUT::default();
        if unsafe { waveOutOpen(Some(&mut h), WAVE_MAPPER, &f, None, None, CALLBACK_NULL) } != 0 {
            return None;
        }
        if let Ok(mut g) = NOW.lock() {
            *g = Some((h.0 as isize, rate, vec![]));
        }
        Some(Player { h, rate, turn, end: None, parts: vec![] })
    }
    /// False: it isn't wanted any more, or the speaker doesn't take it.
    pub fn add(&mut self, f: &[f32]) -> bool {
        let mut s: Vec<i16> = f.iter().map(|x| (x * GAIN * 32767.0).clamp(-32767.0, 32767.0) as i16).collect();
        let mut head = Box::new(WAVEHDR { lpData: windows::core::PSTR(s.as_mut_ptr() as *mut u8), dwBufferLength: s.len() as u32 * 2, ..Default::default() });
        let Ok(mut now) = NOW.lock() else { return false };
        if is_over(self.turn) {
            return false;
        }
        unsafe {
            if waveOutPrepareHeader(self.h, &mut *head, HEAD) != 0 {
                return false;
            }
            if waveOutWrite(self.h, &mut *head, HEAD) != 0 {
                waveOutUnprepareHeader(self.h, &mut *head, HEAD);
                return false;
            }
        }
        if let Some((_, _, all)) = now.as_mut() {
            all.extend(loudness(f, (self.rate / PER_SECOND) as usize));
        }
        // A piece that came late starts when it comes, not when the one before it ended.
        let now = Instant::now();
        self.end = Some(self.end.unwrap_or(now).max(now) + Duration::from_micros(s.len() as u64 * 1_000_000 / self.rate as u64));
        self.parts.push((head, s));
        true
    }
    /// All of it is out. Or it should be by now, and the speaker went away in the middle.
    pub fn silent(&self) -> bool {
        self.end.is_some_and(|e| Instant::now() > e + Duration::from_secs(2)) || self.parts.iter().all(|(h, _)| unsafe { std::ptr::read_volatile(&**h) }.dwFlags & WHDR_DONE != 0)
    }
}
/// Stops at once when something is still playing.
impl Drop for Player {
    fn drop(&mut self) {
        if let Ok(mut g) = NOW.lock() {
            *g = None;
        }
        unsafe {
            waveOutReset(self.h);
            for (h, _) in &mut self.parts {
                waveOutUnprepareHeader(self.h, &mut **h, HEAD);
            }
            waveOutClose(self.h);
        }
    }
}

fn loudness(f: &[f32], step: usize) -> Vec<u8> {
    f.chunks(step.max(1)).map(|c| ((c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt() * 5.0 * 255.0).min(255.0) as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_mouth_follows_the_sound() {
        let mut f = vec![0.0f32; 480];
        f.extend((0..480).map(|i| (i as f32 * 0.3).sin() * 0.2));
        let l = loudness(&f, 480);
        assert!(l.len() == 2 && l[0] == 0 && l[1] > 120, "{l:?}");
        assert!(loudness(&[], 480).is_empty() && loudness(&[9.0; 10], 480) == [255]);
    }
    #[test]
    fn the_layout_is_the_one_of_the_engine() {
        // Counted from its header, version 2.0.4, for 64 bit.
        assert_eq!(std::mem::size_of::<Config>(), 456);
        assert_eq!((std::mem::offset_of!(Config, pocket), std::mem::offset_of!(Config, rule_fsts)), (304, 424));
        assert_eq!((std::mem::size_of::<How>(), std::mem::offset_of!(How, extra)), (104, 48));
    }
    #[test]
    fn the_sample_is_ten_seconds() {
        assert_eq!(include_bytes!("../../look/line-voice.pcm").len(), SAMPLE_RATE as usize * 2 * 10);
    }
}
