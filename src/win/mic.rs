//! touches: windows, microphone, files, programs
//! Hears him while the key is down, and turns it into words on this PC. No sound leaves it.
//! The speech engine is sherpa-onnx 2.0.4, loaded from the "voice" folder only when it is there.
use super::eyes::program;
use super::{wide, Owned};
use serde::Deserialize;
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use windows::core::{s, Interface, PCSTR};
use windows::Win32::Foundation::{HMODULE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH};
use windows::Win32::System::Threading::{CreateEventW, GetCurrentProcessId, WaitForSingleObject};

pub const RATE: u32 = 16_000;
const PIECE: usize = RATE as usize / 20;

/// How loud he is right now, for the line: 0 to 1000.
pub static LOUD: AtomicU32 = AtomicU32::new(0);

// ---- the microphone

/// Records until `go_on` says no. Every piece of 50 ms goes to `each` at once.
pub fn record(mut go_on: impl FnMut() -> bool, mut each: impl FnMut(&[f32])) -> Result<(), String> {
    #[cfg(feature = "practice")]
    if let Ok(file) = std::env::var("TALK_IT_DONE_MIC") {
        return pretend(&file, go_on, each);
    }
    unsafe {
        let ev = Owned(CreateEventW(None, false, false, None).map_err(|e| e.message().to_string())?);
        let f = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
        let mut h = HWAVEIN::default();
        let r = waveInOpen(Some(&mut h), WAVE_MAPPER, &f, Some(ev.0 .0 as usize), None, CALLBACK_EVENT);
        if r != 0 {
            return Err("the microphone did not open. Windows Settings, Privacy, Microphone may have it switched off".into());
        }
        let mut data = vec![[0i16; PIECE]; 8];
        let mut heads: Vec<WAVEHDR> = data.iter_mut().map(|d| WAVEHDR { lpData: windows::core::PSTR(d.as_mut_ptr() as *mut u8), dwBufferLength: (PIECE * 2) as u32, ..Default::default() }).collect();
        let size = std::mem::size_of::<WAVEHDR>() as u32;
        for b in heads.iter_mut() {
            waveInPrepareHeader(h, b, size);
            waveInAddBuffer(h, b, size);
        }
        waveInStart(h);
        let mut next = 0;
        let mut quiet = 0;
        while go_on() {
            if WaitForSingleObject(ev.0, 100) != WAIT_OBJECT_0 {
                quiet += 1;
                if quiet > 20 {
                    break; // the microphone went away
                }
                continue;
            }
            quiet = 0;
            while heads[next].dwFlags & WHDR_DONE != 0 {
                let got = (heads[next].dwBytesRecorded as usize / 2).min(PIECE);
                let f: Vec<f32> = data[next][..got].iter().map(|x| *x as f32 / 32768.0).collect();
                let power = (f.iter().map(|x| x * x).sum::<f32>() / f.len().max(1) as f32).sqrt();
                LOUD.store(((power * 7.0).min(1.0) * 1000.0) as u32, Relaxed);
                each(&f);
                heads[next].dwFlags &= !WHDR_DONE;
                waveInAddBuffer(h, &mut heads[next], size);
                next = (next + 1) % heads.len();
            }
        }
        waveInReset(h);
        for b in heads.iter_mut() {
            waveInUnprepareHeader(h, b, size);
        }
        waveInClose(h);
        LOUD.store(0, Relaxed);
        Ok(())
    }
}

/// The sound in a WAV file (16 kHz, 16 bit, one channel).
pub fn from_file(file: &str) -> Result<Vec<f32>, String> {
    let b = std::fs::read(file).map_err(|e| e.to_string())?;
    let at = b.windows(4).position(|w| w == b"data").ok_or("not a WAV file")? + 8;
    Ok(b.get(at..).unwrap_or_default().as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c) as f32 / 32768.0).collect())
}
/// Somebody who says what is in a file, as fast as a person would, and then nothing.
#[cfg(feature = "practice")]
fn pretend(file: &str, mut go_on: impl FnMut() -> bool, mut each: impl FnMut(&[f32])) -> Result<(), String> {
    let all = from_file(file)?;
    let mut pieces = all.as_chunks::<PIECE>().0.iter();
    while go_on() {
        each(pieces.next().unwrap_or(&[0.0; PIECE]));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Ok(())
}

/// Another program that records right now, such as one he is in a call with. Its file name. When Windows doesn't answer at
/// all, there may be one, too. `no_call`: the ones that always record and are left out.
pub fn taken_by(no_call: &[String]) -> Option<String> {
    let look = || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let r = recording(no_call);
        CoUninitialize();
        r
    };
    // On a thread of its own, because this one may belong to a window.
    std::thread::scope(|s| s.spawn(look).join()).ok().and_then(Result::ok).unwrap_or_else(|| Some(SOMEBODY.into()))
}
const SOMEBODY: &str = "another program";
/// Whether he named this program as one that is no call. He may have written it with its ".exe".
fn left_out(name: &str, no_call: &[String]) -> bool {
    no_call.iter().map(|n| n.trim().to_lowercase()).any(|n| !name.is_empty() && n.strip_suffix(".exe").unwrap_or(&n) == name)
}
unsafe fn recording(no_call: &[String]) -> windows::core::Result<Option<String>> {
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let mics = all.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
    for i in 0..mics.GetCount()? {
        // A single microphone that doesn't answer is passed over.
        let Ok(list) = mics.Item(i).and_then(|m| m.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)).and_then(|m| m.GetSessionEnumerator()) else { continue };
        for n in 0..list.GetCount().unwrap_or(0) {
            let Ok(one) = list.GetSession(n).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            let pid = one.GetProcessId().unwrap_or(0);
            if one.GetState() == Ok(AudioSessionStateActive) && pid != 0 && pid != GetCurrentProcessId() {
                let name = program(pid).0;
                if left_out(&name, no_call) {
                    continue;
                }
                return Ok(Some(if name.is_empty() { SOMEBODY.into() } else { name }));
            }
        }
    }
    Ok(None)
}

// ---- from sound to words. The layout below is that of version 2.0.4 and no other, so the version is checked first.

pub(super) type P = *const c_char;
/// The sound, and the model that listens to it. Hearing words and hearing her name both begin with this part.
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Model {
    sample_rate: i32,
    feature_dim: i32,
    encoder: P,
    decoder: P,
    joiner: P,
    paraformer: [P; 2],
    zipformer2_ctc: P,
    tokens: P,
    num_threads: i32,
    provider: P,
    debug: i32,
    model_type: P,
    modeling_unit: P,
    bpe_vocab: P,
    tokens_buf: *const u8,
    tokens_buf_size: i32,
    nemo_ctc: P,
    t_one_ctc: P,
    kaldi: P,
}
impl Model {
    /// `files`: encoder, decoder, joiner, and the list of pieces that words are made of. They have to outlive this.
    pub(super) fn of(files: &[CString; 4], threads: i32) -> Self {
        let mut m: Model = unsafe { std::mem::zeroed() };
        (m.sample_rate, m.feature_dim, m.num_threads) = (RATE as i32, 80, threads);
        (m.encoder, m.decoder, m.joiner, m.tokens) = (files[0].as_ptr(), files[1].as_ptr(), files[2].as_ptr(), files[3].as_ptr());
        m.provider = c"cpu".as_ptr();
        m
    }
}
pub(super) fn paths(folder: &Path, names: [&str; 4]) -> Result<[CString; 4], String> {
    let one = |f: &str| CString::new(folder.join(f).to_string_lossy().as_bytes()).map_err(|e| e.to_string());
    Ok([one(names[0])?, one(names[1])?, one(names[2])?, one(names[3])?])
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Config {
    model: Model,
    decoding_method: P,
    max_active_paths: i32,
    enable_endpoint: i32,
    rule1: f32,
    rule2: f32,
    rule3: f32,
    hotwords_file: P,
    hotwords_score: f32,
    fst_graph: P,
    fst_max_active: i32,
    rule_fsts: P,
    rule_fars: P,
    blank_penalty: f32,
    hotwords_buf: *const u8,
    hotwords_buf_size: i32,
    hr: [P; 3],
}
const VERSION: &str = "2.0.4";
pub(super) type Any = *const c_void;

struct Calls {
    make: unsafe extern "C" fn(*const Config) -> Any,
    drop: unsafe extern "C" fn(Any),
    stream: unsafe extern "C" fn(Any) -> Any,
    stream_drop: unsafe extern "C" fn(Any),
    sound: unsafe extern "C" fn(Any, i32, *const f32, i32),
    ready: unsafe extern "C" fn(Any, Any) -> i32,
    decode: unsafe extern "C" fn(Any, Any),
    result: unsafe extern "C" fn(Any, Any) -> P,
    result_drop: unsafe extern "C" fn(P),
    finished: unsafe extern "C" fn(Any),
}

pub struct Ear {
    c: Calls,
    it: Any,
}
unsafe impl Send for Ear {}
unsafe impl Sync for Ear {}

pub(super) unsafe fn call<F: Copy>(m: HMODULE, name: PCSTR) -> Result<F, String> {
    let f = GetProcAddress(m, name).ok_or("the speech engine is missing a part")?;
    Ok(std::mem::transmute_copy(&f))
}

/// The first folder below `root` (or itself) with this file in it.
pub(super) fn folder_with(root: &Path, file: &str, deep: u8) -> Option<PathBuf> {
    if root.join(file).is_file() {
        return Some(root.to_path_buf());
    }
    if deep == 0 {
        return None;
    }
    std::fs::read_dir(root).ok()?.flatten().filter(|e| e.path().is_dir()).find_map(|e| folder_with(&e.path(), file, deep - 1))
}

const ENGINE: &str = "sherpa-onnx-c-api.dll";
/// What the engine, and the part that looks for hands, run their models with. A second time it is the same one.
pub(super) fn runtime(voice: &Path) -> Result<HMODULE, String> {
    let engine = folder_with(voice, ENGINE, 4).ok_or("the voice pack isn't installed")?;
    // Windows has an older onnxruntime.dll of its own. Loading by full path takes the one beside the engine.
    unsafe { LoadLibraryExW(wide(&engine.join("onnxruntime.dll").to_string_lossy()).ptr(), None, LOAD_WITH_ALTERED_SEARCH_PATH).map_err(|e| format!("onnxruntime.dll did not load: {}", e.message())) }
}
/// Loads the engine for hearing and for speaking. A second time it is the same one.
pub(super) fn engine(voice: &Path) -> Result<HMODULE, String> {
    runtime(voice)?;
    let engine = folder_with(voice, ENGINE, 4).ok_or("the voice pack isn't installed")?;
    unsafe {
        let m = LoadLibraryExW(wide(&engine.join(ENGINE).to_string_lossy()).ptr(), None, LOAD_WITH_ALTERED_SEARCH_PATH).map_err(|e| format!("the speech engine did not load: {}", e.message()))?;
        let version: unsafe extern "C" fn() -> P = call(m, s!("SherpaOnnxGetVersionStr"))?;
        let v = CStr::from_ptr(version()).to_string_lossy().to_string();
        if v != VERSION {
            return Err(format!("the speech engine is version {v}, and this app needs {VERSION}"));
        }
        Ok(m)
    }
}

impl Ear {
    pub fn new(voice: &Path) -> Result<Self, String> {
        let m = engine(voice)?;
        let model = folder_with(voice, "encoder.int8.onnx", 4).ok_or("the voice model isn't installed")?;
        unsafe {
            let c = Calls {
                make: call(m, s!("SherpaOnnxCreateOnlineRecognizer"))?,
                drop: call(m, s!("SherpaOnnxDestroyOnlineRecognizer"))?,
                stream: call(m, s!("SherpaOnnxCreateOnlineStream"))?,
                stream_drop: call(m, s!("SherpaOnnxDestroyOnlineStream"))?,
                sound: call(m, s!("SherpaOnnxOnlineStreamAcceptWaveform"))?,
                ready: call(m, s!("SherpaOnnxIsOnlineStreamReady"))?,
                decode: call(m, s!("SherpaOnnxDecodeOnlineStream"))?,
                result: call(m, s!("SherpaOnnxGetOnlineStreamResultAsJson"))?,
                result_drop: call(m, s!("SherpaOnnxDestroyOnlineStreamResultJson"))?,
                finished: call(m, s!("SherpaOnnxOnlineStreamInputFinished"))?,
            };
            let files = paths(&model, ["encoder.int8.onnx", "decoder.onnx", "joiner.int8.onnx", "tokens.txt"])?;
            let mut f: Config = std::mem::zeroed();
            f.model = Model::of(&files, 2);
            f.decoding_method = c"greedy_search".as_ptr();
            let it = (c.make)(&f);
            if it.is_null() {
                return Err("the voice model did not load".into());
            }
            Ok(Ear { c, it })
        }
    }
    pub fn listen(&self) -> Hearing<'_> {
        Hearing { ear: self, s: unsafe { (self.c.stream)(self.it) } }
    }
}
impl Drop for Ear {
    fn drop(&mut self) {
        unsafe { (self.c.drop)(self.it) }
    }
}

pub struct Hearing<'a> {
    ear: &'a Ear,
    s: Any,
}
#[derive(Deserialize)]
struct Heard {
    text: String,
}
impl Hearing<'_> {
    pub fn sound(&mut self, f: &[f32]) {
        self.sound_at(RATE, f);
    }
    pub fn sound_at(&mut self, rate: u32, f: &[f32]) {
        unsafe {
            (self.ear.c.sound)(self.s, rate as i32, f.as_ptr(), f.len() as i32);
            while (self.ear.c.ready)(self.ear.it, self.s) != 0 {
                (self.ear.c.decode)(self.ear.it, self.s);
            }
        }
    }
    pub fn words(&self) -> String {
        unsafe {
            let p = (self.ear.c.result)(self.ear.it, self.s);
            if p.is_null() {
                return String::new();
            }
            let t = serde_json::from_slice::<Heard>(CStr::from_ptr(p).to_bytes()).map(|h| h.text).unwrap_or_default();
            (self.ear.c.result_drop)(p);
            t.trim().to_string()
        }
    }
    /// A little silence brings out the last word.
    pub fn finish(self) -> String {
        self.finish_at(RATE)
    }
    pub fn finish_at(mut self, rate: u32) -> String {
        self.sound_at(rate, &vec![0.0; rate as usize * 2 / 3]);
        unsafe { (self.ear.c.finished)(self.s) };
        self.sound_at(rate, &[]);
        self.words()
    }
}
impl Drop for Hearing<'_> {
    fn drop(&mut self) {
        unsafe { (self.ear.c.stream_drop)(self.s) }
    }
}

#[cfg(test)]
mod tests {
    use super::left_out;
    #[test]
    fn only_what_he_named_is_no_call() {
        let named = ["Python.exe ".to_string(), String::new()];
        assert!(left_out("python", &named));
        for other in ["ms-teams", "pythonw", ""] {
            assert!(!left_out(other, &named), "{other}");
        }
        assert!(!left_out("python", &[]));
    }
}
