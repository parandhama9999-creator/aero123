//! Gemini generateContent with the model fallback chain (port of GeminiAiService.kt, transport part).

use super::http;
use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Production models with multimodal vision support; the alias last keeps the app working when named models retire.
pub const MODEL_FALLBACK_CHAIN: [&str; 4] = ["gemini-3.5-flash", "gemini-3.8-flash", "gemini-3.1-flash-lite-preview", "gemini-flash-lite-latest"];

static LAST_CALL: Mutex<Option<Instant>> = Mutex::new(None);

/// At most one request per 500 ms.
fn rate_limit() {
    let mut last = LAST_CALL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = *last {
        let since = t.elapsed();
        if since < Duration::from_millis(500) {
            std::thread::sleep(Duration::from_millis(500) - since);
        }
    }
    *last = Some(Instant::now());
}

pub fn describe_http_error(model: &str, code: u16, body: &str) -> String {
    let api = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.get("message")).and_then(|m| m.as_str()).map(String::from))
        .unwrap_or_default();
    let tail = if api.trim().is_empty() { String::new() } else { format!(": {}", api.chars().take(160).collect::<String>()) };
    match code {
        400 | 401 | 403 => format!("Gemini rejected the request (HTTP {code}){tail}"),
        429 => "Gemini quota exceeded (HTTP 429)".into(),
        _ => format!("Model {model} returned HTTP {code}{tail}"),
    }
}

/// Text of the first candidate, thoughts left out; Err with the reason to try the next model.
pub fn candidate_text(model: &str, body: &str) -> Result<String, String> {
    let root: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let Some(cands) = root.get("candidates") else { return Err("Invalid API response: missing 'candidates' field".into()) };
    let Some(first) = cands.as_array().and_then(|a| a.first()) else { return Err(format!("Model {model} returned no candidates")) };
    if !first.is_object() {
        return Err("Invalid candidate object".into());
    }
    let parts = first.get("content").and_then(|c| c.get("parts")).and_then(|p| p.as_array());
    let Some(parts) = parts.filter(|p| !p.is_empty()) else { return Err(format!("Model {model} returned no response parts")) };
    let mut text = String::new();
    for p in parts {
        if p.get("thought").and_then(|t| t.as_bool()).unwrap_or(false) {
            continue;
        }
        let t = p.get("text").and_then(|t| t.as_str()).unwrap_or("").trim();
        if !t.is_empty() {
            text += t;
        }
    }
    if text.trim().is_empty() {
        Err(format!("Model {model} returned empty response text"))
    } else {
        Ok(text)
    }
}

/// Request body: one user turn with text and an optional JPEG.
pub fn body(prompt: &str, image_b64_jpeg: Option<&str>, temperature: f64, json_reply: bool) -> Value {
    let mut parts = vec![json!({"text": prompt})];
    if let Some(img) = image_b64_jpeg {
        parts.push(json!({"inlineData": {"mimeType": "image/jpeg", "data": img}}));
    }
    let mut cfg = json!({
        "temperature": temperature,
        // Gemini 3 models count "thinking" against this budget
        "maxOutputTokens": 8192,
        "thinkingConfig": {"thinkingLevel": "minimal"}
    });
    if json_reply {
        cfg["responseMimeType"] = json!("application/json");
    }
    json!({"contents": [{"parts": parts}], "generationConfig": cfg})
}

/// Tries each model in turn; Ok(text, model) or Err(last reason).
pub fn generate(api_key: &str, body: &Value) -> Result<(String, String), String> {
    let mut last = None;
    for model in MODEL_FALLBACK_CHAIN {
        rate_limit();
        let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={api_key}");
        let headers = [("User-Agent".to_string(), "AeroFastPro/1.0".to_string())];
        match http::post_json(&url, &headers, body, 90) {
            Err(e) => last = Some(e),
            Ok((code, text)) if !(200..300).contains(&code) => last = Some(describe_http_error(model, code, &text)),
            Ok((_, text)) => match candidate_text(model, &text) {
                Ok(t) => return Ok((t, model.to_string())),
                Err(e) => last = Some(e),
            },
        }
    }
    Err(last.unwrap_or_else(|| "no response".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidate_text_skips_thoughts() {
        let b = r#"{"candidates":[{"content":{"parts":[{"text":"hmm","thought":true},{"text":" Answer "}]}}]}"#;
        assert_eq!(candidate_text("m", b).unwrap(), "Answer");
        assert!(candidate_text("m", r#"{"candidates":[]}"#).unwrap_err().contains("no candidates"));
        assert_eq!(describe_http_error("m", 429, ""), "Gemini quota exceeded (HTTP 429)");
        assert_eq!(describe_http_error("m", 403, r#"{"error":{"message":"key invalid"}}"#), "Gemini rejected the request (HTTP 403): key invalid");
    }
}
