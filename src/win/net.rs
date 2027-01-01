//! touches: windows, internet
//! Two kinds of requests: send JSON to an AI service and read JSON back, and ask GitHub for the newest version. It uses Windows' own web client, so the PC's proxy
//! and certificates count, and it stops at once when he does.
use super::wide;
use std::ffi::c_void;
use std::sync::mpsc::channel;
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Networking::WinHttp::*;

const MOST: usize = 4_000_000;

struct H(*mut c_void);
impl Drop for H {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// `http://` is allowed only for a model on this PC.
pub fn allowed(url: &str) -> bool {
    let u = url.to_lowercase();
    let host = line_core::screen::host_of(&u);
    !u.contains('@') && (u.starts_with("https://") && !host.is_empty() || u.starts_with("http://") && matches!(host.as_str(), "127.0.0.1" | "localhost"))
}

pub fn post(url: &str, headers: &[(&str, String)], body: &str, seconds: i32, stopped: &dyn Fn() -> bool) -> Result<String, String> {
    if !allowed(url) {
        return Err("the address of the AI service must start with https, or be on this PC".into());
    }
    let (tx, rx) = channel();
    let (url, body) = (url.to_string(), body.to_string());
    let heads: String = headers.iter().map(|(k, v)| format!("{k}: {}\r\n", v.replace(['\r', '\n'], ""))).collect();
    let heads = format!("Content-Type: application/json\r\n{heads}");
    // The request runs on a thread of its own and is simply left alone after a stop: its answer is thrown away.
    std::thread::spawn(move || {
        let _ = tx.send(unsafe { talk("POST", &url, &heads, &body, seconds) });
    });
    loop {
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(r) => return r,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if stopped() => return Err("stopped".into()),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return Err("the request broke".into()),
        }
    }
}

/// Nothing of his goes along: no words, no name, no key.
pub fn get(url: &str, seconds: i32) -> Result<String, String> {
    unsafe { talk("GET", url, "Accept: application/json\r\n", "", seconds) }
}

unsafe fn talk(how: &str, url: &str, heads: &str, body: &str, seconds: i32) -> Result<String, String> {
    let secure = url.to_lowercase().starts_with("https://");
    let rest = url.split_once("://").map(|x| x.1).unwrap_or("");
    let (host, path) = rest.find('/').map(|i| rest.split_at(i)).unwrap_or((rest, "/"));
    let (host, port) = match host.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| "the port isn't a number")?),
        None => (host, if secure { 443 } else { 80 }),
    };
    let last = |what: &str| format!("{what} ({})", windows::core::Error::from_thread().code().0 & 0xffff);
    let s = H(WinHttpOpen(wide("talk-it-done-desktop").ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
    if s.0.is_null() {
        return Err(last("no web client"));
    }
    let _ = WinHttpSetTimeouts(s.0, 10_000, 10_000, 30_000, seconds * 1000);
    let c = H(WinHttpConnect(s.0, wide(host).ptr(), port, 0));
    if c.0.is_null() {
        return Err(last("no connection"));
    }
    let r = H(WinHttpOpenRequest(c.0, wide(how).ptr(), wide(path).ptr(), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) }));
    if r.0.is_null() {
        return Err(last("no request"));
    }
    // A key must never travel on to another address.
    let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
    let _ = WinHttpSetOption(Some(r.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&never));
    let h = wide(heads);
    let h = &h.slice()[..h.slice().len() - 1];
    WinHttpSendRequest(r.0, Some(h), Some(body.as_ptr() as *const _), body.len() as u32, body.len() as u32, 0).map_err(|_| last("no internet, or the service can't be reached"))?;
    WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(|_| last("the service did not answer"))?;
    let (mut code, mut n) = (0u32, 4u32);
    let _ = WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut code as *mut _ as *mut _), &mut n, std::ptr::null_mut());
    let mut out: Vec<u8> = vec![];
    loop {
        let mut b = [0u8; 16_384];
        let mut got = 0;
        WinHttpReadData(r.0, b.as_mut_ptr() as *mut _, b.len() as u32, &mut got).map_err(|_| last("the answer broke off"))?;
        if got == 0 {
            break;
        }
        out.extend_from_slice(&b[..got as usize]);
        if out.len() > MOST {
            return Err("the answer is too long".into());
        }
    }
    let t = String::from_utf8_lossy(&out).to_string();
    match code {
        200..=299 => Ok(t),
        401 | 403 if how == "POST" => Err("the service did not accept the key".into()),
        404 if how == "POST" => Err("the service doesn't know that address or model".into()),
        // No credit left. Waiting doesn't help there.
        429 if t.contains("insufficient_quota") => Err("the service says the limit is reached".into()),
        429 | 529 => Err(format!("the service is overloaded ({code})")),
        500..=599 => Err(format!("the service has a problem of its own ({code})")),
        _ => Err(format!("the service answered with error {code}")),
    }
}

#[cfg(test)]
mod tests {
    use super::allowed;
    #[test]
    fn only_safe_addresses() {
        for y in ["https://api.anthropic.com/v1/messages", "http://127.0.0.1:11434/v1", "http://localhost:1234/v1"] {
            assert!(allowed(y), "{y}");
        }
        for n in ["http://example.com/v1", "ftp://x", "", "http://localhost.evil.example/", "https://a@b.example"] {
            assert!(!allowed(n), "{n}");
        }
    }
}
