//! touches: windows, camera
//! The camera, as a stream of pictures that stay in memory: each one is looked at and then forgotten. None is written to the
//! disk, and none leaves this PC. Other programs can use the same camera at the same time, this one never keeps it to itself.
use super::{now_ms, wide};
use line_core::raise::Frame;
use windows::core::{Interface, HSTRING};
use windows::Graphics::Imaging::{BitmapPixelFormat, BitmapSize, SoftwareBitmap};
use windows::Media::Capture::Frames::*;
use windows::Media::Capture::*;
use windows::Storage::Streams::Buffer;
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::WinRT::IBufferByteAccess;

/// The pictures are asked for in this height. Larger ones cost more work and don't find more hands.
const HEIGHT: u32 = 360;
/// A camera that gives nothing for so long is gone.
const SILENT_MS: u64 = 3000;

/// One picture, four bytes per dot, blue first.
pub struct Shot {
    w: usize,
    h: usize,
    dots: Vec<u8>,
}
impl Shot {
    pub fn frame(&self) -> Frame<'_> {
        Frame { w: self.w, h: self.h, dots: &self.dots }
    }
    pub fn of(w: usize, h: usize, dots: Vec<u8>) -> Self {
        Shot { w, h, dots }
    }
}

/// Pictures from a folder in the place of a camera. The number in front of a file's name says for how long it is there, in
/// milliseconds: "1-2000.png", "2-3000.png". After the last one the camera is gone.
#[cfg(feature = "practice")]
pub struct Pretend {
    begun: u64,
    all: Vec<(u64, String)>,
}
#[cfg(feature = "practice")]
impl Pretend {
    pub fn new(files: Vec<String>) -> Self {
        let long = |f: &String| f.rsplit(['-', '\\']).next()?.split('.').next()?.parse::<u64>().ok();
        Pretend { begun: now_ms(), all: files.into_iter().filter_map(|f| Some((long(&f)?, f))).collect() }
    }
}
#[cfg(feature = "practice")]
impl Source for Pretend {
    fn name(&self) -> &str {
        "A pretend camera"
    }
    fn newest(&mut self) -> Result<Option<Shot>, String> {
        let mut left = now_ms() - self.begun;
        for (ms, f) in &self.all {
            if left < *ms {
                return from_file(f).map(Some);
            }
            left -= ms;
        }
        Err("the camera gives no pictures".into())
    }
}

struct Found {
    name: String,
    group: MediaFrameSourceGroup,
    id: HSTRING,
    /// 0: plugged in, so somebody put it there to be used. 1: in the PC. 2: made by a program, such as one for streaming.
    last: u8,
}

/// Every camera that gives colour pictures. The ones for signing in with the face see only heat and are left out.
fn cameras() -> windows::core::Result<Vec<Found>> {
    let mut out = vec![];
    for group in MediaFrameSourceGroup::FindAllAsync()?.join()? {
        let fits = |i: &MediaFrameSourceInfo| i.SourceKind() == Ok(MediaFrameSourceKind::Color) && matches!(i.MediaStreamType(), Ok(MediaStreamType::VideoPreview | MediaStreamType::VideoRecord));
        let Some(info) = group.SourceInfos()?.into_iter().find(fits) else { continue };
        let d = info.DeviceInformation();
        let at = d.as_ref().ok().and_then(|d| d.Id().ok()).map(|i| i.to_string().to_lowercase()).unwrap_or_default();
        let last = match at.trim_start_matches(['\\', '?']) {
            a if a.starts_with("swd#") || a.starts_with("root#") => 2,
            _ => d.and_then(|d| d.EnclosureLocation()).is_ok() as u8,
        };
        out.push(Found { name: group.DisplayName()?.to_string(), id: info.Id()?, group, last });
    }
    out.sort_by_key(|c| c.last);
    Ok(out)
}

pub struct Camera {
    name: String,
    capture: MediaCapture,
    reader: MediaFrameReader,
    /// When the last picture came, by our clock, and its own time.
    last: (u64, i64),
}
impl Drop for Camera {
    fn drop(&mut self) {
        let _ = self.reader.StopAsync().and_then(|a| a.join());
        let _ = self.reader.Close();
        let _ = self.capture.Close();
    }
}

/// Where the pictures come from: a camera, or a test.
pub trait Source {
    fn name(&self) -> &str;
    /// The newest picture. None: there is no new one yet. An error: the camera is gone.
    fn newest(&mut self) -> Result<Option<Shot>, String>;
}

impl Camera {
    /// `name` is a part of the camera's name. Empty: one that is plugged in, and else the one in the PC.
    pub fn open(name: &str) -> Result<Self, String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let all = cameras().map_err(|e| format!("Windows doesn't show its cameras: {}", e.message()))?;
        let names = all.iter().map(|c| c.name.clone()).collect::<Vec<_>>().join(", ");
        let one = all.into_iter().find(|c| c.name.to_lowercase().contains(&name.trim().to_lowercase()));
        let c = one.ok_or_else(|| if names.is_empty() { "there is no camera".to_string() } else { format!("there is no camera called \"{name}\", only {names}") })?;
        Self::start(&c).map_err(|e| {
            const DENIED: i32 = 0x8007_0005_u32 as i32;
            match e.code().0 {
                DENIED => "Windows Settings, Privacy, Camera has it switched off".to_string(),
                _ => format!("the camera {} doesn't open: {}", c.name, e.message()),
            }
        })
    }
    fn start(c: &Found) -> windows::core::Result<Self> {
        let how = MediaCaptureInitializationSettings::new()?;
        how.SetSourceGroup(&c.group)?;
        how.SetSharingMode(MediaCaptureSharingMode::SharedReadOnly)?;
        how.SetMemoryPreference(MediaCaptureMemoryPreference::Cpu)?;
        how.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
        let capture = MediaCapture::new()?;
        capture.InitializeWithSettingsAsync(&how)?.join()?;
        let source = capture.FrameSources()?.Lookup(&c.id)?;
        let f = source.CurrentFormat()?.VideoFormat()?;
        let (w, h) = (f.Width()?.max(1), f.Height()?.max(1));
        // Even numbers: some cameras' pictures can't be made smaller to an odd size.
        let size = if h > HEIGHT { BitmapSize { Width: (w * HEIGHT / h) & !1, Height: HEIGHT } } else { BitmapSize { Width: w, Height: h } };
        let reader = capture.CreateFrameReaderWithSubtypeAndSizeAsync(&source, &HSTRING::from("BGRA8"), size)?.join()?;
        reader.SetAcquisitionMode(MediaFrameReaderAcquisitionMode::Realtime)?;
        let begun = reader.StartAsync()?.join()?;
        let camera = Camera { name: c.name.clone(), capture, reader, last: (now_ms(), 0) };
        if begun != MediaFrameReaderStartStatus::Success {
            return Err(windows::core::Error::new(windows::Win32::Foundation::E_FAIL, format!("it doesn't start ({})", begun.0)));
        }
        Ok(camera)
    }
}
impl Source for Camera {
    fn name(&self) -> &str {
        &self.name
    }
    fn newest(&mut self) -> Result<Option<Shot>, String> {
        let got = self.reader.TryAcquireLatestFrame().ok().and_then(|f| {
            let at = f.SystemRelativeTime().and_then(|t| t.Value()).map(|t| t.Duration).unwrap_or(0);
            let new = at == 0 || at != self.last.1;
            let bitmap = new.then(|| f.VideoMediaFrame().and_then(|v| v.SoftwareBitmap())).and_then(Result::ok);
            let _ = f.Close();
            Some((at, bitmap?))
        });
        let Some((at, bitmap)) = got else {
            return if now_ms().saturating_sub(self.last.0) > SILENT_MS { Err("the camera gives no pictures".into()) } else { Ok(None) };
        };
        self.last = (now_ms(), at);
        shot(bitmap).map(Some).map_err(|e| format!("a picture of the camera can't be read: {}", e.message()))
    }
}

fn shot(b: SoftwareBitmap) -> windows::core::Result<Shot> {
    let b = if b.BitmapPixelFormat()? == BitmapPixelFormat::Bgra8 { b } else { SoftwareBitmap::Convert(&b, BitmapPixelFormat::Bgra8)? };
    let (w, h) = (b.PixelWidth()?.max(0) as usize, b.PixelHeight()?.max(0) as usize);
    let size = w * h * 4;
    let to = Buffer::Create(size as u32)?;
    b.CopyToBuffer(&to)?;
    let _ = b.Close();
    let dots = unsafe {
        let at = to.cast::<IBufferByteAccess>()?.Buffer()?;
        std::slice::from_raw_parts(at, (to.Length()? as usize).min(size)).to_vec()
    };
    Ok(Shot::of(w, h, dots))
}

/// A picture from the disk in the place of the camera's: for the tests, and for whoever wants to know why a hand isn't seen.
pub fn from_file(path: &str) -> Result<Shot, String> {
    let read = || -> windows::core::Result<Shot> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let d = f.CreateDecoderFromFilename(wide(path).ptr(), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
            let one = d.GetFrame(0)?;
            let (mut w, mut h) = (0, 0);
            one.GetSize(&mut w, &mut h)?;
            let s = f.CreateBitmapScaler()?;
            if h > HEIGHT {
                (w, h) = ((w * HEIGHT / h).max(1), HEIGHT);
            }
            s.Initialize(&one, w, h, WICBitmapInterpolationModeFant)?;
            let b = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGRA, &s)?;
            let mut dots = vec![0u8; w as usize * h as usize * 4];
            b.CopyPixels(std::ptr::null(), w * 4, &mut dots)?;
            Ok(Shot::of(w as usize, h as usize, dots))
        }
    };
    read().map_err(|e| format!("{path} can't be read: {}", e.message()))
}

/// Nobody is signed in at the screen. Then the camera is off, and a hand in front of it does nothing. When Windows doesn't
/// tell, it counts as signed in.
pub fn locked() -> bool {
    unsafe {
        let (mut at, mut n) = (windows::core::PWSTR::null(), 0);
        if WTSQuerySessionInformationW(Some(WTS_CURRENT_SERVER_HANDLE), WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut at, &mut n).is_err() || at.is_null() {
            return false;
        }
        let i = (n as usize >= std::mem::size_of::<WTSINFOEXW>()).then(|| (at.0 as *const WTSINFOEXW).read_unaligned());
        WTSFreeMemory(at.0 as *mut _);
        i.is_some_and(|i| i.Level == 1 && i.Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32)
    }
}
