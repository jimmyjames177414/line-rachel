//! touches: nothing
//! The line: one stroke that lies along the bottom of the screen, becomes Rachel, runs to the button that is about to be
//! pressed, ties an amber knot when he is needed and ends in a tick when the result was checked.
//! Here are only points. Painting them is the job of the Windows part.
use crate::world::Mood;
use std::f32::consts::TAU;

/// Size of the strip the line lives in, before scaling for the screen.
pub const W: f32 = 760.0;
pub const H: f32 = 250.0;
/// Height of the line in the strip.
pub const BASE: f32 = 212.0;
const FACE: f32 = 0.5;
const FACE_X: f32 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    pub x: f32,
    pub y: f32,
    /// 0: the pen is up. 1: a full line.
    pub ink: f32,
    /// -1 the iris, -5 a lid, 0 anything else.
    pub eye: i8,
    /// 0 white, 1 amber, 2 green.
    pub tint: u8,
}

struct Point {
    x: f32,
    y: f32,
    d: [(f32, f32); 6],
    ink: f32,
    /// How much it follows a glance, how much it is hair, and where in the breeze.
    glance: f32,
    hair: f32,
    phase: f32,
    eye: i8,
}

struct Bytes<'a>(&'a [u8]);
impl Bytes<'_> {
    fn next(&mut self) -> f32 {
        let (a, b) = self.0.split_at(2);
        self.0 = b;
        i16::from_le_bytes([a[0], a[1]]) as f32
    }
}

pub struct Look {
    face: Vec<Point>,
    signs: Vec<Vec<(f32, f32, f32)>>,
    last: Vec<Dot>,
    from: Option<(f32, Vec<Dot>)>,
    mood: Mood,
    since: f32,
    /// closed, talk1, talk2, look, smile, surprised: where they are now.
    e: [f32; 6],
    glance: f32,
    blink: f32,
    t: f32,
    talk: f32,
    /// Rachel sits in the line. Without her it is only the line.
    pub rachel: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Signals {
    /// Loudness of his voice or of its own, 0 to 1.
    pub loud: f32,
    /// The button it is about to press, in strip coordinates: x, y, width, height.
    pub target: Option<(f32, f32, f32, f32)>,
}

const BEND: f32 = 0.35;
const EVEN: usize = 900;

impl Default for Look {
    fn default() -> Self {
        let mut b = Bytes(include_bytes!("../../../look/rachel.bin"));
        let n = b.next() as usize;
        let face = (0..n)
            .map(|_| {
                let (x, y) = (b.next() / 20.0, b.next() / 20.0);
                let mut d = [(0.0, 0.0); 6];
                for e in &mut d {
                    *e = (b.next() / 100.0, b.next() / 100.0);
                }
                Point { x, y, d, ink: b.next() / 1000.0, glance: b.next() / 1000.0, hair: b.next() / 1000.0, phase: b.next() / 1000.0, eye: b.next() as i8 }
            })
            .collect();
        let mut b = Bytes(include_bytes!("../../../look/signs.bin"));
        let count = b.next() as usize;
        let signs = (0..count).map(|_| (0..b.next() as usize).map(|_| (b.next() / 20.0, b.next() / 20.0, b.next() / 1000.0)).collect()).collect();
        Look { face, signs, last: vec![], from: None, mood: Mood::Resting, since: 0.0, e: [0.0; 6], glance: 0.0, blink: 2.5, t: 0.0, talk: 0.0, rachel: true }
    }
}

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn same_kind(a: Mood, b: Mood) -> bool {
    std::mem::discriminant(&a) == std::mem::discriminant(&b)
}

impl Look {
    pub fn set(&mut self, mood: Mood) {
        if self.mood == mood {
            return;
        }
        if !same_kind(self.mood, mood) || matches!(mood, Mood::Pointing(..)) {
            self.from = Some((self.t, even(&self.last)));
        }
        self.mood = mood;
        self.since = self.t;
    }
    pub fn mood(&self) -> Mood {
        self.mood
    }
    pub fn age(&self) -> f32 {
        self.t - self.since
    }

    /// How far her mouth is open while it says something, in any mood.
    pub fn talk(&mut self, m: f32) {
        self.talk = m.clamp(0.0, 1.0);
    }

    /// The line, `dt` seconds later.
    pub fn frame(&mut self, dt: f32, s: Signals) -> &[Dot] {
        self.t += dt;
        let t = self.t;
        let loud = s.loud.clamp(0.0, 1.0);
        let mut goal = [0.0f32; 6];
        let mut look_to = 0.0;
        match self.mood {
            Mood::Listening => (goal[4], look_to) = (0.4, 0.0),
            Mood::Thinking => (goal[3], look_to) = (if (t * 0.8).sin() > 0.0 { 0.8 } else { 0.0 }, 0.7 * (t * 0.9).sin()),
            Mood::Pointing(..) => look_to = 1.0,
            Mood::NeedsYou => goal[5] = 0.5,
            Mood::Speaking => goal[4] = 0.2,
            Mood::Done => goal[4] = 1.0,
            Mood::Unsure | Mood::Failed => goal[3] = 0.9,
            Mood::Resting => {}
        }
        let m = if self.mood == Mood::Speaking { loud } else { self.talk };
        if m > 0.0 {
            goal[1] = if m < 0.5 { m * 2.0 } else { 2.0 - m * 2.0 };
            goal[2] = (m * 2.0 - 1.0).max(0.0);
        }
        if t > self.blink {
            self.blink = t + 2.6 + 1.9 * (t * 7.3).sin().abs();
        }
        if self.blink - t < 0.12 {
            goal[0] = 1.1;
        }
        let quick = 1.0 - (-dt * 26.0).exp();
        let slow = 1.0 - (-dt * 8.0).exp();
        for (i, (e, g)) in self.e.iter_mut().zip(goal).enumerate() {
            *e = mix(*e, g, if i < 3 { quick } else { slow });
        }
        self.glance = mix(self.glance, look_to, slow);

        let mut p = Pen { dots: vec![], x: 0.0, t };
        p.dot(0.0, BASE + p.swell(0.0), 1.0, 0, 0);
        p.run(FACE_X, 0.0, 0);
        if self.rachel {
            self.face(&mut p);
        }
        let age = self.age();
        match self.mood {
            Mood::Listening => p.run(W, 5.0 + 34.0 * loud, 0),
            Mood::Speaking => p.run(W, 4.0 + 14.0 * loud, 0),
            Mood::Thinking => {
                p.run(p.x + 90.0, 0.0, 0);
                for i in 0..3 {
                    let r = 9.0 + 4.0 * (t * 2.6 - i as f32 * 0.9).sin();
                    p.curl(r, 0);
                    p.run(p.x + 46.0, 0.0, 0);
                }
                p.run(W, 0.0, 0);
            }
            Mood::NeedsYou => {
                p.run(p.x + 60.0, 0.0, 1);
                p.sign(&self.signs[1], 0.2, 1, 1.0 + 0.04 * (t * 3.0).sin());
                p.run(W, 0.0, 1);
            }
            Mood::Done => {
                p.run(p.x + 70.0, 0.0, 0);
                p.sign(&self.signs[0], 0.2 * ease(age / 0.3).max(0.05), 2, 1.0);
                p.run(W, 0.0, 0);
            }
            // The line breaks: it did not see that the task is done.
            Mood::Unsure | Mood::Failed => {
                p.run(p.x + 90.0, 0.0, 0);
                let gap = 70.0 * ease(age / 0.3);
                let drop = if self.mood == Mood::Failed { 16.0 * ease(age / 0.4) } else { 0.0 };
                let x = p.x;
                p.dot(x + gap, BASE + drop, 0.0, 0, 0);
                p.x = x + gap;
                let from = p.dots.len();
                p.run(W, 0.0, 0);
                for d in &mut p.dots[from..] {
                    d.y += drop;
                }
            }
            Mood::Pointing(..) => match s.target {
                Some((x, y, w, h)) => p.around(x, y, w, h),
                None => p.run(W, 0.0, 0),
            },
            Mood::Resting => p.run(W, 0.0, 0),
        }
        let mut dots = p.dots;
        if let Some((t0, old)) = &self.from {
            let u = (t - t0) / BEND;
            if u >= 1.0 || old.len() != EVEN {
                self.from = None;
            } else {
                let new = even(&dots);
                let u = ease(u);
                dots = old.iter().zip(new).map(|(a, b)| Dot { x: mix(a.x, b.x, u), y: mix(a.y, b.y, u), ..if u < 0.5 { *a } else { b } }).collect();
            }
        }
        self.last = dots;
        &self.last
    }

    fn face(&self, p: &mut Pen) {
        let Some(first) = self.face.first() else { return };
        let (x0, open) = (p.x, 1.0 - self.e[0].clamp(0.0, 1.0));
        let breeze = self.t * 1.55;
        let shut = self.e[0] > 0.55;
        let mut end = x0;
        for q in &self.face[1..] {
            let (mut x, mut y) = (q.x, q.y);
            for (i, (e, d)) in self.e.iter().zip(q.d).enumerate() {
                let e = if i > 3 { e * open } else { *e };
                x += d.0 * e;
                y += d.1 * e;
            }
            x += q.glance * self.glance * 7.0;
            if q.hair > 0.01 {
                let s = (breeze - q.phase).sin();
                x += q.hair * 7.0 * s;
                y += q.hair * 2.4 * s;
            }
            end = x0 + (x - first.x) * FACE;
            p.dots.push(Dot { x: end, y: BASE + y * FACE * (1.0 + 0.008 * breeze.sin()), ink: if q.ink < 0.4 { 0.0 } else { q.ink }, eye: if shut { 0 } else { q.eye }, tint: 0 });
        }
        p.x = end;
    }
}

struct Pen {
    dots: Vec<Dot>,
    x: f32,
    t: f32,
}

impl Pen {
    fn swell(&self, x: f32) -> f32 {
        1.4 * (x / 95.0 - self.t * 1.5).sin() + 0.8 * (x / 57.0 + self.t * 1.5).sin()
    }
    fn dot(&mut self, x: f32, y: f32, ink: f32, eye: i8, tint: u8) {
        self.dots.push(Dot { x, y, ink, eye, tint });
        self.x = x;
    }
    fn run(&mut self, to: f32, wave: f32, tint: u8) {
        let from = self.x;
        let y0 = self.dots.last().map(|d| d.y - BASE - self.swell(from)).unwrap_or(0.0);
        let n = (((to - from).abs() / 5.0) as usize).max(2);
        for i in 1..=n {
            let u = i as f32 / n as f32;
            let x = mix(from, to, u);
            let rise = wave * (u * std::f32::consts::PI).sin().max(0.0).powf(0.7) * (x / 11.0 - self.t * 9.0).sin();
            self.dot(x, BASE + self.swell(x) + y0 * (1.0 - ease(u * 4.0)) + rise, 1.0, 0, tint);
        }
    }
    fn curl(&mut self, r: f32, tint: u8) {
        let (x, y) = (self.x, self.dots.last().map(|d| d.y).unwrap_or(BASE));
        for i in 1..=22 {
            let a = i as f32 / 22.0 * TAU;
            self.dot(x + r * a.sin(), y - r * (1.0 - a.cos()), 1.0, 0, tint);
        }
    }
    fn sign(&mut self, sign: &[(f32, f32, f32)], size: f32, tint: u8, tall: f32) {
        let x0 = self.x;
        for q in sign.iter().skip(1) {
            self.dot(x0 + q.0 * size, BASE + q.1 * size * tall, if q.2 < 0.4 { 0.0 } else { 1.0 }, 0, tint);
        }
    }
    /// From the strip to the button and once around it.
    fn around(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let (rx, ry) = ((w / 2.0 * 1.25 + 10.0).min(w / 2.0 + 60.0), h / 2.0 * 1.25 + 10.0);
        self.run(self.x + 40.0, 0.0, 0);
        let (sx, sy) = (self.x, self.dots.last().map(|d| d.y).unwrap_or(BASE));
        // It arrives at the bottom of the ring when it comes from below, else at the top.
        let a0: f32 = if sy > cy { TAU / 4.0 } else { -TAU / 4.0 };
        let (ex, ey) = (cx + rx * a0.cos(), cy + ry * a0.sin());
        let far = ((ex - sx).powi(2) + (ey - sy).powi(2)).sqrt();
        let n = ((far / 7.0) as usize).clamp(12, 300);
        let pull = far * 0.45;
        for i in 1..=n {
            let u = i as f32 / n as f32;
            let v = 1.0 - u;
            let (b0, b1, b2, b3) = (v * v * v, 3.0 * v * v * u, 3.0 * v * u * u, u * u * u);
            self.dot(b0 * sx + b1 * (sx + pull) + b2 * (ex - pull * 0.6) + b3 * ex, b0 * sy + b1 * sy + b2 * ey + b3 * ey, 1.0, 0, 0);
        }
        let turn = if a0 > 0.0 { -1.0 } else { 1.0 };
        for i in 1..=64 {
            let a = a0 + turn * TAU * 1.03 * i as f32 / 64.0;
            self.dot(cx + rx * a.cos(), cy + ry * a.sin(), 1.0, 0, 0);
        }
    }
}

/// The same line with a fixed number of points, all equally far apart, so that one shape can bend into another.
fn even(dots: &[Dot]) -> Vec<Dot> {
    if dots.len() < 2 {
        return vec![];
    }
    let mut far = vec![0.0f32];
    for d in dots.windows(2) {
        far.push(far[far.len() - 1] + ((d[1].x - d[0].x).powi(2) + (d[1].y - d[0].y).powi(2)).sqrt());
    }
    let all = far[far.len() - 1];
    let mut i = 0;
    (0..EVEN)
        .map(|k| {
            let s = all * k as f32 / (EVEN - 1) as f32;
            while i + 2 < dots.len() && far[i + 1] < s {
                i += 1;
            }
            let u = if far[i + 1] > far[i] { ((s - far[i]) / (far[i + 1] - far[i])).clamp(0.0, 1.0) } else { 0.0 };
            Dot { x: mix(dots[i].x, dots[i + 1].x, u), y: mix(dots[i].y, dots[i + 1].y, u), ..dots[i] }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: [Mood; 9] = [Mood::Resting, Mood::Listening, Mood::Thinking, Mood::Pointing(1, 1, 1, 1), Mood::NeedsYou, Mood::Speaking, Mood::Done, Mood::Unsure, Mood::Failed];
    #[test]
    fn every_mood_is_a_line_without_holes_or_jumps() {
        let mut l = Look::default();
        for m in ALL {
            l.set(m);
            for _ in 0..90 {
                let s = Signals { loud: 0.7, target: Some((900.0, -400.0, 80.0, 30.0)) };
                let dots = l.frame(1.0 / 30.0, s);
                assert!(dots.len() > 500 && dots.iter().all(|d| d.x.is_finite() && d.y.is_finite()), "{m:?}");
                for d in dots.windows(2) {
                    let far = ((d[1].x - d[0].x).powi(2) + (d[1].y - d[0].y).powi(2)).sqrt();
                    assert!(far < 40.0 || d[1].ink == 0.0, "{m:?} jumps {far}");
                }
            }
        }
    }
    #[test]
    fn the_ring_goes_around_the_button() {
        let mut l = Look::default();
        l.set(Mood::Pointing(0, 0, 0, 0));
        let mut dots = vec![];
        for _ in 0..30 {
            dots = l.frame(1.0 / 30.0, Signals { loud: 0.0, target: Some((300.0, -500.0, 100.0, 40.0)) }).to_vec();
        }
        let ring = &dots[dots.len() - 64..];
        assert!(ring.iter().all(|d| !(302.0..398.0).contains(&d.x) || !(-498.0..-462.0).contains(&d.y)), "it never covers the words on the button");
        assert!(ring.iter().any(|d| d.x < 300.0) && ring.iter().any(|d| d.x > 400.0) && ring.iter().any(|d| d.y < -500.0) && ring.iter().any(|d| d.y > -460.0));
    }
    #[test]
    fn only_what_was_not_seen_breaks_the_line() {
        let broken = |m| {
            let mut l = Look::default();
            l.set(m);
            for _ in 0..40 {
                l.frame(1.0 / 30.0, Signals::default());
            }
            let dots = l.frame(0.01, Signals::default());
            dots.windows(2).any(|d| d[1].ink == 0.0 && (d[1].x - d[0].x) > 40.0)
        };
        assert!(broken(Mood::Unsure) && broken(Mood::Failed));
        assert!(!broken(Mood::Done) && !broken(Mood::Speaking) && !broken(Mood::NeedsYou));
    }
}
