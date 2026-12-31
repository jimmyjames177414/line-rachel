//! touches: nothing
//! The few things the app can do. There is no "run a program with these arguments" and no "delete a file". A file can be
//! moved, one at a time, and never over another one.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// Press the control with this number.
    Press {
        n: u32,
    },
    /// Type into the control with this number.
    Type {
        n: u32,
        text: String,
        #[serde(default)]
        replace: bool,
    },
    /// Press a key or a shortcut, such as "ctrl+s".
    Keys {
        keys: String,
    },
    Scroll {
        n: u32,
        down: bool,
    },
    /// Start a program from the Start menu, by its name there.
    OpenApp {
        name: String,
    },
    OpenPage {
        url: String,
    },
    /// Bring an open window to the front, by its number on the list of windows.
    Bring {
        window: u32,
    },
    /// Put one file into another folder, under the same name.
    MoveFile {
        from: String,
        to: String,
    },
    Wait {
        ms: u32,
    },
}

impl Step {
    /// Can this step change something, or does it only look and wait?
    pub fn acts(&self) -> bool {
        !matches!(self, Step::Wait { .. } | Step::Scroll { .. })
    }
    pub fn target(&self) -> Option<u32> {
        match self {
            Step::Press { n } | Step::Type { n, .. } | Step::Scroll { n, .. } => Some(*n),
            _ => None,
        }
    }
}

/// A shortcut, split and put in one order: ctrl, alt, shift, win, then the key.
pub fn normal_keys(s: &str) -> Option<String> {
    let mut mods = [false; 4];
    let mut key: Option<String> = None;
    for part in s.split('+').map(|p| p.trim().to_lowercase()) {
        match part.as_str() {
            "ctrl" | "control" => mods[0] = true,
            "alt" => mods[1] = true,
            "shift" => mods[2] = true,
            "win" | "windows" | "super" | "meta" | "cmd" => mods[3] = true,
            "" => return None,
            k => {
                if key.is_some() {
                    return None;
                }
                key = Some(
                    match k {
                        "return" => "enter",
                        "escape" => "esc",
                        "del" => "delete",
                        "pgup" => "pageup",
                        "pgdn" | "pgdown" => "pagedown",
                        "arrowup" => "up",
                        "arrowdown" => "down",
                        "arrowleft" => "left",
                        "arrowright" => "right",
                        k => k,
                    }
                    .to_string(),
                );
            }
        }
    }
    let key = key?;
    const NAMED: &[&str] = &["enter", "esc", "tab", "space", "backspace", "delete", "insert", "home", "end", "pageup", "pagedown", "up", "down", "left", "right"];
    let f = key.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=12).contains(&n));
    let one = key.len() == 1 && key.chars().all(|c| c.is_ascii_alphanumeric());
    if !(NAMED.contains(&key.as_str()) || f || one) {
        return None;
    }
    let mut out = String::new();
    for (on, name) in mods.iter().zip(["ctrl+", "alt+", "shift+", "win+"]) {
        if *on {
            out.push_str(name);
        }
    }
    Some(out + &key)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_have_one_spelling() {
        assert_eq!(normal_keys("Shift + Control+S").as_deref(), Some("ctrl+shift+s"));
        assert_eq!(normal_keys("Return").as_deref(), Some("enter"));
        for bad in ["", "ctrl+", "ctrl+s+a", "ctrl+format", "ß"] {
            assert_eq!(normal_keys(bad), None, "{bad}");
        }
    }
}
