//! touches: windows, screen
//! A picture of one window, asked from the window itself. What lies over it, behind it or beside it can't get in. It stays
//! in memory and is never written to the disk.
use super::eyes::area;
use line_core::world::Picture;
use windows::Win32::Foundation::{HGLOBAL, HWND, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, STATFLAG_NONAME, STREAM_SEEK_SET};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsHungAppWindow};

/// The longest side that is sent. The services make larger ones smaller anyway.
const MOST: usize = 1568;
/// Also what a browser or a game draws by itself.
const FULL_CONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);

/// Blue, green, red for every point, from the top left.
pub struct Shot {
    wide: usize,
    high: usize,
    /// Where its corner lies on the desktop.
    at: (i32, i32),
    dots: Vec<[u8; 3]>,
    /// Windows makes this program larger by itself, so places on the screen aren't places in the picture.
    stretched: bool,
}

struct Paper {
    dc: HDC,
    bits: HBITMAP,
    old: HGDIOBJ,
}
impl Drop for Paper {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bits.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// It asks the program to draw itself, so a program that hangs would hold up whoever calls this.
pub fn of(h: HWND) -> Result<Shot, String> {
    unsafe {
        if IsHungAppWindow(h).as_bool() {
            return Err("the program does not answer".into());
        }
        let mut r = RECT::default();
        GetWindowRect(h, &mut r).map_err(|_| "it is gone")?;
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        if wide < 2 || high < 2 || wide as i64 * high as i64 > 70_000_000 {
            return Err("it has no size a picture could have".into());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: wide, biHeight: -high, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut at = std::ptr::null_mut();
        let bits = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut at, None, 0).map_err(|_| "there is no room for a picture")?;
        let dc = CreateCompatibleDC(None);
        let paper = Paper { dc, bits, old: SelectObject(dc, bits.into()) };
        if at.is_null() || !PrintWindow(h, paper.dc, FULL_CONTENT).as_bool() {
            return Err("the program doesn't draw itself for a picture".into());
        }
        let _ = GdiFlush();
        let all = std::slice::from_raw_parts(at as *const [u8; 4], wide as usize * high as usize);
        // Without the shadow around the window.
        let a = area(h);
        let (x, y) = ((a.0 - r.left).clamp(0, wide - 1), (a.1 - r.top).clamp(0, high - 1));
        let (w, t) = (a.2.clamp(1, wide - x) as usize, a.3.clamp(1, high - y) as usize);
        let dots = (0..t).flat_map(|n| &all[(y as usize + n) * wide as usize + x as usize..][..w]).map(|d| [d[0], d[1], d[2]]).collect();
        let (mut dpi, mut same) = (0, 0);
        let _ = GetDpiForMonitor(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        Ok(Shot { wide: w, high: t, at: (r.left + x, r.top + y), dots, stretched: dpi != GetDpiForWindow(h) })
    }
}

impl Shot {
    /// Paints over these places of the desktop: x, y, width, height.
    pub fn hide(&mut self, places: &[(i32, i32, i32, i32)]) -> Result<(), String> {
        if self.stretched && !places.is_empty() {
            return Err("there is something private in it, and I can't tell where in the picture".into());
        }
        // A little more than the place itself, because its edge may lie between two points.
        const EDGE: i64 = 2;
        for p in places.iter().map(|p| [p.0, p.1, p.2, p.3].map(i64::from)) {
            let (x, y) = (p[0] - self.at.0 as i64, p[1] - self.at.1 as i64);
            let cut = |v: i64, most: usize| v.clamp(0, most as i64) as usize;
            let (left, right) = (cut(x - EDGE, self.wide), cut(x + p[2] + EDGE, self.wide));
            for row in cut(y - EDGE, self.high)..cut(y + p[3] + EDGE, self.high) {
                self.dots[row * self.wide + left..row * self.wide + right].fill([0; 3]);
            }
        }
        Ok(())
    }
    /// One colour all over: the program keeps itself out of pictures, or it draws nothing while it is covered.
    pub fn empty(&self) -> bool {
        self.dots.iter().all(|d| *d == self.dots[0])
    }
    /// Every point becomes the middle of the points it stands for.
    fn smaller(self) -> Self {
        let long = self.wide.max(self.high);
        if long <= MOST {
            return self;
        }
        let (w, h) = ((self.wide * MOST / long).max(1), (self.high * MOST / long).max(1));
        let mut dots = Vec::with_capacity(w * h);
        for y in 0..h {
            let (top, low) = (y * self.high / h, (y + 1) * self.high / h);
            for x in 0..w {
                let (left, right) = (x * self.wide / w, (x + 1) * self.wide / w);
                let mut sum = [0u32; 3];
                for row in top..low {
                    for d in &self.dots[row * self.wide + left..row * self.wide + right] {
                        (0..3).for_each(|c| sum[c] += d[c] as u32);
                    }
                }
                let n = ((low - top) * (right - left)) as u32;
                dots.push(sum.map(|s| (s / n) as u8));
            }
        }
        Shot { wide: w, high: h, dots, ..self }
    }
    /// Red, green, blue at this place of the desktop. For the tests.
    #[cfg(feature = "practice")]
    pub fn dot(&self, x: i32, y: i32) -> Option<[u8; 3]> {
        let (x, y) = (usize::try_from(x - self.at.0).ok()?, usize::try_from(y - self.at.1).ok()?);
        (x < self.wide && y < self.high).then(|| self.dots[y * self.wide + x]).map(|d| [d[2], d[1], d[0]])
    }
    pub fn picture(self) -> Result<Picture, String> {
        let s = self.smaller();
        let jpeg = unsafe { jpeg(&s) }.map_err(|e| format!("the picture could not be made: {}", e.message()))?;
        Ok(Picture { jpeg, size: (s.wide as u32, s.high as u32) })
    }
}

unsafe fn jpeg(s: &Shot) -> windows::core::Result<Vec<u8>> {
    let maker: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
    let to = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
    let file = maker.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
    file.Initialize(&to, WICBitmapEncoderNoCache)?;
    let mut page = None;
    file.CreateNewFrame(&mut page, std::ptr::null_mut())?;
    let page: IWICBitmapFrameEncode = page.ok_or(windows::core::Error::empty())?;
    page.Initialize(None)?;
    page.SetSize(s.wide as u32, s.high as u32)?;
    let mut kind = GUID_WICPixelFormat24bppBGR;
    page.SetPixelFormat(&mut kind)?;
    page.WritePixels(s.high as u32, s.wide as u32 * 3, s.dots.as_flattened())?;
    page.Commit()?;
    file.Commit()?;
    let mut about = Default::default();
    to.Stat(&mut about, STATFLAG_NONAME)?;
    to.Seek(0, STREAM_SEEK_SET, None)?;
    let mut out = vec![0u8; about.cbSize as usize];
    let mut got = 0;
    to.Read(out.as_mut_ptr() as *mut _, out.len() as u32, Some(&mut got)).ok()?;
    out.truncate(got as usize);
    Ok(out)
}

/// Three bars on white: red, green and blue. For the tests, so that no real window has to be sent anywhere.
#[cfg(any(test, feature = "practice"))]
pub fn bars(tallest: usize) -> Result<Picture, String> {
    const BARS: [[u8; 3]; 3] = [[40, 30, 210], [60, 160, 30], [200, 80, 20]];
    let dot = |x: usize, y: usize| {
        let n = x / 200;
        let high = if n == tallest { 340 } else { 120 };
        if (40..160).contains(&(x % 200)) && (400 - high..400).contains(&y) {
            BARS[n]
        } else {
            [255; 3]
        }
    };
    let dots = (0..400).flat_map(|y| (0..600).map(move |x| (x, y))).map(|(x, y)| dot(x, y)).collect();
    std::thread::spawn(move || unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        Shot { wide: 600, high: 400, at: (0, 0), dots, stretched: false }.picture()
    })
    .join()
    .map_err(|_| "it broke")?
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plain(wide: usize, high: usize) -> Shot {
        Shot { wide, high, at: (100, 50), dots: vec![[200; 3]; wide * high], stretched: false }
    }
    #[test]
    fn what_is_private_is_painted_over() {
        let mut s = plain(40, 30);
        assert!(s.empty(), "one colour all over");
        s.hide(&[(110, 60, 10, 5), (-500, -500, 20, 20), (130, 70, i32::MAX, i32::MAX)]).unwrap();
        let black = |x: usize, y: usize| s.dots[y * 40 + x] == [0; 3];
        assert!(black(10, 10) && black(19, 14) && black(39, 29) && !black(0, 0) && !black(25, 12) && !s.empty());
        // Where Windows stretches a program, the places don't fit. Then there is no picture at all.
        let mut s = Shot { stretched: true, ..plain(4, 4) };
        assert!(s.hide(&[]).is_ok() && s.hide(&[(0, 0, 1, 1)]).is_err());
    }
    #[test]
    fn a_large_picture_gets_smaller() {
        let mut s = plain(3200, 1000);
        (0..1000).for_each(|y| s.dots[y * 3200..y * 3200 + 1600].fill([0; 3]));
        let s = s.smaller();
        assert_eq!((s.wide, s.high, s.dots.len()), (1568, 490, 1568 * 490));
        assert_eq!((s.dots[0], s.dots[1567]), ([0; 3], [200; 3]));
        assert_eq!(plain(300, 200).smaller().wide, 300, "a small one stays");
    }
    #[test]
    fn it_is_a_real_picture() {
        let p = bars(1).unwrap();
        assert_eq!((p.size, &p.jpeg[..3], &p.jpeg[p.jpeg.len() - 2..]), ((600, 400), &[0xff, 0xd8, 0xff][..], &[0xff, 0xd9][..]));
    }
}
