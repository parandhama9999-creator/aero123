//! Blocking HTTPS (rustls, bundled root certificates) and the helper that runs work off the UI thread.

use serde_json::Value;
use std::io::Read;
use std::time::Duration;

fn agent(timeout_s: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout(Duration::from_secs(timeout_s))
        .build()
}

fn finish(r: Result<ureq::Response, ureq::Error>) -> Result<(u16, Vec<u8>), String> {
    let resp = match r {
        Ok(resp) => resp,
        Err(ureq::Error::Status(_, resp)) => resp,
        Err(e) => return Err(e.to_string()),
    };
    let code = resp.status();
    let mut buf = Vec::new();
    resp.into_reader().take(200 * 1024 * 1024).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    Ok((code, buf))
}

fn text((code, b): (u16, Vec<u8>)) -> (u16, String) {
    (code, String::from_utf8_lossy(&b).into_owned())
}

/// POST a JSON body; any HTTP status comes back with its body (only transport failures are errors).
pub fn post_json(url: &str, headers: &[(String, String)], body: &Value, timeout_s: u64) -> Result<(u16, String), String> {
    let mut req = agent(timeout_s).post(url).set("Content-Type", "application/json");
    for (k, v) in headers {
        req = req.set(k, v);
    }
    finish(req.send_string(&body.to_string())).map(text)
}

pub fn get(url: &str, headers: &[(String, String)], timeout_s: u64) -> Result<(u16, String), String> {
    get_bytes(url, headers, timeout_s).map(text)
}

pub fn get_bytes(url: &str, headers: &[(String, String)], timeout_s: u64) -> Result<(u16, Vec<u8>), String> {
    let mut req = agent(timeout_s).get(url);
    for (k, v) in headers {
        req = req.set(k, v);
    }
    finish(req.call())
}

/// Runs `work` on a worker thread and hands its result to `done` on the UI thread, with the app.
pub fn bg<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(&crate::App, T) + Send + 'static) {
    std::thread::spawn(move || {
        let out = work();
        let _ = slint::invoke_from_event_loop(move || crate::with_app(|app| done(app, out)));
    });
}
