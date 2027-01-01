//! touches: internet, programs, keyring
//! The AI that plans. Three ways to reach one; all of them get the same words and must give the same JSON.
use crate::settings::Model;
use crate::win::{codex, net, secret};
use line_core::world::{Picture, Said};
use serde_json::{json, Value};

const SECONDS: i32 = 90;

pub struct Brain {
    model: Model,
    codex: Option<codex::Codex>,
}

/// One turn after the other, as the services want it: his side first, then in turns.
fn turns(talk: &[Said]) -> Vec<Said> {
    let mut out: Vec<Said> = vec![];
    for s in talk {
        match out.last_mut() {
            Some(l) if l.model == s.model => {
                l.text += &format!("\n\n{}", s.text);
                l.picture = s.picture.clone().or(l.picture.take());
            }
            _ => out.push(s.clone()),
        }
    }
    out
}
fn role(s: &Said) -> &'static str {
    if s.model {
        "assistant"
    } else {
        "user"
    }
}
/// The bytes as text, the way every service takes a picture.
pub fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let n = three.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - three.len()));
        (0..4).for_each(|i| out.push(if i <= three.len() { SIGNS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' }));
    }
    out
}
pub fn address(p: &Picture) -> String {
    format!("data:image/jpeg;base64,{}", base64(&p.jpeg))
}

pub fn anthropic(model: &str, system: &str, talk: &[Said]) -> Value {
    let content = |s: &Said| match &s.picture {
        None => json!(s.text),
        Some(p) => json!([{"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": base64(&p.jpeg)}}, {"type": "text", "text": s.text}]),
    };
    let m: Vec<Value> = turns(talk).iter().map(|s| json!({"role": role(s), "content": content(s)})).collect();
    json!({"model": model, "max_tokens": 4000, "system": [{"type": "text", "text": system, "cache_control": {"type": "ephemeral"}}], "messages": m})
}
pub fn anthropic_text(v: &Value) -> Option<String> {
    let t: String = v["content"].as_array()?.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
    Some(t).filter(|t| !t.is_empty())
}
pub fn openai(model: &str, system: &str, talk: &[Said]) -> Value {
    let mut m = vec![json!({"role": "system", "content": system})];
    let content = |s: &Said| match &s.picture {
        None => json!(s.text),
        Some(p) => json!([{"type": "text", "text": s.text}, {"type": "image_url", "image_url": {"url": address(p)}}]),
    };
    m.extend(turns(talk).iter().map(|s| json!({"role": role(s), "content": content(s)})));
    json!({"model": model, "messages": m, "response_format": {"type": "json_object"}})
}
pub fn openai_text(v: &Value) -> Option<String> {
    v["choices"][0]["message"]["content"].as_str().filter(|t| !t.is_empty()).map(String::from)
}
/// Codex gets the whole talk as one text, because each question is a talk of its own there.
pub fn as_one(talk: &[Said]) -> String {
    turns(talk).iter().map(|s| format!("[{}]\n{}\n", if s.model { "you, before" } else { "the PC" }, s.text)).collect::<Vec<_>>().join("\n")
}

fn join(base: &str, path: &str) -> String {
    format!("{}/{path}", base.trim_end_matches('/'))
}

impl Brain {
    pub fn new(model: Model) -> Self {
        codex::sweep();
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
        let r = self.answer(system, talk, stopped);
        // The service only says that it didn't like the question.
        let blind = |e: String| if e.contains("error 4") && talk.iter().any(|s| s.picture.is_some()) { format!("{e}. Maybe this model can't look at pictures") } else { e };
        r.map_err(blind)
    }
    fn answer(&mut self, system: &str, talk: &[Said], stopped: &dyn Fn() -> bool) -> Result<String, String> {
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
                    Some(c) => c.ask(&m.name, system, &as_one(talk), talk.iter().rev().find_map(|s| s.picture.as_ref()).map(address), stopped),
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
        [(false, "do it"), (true, "{}"), (false, "no"), (false, "screen")].map(|(model, t)| Said::new(model, t)).to_vec()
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
    fn a_picture_goes_along_in_the_words_of_each_service() {
        assert_eq!(["", "M", "Ma", "Man", "Many"].map(|s| base64(s.as_bytes())), ["", "TQ==", "TWE=", "TWFu", "TWFueQ=="]);
        assert_eq!(base64(&[0, 255, 254, 251]), "AP/++w==");
        let mut t = talk();
        t[2].picture = Some(Picture { jpeg: b"Man".to_vec(), size: (1, 1) });
        let a = &anthropic("m", "sys", &t)["messages"];
        assert_eq!((&a[2]["content"][0]["source"]["data"], &a[2]["content"][1]["text"], &a[0]["content"]), (&json!("TWFu"), &json!("no\n\nscreen"), &json!("do it")));
        let o = &openai("m", "sys", &t)["messages"][3]["content"];
        assert_eq!((&o[0]["text"], &o[1]["image_url"]["url"]), (&json!("no\n\nscreen"), &json!("data:image/jpeg;base64,TWFu")));
        assert!(!as_one(&t).contains("TWFu"), "Codex gets it beside the text");
    }
    #[test]
    fn answers_are_found() {
        assert_eq!(anthropic_text(&json!({"content": [{"type": "thinking", "thinking": "x"}, {"type": "text", "text": "{}"}]})).as_deref(), Some("{}"));
        assert_eq!(openai_text(&json!({"choices": [{"message": {"content": "{}"}}]})).as_deref(), Some("{}"));
        assert_eq!(openai_text(&json!({"error": "x"})), None);
    }
}
