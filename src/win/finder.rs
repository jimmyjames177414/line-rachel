//! touches: windows
//! Finds raised hands in a picture, on this PC. The two models are inside the app: the palm and the hand of MediaPipe, by
//! Google, as OpenCV gives them out. They run in the engine that came with the speech parts, so nothing more is fetched.
use super::mic::{call, runtime};
use line_core::raise::{once, palms, raised, small, squares, Frame, Palm, Turn, PALM, PLACES, POINTS};
use std::ffi::{c_char, c_void, CStr};
use std::path::Path;
use windows::core::s;

/// Made by Google, licence Apache 2.0. Where they come from stands in docs/third-party.txt.
static PALM_MODEL: &[u8] = include_bytes!("../../look/hand/palm.onnx");
static POINTS_MODEL: &[u8] = include_bytes!("../../look/hand/points.onnx");

type Any = *mut c_void;
type Status = *mut c_void;
/// The engine gives out a list of its calls. New ones are only ever added at the end, so these numbers stay true.
#[derive(Clone, Copy)]
struct Calls(*const *const c_void);
const LIST: u32 = 17;
impl Calls {
    /// `F` has to be the type of call number `i`.
    unsafe fn get<F: Copy>(self, i: usize) -> F {
        std::mem::transmute_copy(&*self.0.add(i))
    }
    unsafe fn check(self, s: Status) -> Result<(), String> {
        if s.is_null() {
            return Ok(());
        }
        let words = CStr::from_ptr(self.get::<unsafe extern "C" fn(Status) -> *const c_char>(2)(s)).to_string_lossy().to_string();
        self.get::<unsafe extern "C" fn(Status)>(93)(s);
        Err(format!("the part that looks for hands does not work: {words}"))
    }
    unsafe fn free(self, call: usize, it: Any) {
        if !it.is_null() {
            self.get::<unsafe extern "C" fn(Any)>(call)(it);
        }
    }
}
const FREE_ENV: usize = 92;
const FREE_MEMORY: usize = 94;
const FREE_SESSION: usize = 95;
const FREE_VALUE: usize = 96;
const FREE_SHAPE: usize = 99;
const FREE_OPTIONS: usize = 100;
const NUMBERS: i32 = 1;

pub struct Finder {
    c: Calls,
    env: Any,
    memory: Any,
    palm: Any,
    points: Any,
}
/// Only ever used by the thread that owns it.
unsafe impl Send for Finder {}
impl Drop for Finder {
    fn drop(&mut self) {
        unsafe {
            for (call, it) in [(FREE_SESSION, self.palm), (FREE_SESSION, self.points), (FREE_MEMORY, self.memory), (FREE_ENV, self.env)] {
                self.c.free(call, it);
            }
        }
    }
}

impl Finder {
    pub fn new(voice: &Path) -> Result<Self, String> {
        unsafe {
            let base: unsafe extern "C" fn() -> *const [*const c_void; 2] = call(runtime(voice)?, s!("OrtGetApiBase"))?;
            let list: unsafe extern "C" fn(u32) -> *const *const c_void = std::mem::transmute((*base())[0]);
            let c = Calls(list(LIST));
            if c.0.is_null() {
                return Err("the speech engine is too old to look for hands".into());
            }
            let mut f = Finder { c, env: std::ptr::null_mut(), memory: std::ptr::null_mut(), palm: std::ptr::null_mut(), points: std::ptr::null_mut() };
            // Level 3: it only writes down what went wrong.
            c.check(c.get::<unsafe extern "C" fn(i32, *const c_char, *mut Any) -> Status>(3)(3, c"hands".as_ptr(), &mut f.env))?;
            c.check(c.get::<unsafe extern "C" fn(i32, i32, *mut Any) -> Status>(69)(1, 0, &mut f.memory))?;
            f.palm = f.load(PALM_MODEL)?;
            f.points = f.load(POINTS_MODEL)?;
            Ok(f)
        }
    }
    unsafe fn load(&self, model: &[u8]) -> Result<Any, String> {
        let (c, mut how, mut it) = (self.c, std::ptr::null_mut(), std::ptr::null_mut());
        c.check(c.get::<unsafe extern "C" fn(*mut Any) -> Status>(10)(&mut how))?;
        // One thread: it runs all day beside his work.
        let r = c
            .check(c.get::<unsafe extern "C" fn(Any, i32) -> Status>(24)(how, 1))
            .and_then(|_| c.check(c.get::<unsafe extern "C" fn(Any, *const c_void, usize, Any, *mut Any) -> Status>(8)(self.env, model.as_ptr() as *const c_void, model.len(), how, &mut it)));
        c.free(FREE_OPTIONS, how);
        r.map(|_| it)
    }

    /// Puts one square picture in and hands out the first numbers of two answers, in this order.
    fn run(&self, model: Any, side: usize, picture: &mut [f32], want: [(&CStr, usize); 2]) -> Result<[Vec<f32>; 2], String> {
        let shape = [1i64, side as i64, side as i64, 3];
        assert_eq!(picture.len(), side * side * 3);
        let c = self.c;
        unsafe {
            let mut input = std::ptr::null_mut();
            let make: unsafe extern "C" fn(Any, *mut c_void, usize, *const i64, usize, i32, *mut Any) -> Status = c.get(49);
            c.check(make(self.memory, picture.as_mut_ptr() as *mut c_void, std::mem::size_of_val(picture), shape.as_ptr(), shape.len(), NUMBERS, &mut input))?;
            let (names, mut out) = ([want[0].0.as_ptr(), want[1].0.as_ptr()], [std::ptr::null_mut(); 2]);
            let run: unsafe extern "C" fn(Any, Any, *const *const c_char, *const Any, usize, *const *const c_char, usize, *mut Any) -> Status = c.get(9);
            let r = c.check(run(model, std::ptr::null_mut(), &c"input_1".as_ptr(), &input, 1, names.as_ptr(), 2, out.as_mut_ptr()));
            let r = r.and_then(|_| Ok([self.numbers(out[0], want[0].1)?, self.numbers(out[1], want[1].1)?]));
            out.iter().for_each(|o| c.free(FREE_VALUE, *o));
            c.free(FREE_VALUE, input);
            r
        }
    }
    /// A copy of the numbers in an answer. Only when there are as many as there should be.
    unsafe fn numbers(&self, v: Any, want: usize) -> Result<Vec<f32>, String> {
        let (c, mut shape, mut n, mut kind, mut at) = (self.c, std::ptr::null_mut(), 0usize, 0i32, std::ptr::null_mut::<f32>());
        c.check(c.get::<unsafe extern "C" fn(Any, *mut Any) -> Status>(65)(v, &mut shape))?;
        let r =
            c.check(c.get::<unsafe extern "C" fn(Any, *mut usize) -> Status>(64)(shape, &mut n)).and_then(|_| c.check(c.get::<unsafe extern "C" fn(Any, *mut i32) -> Status>(60)(shape, &mut kind)));
        c.free(FREE_SHAPE, shape);
        r?;
        c.check(c.get::<unsafe extern "C" fn(Any, *mut *mut f32) -> Status>(51)(v, &mut at))?;
        if n != want || kind != NUMBERS || at.is_null() {
            return Err("the part that looks for hands gives an answer I don't know".into());
        }
        Ok(std::slice::from_raw_parts(at, n).to_vec())
    }

    pub fn palms(&self, f: &Frame) -> Result<Vec<Palm>, String> {
        let mut all = vec![];
        for s in squares(f.w, f.h) {
            let [boxes, scores] = self.run(self.palm, PALM, &mut small(f, s), [(c"Identity", PLACES * 18), (c"Identity_1", PLACES)])?;
            all.extend(palms(&boxes, &scores, s));
        }
        all.sort_by(|a: &Palm, b| b.sure.total_cmp(&a.sure));
        Ok(once(all))
    }
    /// Is there a raised hand? `kept`: there was one a moment ago. None: there isn't even a palm that points up.
    pub fn raised(&self, f: &Frame, kept: bool) -> Result<Option<bool>, String> {
        let mut any = None;
        for p in self.palms(f)?.iter().filter(|p| p.may_be_up()) {
            let t = Turn::of(p);
            let [points, sure] = self.run(self.points, POINTS, &mut t.cut(f), [(c"Identity", 63), (c"Identity_1", 1)])?;
            if raised(&points, sure[0], &t, f.h, kept) {
                return Ok(Some(true));
            }
            any = Some(false);
        }
        Ok(any)
    }
}
