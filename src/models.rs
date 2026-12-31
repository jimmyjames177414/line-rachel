//! touches: internet, programs, keyring
//! The AI that plans. Three ways to reach one; all of them get the same words and must give the same JSON.
use crate::settings::Model;
use crate::win::{codex, net, secret};
use line_core::world::Said;
use serde_json::{json, Value};

const SECONDS: i32 = 90;

pub struct Brain {
    model: Model,
    codex: Option<codex::Codex>,
}

/// One turn after the other, as the services want it: his side first, then in turns.
fn turns(talk: &[Said]) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = vec![];
    for s in talk {
        match out.last_mut() {
            Some(l) if l.0 == s.model => l.1 += &format!("\n\n{}", s.text),
            _ => out.push((s.model, s.text.clone())),
        }
    }
    out
}

pub fn anthropic(model: &str, system: &str, talk: &[Said]) -> Value {
    let m: Vec<Value> = turns(talk).into_iter().map(|(a, t)| json!({"role": if a { "assistant" } else { "user" }, "content": t})).collect();
    json!({"model": model, "max_tokens": 4000, "system": [{"type": "text", "text": system, "cache_control": {"type": "ephemeral"}}], "messages": m})
}
pub fn anthropic_text(v: &Value) -> Option<String> {
    let t: String = v["content"].as_array()?.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
    Some(t).filter(|t| !t.is_empty())
}
pub fn openai(model: &str, system: &str, talk: &[Said]) -> Value {
    let mut m = vec![json!({"role": "system", "content": system})];
    m.extend(turns(talk).into_iter().map(|(a, t)| json!({"role": if a { "assistant" } else { "user" }, "content": t})));
    json!({"model": model, "messages": m, "response_format": {"type": "json_object"}})
}
pub fn openai_text(v: &Value) -> Option<String> {
    v["choices"][0]["message"]["content"].as_str().filter(|t| !t.is_empty()).map(String::from)
}
/// Codex gets the whole talk as one text, because each question is a talk of its own there.
pub fn as_one(talk: &[Said]) -> String {
    turns(talk).into_iter().map(|(a, t)| format!("[{}]\n{t}\n", if a { "you, before" } else { "the PC" })).collect::<Vec<_>>().join("\n")
}

fn join(base: &str, path: &str) -> String {
    format!("{}/{path}", base.trim_end_matches('/'))
}

impl Brain {
    pub fn new(model: Model) -> Self {
        Brain { model, codex: None }
    }
    /// What is missing before it can work, in words he can act on.
    pub fn ready(&self) -> Result<(), String> {
        let m = &self.model;
        match m.kind.as_str() {
            "codex" => codex::find(&m.url).map(|_| ()).ok_or_else(|| "Codex isn't installed on this PC. Install it and sign in, or choose another model in settings.json".into()),
            "anthropic" => secret::get("anthropic").map(|_| ()).ok_or_else(|| "there is no key for Claude yet. Run: talk-it-done-desktop key anthropic".into()),
            "openai" if m.name.is_empty() => Err("settings.json doesn't name a model yet".into()),
            "openai" if m.url.to_lowercase().starts_with("http://") => Ok(()),
            "openai" => secret::get("openai").map(|_| ()).ok_or_else(|| "there is no key for the AI service yet. Run: talk-it-done-desktop key openai".into()),
            other => Err(format!("settings.json asks for \"{other}\", and I know codex, anthropic and openai")),
        }
    }
    pub fn ask(&mut self, system: &str, talk: &[Said], stopped: &dyn Fn() -> bool) -> Result<String, String> {
        self.ready()?;
        let m = self.model.clone();
        let parse = |t: String| serde_json::from_str::<Value>(&t).map_err(|_| "the service sent something that isn't JSON".to_string());
        match m.kind.as_str() {
            "anthropic" => {
                let url = join(if m.url.is_empty() { "https://api.anthropic.com/v1" } else { &m.url }, "messages");
                let name = if m.name.is_empty() { "claude-sonnet-5-6" } else { &m.name };
                let heads = [("x-api-key", secret::get("anthropic").unwrap_or_default()), ("anthropic-version", "2023-06-01".into())];
                anthropic_text(&parse(net::post(&url, &heads, &anthropic(name, system, talk).to_string(), SECONDS, stopped)?)?).ok_or_else(|| "the answer was empty".into())
            }
            "openai" => {
                let url = join(if m.url.is_empty() { "https://api.openai.com/v1" } else { &m.url }, "chat/completions");
                let heads: Vec<(&str, String)> = secret::get("openai").map(|k| ("Authorization", format!("Bearer {k}"))).into_iter().collect();
                openai_text(&parse(net::post(&url, &heads, &openai(&m.name, system, talk).to_string(), SECONDS, stopped)?)?).ok_or_else(|| "the answer was empty".into())
            }
            _ => {
                if self.codex.is_none() {
                    let exe = codex::find(&m.url).ok_or("Codex isn't installed")?;
                    self.codex = Some(codex::Codex::start(&exe)?);
                }
                let r = match self.codex.as_mut() {
                    Some(c) => c.ask(&m.name, system, &as_one(talk), stopped),
                    None => Err("Codex isn't running".into()),
                };
                if r.is_err() {
                    self.codex = None; // the next question starts a fresh one
                }
                r
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn talk() -> Vec<Said> {
        [(false, "do it"), (true, "{}"), (false, "no"), (false, "screen")].map(|(model, t)| Said { model, text: t.into() }).to_vec()
    }
    #[test]
    fn requests_have_the_right_shape() {
        let a = anthropic("m", "sys", &talk());
        assert_eq!(a["messages"].as_array().unwrap().len(), 3, "two in a row from one side become one");
        assert_eq!(a["system"][0]["text"], "sys");
        let o = openai("m", "sys", &talk());
        assert_eq!(o["messages"][0]["role"], "system");
        assert_eq!(o["messages"][3]["content"], "no\n\nscreen");
    }
    #[test]
    fn answers_are_found() {
        assert_eq!(anthropic_text(&json!({"content": [{"type": "thinking", "thinking": "x"}, {"type": "text", "text": "{}"}]})).as_deref(), Some("{}"));
        assert_eq!(openai_text(&json!({"choices": [{"message": {"content": "{}"}}]})).as_deref(), Some("{}"));
        assert_eq!(openai_text(&json!({"error": "x"})), None);
    }
}
