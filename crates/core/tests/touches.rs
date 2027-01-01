//! Every source file says on its first line what it may touch: `//! touches: files, internet`. This test looks for the calls
//! that reach further and fails when one is not declared, or when a declared one isn't used.
use std::path::{Path, PathBuf};

/// What gives a thing away in the source.
const SIGNS: &[(&str, &[&str])] = &[
    ("windows", &["windows::"]),
    ("files", &["std::fs", "MoveFileExW", "File::open", "File::create", ".is_file()", ".is_dir()", ".exists()"]),
    ("internet", &["WinHttp", "TcpStream", "UdpSocket", "net::post", "net::get"]),
    ("programs", &["Command::new", "ShellExecute", "TerminateProcess", "LoadLibrary", "codex::", "Stops::start"]),
    ("keys", &["SendInput", "SetWindowsHookEx", "VK_RETURN"]),
    ("screen", &["IUIAutomation", "GetForegroundWindow", "BitBlt", "PrintWindow"]),
    ("microphone", &["waveIn"]),
    ("camera", &["MediaCapture", "Camera::open"]),
    ("requests", &["CreateNamedPipeW"]),
    ("his hands", &["RegisterRawInputDevices"]),
    ("speaker", &["ISpVoice", "PlaySound", "waveOut"]),
    ("settings", &["RegSetKeyValue", "SetMasterVolumeLevelScalar"]),
    ("keyring", &["CredRead", "CredWrite", "secret::get", "secret::set"]),
];
/// Reading which window is in front, only to know where to draw or where to go back to.
const SMALL: &[(&str, &str)] = &[("src/win/paint.rs", "GetForegroundWindow"), ("src/win/typebox.rs", "GetForegroundWindow")];

fn all(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            all(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}
fn sources() -> Vec<(String, String)> {
    let mut v = vec![];
    all(&root().join("src"), &mut v);
    all(&root().join("crates/core/src"), &mut v);
    v.into_iter().map(|p| (p.strip_prefix(root()).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read_to_string(&p).unwrap())).collect()
}
/// Without comments and without the tests at the end of the file.
fn code(s: &str) -> String {
    let s = s.split("#[cfg(test)]").next().unwrap_or("");
    s.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}
fn wrong(file: &str, text: &str) -> Vec<String> {
    let Some(said) = text.lines().next().and_then(|l| l.strip_prefix("//! touches: ")) else { return vec![format!("{file}: the first line must say what it touches")] };
    let said: Vec<&str> = said.split(',').map(str::trim).filter(|s| *s != "nothing").collect();
    let c = code(text);
    let mut out = vec![];
    for (thing, signs) in SIGNS {
        let hit = signs.iter().find(|s| c.contains(**s) && !SMALL.contains(&(file, **s)));
        match (hit, said.contains(thing)) {
            (Some(s), false) => out.push(format!("{file}: uses {s} and doesn't say \"{thing}\"")),
            (None, true) => out.push(format!("{file}: says \"{thing}\" and doesn't use it")),
            _ => {}
        }
    }
    for s in said {
        if !SIGNS.iter().any(|(t, _)| *t == s) {
            out.push(format!("{file}: \"{s}\" isn't a known thing to touch"));
        }
    }
    out
}

#[test]
fn no_file_reaches_further_than_it_says() {
    let all = sources();
    assert!(all.len() > 20, "only {} files found", all.len());
    let bad: Vec<String> = all.iter().flat_map(|(f, t)| wrong(f, t)).collect();
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}
#[test]
fn the_check_itself_notices() {
    assert_eq!(wrong("a.rs", "//! touches: nothing\nfn f() { std::fs::write(\"x\", \"y\"); }").len(), 1);
    assert_eq!(wrong("a.rs", "//! touches: files\nfn f() {}").len(), 1);
    assert_eq!(wrong("a.rs", "fn f() {}").len(), 1);
    assert_eq!(wrong("a.rs", "//! touches: files\nfn f() { std::fs::write(\"x\", \"y\"); }").len(), 0);
}
#[test]
fn only_a_key_gives_consent() {
    let makes: Vec<String> = sources().into_iter().filter(|(_, t)| code(t).contains("Consent::from_a_key()")).map(|(f, _)| f).collect();
    assert_eq!(makes, ["src/pc.rs"], "a yes may only be made where the key is watched");
    let (_, pc) = sources().into_iter().find(|(f, _)| f == "src/pc.rs").unwrap();
    assert_eq!(code(&pc).matches("Consent::from_a_key()").count(), 1);
    assert!(code(&pc).contains("if fresh && keys::held_ms() >= YES_MS {"));
}
