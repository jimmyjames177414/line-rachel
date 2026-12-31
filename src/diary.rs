//! touches: files
//! What happened, one line each: the time, the kind of step, the number of the rule. Never what was said, typed or shown.
use std::io::Write;

const MOST: u64 = 2_000_000;

pub fn note(event: &str, detail: &str) {
    let f = crate::settings::folder().join("diary.log");
    if std::fs::metadata(&f).is_ok_and(|m| m.len() > MOST) {
        let _ = std::fs::rename(&f, f.with_extension("old.log"));
    }
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let clean = |s: &str| s.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_')).take(40).collect::<String>();
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(f).and_then(|mut f| writeln!(f, "{t} {} {}", clean(event), clean(detail)));
}
