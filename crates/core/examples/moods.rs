//! Writes every mood as one SVG, to look at: cargo run -p line-core --example moods > moods.svg
use line_core::look::{Look, Signals, H, W};
use line_core::world::Mood;
fn main() {
    let all = [Mood::Resting, Mood::Listening, Mood::Thinking, Mood::Pointing(0, 0, 0, 0), Mood::NeedsYou, Mood::Speaking, Mood::Done, Mood::Unsure, Mood::Failed];
    println!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {} {}' style='background:#223'>", W * 2.0 + 40.0, (H + 30.0) * 5.0);
    for (k, m) in all.iter().enumerate() {
        let mut l = Look::default();
        l.set(*m);
        let mut dots = vec![];
        for _ in 0..50 {
            dots = l.frame(1.0 / 30.0, Signals { loud: 0.7, target: Some((560.0, 40.0, 90.0, 32.0)) }).to_vec();
        }
        println!("<g transform='translate({},{})'><text x='4' y='24' fill='#99a' font-size='18'>{m:?}</text>", (k % 2) as f32 * (W + 40.0), (k / 2) as f32 * (H + 30.0));
        let mut d = String::new();
        let mut up = true;
        for p in &dots {
            if p.ink == 0.0 {
                up = true;
                continue;
            }
            d += &format!("{}{:.1} {:.1}", if up { "M" } else { "L" }, p.x, p.y);
            up = false;
        }
        println!("<path d='{d}' fill='none' stroke='#fff' stroke-width='3' stroke-linejoin='round' stroke-linecap='round'/>");
        for p in dots.iter().filter(|p| p.eye != 0) {
            println!("<circle cx='{:.1}' cy='{:.1}' r='1' fill='{}'/>", p.x, p.y, if p.eye == -5 { "#f0f" } else { "#fa0" });
        }
        println!("</g>");
    }
    println!("</svg>");
}
