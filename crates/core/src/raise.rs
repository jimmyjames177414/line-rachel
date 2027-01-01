//! touches: nothing
//! What a raised hand looks like, and how long it has to be there. Two small models find the palm and the 21 points of a
//! hand; this file cuts out what they look at, reads what they answer, and decides. A raised hand only opens the microphone.

/// One picture of the camera: four bytes per dot, blue first.
pub struct Frame<'a> {
    pub w: usize,
    pub h: usize,
    pub dots: &'a [u8],
}
impl Frame<'_> {
    /// Red, green, blue. Outside of the picture it is black.
    fn at(&self, x: i64, y: i64) -> [f32; 3] {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return [0.0; 3];
        }
        let i = (y as usize * self.w + x as usize) * 4;
        self.dots.get(i..i + 3).map(|d| [d[2] as f32, d[1] as f32, d[0] as f32]).unwrap_or([0.0; 3])
    }
    /// Between four dots.
    fn between(&self, x: f32, y: f32) -> [f32; 3] {
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let p = |dx, dy| self.at(x0 as i64 + dx, y0 as i64 + dy);
        let (a, b, c, d) = (p(0, 0), p(1, 0), p(0, 1), p(1, 1));
        std::array::from_fn(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy)
    }
}

/// A square of the picture: its left top corner and its side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Square {
    pub x: f32,
    pub y: f32,
    pub side: f32,
}
/// The model looks at a square. A wide picture is looked at as two that overlap: in one look a hand two steps away would be
/// too small.
pub fn squares(w: usize, h: usize) -> Vec<Square> {
    let side = w.min(h) as f32;
    let (right, low) = (w as f32 - side, h as f32 - side);
    let first = Square { x: 0.0, y: 0.0, side };
    if right.max(low) < side * 0.1 {
        return vec![first];
    }
    vec![first, Square { x: right, y: low, side }]
}

/// The side of what the palm model looks at, and of what the model for the 21 points looks at.
pub const PALM: usize = 192;
pub const POINTS: usize = 224;
/// So many places the palm model answers for, with 18 numbers each.
pub const PLACES: usize = 2016;

/// The square, made small: every dot is the middle of the dots it stands for.
pub fn small(f: &Frame, s: Square) -> Vec<f32> {
    let step = s.side / PALM as f32;
    let mut out = Vec::with_capacity(PALM * PALM * 3);
    for y in 0..PALM {
        for x in 0..PALM {
            let (from_x, from_y) = (s.x + x as f32 * step, s.y + y as f32 * step);
            let (x0, y0) = (from_x as i64, from_y as i64);
            let (x1, y1) = (((from_x + step) as i64).max(x0 + 1), ((from_y + step) as i64).max(y0 + 1));
            let mut sum = [0.0f32; 3];
            for py in y0..y1 {
                for px in x0..x1 {
                    let d = f.at(px, py);
                    (0..3).for_each(|i| sum[i] += d[i]);
                }
            }
            let n = ((x1 - x0) * (y1 - y0)) as f32 * 255.0;
            out.extend(sum.map(|v| v / n));
        }
    }
    out
}

type P = (f32, f32);
fn minus(a: P, b: P) -> P {
    (a.0 - b.0, a.1 - b.1)
}
fn long(a: P) -> f32 {
    a.0.hypot(a.1)
}
/// How far it leans from straight up, in degrees.
fn lean(a: P) -> f32 {
    a.0.atan2(-a.1).to_degrees().abs()
}

/// A palm: the wrist, the roots of the four fingers, and two points of the thumb.
#[derive(Clone, Debug, PartialEq)]
pub struct Palm {
    pub sure: f32,
    pub points: [P; 7],
}
impl Palm {
    fn size(&self) -> f32 {
        long(minus(self.points[2], self.points[0]))
    }
    /// A palm that hangs, or lies on a desk, needs no second look.
    pub fn may_be_up(&self) -> bool {
        lean(minus(self.points[2], self.points[0])) <= LEAN_KEPT + 10.0
    }
}

/// The middle of place `i`: a grid of 24 by 24 with two places each, then one of 12 by 12 with six.
fn place(i: usize) -> P {
    let (grid, n) = if i < 24 * 24 * 2 { (24, i / 2) } else { (12, (i - 24 * 24 * 2) / 6) };
    (((n % grid) as f32 + 0.5) / grid as f32, ((n / grid) as f32 + 0.5) / grid as f32)
}

/// What the palm model answered, as places in the whole picture. The surest first, each hand once, at most three.
pub fn palms(boxes: &[f32], scores: &[f32], s: Square) -> Vec<Palm> {
    let mut found: Vec<Palm> = scores
        .iter()
        .zip(boxes.as_chunks::<18>().0)
        .enumerate()
        .filter(|(_, (x, _))| **x > 0.0)
        .map(|(i, (x, b))| {
            let m = place(i);
            let p = |k: usize| (s.x + (b[4 + 2 * k] / PALM as f32 + m.0) * s.side, s.y + (b[5 + 2 * k] / PALM as f32 + m.1) * s.side);
            Palm { sure: 1.0 / (1.0 + (-x).exp()), points: std::array::from_fn(p) }
        })
        .collect();
    found.sort_by(|a, b| b.sure.total_cmp(&a.sure));
    once(found)
}
/// The same hand is often found at several places, and in both squares.
pub fn once(found: Vec<Palm>) -> Vec<Palm> {
    let mut out: Vec<Palm> = vec![];
    for p in found {
        if out.len() < 3 && !out.iter().any(|o| long(minus(o.points[2], p.points[2])) < o.size().max(p.size())) {
            out.push(p);
        }
    }
    out
}

/// Where the square for the second model lies: turned, so that the fingers point up in it.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    corner: P,
    /// One dot to the right and one dot down in the square, as steps in the picture.
    right: P,
    down: P,
}
impl Turn {
    pub fn of(p: &Palm) -> Self {
        let wrist = p.points[0];
        let up = minus(p.points[2], wrist);
        let n = long(up).max(0.001);
        let (up, side) = ((up.0 / n, up.1 / n), (-up.1 / n, up.0 / n));
        // The seven points, seen from the wrist: to the side, and along the palm.
        let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for q in p.points {
            let d = minus(q, wrist);
            let (a, b) = (d.0 * side.0 + d.1 * side.1, d.0 * up.0 + d.1 * up.1);
            lo = (lo.0.min(a), lo.1.min(b));
            hi = (hi.0.max(a), hi.1.max(b));
        }
        let palm = (hi.0 - lo.0).max(hi.1 - lo.1).max(1.0);
        // The fingers are above the palm, so the square is three palms large and its middle lies higher.
        let (half, mid) = (palm * 1.5, ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0 + palm * 0.4));
        let dot = palm * 3.0 / POINTS as f32;
        let at = |a: f32, b: f32| (wrist.0 + side.0 * a + up.0 * b, wrist.1 + side.1 * a + up.1 * b);
        Turn { corner: at(mid.0 - half, mid.1 + half), right: (side.0 * dot, side.1 * dot), down: (-up.0 * dot, -up.1 * dot) }
    }
    fn to_picture(self, x: f32, y: f32) -> P {
        (self.corner.0 + self.right.0 * x + self.down.0 * y, self.corner.1 + self.right.1 * x + self.down.1 * y)
    }
    pub fn cut(&self, f: &Frame) -> Vec<f32> {
        let mut out = Vec::with_capacity(POINTS * POINTS * 3);
        for y in 0..POINTS {
            for x in 0..POINTS {
                let (px, py) = self.to_picture(x as f32, y as f32);
                out.extend(f.between(px, py).map(|v| v / 255.0));
            }
        }
        out
    }
}

/// How far a hand may lean: to open the microphone, and to keep it open while he talks and moves.
const LEAN: f32 = 40.0;
const LEAN_KEPT: f32 = 60.0;
/// Less sure than this: it isn't a hand.
const SURE: f32 = 0.6;
/// A palm shorter than this part of the picture belongs to somebody far behind him.
const NEAR: f32 = 0.04;

/// Is this an open hand that points up? `points` are the 21 points in the cut square, three numbers each. `kept`: the
/// microphone is open already, so a hand that sinks a little or bends a finger still counts.
pub fn raised(points: &[f32], sure: f32, turn: &Turn, height: usize, kept: bool) -> bool {
    if points.len() < 63 || sure.is_nan() || sure < SURE {
        return false;
    }
    let p = |i: usize| turn.to_picture(points[i * 3], points[i * 3 + 1]);
    let palm = minus(p(9), p(0));
    let n = long(palm);
    if n < NEAR * height as f32 || lean(palm) > if kept { LEAN_KEPT } else { LEAN } {
        return false;
    }
    // From the root to the tip: how straight, how long beside the palm, how much of it goes up, and how far it leans from the
    // palm, in degrees.
    let finger = |root: usize| {
        let all: f32 = (root..root + 3).map(|i| long(minus(p(i + 1), p(i)))).sum();
        let way = minus(p(root + 3), p(root));
        let l = long(way).max(0.001);
        (l / all.max(0.001), l / n, -way.1 / l, ((way.0 * palm.0 + way.1 * palm.1) / (l * n)).clamp(-1.0, 1.0).acos().to_degrees())
    };
    let f = [finger(5), finger(9), finger(13), finger(17)];
    if kept {
        return f.iter().filter(|x| x.0 > 0.8 && x.1 > 0.35 && x.2 > 0.2).count() >= 3;
    }
    // A hand that holds a phone or a cup bends over it: from the camera its palm looks short, and its fingers long and
    // askew. The back of a raised hand looks short, too, but there the fingers go on straight.
    let long_as = f[1].1;
    let shape = long_as < 1.15 || long_as < 1.4 && f.iter().map(|x| x.3).sum::<f32>() / 4.0 < 15.0;
    f.iter().all(|x| x.0 > 0.85 && x.2 > 0.5) && shape && f[3].1 > 0.42
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    /// It went up and stayed: listen.
    Up,
    /// It is down again: that was all.
    Down,
    /// It was up for so long that it may be a picture on the wall.
    TooLong,
}

/// So long it has to stay up. A hand that scratches a head or greets somebody is no sign.
pub const UP_MS: u64 = 2000;
/// At least so many looks have to find it, and two of three. Not more, or it would never count on a slow PC.
const UP_LOOKS: u32 = 4;
/// From this one on it is on its way, and may lean and move as while he talks.
const COMING_LOOKS: u32 = 3;
/// From the first look that doesn't find it. One blurred picture is not enough, also when the camera had stopped before it.
pub const DOWN_MS: u64 = 600;
const DOWN_LOOKS: u32 = 3;
pub const LONGEST_MS: u64 = 60_000;
/// So long it may be missed on its way. In two seconds a look or two goes wrong.
const GAP_MS: u64 = 500;

#[derive(Debug, Default)]
enum Is {
    /// A hand that is there from the start doesn't count. It has to be down once.
    #[default]
    Unknown,
    Down,
    Up(u64),
}
#[derive(Debug, Default)]
pub struct Watch {
    is: Is,
    /// Since when it has been on its way, and in how many looks of how many it was seen.
    first: u64,
    looks: u32,
    all: u32,
    /// Since when it has been missed, and how often in a row.
    missed: u64,
    misses: u32,
}
impl Watch {
    pub fn up(&self) -> bool {
        matches!(self.is, Is::Up(_))
    }
    /// It is up, or on its way.
    pub fn kept(&self) -> bool {
        self.up() || self.looks >= COMING_LOOKS
    }
    /// One look at the picture of the camera.
    pub fn look(&mut self, now: u64, seen: bool) -> Option<Hand> {
        if seen {
            if self.looks == 0 {
                (self.first, self.all) = (now, 0);
            }
            self.looks += 1;
            self.misses = 0;
        } else {
            if self.misses == 0 {
                self.missed = now;
            }
            self.misses += 1;
        }
        self.all += 1;
        // Seen too seldom, or gone for a moment: it begins anew.
        if self.looks * 3 < self.all * 2 || self.misses >= DOWN_LOOKS && now.saturating_sub(self.missed) >= GAP_MS {
            (self.looks, self.all) = (0, 0);
        }
        let gone = self.misses >= DOWN_LOOKS && now.saturating_sub(self.missed) >= DOWN_MS;
        match self.is {
            Is::Unknown | Is::Up(_) if gone => {
                let was = self.up();
                self.is = Is::Down;
                was.then_some(Hand::Down)
            }
            Is::Down if seen && self.looks >= UP_LOOKS && now - self.first >= UP_MS => {
                self.is = Is::Up(now);
                Some(Hand::Up)
            }
            Is::Up(since) if now.saturating_sub(since) >= LONGEST_MS => {
                self.is = Is::Unknown;
                Some(Hand::TooLong)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An open hand in the cut square, fingers up: wrist, thumb, then four fingers of four points.
    fn open() -> Vec<f32> {
        let mut p = vec![(112.0, 190.0), (85.0, 175.0), (65.0, 155.0), (52.0, 138.0), (42.0, 122.0)];
        for (x, root, step) in [(88.0, 120.0, 22.0), (106.0, 115.0, 24.0), (124.0, 119.0, 22.0), (141.0, 128.0, 17.0)] {
            (0..4).for_each(|i| p.push((x, root - step * i as f32)));
        }
        p.into_iter().flat_map(|(x, y)| [x, y, 0.0]).collect()
    }
    fn straight() -> Turn {
        Turn { corner: (100.0, 50.0), right: (1.0, 0.0), down: (0.0, 1.0) }
    }
    fn leaning(degrees: f32) -> Turn {
        let (s, c) = degrees.to_radians().sin_cos();
        Turn { corner: (300.0, 200.0), right: (c, s), down: (-s, c) }
    }
    /// The last two parts of these fingers fold back to the palm.
    fn folded(fingers: &[usize]) -> Vec<f32> {
        let mut p = open();
        for f in fingers {
            let root = 5 + 4 * f;
            p[(root + 2) * 3 + 1] = p[root * 3 + 1] - 6.0;
            p[(root + 3) * 3 + 1] = p[root * 3 + 1] + 8.0;
        }
        p
    }

    #[test]
    fn an_open_hand_that_points_up() {
        let is = |p: &[f32], sure, t: &Turn, kept| raised(p, sure, t, 360, kept);
        assert!(is(&open(), 0.95, &straight(), false));
        assert!(is(&open(), 0.95, &leaning(30.0), false) && is(&open(), 0.95, &leaning(-30.0), false));
        assert!(!is(&open(), 0.3, &straight(), false), "the model isn't sure that it is a hand");
        assert!(!is(&open(), f32::NAN, &straight(), true) && !is(&[], 1.0, &straight(), true));
        assert!(!raised(&open(), 0.95, &straight(), 4000, false), "far behind him");
        for d in [90.0, 180.0, -90.0] {
            assert!(!is(&open(), 0.95, &leaning(d), false) && !is(&open(), 0.95, &leaning(d), true), "{d}");
        }
    }
    #[test]
    fn other_hands_are_no_sign() {
        let is = |p: &[f32], kept| raised(p, 0.95, &straight(), 360, kept);
        for f in [&[0, 1, 2, 3][..], &[1, 2, 3], &[2, 3], &[0, 3], &[3], &[0]] {
            assert!(!is(&folded(f), false), "{f:?}");
        }
        assert!(!is(&folded(&[0, 1, 2, 3]), true), "a fist closes the microphone");
        // Around a phone: the same fingers over a palm that looks short.
        let mut phone = open();
        phone[1] = 168.0;
        assert!(is(&phone, false), "this much is the back of a raised hand");
        phone[1] = 160.0;
        assert!(!is(&phone, false));
        // The palm as short as in the first one, and the fingers go to the side.
        phone[1] = 168.0;
        (5..21).for_each(|i| phone[i * 3] += (120.0 - phone[i * 3 + 1]).max(0.0) * 0.5);
        assert!(!is(&phone, false));
    }
    #[test]
    fn while_he_talks_it_may_move_a_little() {
        assert!(!raised(&open(), 0.95, &leaning(50.0), 360, false) && raised(&open(), 0.95, &leaning(50.0), 360, true));
        assert!(raised(&folded(&[3]), 0.95, &straight(), 360, true));
    }

    /// One look every 120 ms. Returns what happened, and when.
    fn run(w: &mut Watch, from: u64, seen: &[(u64, bool)]) -> Vec<(u64, Hand)> {
        let (mut t, mut out) = (from, vec![]);
        for (ms, s) in seen {
            let end = t + ms;
            while t < end {
                out.extend(w.look(t, *s).map(|h| (t - from, h)));
                t += 120;
            }
        }
        out
    }
    #[test]
    fn up_listens_and_down_ends() {
        let mut w = Watch::default();
        let e = run(&mut w, 5_000, &[(2000, false), (6000, true), (2000, false)]);
        assert_eq!(e.iter().map(|x| x.1).collect::<Vec<_>>(), [Hand::Up, Hand::Down]);
        assert!((4000..4200).contains(&e[0].0), "{e:?}");
        assert!((8600..8900).contains(&e[1].0), "{e:?}");
    }
    #[test]
    fn a_hand_that_passes_by_is_no_sign() {
        let mut w = Watch::default();
        let e = run(&mut w, 0, &[(2000, false), (1800, true), (700, false), (1800, true), (700, false), (240, true), (2000, false)]);
        assert_eq!(e, []);
    }
    /// One look every `step` ms, and these of them in turn find a hand. When it counts, in ms.
    fn counts(step: u64, turn: &[bool]) -> Option<u64> {
        let mut w = Watch::default();
        (0..10).for_each(|i| assert_eq!(w.look(i * step, false), None));
        let from = 10 * step;
        (0..10_000 / step).map(|i| i * step).zip(turn.iter().cycle()).find(|(t, s)| w.look(from + t, **s) == Some(Hand::Up)).map(|x| x.0)
    }
    #[test]
    fn a_slow_pc_counts_too_and_a_flicker_does_not() {
        assert_eq!(counts(100, &[true]), Some(2000));
        assert_eq!(counts(520, &[true]), Some(2080));
        assert_eq!(counts(900, &[true]), Some(2700));
        // Every sixth look misses it, or two in a row.
        assert!(counts(260, &[true, true, true, true, true, false]).is_some_and(|t| t < 2400));
        assert!(counts(260, &[true, true, true, true, true, true, false, false]).is_some_and(|t| t < 2700));
        for turn in [&[true, false][..], &[true, true, false, false, false], &[true, false, false, false]] {
            assert_eq!(counts(100, turn), None, "{turn:?}");
        }
    }
    #[test]
    fn a_hand_missed_for_a_moment_is_still_up() {
        let mut w = Watch::default();
        let e = run(&mut w, 0, &[(1200, false), (720, true), (360, false), (1200, true), (480, false), (2000, true)]);
        assert_eq!(e.iter().map(|x| x.1).collect::<Vec<_>>(), [Hand::Up], "{e:?}");
        assert!(w.up());
    }
    #[test]
    fn a_camera_that_stops_for_a_moment_is_no_hand_that_goes_down() {
        let mut w = Watch::default();
        run(&mut w, 0, &[(1200, false), (3120, true)]);
        assert!(w.up());
        // Two seconds without any picture, then one that is blurred, and the hand is still there.
        assert_eq!((w.look(6400, false), w.look(6500, true), w.look(8400, false), w.look(8500, false), w.look(8600, true)), (None, None, None, None, None));
        assert!(w.up());
        let e = run(&mut w, 8700, &[(1500, false)]);
        assert_eq!(e.iter().map(|x| x.1).collect::<Vec<_>>(), [Hand::Down]);
    }
    #[test]
    fn a_hand_that_stays_is_let_go_after_a_minute() {
        let mut w = Watch::default();
        assert_eq!(run(&mut w, 0, &[(300_000, true)]), [], "it was there when the camera started");
        let mut w = Watch::default();
        let e = run(&mut w, 0, &[(1200, false), (200_000, true), (1200, false), (3000, true)]);
        assert_eq!(e.iter().map(|x| x.1).collect::<Vec<_>>(), [Hand::Up, Hand::TooLong, Hand::Up], "{e:?}");
        assert!((63_000..64_500).contains(&e[1].0), "{e:?}");
    }

    #[test]
    fn places_of_the_palm_model() {
        assert_eq!(place(0), (0.5 / 24.0, 0.5 / 24.0));
        assert_eq!(place(1), place(0));
        assert_eq!(place(24 * 2), (0.5 / 24.0, 1.5 / 24.0));
        assert_eq!(place(1152), (0.5 / 12.0, 0.5 / 12.0));
        assert_eq!(place(PLACES - 1), (11.5 / 12.0, 11.5 / 12.0));
    }
    #[test]
    fn each_hand_is_found_once() {
        let (mut boxes, mut scores) = (vec![0.0f32; PLACES * 18], vec![-9.0f32; PLACES]);
        // Two places side by side see the same hand, a third sees another one.
        for (i, x) in [(610, 2.0), (612, 3.0), (40, 1.0)] {
            scores[i] = x;
            (boxes[i * 18 + 5], boxes[i * 18 + 9]) = (20.0, -20.0);
        }
        let s = Square { x: 280.0, y: 0.0, side: 360.0 };
        let p = palms(&boxes, &scores, s);
        assert_eq!(p.len(), 2, "{p:?}");
        assert!(p[0].sure > p[1].sure && p[0].may_be_up());
        let m = place(612);
        assert_eq!(p[0].points[0], (280.0 + m.0 * 360.0, (20.0 / 192.0 + m.1) * 360.0));
        assert_eq!(once([p.clone(), p].concat()).len(), 2, "the two squares overlap");
    }
    #[test]
    fn a_wide_picture_is_two_squares() {
        assert_eq!(squares(640, 360), [Square { x: 0.0, y: 0.0, side: 360.0 }, Square { x: 280.0, y: 0.0, side: 360.0 }]);
        assert_eq!(squares(480, 480).len(), 1);
    }
    #[test]
    fn the_cut_square_is_turned_back() {
        // A palm that leans to the right: in the square its wrist is below its middle finger.
        let wrist = (100.0, 200.0);
        let at = |a: f32, b: f32| (wrist.0 + 0.6 * b + 0.8 * a, wrist.1 - 0.8 * b + 0.6 * a);
        let p = Palm { sure: 1.0, points: [wrist, at(-20.0, 48.0), at(0.0, 50.0), at(15.0, 46.0), at(28.0, 40.0), at(-18.0, 10.0), at(-30.0, 25.0)] };
        let t = Turn::of(&p);
        let inside = |q: P| {
            let (d, n) = (minus(q, t.corner), long(t.right).powi(2));
            ((d.0 * t.right.0 + d.1 * t.right.1) / n, (d.0 * t.down.0 + d.1 * t.down.1) / n)
        };
        let (w, m) = (inside(p.points[0]), inside(p.points[2]));
        assert!((w.0 - m.0).abs() < 0.5 && w.1 > m.1 && w.1 < 224.0 && m.1 > 80.0, "{w:?} {m:?}");
        let dots: Vec<u8> = (0..300 * 300).flat_map(|i| [(i % 300 / 2) as u8, 0, 0, 255]).collect();
        let c = t.cut(&Frame { w: 300, h: 300, dots: &dots });
        assert_eq!(c.len(), POINTS * POINTS * 3);
        let (x, y) = (w.0.round() as usize, w.1.round() as usize);
        assert!((c[(y * POINTS + x) * 3 + 2] * 255.0 - 50.0).abs() < 1.5);
    }
    #[test]
    fn a_small_picture_keeps_its_colours() {
        let dots: Vec<u8> = (0..400 * 200).flat_map(|i| if i % 400 < 200 { [0, 0, 255, 255] } else { [255, 0, 0, 255] }).collect();
        let f = Frame { w: 400, h: 200, dots: &dots };
        let s = squares(400, 200);
        let (l, r) = (small(&f, s[0]), small(&f, s[1]));
        assert_eq!((l.len(), &l[..3], &r[r.len() - 3..]), (PALM * PALM * 3, &[1.0, 0.0, 0.0][..], &[0.0, 0.0, 1.0][..]));
    }
}
