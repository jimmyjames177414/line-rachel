//! Takes the drawing out of the app's own src/win/paint.rs, so that the pictures can't look different from the app. Only the
//! parts that call Windows stay behind. When paint.rs changes its shape, this stops with a word about what is missing.
use std::{env, fs, path::Path};

fn between<'a>(s: &'a str, from: &str, to: &str) -> &'a str {
    let a = s.find(from).unwrap_or_else(|| panic!("the app's source has no \"{from}\" any more"));
    let b = s[a..].find(to).unwrap_or_else(|| panic!("the app's source has no \"{to}\" after \"{from}\" any more"));
    &s[a..a + b]
}

fn main() {
    let src = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../src");
    let read = |f: &str| {
        println!("cargo:rerun-if-changed={}", src.join(f).display());
        fs::read_to_string(src.join(f)).unwrap()
    };
    let (paint, pc) = (read("win/paint.rs"), read("pc.rs"));
    let parts = [
        "#[allow(dead_code)]",
        between(&paint, "#[derive(Clone, Debug)]\nstruct Wish", "/// What the rest of the app talks to."),
        between(&paint, "const FADE_AFTER_MS", "impl Line {"),
        between(&paint, "fn whole_dots(", "/// Where that picture goes"),
        between(&paint, "#[derive(Default)]\nstruct Canvas", "fn sheet("),
        between(&pc, "/// So long he has to hold the key", "/// Shorter than this is a tap"),
        between(&pc, "fn aloud(", "/// Did this hold begin"),
        between(&pc, "fn first_up(", "impl Clock"),
    ];
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("app.rs"), parts.join("\n")).unwrap();
    // These words stand in the middle of the app's code. src/pc.rs here says them too, so they have to stay the same.
    for words in ["None => \"Esc stops it\".into()", "format!(\"{what}?\\n{}\", first_up(why))", "\"Hold {} until the bar is full: yes.   Tap it: no.   Esc: stop.\""] {
        assert!(pc.contains(words), "src/pc.rs doesn't say {words} any more");
    }
}
