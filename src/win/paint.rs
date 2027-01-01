//! touches: windows
//! Paints the line over everything else. Clicks go through it, and it isn't in pictures of the screen.
use super::{mic, now_ms, speak, wide};
use line_core::look::{Dot, Look, Signals, BASE, H, W};
use line_core::world::Mood;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForMonitor;
use windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug)]
struct Wish {
    mood: Mood,
    words: String,
    /// The small second line: what to press for yes and no.
    hint: String,
    /// The control a question is about.
    ring: Option<(i32, i32, i32, i32)>,
    /// How much of a yes is held already, 0 to 1.
    held: f32,
    at: u64,
    quit: bool,
}

/// What the rest of the app talks to.
#[derive(Clone)]
pub struct Line(Arc<(Mutex<Wish>, Condvar)>);

const FADE_AFTER_MS: u64 = 2600;
/// Beside her: the words above the line, the small hint below it, and the bar at the very bottom.
const LEFT: f32 = 256.0;
const TOP: f32 = 18.0;
const WORDS_END: f32 = 140.0;
const HINT_TOP: f32 = BASE + 5.0;
const HINT_END: f32 = H - 11.0;

impl Line {
    pub fn start(rachel: bool) -> Self {
        let l = Line(Arc::new((Mutex::new(Wish { mood: Mood::Resting, words: String::new(), hint: String::new(), ring: None, held: 0.0, at: 0, quit: false }), Condvar::new())));
        let me = l.clone();
        std::thread::spawn(move || unsafe { me.paint(rachel) });
        l
    }
    pub fn show(&self, mood: Mood, words: &str, hint: &str) {
        self.ask(mood, words, hint, None);
    }
    pub fn ask(&self, mood: Mood, words: &str, hint: &str, ring: Option<(i32, i32, i32, i32)>) {
        if let Ok(mut w) = self.0 .0.lock() {
            *w = Wish { mood, words: words.into(), hint: hint.into(), ring, held: 0.0, at: now_ms(), quit: false };
        }
        self.0 .1.notify_all();
    }
    pub fn held(&self, part: f32) {
        if let Ok(mut w) = self.0 .0.lock() {
            w.held = part;
        }
    }
    pub fn close(&self) {
        if let Ok(mut w) = self.0 .0.lock() {
            w.quit = true;
        }
        self.0 .1.notify_all();
    }

    unsafe fn paint(&self, rachel: bool) {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let class = wide("TalkItDonePaint");
        let c = WNDCLASSW { lpfnWndProc: Some(plain), hInstance: module.into(), lpszClassName: class.ptr(), ..Default::default() };
        RegisterClassW(&c);
        let Ok(h) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.ptr(),
            wide(super::APP).ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(module.into()),
            None,
        ) else {
            return;
        };
        let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
        let mut look = Look::default();
        look.rachel = rachel;
        let mut shown = false;
        let mut alpha = 0.0f32;
        let mut last = now_ms();
        let mut home: Option<(RECT, f32)> = None;
        let mut canvas = Canvas::default();
        loop {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            let w = match self.0 .0.lock() {
                Ok(w) => w.clone(),
                Err(_) => return,
            };
            if w.quit {
                let _ = DestroyWindow(h);
                return;
            }
            let now = now_ms();
            let idle = w.mood == Mood::Resting || (matches!(w.mood, Mood::Done | Mood::Unsure | Mood::Failed | Mood::Speaking) && !speak::talking());
            let read_ms = FADE_AFTER_MS + w.words.chars().count() as u64 * 45;
            let away = w.at == 0 || idle && now.saturating_sub(w.at) > if w.mood == Mood::Resting { 500 } else { read_ms };
            if away && alpha <= 0.01 {
                if shown {
                    let _ = ShowWindow(h, SW_HIDE);
                    shown = false;
                    home = None;
                }
                // Nothing to show: no work at all until somebody calls.
                if let Ok(g) = self.0 .0.lock() {
                    if g.at == w.at && !g.quit {
                        let _ = self.0 .1.wait_timeout(g, Duration::from_millis(1500));
                    }
                }
                last = now_ms();
                continue;
            }
            let dt = (now.saturating_sub(last) as f32 / 1000.0).clamp(0.0, 0.1);
            last = now;
            alpha += ((if away { 0.0 } else { 1.0 }) - alpha) * (1.0 - (-dt * 12.0).exp());
            if away && alpha < 0.03 {
                alpha = 0.0;
            }
            let (area, scale) = *home.get_or_insert_with(|| place());
            let origin = corner(&area, scale);
            let target = match w.mood {
                Mood::Pointing(x, y, tw, th) => Some((on_panel(x, origin.0, scale), on_panel(y, origin.1, scale), tw as f32 / scale, th as f32 / scale)),
                _ => None,
            };
            let t = now as f32 / 1000.0;
            let loud = match w.mood {
                Mood::Listening => mic::LOUD.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0,
                _ if speak::talking() => speak::loud(t),
                _ => 0.0,
            };
            // It may say something in any mood. Then her mouth moves.
            look.set(w.mood);
            look.talk(if speak::talking() { loud } else { 0.0 });
            let dots = look.frame(dt, Signals { loud, target }).to_vec();
            let ring = w.ring.map(|(x, y, tw, th)| (on_panel(x, origin.0, scale) - 6.0, on_panel(y, origin.1, scale) - 6.0, tw as f32 / scale + 12.0, th as f32 / scale + 12.0));
            if let Some((p, at)) = canvas.picture(&dots, scale, &w, ring, alpha) {
                push(h, &p, on_screen(origin, at));
            }
            if !shown {
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                shown = true;
            }
            let spent = now_ms().saturating_sub(now);
            std::thread::sleep(Duration::from_millis(33u64.saturating_sub(spent).max(4)));
        }
    }
}

unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, w, l)
}

/// The screen of the window in front, without the task bar, and its scale.
unsafe fn place() -> (RECT, f32) {
    let m = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !GetMonitorInfoW(m, &mut i).as_bool() {
        return (RECT { left: 0, top: 0, right: 1280, bottom: 720 }, 1.0);
    }
    let (mut x, mut y) = (96, 96);
    let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    let wide = (i.rcWork.right - i.rcWork.left) as f32;
    (i.rcWork, (x as f32 / 96.0).min(wide / (W + 40.0)))
}

/// Where the corner of the panel lies on the desktop.
fn corner(area: &RECT, scale: f32) -> (f32, f32) {
    ((area.left + area.right) as f32 / 2.0 - W * scale / 2.0, area.bottom as f32 - H * scale - 10.0 * scale)
}
/// A place on the desktop, seen from that corner and in the size she is drawn in.
fn on_panel(at: i32, corner: f32, scale: f32) -> f32 {
    (at as f32 - corner) / scale
}
/// The corner of a picture, in whole dots.
fn whole_dots(l: f32, t: f32, k: f32) -> (i32, i32) {
    ((l * k) as i32, (t * k) as i32)
}
/// Where that picture goes on the desktop.
fn on_screen(corner: (f32, f32), picture: (i32, i32)) -> (i32, i32) {
    (corner.0 as i32 + picture.0, corner.1 as i32 + picture.1)
}
/// How many dots beside this place of the desktop something lands that is drawn for it, when it is the upper left end of the
/// picture or lies inside the panel's. Nothing is drawn for that. For the tests.
#[cfg(feature = "practice")]
pub fn off_by(x: i32, y: i32) -> (f32, f32) {
    let (area, k) = unsafe { place() };
    let from = corner(&area, k);
    let at = (on_panel(x, from.0, k), on_panel(y, from.1, k));
    let (l, t) = (at.0.min(0.0), at.1.min(0.0));
    let to = on_screen(from, whole_dots(l, t, k));
    (to.0 as f32 + (at.0 - l) * k - x as f32, to.1 as f32 + (at.1 - t) * k - y as f32)
}

#[derive(Default)]
struct Canvas {
    /// The words, drawn by Windows as white on black: how white a dot is says how much of it is covered.
    text: Option<(String, i32, i32, Vec<u8>)>,
}

const WHITE: (u8, u8, u8) = (255, 255, 255);
const AMBER: (u8, u8, u8) = (255, 164, 58);
const GREEN: (u8, u8, u8) = (111, 227, 155);

impl Canvas {
    /// The picture, and where its corner lies seen from the corner of the panel.
    unsafe fn picture(&mut self, dots: &[Dot], k: f32, wish: &Wish, ring: Option<(f32, f32, f32, f32)>, alpha: f32) -> Option<(Pixmap, (i32, i32))> {
        let mood = wish.mood;
        // Only as large as it has to be: the panel, and the ring around a button when there is one.
        let (mut l, mut t, mut r, mut b) = (0.0f32, 0.0f32, W, H);
        for d in dots {
            l = l.min(d.x - 8.0);
            r = r.max(d.x + 8.0);
            t = t.min(d.y - 8.0);
            b = b.max(d.y + 8.0);
        }
        if let Some((x, y, w, h)) = ring {
            (l, t, r, b) = (l.min(x - 8.0), t.min(y - 8.0), r.max(x + w + 8.0), b.max(y + h + 8.0));
        }
        let (pw, ph) = ((((r - l) * k).ceil() as u32).clamp(1, 8000), (((b - t) * k).ceil() as u32).clamp(1, 8000));
        let mut p = Pixmap::new(pw, ph)?;
        let to = Transform::from_translate(-l, -t).post_scale(k, k);
        let paint = |c: (u8, u8, u8), a: f32| {
            let mut x = Paint::default();
            x.set_color(Color::from_rgba8(c.0, c.1, c.2, (a.clamp(0.0, 1.0) * 255.0) as u8));
            x.anti_alias = true;
            x
        };
        if let Some(panel) = rounded(0.0, 0.0, W, H, 18.0) {
            p.fill_path(&panel, &paint((14, 12, 20), 0.86 * alpha), FillRule::Winding, to, None);
        }
        let s = |w: f32| Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        if let Some(path) = ring.and_then(|(x, y, w, h)| rounded(x, y, w, h, 8.0f32.min(w / 2.0).min(h / 2.0))) {
            p.stroke_path(&path, &paint((0, 0, 0), 0.6 * alpha), &s(8.0), to, None);
            p.stroke_path(&path, &paint(AMBER, alpha), &s(3.4), to, None);
        }
        if wish.held > 0.0 {
            if let Some(bar) = Rect::from_xywh(LEFT, H - 9.0, (W - LEFT - 22.0) * wish.held.min(1.0), 5.0) {
                p.fill_rect(bar, &paint(AMBER, alpha), to, None);
            }
        }
        for (path, tint) in strokes(dots) {
            if matches!(mood, Mood::Pointing(..)) {
                p.stroke_path(&path, &paint((0, 0, 0), 0.55 * alpha), &s(8.0), to, None);
            }
            p.stroke_path(&path, &paint([WHITE, AMBER, GREEN][tint.min(2) as usize], alpha), &s(3.4), to, None);
        }
        eyes(&mut p, dots, alpha, to);
        self.words(&mut p, &wish.words, &wish.hint, k, alpha, (-l * k, -t * k), mood);
        Some((p, whole_dots(l, t, k)))
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn words(&mut self, p: &mut Pixmap, words: &str, hint: &str, k: f32, alpha: f32, at: (f32, f32), mood: Mood) {
        if words.is_empty() && hint.is_empty() {
            return;
        }
        let (w, h) = (((W - LEFT - 22.0) * k) as i32, ((HINT_END - TOP) * k) as i32);
        let key = format!("{words}\n{hint}\n{k}");
        if self.text.as_ref().map(|t| &t.0) != Some(&key) {
            self.text = cover(words, hint, w, h, k).map(|c| (key, w, h, c));
        }
        let Some((_, w, h, c)) = &self.text else { return };
        let (ox, oy) = ((at.0 + LEFT * k) as i32, (at.1 + TOP * k) as i32);
        let (pw, ph) = (p.width() as i32, p.height() as i32);
        let color = if mood == Mood::NeedsYou { (255u32, 226, 190) } else { (255, 255, 255) };
        let px = p.pixels_mut();
        for y in 0..*h {
            for x in 0..*w {
                let a = (c[(y * w + x) as usize] as f32 * alpha) as u32;
                let (tx, ty) = (x + ox, y + oy);
                if a == 0 || tx < 0 || ty < 0 || tx >= pw || ty >= ph {
                    continue;
                }
                let q = &mut px[(ty * pw + tx) as usize];
                let over = |new: u32, old: u8| ((new * a + old as u32 * (255 - a)) / 255) as u8;
                let na = over(255, q.alpha());
                if let Some(n) = tiny_skia::PremultipliedColorU8::from_rgba(over(color.0, q.red()).min(na), over(color.1, q.green()).min(na), over(color.2, q.blue()).min(na), na) {
                    *q = n;
                }
            }
        }
    }
}

/// One path per piece where the pen is down and the colour stays the same.
fn strokes(dots: &[Dot]) -> Vec<(tiny_skia::Path, u8)> {
    let mut out = vec![];
    let mut i = 0;
    while i < dots.len() {
        if dots[i].ink == 0.0 || dots[i].eye == -1 {
            i += 1;
            continue;
        }
        let from = i;
        while i < dots.len() && dots[i].ink > 0.0 && dots[i].eye != -1 && dots[i].tint == dots[from].tint {
            i += 1;
        }
        // From the dot before, so that two colours touch.
        let d = &dots[if from > 0 && dots[from - 1].ink > 0.0 && dots[from - 1].eye != -1 { from - 1 } else { from }..i];
        let mut b = PathBuilder::new();
        b.move_to(d[0].x, d[0].y);
        for q in d.windows(2).skip(1) {
            b.quad_to(q[0].x, q[0].y, (q[0].x + q[1].x) / 2.0, (q[0].y + q[1].y) / 2.0);
        }
        if let Some(e) = d.last() {
            b.line_to(e.x, e.y);
        }
        if let Some(p) = b.finish() {
            out.push((p, dots[from].tint));
        }
    }
    out
}

/// Brown, with a pupil and a light in it.
fn eyes(p: &mut Pixmap, dots: &[Dot], alpha: f32, to: Transform) {
    let mut i = 0;
    while i < dots.len() {
        if dots[i].eye != -1 {
            i += 1;
            continue;
        }
        let from = i;
        while i < dots.len() && dots[i].eye == -1 {
            i += 1;
        }
        let d = &dots[from..i];
        let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for q in d {
            x0 = x0.min(q.x);
            x1 = x1.max(q.x);
            y0 = y0.min(q.y);
            y1 = y1.max(q.y);
        }
        let (rx, ry) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
        if rx < 0.6 || ry < 0.5 {
            continue;
        }
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        for (r, c) in [(1.0, (138, 74, 32)), (0.5, (30, 14, 6))] {
            if let Some(o) = Rect::from_xywh(cx - rx * r, cy - ry * r, rx * r * 2.0, ry * r * 2.0).and_then(PathBuilder::from_oval) {
                let mut x = Paint { anti_alias: true, ..Default::default() };
                x.set_color(Color::from_rgba8(c.0, c.1, c.2, (alpha * 255.0) as u8));
                p.fill_path(&o, &x, FillRule::Winding, to, None);
            }
        }
        if let Some(o) = PathBuilder::from_circle(cx - rx * 0.3, cy - ry * 0.35, (rx.min(ry) * 0.28).max(0.5)) {
            let mut x = Paint { anti_alias: true, ..Default::default() };
            x.set_color(Color::from_rgba8(255, 255, 255, (alpha * 255.0) as u8));
            p.fill_path(&o, &x, FillRule::Winding, to, None);
        }
    }
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(x + w - r, y);
    b.quad_to(x + w, y, x + w, y + r);
    b.line_to(x + w, y + h - r);
    b.quad_to(x + w, y + h, x + w - r, y + h);
    b.line_to(x + r, y + h);
    b.quad_to(x, y + h, x, y + h - r);
    b.line_to(x, y + r);
    b.quad_to(x, y, x + r, y);
    b.close();
    b.finish()
}

fn sheet(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
        ..Default::default()
    }
}

unsafe fn cover(words: &str, hint: &str, w: i32, h: i32, k: f32) -> Option<Vec<u8>> {
    let dc = CreateCompatibleDC(None);
    let mut bits = std::ptr::null_mut();
    let bmp = CreateDIBSection(Some(dc), &sheet(w, h), DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
    let old = SelectObject(dc, bmp.into());
    SetBkMode(dc, TRANSPARENT);
    let line = |t: &str, size: f32, weight: i32, top: i32, bottom: i32, how: DRAW_TEXT_FORMAT, grey: u32| {
        if t.is_empty() {
            return; // DrawTextW reads through the pointer of an empty text, and the app is gone
        }
        let f = CreateFontW(-(size * k) as i32, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, wide("Segoe UI").ptr());
        let was = SelectObject(dc, f.into());
        SetTextColor(dc, COLORREF(grey * 0x01_01_01));
        let mut u: Vec<u16> = t.encode_utf16().collect();
        let mut r = RECT { left: 0, top, right: w, bottom };
        DrawTextW(dc, &mut u, &mut r, how | DT_NOPREFIX);
        SelectObject(dc, was);
        let _ = DeleteObject(f.into());
    };
    line(words, 21.0, 500, 0, ((WORDS_END - TOP) * k) as i32, DT_WORDBREAK | DT_END_ELLIPSIS | DT_EDITCONTROL, 255);
    line(hint, 15.0, 400, ((HINT_TOP - TOP) * k) as i32, h, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS, 200);
    let _ = GdiFlush();
    let px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
    let out = px.chunks(4).map(|c| c[1]).collect();
    SelectObject(dc, old);
    let _ = DeleteObject(bmp.into());
    let _ = DeleteDC(dc);
    Some(out)
}

unsafe fn push(h: HWND, p: &Pixmap, at: (i32, i32)) {
    let (w, ht) = (p.width() as i32, p.height() as i32);
    let dc = CreateCompatibleDC(None);
    let mut bits = std::ptr::null_mut();
    if let Ok(bmp) = CreateDIBSection(Some(dc), &sheet(w, ht), DIB_RGB_COLORS, &mut bits, None, 0) {
        let to = std::slice::from_raw_parts_mut(bits as *mut u8, (w * ht * 4) as usize);
        // Same dots, other order: Windows wants blue first.
        for (o, i) in to.as_chunks_mut::<4>().0.iter_mut().zip(p.data().as_chunks::<4>().0) {
            o.copy_from_slice(&[i[2], i[1], i[0], i[3]]);
        }
        let old = SelectObject(dc, bmp.into());
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let _ = UpdateLayeredWindow(h, None, Some(&POINT { x: at.0, y: at.1 }), Some(&SIZE { cx: w, cy: ht }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
    }
    let _ = DeleteDC(dc);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn amber(p: &Pixmap, x: f32, y: f32) -> bool {
        p.pixel(x as u32, y as u32).is_some_and(|c| c.red() > 200 && (120..200).contains(&c.green()) && c.blue() < 110)
    }
    #[test]
    fn no_sign_runs_through_the_words() {
        for mood in [Mood::NeedsYou, Mood::Done, Mood::Unsure, Mood::Failed, Mood::Thinking, Mood::Speaking] {
            let mut look = Look::default();
            look.set(mood);
            for _ in 0..200 {
                let dots = look.frame(0.033, Signals { loud: 1.0, target: None });
                let high = dots.iter().filter(|d| d.x > LEFT && d.ink > 0.0).map(|d| d.y).fold(f32::MAX, f32::min);
                assert!(high > WORDS_END, "{mood:?}: {high}");
            }
        }
    }
    #[test]
    fn every_mix_of_words_and_hint_can_be_drawn() {
        let dots = Look::default().frame(0.033, Signals::default()).to_vec();
        for (words, hint) in [("", ""), ("Done.", ""), ("", "Esc stops it"), ("Dear\n\nAnna", "x"), (&"long ".repeat(200), &"long ".repeat(50))] {
            let wish = Wish { mood: Mood::Done, words: words.into(), hint: hint.into(), ring: None, held: 0.0, at: 1, quit: false };
            assert!(unsafe { Canvas::default().picture(&dots, 1.25, &wish, None, 1.0) }.is_some(), "{words} {hint}");
        }
    }
    #[test]
    fn a_question_shows_the_button_and_the_hold() {
        let mut look = Look::default();
        look.set(Mood::NeedsYou);
        for _ in 0..90 {
            look.frame(0.033, Signals::default());
        }
        let dots = look.frame(0.033, Signals::default()).to_vec();
        // The button lies left above the panel, so the picture has to grow to that side.
        let ring = (-200.0, -300.0, 120.0, 40.0);
        let mut wish = Wish {
            mood: Mood::NeedsYou,
            words: "Press \"Pay $12\" in \"Practice\"?\nThere is an amount of money on it".into(),
            hint: "Hold F9 until the bar is full: yes.   Tap it: no.   Esc: stop.".into(),
            ring: None,
            held: 0.0,
            at: 1,
            quit: false,
        };
        let k = 1.5;
        for held in [0.0, 0.5, 1.0] {
            wish.held = held;
            let (p, at) = unsafe { Canvas::default().picture(&dots, k, &wish, Some(ring), 1.0) }.unwrap();
            let px = |x: f32, y: f32| amber(&p, x * k - at.0 as f32, y * k - at.1 as f32);
            assert!(px(-140.0, -300.0) && px(-200.0, -280.0) && px(-80.0, -280.0), "a ring on all sides");
            assert!(!px(-140.0, -280.0), "and nothing on the button itself");
            let bar = |part: f32| px(LEFT + (W - LEFT - 22.0) * part, H - 6.5);
            assert_eq!((bar(0.05), bar(0.45), bar(0.55), bar(0.95)), (held > 0.0, held > 0.0, held > 0.9, held > 0.9), "{held}");
            if let Ok(f) = std::env::var("TALK_IT_DONE_PICTURE") {
                let mut out = format!("P6 {} {} 255\n", p.width(), p.height()).into_bytes();
                out.extend(p.pixels().iter().flat_map(|c| [c.red(), c.green(), c.blue()]));
                std::fs::write(format!("{f}-{held}.ppm"), out).unwrap();
            }
        }
    }
}
