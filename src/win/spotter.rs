//! touches: windows
//! Hears her name in the sound, with a model of three million numbers (KWS Zipformer, trained on GigaSpeech, Apache 2.0). It
//! knows nothing but this one name and needs about a fiftieth of one core.
use super::mic::{call, engine, folder_with, paths, Any, Model, P, RATE};
use std::path::Path;
use windows::core::s;

/// The layout is that of sherpa-onnx 2.0.4 and no other. `engine` checks the version first.
#[repr(C)]
struct Config {
    model: Model,
    max_active_paths: i32,
    num_trailing_blanks: i32,
    score: f32,
    threshold: f32,
    keywords_file: P,
    keywords_buf: P,
    keywords_buf_size: i32,
}
/// "Hey Rachel", in the pieces this model makes words of.
const NAME: &std::ffi::CStr = c"\xe2\x96\x81HE Y \xe2\x96\x81RA CH EL";
/// Of the settings tried, these heard 161 of 168 made voices and were not fooled once in five and a half hours of other speech.
const SCORE: f32 = 2.0;
const THRESHOLD: f32 = 0.1;
const FILES: [&str; 4] = ["encoder-epoch-12-avg-2-chunk-16-left-64.int8.onnx", "decoder-epoch-12-avg-2-chunk-16-left-64.onnx", "joiner-epoch-12-avg-2-chunk-16-left-64.int8.onnx", "tokens.txt"];

struct Calls {
    drop: unsafe extern "C" fn(Any),
    stream: unsafe extern "C" fn(Any) -> Any,
    stream_drop: unsafe extern "C" fn(Any),
    sound: unsafe extern "C" fn(Any, i32, *const f32, i32),
    ready: unsafe extern "C" fn(Any, Any) -> i32,
    decode: unsafe extern "C" fn(Any, Any),
    reset: unsafe extern "C" fn(Any, Any),
    result: unsafe extern "C" fn(Any, Any) -> *const P,
    result_drop: unsafe extern "C" fn(*const P),
}
pub struct Spotter {
    c: Calls,
    it: Any,
    s: Any,
}
unsafe impl Send for Spotter {}

impl Spotter {
    pub fn new(voice: &Path) -> Result<Self, String> {
        let m = engine(voice)?;
        let model = folder_with(voice, FILES[0], 4).ok_or("what she needs to hear her name isn't installed. Run the setup again")?;
        let files = paths(&model, FILES)?;
        unsafe {
            let c = Calls {
                drop: call(m, s!("SherpaOnnxDestroyKeywordSpotter"))?,
                stream: call(m, s!("SherpaOnnxCreateKeywordStream"))?,
                stream_drop: call(m, s!("SherpaOnnxDestroyOnlineStream"))?,
                sound: call(m, s!("SherpaOnnxOnlineStreamAcceptWaveform"))?,
                ready: call(m, s!("SherpaOnnxIsKeywordStreamReady"))?,
                decode: call(m, s!("SherpaOnnxDecodeKeywordStream"))?,
                reset: call(m, s!("SherpaOnnxResetKeywordStream"))?,
                result: call(m, s!("SherpaOnnxGetKeywordResult"))?,
                result_drop: call(m, s!("SherpaOnnxDestroyKeywordResult"))?,
            };
            let make: unsafe extern "C" fn(*const Config) -> Any = call(m, s!("SherpaOnnxCreateKeywordSpotter"))?;
            let f = Config {
                model: Model::of(&files, 1),
                max_active_paths: 4,
                num_trailing_blanks: 1,
                score: SCORE,
                threshold: THRESHOLD,
                keywords_file: std::ptr::null(),
                keywords_buf: NAME.as_ptr(),
                keywords_buf_size: NAME.to_bytes().len() as i32,
            };
            let it = make(&f);
            if it.is_null() {
                return Err("the model that hears her name did not load".into());
            }
            let s = (c.stream)(it);
            Ok(Spotter { c, it, s })
        }
    }
    /// True when her name has just been said.
    pub fn sound(&mut self, f: &[f32]) -> bool {
        let mut heard = false;
        unsafe {
            (self.c.sound)(self.s, RATE as i32, f.as_ptr(), f.len() as i32);
            while (self.c.ready)(self.it, self.s) != 0 {
                (self.c.decode)(self.it, self.s);
                let r = (self.c.result)(self.it, self.s);
                if !r.is_null() {
                    // The first thing in it is the name that was heard, and an empty text when none was.
                    let now = !(*r).is_null() && **r != 0;
                    (self.c.result_drop)(r);
                    if now {
                        heard = true;
                        (self.c.reset)(self.it, self.s);
                    }
                }
            }
        }
        heard
    }
    /// What was heard before has nothing to do with what comes now.
    pub fn forget(&mut self) {
        unsafe {
            (self.c.stream_drop)(self.s);
            self.s = (self.c.stream)(self.it);
        }
    }
}
impl Drop for Spotter {
    fn drop(&mut self) {
        unsafe {
            (self.c.stream_drop)(self.s);
            (self.c.drop)(self.it);
        }
    }
}
