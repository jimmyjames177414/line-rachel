//! touches: files
//! One small file: %APPDATA%\Talk It Done Desktop\settings.json. Keys for AI services are not in it.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Settings {
    /// Hold it to talk, tap it to type. F1 to F24, "Pause", "Scroll Lock", "Right Ctrl" or "Right Alt".
    pub talk_key: String,
    pub model: Model,
    /// A hand raised in front of the camera does what holding the talk key does: as long as it is up, he is listened to. It never
    /// says yes. The pictures are looked at on this PC and then forgotten.
    pub raise_hand: bool,
    /// "Hey Rachel" does what holding the talk key does, until he stops talking. The microphone is open all the time then. Its
    /// sound is listened to on this PC and then forgotten. It never says yes.
    pub hey_rachel: bool,
    /// At the start, and then once a day, she asks GitHub if there is a newer version, and says so. She fetches nothing.
    pub new_versions: bool,
    /// A part of the camera's name. Empty: one that is plugged in, and else the one in the PC.
    pub camera: String,
    /// Programs that always keep the microphone open and are no call, such as one that waits for its own wake word. Their file
    /// names. While only they record, a raised hand counts.
    pub no_call: Vec<String>,
    /// Takes requests that somebody said to an Echo and Talk It Done handed over. Whatever needs a yes still waits for a finger
    /// on the talk key.
    pub from_echo: bool,
    /// Claude Code, and other programs that speak MCP, may look at his windows and work in them. Before it acts in a window he is
    /// asked.
    pub claude_code: bool,
    /// She stops when he takes the mouse or the keys while she points, presses or types.
    pub let_go: bool,
    /// Says its answers aloud.
    pub speak: bool,
    /// She may take a picture of a window and show it to the AI when a task needs one. Never of a bank or a password manager.
    pub pictures: bool,
    /// Rachel sits in the line. Off: only the line.
    pub rachel: bool,
    /// Where the voice pack is. Empty: the folder "voice" beside the app.
    pub voice: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Model {
    /// "codex": the Codex program he is signed in to. "anthropic": Claude with a key. "openai": every service that speaks
    /// OpenAI's language, with a key, and models on this PC such as Ollama or LM Studio.
    pub kind: String,
    /// The model's name there. Empty with "codex": the one set in Codex.
    pub name: String,
    /// The address. Empty: the usual one of that kind.
    pub url: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            talk_key: "F9".into(),
            model: Model::default(),
            raise_hand: false,
            hey_rachel: false,
            new_versions: false,
            camera: String::new(),
            no_call: vec![],
            from_echo: false,
            claude_code: false,
            let_go: true,
            speak: true,
            pictures: true,
            rachel: true,
            voice: String::new(),
        }
    }
}
impl Default for Model {
    fn default() -> Self {
        Model { kind: "codex".into(), name: String::new(), url: String::new() }
    }
}

pub fn folder() -> PathBuf {
    let root = std::env::var_os("TALK_IT_DONE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Talk It Done Desktop")));
    root.unwrap_or_else(|| PathBuf::from("."))
}
pub fn file() -> PathBuf {
    folder().join("settings.json")
}

impl Settings {
    /// A file that can't be read is an error, not a reason to start with other settings.
    pub fn load() -> Result<Self, String> {
        let f = file();
        match std::fs::read_to_string(&f) {
            Ok(t) => serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| format!("{} has a mistake in it: {e}", f.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let s = Settings::default();
                std::fs::create_dir_all(folder())
                    .and_then(|_| std::fs::write(&f, serde_json::to_string_pretty(&s).unwrap_or_default()))
                    .map_err(|e| format!("{} can't be written: {e}", f.display()))?;
                Ok(s)
            }
            Err(e) => Err(format!("{} can't be read: {e}", f.display())),
        }
    }
    /// Changes one thing in the file as it is now, and keeps the other settings.
    pub fn change(f: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let mut s = Settings::load()?;
        f(&mut s);
        // First beside it, so that there is never half a file.
        let new = file().with_extension("new");
        std::fs::write(&new, serde_json::to_string_pretty(&s).unwrap_or_default()).and_then(|_| std::fs::rename(&new, file())).map_err(|e| format!("{} can't be written: {e}", file().display()))
    }
    pub fn voice_folder(&self) -> PathBuf {
        if self.voice.is_empty() {
            std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("voice"))).unwrap_or_else(|| "voice".into())
        } else {
            PathBuf::from(&self.voice)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_short_file_is_enough() {
        let s: Settings = serde_json::from_str(r#"{"model":{"kind":"openai","url":"http://127.0.0.1:11434/v1","name":"qwen"}}"#).unwrap();
        assert_eq!((s.talk_key.as_str(), s.model.kind.as_str(), s.speak), ("F9", "openai", true));
    }
}
