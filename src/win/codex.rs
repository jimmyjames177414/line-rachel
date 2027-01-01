//! touches: windows, programs, files
//! Uses the Codex program he is already signed in to, so no key is needed. Codex gets words, and a picture when a task needs one: an empty
//! folder, a sandbox that can't write, no tools, no internet of its own. The moment it tries to do more than answer, it is closed.
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

pub struct Codex {
    child: Child,
    to: ChildStdin,
    from: Receiver<Value>,
    next: u64,
    /// Made for this one Codex. Two folders in it: an empty one to work in, and one for what Codex writes down by itself.
    folder: PathBuf,
    /// Came in while an answer to something else was awaited.
    kept: VecDeque<Value>,
    /// These models take words only.
    blind: Vec<String>,
    /// The model Codex suggests for this account. The one in his Codex settings may belong to another account.
    usual: String,
}
impl Drop for Codex {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

const FOLDER: &str = "talk-it-done-desktop-codex-";
/// What a Codex left behind that was closed together with the app. Windows keeps the files of one that still runs.
pub fn sweep() {
    let ours = format!("{FOLDER}{}-", std::process::id());
    for e in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with(FOLDER) && !name.starts_with(&ours) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// Everything of Codex that could do more than think. Each version of Codex knows some of them, and closes at once when it
/// is told to switch off one it doesn't know. So it is asked first which ones it has.
const OFF: &[&str] = &[
    "apply_patch_freeform",
    "apps",
    "browser_use",
    "browser_use_external",
    "browser_use_full_cdp_access",
    "code_mode",
    "code_mode_host",
    "code_mode_only",
    "computer_use",
    "deferred_executor",
    "enable_fanout",
    "enable_mcp_apps",
    "goals",
    "guardian_approval",
    "hooks",
    "image_generation",
    "in_app_browser",
    "in_app_chat",
    "in_app_dictation",
    "in_app_local_automation",
    "in_app_updates",
    "in_app_voice",
    "js_repl",
    "js_repl_tools_only",
    "memories",
    "mentions_v2",
    "multi_agent",
    "multi_agent_v2",
    "plugin_hooks",
    "plugin_sharing",
    "plugins",
    "remote_plugin",
    "request_permissions_tool",
    "search_tool",
    "shell_snapshot",
    "shell_tool",
    "shell_zsh_fork",
    "skill_mcp_dependency_install",
    "skill_search",
    "sleep_tool",
    "standalone_web_search",
    "tool_call_mcp_elicitation",
    "tool_search",
    "tool_suggest",
    "unified_exec",
    "unified_exec_tty",
    "unified_exec_zsh_fork",
    "view_image",
    "workspace_dependencies",
];
const NO_WINDOW: u32 = 0x0800_0000;
/// Without these being really off, Codex isn't used at all.
const MUST_BE_OFF: &[&str] = &[
    "apply_patch_freeform",
    "apps",
    "browser_use",
    "code_mode",
    "code_mode_host",
    "code_mode_only",
    "computer_use",
    "deferred_executor",
    "enable_fanout",
    "enable_mcp_apps",
    "hooks",
    "in_app_browser",
    "in_app_local_automation",
    "js_repl",
    "js_repl_tools_only",
    "multi_agent",
    "multi_agent_v2",
    "plugin_hooks",
    "plugins",
    "request_permissions_tool",
    "search_tool",
    "shell_tool",
    "shell_zsh_fork",
    "standalone_web_search",
    "tool_search",
    "unified_exec",
    "unified_exec_zsh_fork",
    "view_image",
];
const WORK: &str = "empty";
const LOG: &str = "log";
const KINDS: &[&str] = &["userMessage", "agentMessage", "reasoning"];

/// Codex says itself what is switched on. What it says must fit, or it gets nothing from us.
/// `log`: the folder it has to keep its own log in. Some versions write every question into it, word for word.
fn closed_off(config: &Value, tools: &Value, has: &[String], log: &str) -> Result<(), String> {
    let c = &config["config"];
    let mut why: Vec<String> = vec![];
    let mut must = |ok: bool, what: &str| {
        if !ok {
            why.push(what.into());
        }
    };
    must(c.is_object(), "it doesn't show its settings");
    let one_of = |v: &Value, ok: &[&str]| v.is_null() || v.as_str().is_some_and(|s| ok.contains(&s.trim_end_matches('/')));
    must(one_of(&c["model_provider"], &["openai"]) && c["model_providers"]["openai"].is_null(), "another service behind it");
    must(one_of(&c["openai_base_url"], &["https://api.openai.com/v1"]) && one_of(&c["chatgpt_base_url"], &["https://chatgpt.com/backend-api"]), "another address behind it");
    must(c["approval_policy"] == "on-request" && c["sandbox_mode"] == "read-only", "the sandbox");
    must(c["web_search"] == "disabled", "web search");
    must(c["history"]["persistence"] == "none", "its history");
    must(c["sqlite_home"] == log, "a log in another place");
    must(c["project_doc_max_bytes"] == 0, "project files");
    must(["instructions", "developer_instructions"].iter().all(|k| c[*k].is_null() || c[*k] == ""), "instructions of its own");
    must(c["mcp_servers"].as_object().is_none_or(|m| m.values().all(|v| v["enabled"] == json!(false))), "a tool server");
    must(tools["data"].as_array().is_some_and(|l| l.iter().all(|s| s["tools"].as_object().is_some_and(|t| t.is_empty()))), "tools of a tool server");
    must(has.iter().any(|h| h == "shell_tool"), "it doesn't say what it can do");
    for f in MUST_BE_OFF.iter().filter(|f| has.iter().any(|h| h == **f)) {
        must(c["features"][*f] == json!(false), f);
    }
    match why.first() {
        None => Ok(()),
        Some(w) => Err(format!("Codex could do more than answer ({w}), so I don't use it. Another AI can be chosen in Settings")),
    }
}

/// The real program. The one npm puts on the path is a script around it.
pub fn find(given: &str) -> Option<PathBuf> {
    if !given.is_empty() {
        return Some(PathBuf::from(given)).filter(|p| p.is_file());
    }
    let path = std::env::var_os("PATH")?;
    let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    if let Some(p) = dirs.iter().map(|d| d.join("codex.exe")).find(|p| p.is_file()) {
        return Some(p);
    }
    let inner = |d: &PathBuf| {
        let root = d.join("node_modules").join("@openai");
        let mut stack = vec![(root, 0)];
        while let Some((at, deep)) = stack.pop() {
            for e in std::fs::read_dir(&at).ok()?.flatten() {
                let p = e.path();
                if p.is_dir() && deep < 8 {
                    stack.push((p, deep + 1));
                } else if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("codex.exe")) {
                    return Some(p);
                }
            }
        }
        None
    };
    dirs.iter().filter(|d| d.join("codex.cmd").is_file()).find_map(inner)
}

/// Every item in a message, alone or in a list of a whole turn, must be talk or thought.
fn only_talks(v: &Value) -> bool {
    let p = &v["params"];
    let one = |i: &Value| i["type"].as_str().is_some_and(|k| KINDS.contains(&k));
    let turns = [&p["turn"], &v["result"]["turn"]];
    (p["item"].is_null() || one(&p["item"])) && turns.iter().all(|t| t["items"].as_array().is_none_or(|l| l.iter().all(one)))
}

/// What this version of Codex can do, one name per line.
fn features(exe: &PathBuf) -> Result<Vec<String>, String> {
    let out = Command::new(exe).args(["features", "list"]).stdin(Stdio::null()).creation_flags(NO_WINDOW).output().map_err(|e| format!("Codex did not start: {e}"))?;
    let list: Vec<String> = String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.split_whitespace().next().map(String::from)).collect();
    if out.status.success() && !list.is_empty() {
        Ok(list)
    } else {
        Err("this version of Codex doesn't say what it can do, so I don't use it. An update of Codex may help".into())
    }
}

impl Codex {
    /// Tool servers from his own Codex settings are switched off by name, which needs a second start.
    pub fn start(exe: &PathBuf) -> Result<Self, String> {
        let has = features(exe)?;
        let mut first = Self::open(exe, &[], &has)?;
        let c = first.request("config/read", json!({"includeLayers": false}), 15, &|| false)?;
        let on: Vec<String> = c["config"]["mcp_servers"].as_object().map(|m| m.iter().filter(|(_, v)| v["enabled"] != json!(false)).map(|(k, _)| k.clone()).collect()).unwrap_or_default();
        if on.is_empty() {
            first.closed(&c, &has)?;
            first.choose()?;
            return Ok(first);
        }
        if on.iter().any(|n| !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')) {
            return Err("a tool server in your Codex settings can't be switched off, so I don't use Codex".into());
        }
        drop(first);
        let mut second = Self::open(exe, &on, &has)?;
        let c = second.request("config/read", json!({"includeLayers": false}), 15, &|| false)?;
        second.closed(&c, &has)?;
        second.choose()?;
        Ok(second)
    }
    fn closed(&mut self, config: &Value, has: &[String]) -> Result<(), String> {
        let mut ask = json!({});
        for _ in 0..20 {
            let tools = self.request("mcpServerStatus/list", ask, 15, &|| false)?;
            closed_off(config, &tools, has, &self.folder.join(LOG).display().to_string())?;
            match tools["nextCursor"].as_str() {
                None => return Ok(()),
                Some(next) => ask = json!({"cursor": next}),
            }
        }
        Err("Codex has too many tool servers to look through, so I don't use it".into())
    }
    fn choose(&mut self) -> Result<(), String> {
        let a = self.request("account/read", json!({"refreshToken": false}), 15, &|| false)?;
        if a["account"].is_null() {
            return Err("nobody is signed in to Codex on this PC. Open a terminal, run: codex login".into());
        }
        let l = self.request("model/list", json!({"limit": 50}), 20, &|| false)?;
        let list: Vec<&Value> = l["data"].as_array().map(|v| v.iter().filter(|m| m["hidden"] != json!(true)).collect()).unwrap_or_default();
        let best = list.iter().find(|m| m["isDefault"] == json!(true)).or(list.first());
        let name = |m: &Value| m["model"].as_str().or(m["id"].as_str()).unwrap_or("").to_string();
        self.usual = best.map(|m| name(m)).unwrap_or_default();
        self.blind = list.iter().filter(|m| m["inputModalities"].as_array().is_some_and(|k| !k.contains(&json!("image")))).map(|m| name(m)).collect();
        Ok(())
    }
    fn open(exe: &PathBuf, servers_off: &[String], has: &[String]) -> Result<Self, String> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let folder = std::env::temp_dir().join(format!("{FOLDER}{}-{}", std::process::id(), COUNT.fetch_add(1, SeqCst)));
        let (work, log) = (folder.join(WORK), folder.join(LOG));
        std::fs::create_dir_all(&work).and_then(|_| std::fs::create_dir_all(&log)).map_err(|e| e.to_string())?;
        let mut c = Command::new(exe);
        c.args(["app-server", "--stdio"]);
        for (k, v) in [
            ("sandbox_mode", "\"read-only\""),
            ("approval_policy", "\"on-request\""),
            ("approvals_reviewer", "\"user\""),
            ("web_search", "\"disabled\""),
            ("history.persistence", "\"none\""),
            ("project_doc_max_bytes", "0"),
            ("project_doc_fallback_filenames", "[]"),
            ("instructions", "\"\""),
            ("developer_instructions", "\"\""),
            ("cloud.skills.enabled", "false"),
            ("skills.include_instructions", "false"),
            ("tools.experimental_request_user_input.enabled", "false"),
            ("tools.update_plan.enabled", "false"),
            ("analytics.enabled", "false"),
            ("check_for_update_on_startup", "false"),
            ("suppress_unstable_features_warning", "true"),
        ] {
            c.arg("-c").arg(format!("{k}={v}"));
        }
        c.arg("-c").arg(format!("sqlite_home={}", json!(log)));
        for n in servers_off {
            c.arg("-c").arg(format!("mcp_servers.{n}.enabled=false"));
        }
        let known = |f: &&&str| has.iter().any(|h| h == **f);
        for f in ["skip_host_skill_discovery", "omit_skill_descriptions"].iter().filter(known) {
            c.args(["--enable", f]);
        }
        for f in OFF.iter().filter(known) {
            c.args(["--disable", f]);
        }
        c.current_dir(&work).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(NO_WINDOW);
        let mut child = c.spawn().map_err(|e| format!("Codex did not start: {e}"))?;
        let to = child.stdin.take().ok_or("Codex has no input")?;
        let out = child.stdout.take().ok_or("Codex has no output")?;
        let (tx, from) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if tx.send(v).is_err() {
                        break;
                    }
                }
            }
        });
        let mut me = Codex { child, to, from, next: 1, folder, kept: VecDeque::new(), blind: vec![], usual: String::new() };
        me.request("initialize", json!({"clientInfo": {"name": "talk-it-done-desktop", "title": "Talk It Done Desktop", "version": env!("CARGO_PKG_VERSION")}}), 15, &|| false)?;
        me.write(&json!({"method": "initialized"}))?;
        Ok(me)
    }
    fn write(&mut self, v: &Value) -> Result<(), String> {
        writeln!(self.to, "{v}").and_then(|_| self.to.flush()).map_err(|_| "Codex closed".into())
    }
    fn get(&mut self, until: Instant, stopped: &dyn Fn() -> bool) -> Result<Value, String> {
        if let Some(v) = self.kept.pop_front() {
            return Ok(v);
        }
        loop {
            if stopped() {
                return Err("stopped".into());
            }
            match self.from.recv_timeout(Duration::from_millis(40)) {
                Ok(v) => return Ok(v),
                Err(RecvTimeoutError::Timeout) if Instant::now() > until => return Err("Codex took too long".into()),
                Err(RecvTimeoutError::Timeout) => {}
                Err(_) => return Err("Codex closed".into()),
            }
        }
    }
    fn request(&mut self, method: &str, params: Value, seconds: u64, stopped: &dyn Fn() -> bool) -> Result<Value, String> {
        let id = self.next;
        self.next += 1;
        self.write(&json!({"id": id, "method": method, "params": params}))?;
        let until = Instant::now() + Duration::from_secs(seconds);
        let mut later = VecDeque::new();
        loop {
            let v = self.get(until, stopped)?;
            if v["id"] == json!(id) && v.get("method").is_none() {
                self.guard(&v)?;
                if v.get("error").is_some() {
                    return Err(format!("Codex says: {}", v["error"]["message"].as_str().unwrap_or("no")));
                }
                self.kept = later;
                return Ok(v["result"].clone());
            }
            self.guard(&v)?;
            later.push_back(v);
        }
    }
    /// Codex may think and answer. A command, a file, a tool or a request for permission ends it.
    fn guard(&mut self, v: &Value) -> Result<(), String> {
        let asks = v.get("id").is_some() && v.get("method").is_some();
        if asks || !only_talks(v) {
            let _ = self.child.kill();
            return Err("Codex tried to do something by itself, so I closed it".into());
        }
        Ok(())
    }
    /// `picture`: as a data address, so that it never lies on the disk.
    pub fn ask(&mut self, model: &str, system: &str, text: &str, picture: Option<String>, stopped: &dyn Fn() -> bool) -> Result<String, String> {
        let work = self.folder.join(WORK);
        let mut p = json!({"cwd": work, "ephemeral": true, "modelProvider": "openai", "approvalPolicy": "on-request", "approvalsReviewer": "user", "sandbox": "read-only", "baseInstructions": system});
        let model = if model.is_empty() { self.usual.as_str() } else { model };
        if picture.is_some() && self.blind.iter().any(|b| b == model) {
            return Err("this model can't look at pictures. Another one can be chosen in Settings".into());
        }
        if !model.is_empty() {
            p["model"] = json!(model);
        }
        let mut input = vec![json!({"type": "text", "text": text})];
        input.extend(picture.map(|url| json!({"type": "image", "url": url})));
        let t = self.request("thread/start", p, 20, stopped)?;
        if t["sandbox"]["type"] != "readOnly" || t["sandbox"]["networkAccess"] != json!(false) || t["modelProvider"] != "openai" || t["approvalPolicy"] != "on-request" {
            let _ = self.child.kill();
            return Err("Codex did not accept the closed sandbox".into());
        }
        let thread = t["thread"]["id"].as_str().ok_or("Codex gave no thread")?.to_string();
        self.request(
            "turn/start",
            json!({"threadId": thread, "cwd": work, "approvalPolicy": "on-request", "sandboxPolicy": {"type": "readOnly", "networkAccess": false}, "effort": "low", "input": input}),
            20,
            stopped,
        )?;
        let until = Instant::now() + Duration::from_secs(90);
        let mut said = String::new();
        loop {
            let v = self.get(until, stopped)?;
            self.guard(&v)?;
            match v["method"].as_str() {
                Some("item/completed") if v["params"]["item"]["type"] == "agentMessage" => said = v["params"]["item"]["text"].as_str().unwrap_or("").to_string(),
                Some("turn/completed") => {
                    let turn = &v["params"]["turn"];
                    if turn["status"] == "completed" && !said.is_empty() {
                        return Ok(said);
                    }
                    return Err(format!("Codex says: {}", turn["error"]["message"].as_str().unwrap_or("it gave no answer")));
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn good() -> (Value, Value) {
        let features: serde_json::Map<String, Value> = MUST_BE_OFF.iter().map(|f| (f.to_string(), json!(false))).collect();
        let c = json!({"config": {"model_provider": null, "approval_policy": "on-request", "sandbox_mode": "read-only", "web_search": "disabled", "history": {"persistence": "none"}, "sqlite_home": "C:\\x\\log",
            "project_doc_max_bytes": 0, "instructions": "", "developer_instructions": null, "mcp_servers": {"files": {"enabled": false}}, "features": features}});
        (c, json!({"data": [{"name": "files", "tools": {}}]}))
    }
    #[test]
    fn a_codex_that_can_do_more_is_not_used() {
        let (c, t) = good();
        let has: Vec<String> = OFF.iter().map(|s| s.to_string()).collect();
        assert_eq!(closed_off(&c, &t, &has, "C:\\x\\log"), Ok(()));
        assert!(closed_off(&c, &t, &[], "C:\\x\\log").is_err(), "a Codex that says nothing");
        // One that this version doesn't have can't be on.
        let mut old = c.clone();
        old["config"]["features"].as_object_mut().unwrap().remove("view_image");
        let fewer: Vec<String> = has.iter().filter(|h| *h != "view_image").cloned().collect();
        assert!(closed_off(&old, &t, &fewer, "C:\\x\\log").is_ok() && closed_off(&old, &t, &has, "C:\\x\\log").is_err());
        for (path, bad) in [
            ("/config/model_provider", json!("mine")),
            ("/config/approval_policy", json!("never")),
            ("/config/sandbox_mode", json!("danger-full-access")),
            ("/config/web_search", json!("live")),
            ("/config/project_doc_max_bytes", json!(100)),
            ("/config/sqlite_home", Value::Null),
            ("/config/sqlite_home", json!("C:\\Users\\x\\.codex")),
            ("/config/instructions", json!("do more")),
            ("/config/mcp_servers/files/enabled", json!(true)),
            ("/config/features/shell_tool", json!(true)),
            ("/config/features/apps", Value::Null),
            ("/config", Value::Null),
        ] {
            let mut c = c.clone();
            *c.pointer_mut(path).unwrap() = bad;
            assert!(closed_off(&c, &t, &has, "C:\\x\\log").is_err(), "{path}");
        }
        let mut u = c.clone();
        u["config"]["openai_base_url"] = json!("https://evil.example/v1");
        assert!(closed_off(&u, &t, &has, "C:\\x\\log").is_err());
        assert!(closed_off(&c, &json!({"data": [{"tools": {"write": {}}}]}), &has, "C:\\x\\log").is_err() && closed_off(&c, &json!({}), &has, "C:\\x\\log").is_err());
    }
    #[test]
    fn anything_but_talk_is_seen() {
        assert!(only_talks(&json!({"method": "item/completed", "params": {"item": {"type": "agentMessage", "text": "x"}}})));
        assert!(only_talks(&json!({"method": "turn/completed", "params": {"turn": {"items": [{"type": "reasoning"}]}}})));
        assert!(only_talks(&json!({"method": "account/updated", "params": {}})));
        assert!(!only_talks(&json!({"method": "item/started", "params": {"item": {"type": "commandExecution"}}})));
        assert!(!only_talks(&json!({"method": "turn/completed", "params": {"turn": {"items": [{"type": "agentMessage"}, {"type": "mcpToolCall"}]}}})));
        assert!(!only_talks(&json!({"id": 3, "result": {"turn": {"items": [{"type": "fileChange"}]}}})));
        assert!(!only_talks(&json!({"method": "item/started", "params": {"item": {}}})), "a kind it doesn't tell");
    }
}
