//! The seven stories, and the plain windows they happen in. The windows are drawn from the same list of controls that the app's
//! thinking part gets.
use crate::draw::{Paper, Rgb};
use crate::pc::*;
use crate::{HIGH, STRIP, WIDE};
use line_core::screen::{Item, Role, Screen};
use line_core::session::Session;

pub type Story = (&'static str, fn() -> Film);
pub const ALL: &[Story] = &[("hero", hero), ("show-me", show_me), ("asks-first", asks_first), ("other-windows", other_windows), ("undo", undo), ("esc", esc), ("move-a-file", move_a_file)];

const X: i32 = 170;
const Y: i32 = 34;
const WW: i32 = 700;
const WH: i32 = 344;

fn letter(name: &str, text: &str) -> Screen {
    window(
        "letters",
        name,
        vec![field(1, "Letter", text, (X + 40, Y + 126, WW - 80, 140)), item(2, Role::Button, "Save", (X + 40, Y + 56, 84, 36)), item(3, Role::Button, "Print", (X + 136, Y + 56, 84, 36))],
    )
}
fn save(s: &mut Screen, what: &str) {
    if what == "Save" {
        s.items.push(item(9, Role::Text, "Saved", (X + 236, Y + 62, 90, 24)));
    }
}

fn hero() -> Film {
    let mut pc = Pc::new(
        letter("thank-you.docx", ""),
        save,
        &[r#"{"check":{"kind":"file_saved","path":"Documents\\thank-you.docx"},"last":true,"steps":[
            {"do":"type","n":1,"text":"Dear Anna,\nThank you for the lovely evening. Your soup was wonderful!"},{"do":"press","n":2}]}"#],
    );
    pc.task(&mut Session::default(), "Write a thank-you note to Anna and save it");
    pc.film(780, 2300)
}

fn settings(page: &[(&str, Role)], on: &str) -> Screen {
    let mut v = vec![];
    for (n, name) in ["Sound", "Screen", "Keyboard", "Privacy"].iter().enumerate() {
        v.push(Item { on: Some(*name == on), ..item(n as u32 + 1, Role::Tab, name, (X + 20, Y + 62 + n as i32 * 48, 170, 38)) });
    }
    for (n, (name, role)) in page.iter().enumerate() {
        v.push(item(n as u32 + 10, *role, name, (X + 230, Y + 62 + n as i32 * 58, 430, 46)));
    }
    window("settings", "Settings", v)
}
fn show_me() -> Film {
    let start = settings(&[("Volume", Role::Item), ("Microphone", Role::Item), ("Sounds", Role::Item)], "Sound");
    let press: Pressed = |s, what| match what {
        "Screen" => *s = settings(&[("Brightness", Role::Item), ("Text size", Role::Item), ("Night light", Role::Item)], "Screen"),
        "Text size" => *s = settings(&[("Text size", Role::Text), ("How large", Role::Slider)], "Screen"),
        _ => {}
    };
    let mut pc = Pc::new(start, press, &[r#"{"show":{"n":2,"say":"First press Screen."}}"#, r#"{"show":{"n":11,"say":"Now press Text size."},"last":true}"#]);
    pc.task(&mut Session::default(), "Where do I change the size of the text?");
    pc.film(780, 1700)
}

fn drafts(names: &[&str]) -> Screen {
    let mut v = vec![item(1, Role::Button, "Delete drafts", (X + WW - 200, Y + 56, 160, 38))];
    for (n, name) in names.iter().enumerate() {
        v.push(item(n as u32 + 2, Role::Item, name, (X + 40, Y + 112 + n as i32 * 56, WW - 80, 46)));
    }
    if names.is_empty() {
        v.push(item(9, Role::Text, "No drafts left", (X + WW / 2 - 60, Y + 170, 140, 26)));
    }
    window("notes", "Drafts", v)
}
fn asks_first() -> Film {
    let press: Pressed = |s, what| {
        if what == "Delete drafts" {
            *s = drafts(&[])
        }
    };
    let mut pc = Pc::new(
        drafts(&["Letter, first try", "Letter, second try", "Shopping list"]),
        press,
        &[r#"{"check":{"kind":"text_shown","text":"No drafts left"},"last":true,"steps":[{"do":"press","n":1}]}"#],
    );
    pc.task(&mut Session::default(), "Delete the old drafts");
    pc.film(780, 2300)
}

fn other_windows() -> Film {
    let mut pc = Pc::new(
        letter("anna.docx", "Dear Anna,\nI can't wait to see you! My train gets in at"),
        save,
        &[
            r#"{"windows":true}"#,
            r#"{"read":2}"#,
            r#"{"check":{"kind":"field_holds","name":"Letter","text":"2:05 PM on Friday"},"last":true,"steps":[{"do":"type","n":1,"text":" 2:05 PM on Friday."}]}"#,
        ],
    );
    let (x, y) = BACK;
    let mut trip = vec![];
    for (n, t) in ["My trip", "Leaves", "Friday, 9:40 AM", "Arrives", "Friday, 2:05 PM", "Seat", "Car 4, 61"].iter().enumerate().skip(1) {
        let n = n as i32 - 1;
        trip.push(item(n as u32 + 1, Role::Text, t, (x + 22 + n % 2 * 120, y + 66 + n / 2 * 46, 200, 26)));
    }
    pc.behind(window("notes", "My trip", trip));
    pc.task(&mut Session::default(), "Put in when my train arrives. It's in the other window");
    pc.film(780, 2600)
}

fn undo() -> Film {
    let mut pc = Pc::new(
        letter("sunday.docx", "Hello everyone,\nSee you on Sunday at noon."),
        save,
        &[r#"{"check":{"kind":"field_holds","name":"Letter","text":"I will bring a salad"},"last":true,"steps":[{"do":"type","n":1,"text":" I will bring a salad."}]}"#],
    );
    let mut s = Session::default();
    pc.task(&mut s, "Add that I will bring a salad");
    let start = pc.now;
    pc.now += 1500;
    pc.task(&mut s, "Undo that");
    pc.film(start / 60 * 60, 2600)
}

fn esc() -> Film {
    let mut pc = Pc::new(
        letter("invitation.docx", ""),
        save,
        &[r#"{"check":{"kind":"field_holds","name":"Letter","text":"Come hungry"},"last":true,"steps":[{"do":"type","n":1,
            "text":"Dear neighbours,\nOn Saturday we light the grill in the garden. Come at five and bring a chair. Come hungry!"}]}"#],
    );
    pc.esc_after = Some(73);
    pc.task(&mut Session::default(), "Write an invitation for Saturday");
    pc.now += 500;
    pc.ev(Ev::Key("Esc", false));
    pc.now += 300;
    pc.ev(Ev::Tell(Who::Nobody, "Two notes down: it has stopped. Nothing more is typed.".into()));
    pc.film(780, 2300)
}

fn folders(left: &[&str], right: &[&str]) -> Screen {
    let mut v = vec![item(1, Role::Text, "Downloads", (X + 30, Y + 54, 200, 26)), item(2, Role::Text, "Documents", (X + 370, Y + 54, 200, 26))];
    for (side, names) in [(30, left), (370, right)] {
        for (n, name) in names.iter().enumerate() {
            v.push(item(v.len() as u32 + 1, Role::Item, name, (X + side, Y + 90 + n as i32 * 56, 300, 46)));
        }
    }
    window("folders", "My files", v)
}
fn move_a_file() -> Film {
    let press: Pressed = |s, what| {
        if what == "recipe.pdf" {
            *s = folders(&["ticket.pdf", "song.mp3"], &["letter.docx", "recipe.pdf"])
        }
    };
    let mut pc = Pc::new(
        folders(&["recipe.pdf", "ticket.pdf", "song.mp3"], &["letter.docx"]),
        press,
        &[r#"{"check":{"kind":"file_moved","from":"Downloads\\recipe.pdf","to":"Documents"},"last":true,"steps":[{"do":"move_file","from":"Downloads\\recipe.pdf","to":"Documents"}]}"#],
    );
    pc.task(&mut Session::default(), "Move the recipe to my documents");
    pc.film(780, 2300)
}

// ---- drawing

const DESK: Rgb = (196, 208, 226);
const INK: Rgb = (32, 34, 44);
const SOFT: Rgb = (110, 114, 130);
const RULE: Rgb = (214, 217, 226);
const PALE: Rgb = (241, 243, 248);
const BLUE: Rgb = (58, 92, 190);

/// Where the other window stands: to the left of the one in front, and mostly under it.
const BACK: (i32, i32) = (28, 62);

fn frame(p: &mut Paper, x: f32, y: f32, w: f32, h: f32, title: &str) {
    for i in 1..=4 {
        let g = i as f32 * 3.0;
        p.fill(x - g, y - g + 5.0, w + 2.0 * g, h + 2.0 * g, 12.0 + g, (40, 52, 84), 0.045);
    }
    p.fill(x, y, w, h, 12.0, (255, 255, 255), 1.0);
    p.text(title, x + 20.0, y + 10.0, 17.0, true, INK);
    let (cx, cy) = (x + w - 28.0, y + 22.0);
    p.path(&[(cx - 5.0, cy - 5.0), (cx + 5.0, cy + 5.0)], SOFT, 1.6, false);
    p.path(&[(cx + 5.0, cy - 5.0), (cx - 5.0, cy + 5.0)], SOFT, 1.6, false);
    p.edge(cx - 41.0, cy - 5.0, 10.0, 10.0, 2.0, SOFT, 1.6);
    p.path(&[(cx - 77.0, cy), (cx - 67.0, cy)], SOFT, 1.6, false);
    p.path(&[(x, y + 43.0), (x + w, y + 43.0)], RULE, 1.0, false);
}

pub fn desk(p: &mut Paper, now: &Now) {
    p.fill(0.0, 0.0, WIDE, HIGH, 0.0, DESK, 1.0);
    p.circle(930.0, 120.0, 210.0, (208, 218, 233), 1.0);
    p.circle(90.0, 560.0, 260.0, (186, 199, 220), 1.0);
    if let Some(b) = &now.behind {
        frame(p, BACK.0 as f32, BACK.1 as f32, 560.0, 344.0, &b.window.title);
        b.items.iter().for_each(|i| control(p, i));
    }
    frame(p, X as f32, Y as f32, WW as f32, WH as f32, &now.screen.window.title);
    for i in &now.screen.items {
        control(p, i);
    }
}

fn control(p: &mut Paper, i: &Item) {
    let (x, y, w, h) = (i.area.0 as f32, i.area.1 as f32, i.area.2 as f32, i.area.3 as f32);
    let size = 18.0;
    let (tw, th) = p.size(&i.name, size, false);
    let mid = y + (h - th) / 2.0;
    match i.role {
        Role::Field => {
            p.fill(x, y, w, h, 8.0, (252, 252, 254), 1.0);
            p.edge(x, y, w, h, 8.0, RULE, 1.4);
            let rows = p.rows(i.value.as_deref().unwrap_or(""), 20.0, w - 32.0);
            let tall = p.size("M", 20.0, false).1;
            for (n, r) in rows.iter().enumerate() {
                p.text(r, x + 16.0, y + 12.0 + n as f32 * tall, 20.0, false, INK);
            }
            if let Some(r) = rows.last() {
                let (cx, cy) = (x + 17.5 + p.size(r, 20.0, false).0, y + 12.0 + (rows.len() - 1) as f32 * tall);
                p.path(&[(cx, cy + 4.0), (cx, cy + tall - 3.0)], BLUE, 1.8, false);
            }
        }
        Role::Button => {
            let main = i.name == "Save";
            p.fill(x, y, w, h, 7.0, if main { BLUE } else { PALE }, 1.0);
            if !main {
                p.edge(x, y, w, h, 7.0, RULE, 1.4);
            }
            p.text(&i.name, x + (w - tw) / 2.0, mid, size, false, if main { (255, 255, 255) } else { INK });
        }
        Role::Tab => {
            if i.on == Some(true) {
                p.fill(x, y, w, h, 7.0, (224, 231, 248), 1.0);
                p.fill(x, y + 9.0, 4.0, h - 18.0, 2.0, BLUE, 1.0);
            }
            p.text(&i.name, x + 18.0, mid, size, false, INK);
        }
        Role::Item => {
            p.fill(x, y, w, h, 8.0, PALE, 1.0);
            let file = i.name.contains('.') || i.name.contains(',') || i.name.ends_with("list");
            if file {
                p.fill(x + 16.0, y + 11.0, 18.0, 24.0, 3.0, (255, 255, 255), 1.0);
                p.edge(x + 16.0, y + 11.0, 18.0, 24.0, 3.0, BLUE, 1.6);
                p.path(&[(x + 20.5, y + 20.0), (x + 29.5, y + 20.0)], BLUE, 1.4, false);
                p.path(&[(x + 20.5, y + 26.0), (x + 29.5, y + 26.0)], BLUE, 1.4, false);
            } else {
                let c = x + w - 22.0;
                p.path(&[(c - 3.0, y + h / 2.0 - 6.0), (c + 3.0, y + h / 2.0), (c - 3.0, y + h / 2.0 + 6.0)], SOFT, 1.8, false);
            }
            p.text(&i.name, x + if file { 48.0 } else { 18.0 }, mid, size, false, INK);
        }
        Role::Slider => {
            p.text("A", x + 4.0, y + 11.0, 15.0, false, SOFT);
            p.text("A", x + w - 24.0, y + 2.0, 27.0, false, SOFT);
            p.fill(x + 28.0, y + 21.0, w - 66.0, 5.0, 2.5, RULE, 1.0);
            p.fill(x + 28.0, y + 21.0, 120.0, 5.0, 2.5, BLUE, 1.0);
            p.circle(x + 148.0, y + 23.5, 10.0, BLUE, 1.0);
        }
        _ => {
            let good = i.name == "Saved";
            if good {
                p.path(&[(x, y + 13.0), (x + 5.0, y + 18.0), (x + 14.0, y + 7.0)], (40, 140, 84), 2.4, false);
            }
            p.text(&i.name, x + if good { 22.0 } else { 0.0 }, mid, size, !good, if good { (40, 140, 84) } else { INK });
        }
    }
}

/// The mouse of the person, and the strip below the screen.
pub fn over(p: &mut Paper, now: &Now, t: u64) {
    let (a, b, since) = now.mouse;
    if since > 0 {
        let u = ((t - since) as f32 / MOUSE_MS as f32).clamp(0.0, 1.0);
        let u = u * u * (3.0 - 2.0 * u);
        let (x, y) = (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
        if now.click > 0 && t - now.click < 300 {
            p.circle(x, y, 8.0 + (t - now.click) as f32 / 14.0, BLUE, 0.28);
        }
        let shape = [(0.0, 0.0), (0.0, 23.0), (5.5, 18.0), (9.5, 27.0), (13.5, 25.2), (9.6, 16.6), (17.0, 16.6)].map(|q| (x + q.0, y + q.1));
        p.path(&shape, (20, 22, 30), 1.0, true);
        let mut round = shape.to_vec();
        round.push(shape[0]);
        p.path(&round, (255, 255, 255), 1.6, false);
    }

    let y = HIGH;
    p.fill(0.0, y, WIDE, STRIP + 2.0, 0.0, (250, 250, 252), 1.0);
    let name = if now.key == Some("Esc") || now.told.contains("Esc") || now.told.starts_with("Two notes") { "Esc" } else { "F9" };
    let down = now.key == Some(name);
    let sink = if down { 3.0 } else { 0.0 };
    p.fill(20.0, y + 12.0, 56.0, 37.0, 7.0, if down { (190, 112, 20) } else { (170, 174, 188) }, 1.0);
    p.fill(20.0, y + 9.0 + sink, 56.0, 35.0, 7.0, if down { (255, 164, 58) } else { (255, 255, 255) }, 1.0);
    p.edge(20.0, y + 9.0 + sink, 56.0, 35.0, 7.0, if down { (190, 112, 20) } else { (170, 174, 188) }, 1.4);
    let (tw, th) = p.size(name, 17.0, true);
    p.text(name, 48.0 - tw / 2.0, y + 9.0 + sink + (35.0 - th) / 2.0, 17.0, true, INK);

    let mut x = 96.0;
    let tag = match now.who {
        Who::You => Some(("You", BLUE)),
        Who::Line => Some(("Line Rachel", (32, 34, 44))),
        Who::Nobody => None,
    };
    if let Some((t, c)) = tag {
        let (tw, th) = p.size(t, 15.0, true);
        p.fill(x, y + 15.0, tw + 22.0, 29.0, 14.5, c, 1.0);
        p.text(t, x + 11.0, y + 15.0 + (29.0 - th) / 2.0, 15.0, true, (255, 255, 255));
        x += tw + 36.0;
    }
    // A long question gets two rows and smaller letters.
    let wide = WIDE - x - 18.0;
    let size = if p.size(&now.told, 20.0, false).0 <= wide { 20.0 } else { 16.5 };
    let rows = p.rows(&now.told, size, wide);
    let tall = p.size("M", size, false).1;
    for (n, r) in rows.iter().enumerate() {
        p.text(r, x, y + STRIP / 2.0 + (n as f32 - rows.len() as f32 / 2.0) * tall, size, false, INK);
    }
}
