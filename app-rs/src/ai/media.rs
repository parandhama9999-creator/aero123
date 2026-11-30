//! AI images (Gemini image models, generateContent with an IMAGE reply) and AI video (Veo, predictLongRunning)
//! through the user's own Gemini key (port of MediaAi.kt). The results are illustrations, not to scale.

use super::http;
use base64::Engine;
use serde_json::{json, Value};

const BASE: &str = "https://generativelanguage.googleapis.com/v1beta";

#[derive(Clone, Debug, PartialEq)]
pub struct MediaModel {
    pub id: String,
    pub display_name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaModels {
    pub image: Vec<MediaModel>,
    pub video: Vec<MediaModel>,
}

pub struct AiImage {
    pub bytes: Vec<u8>,
    pub note: String,
}

#[derive(Debug, PartialEq)]
pub enum VideoJob {
    Running,
    Ready { uri: Option<String>, bytes: Option<Vec<u8>> },
    Failed(String),
}

fn url(path: &str) -> String {
    if path.starts_with("http") {
        path.to_string()
    } else {
        format!("{BASE}/{path}")
    }
}
fn headers(key: &str) -> Vec<(String, String)> {
    vec![("x-goog-api-key".into(), key.into())]
}
fn error(code: u16, body: &str) -> String {
    let msg = serde_json::from_str::<Value>(body).ok().and_then(|v| v.get("error")?.get("message")?.as_str().map(String::from)).filter(|m| !m.trim().is_empty());
    format!("HTTP {code}: {}", msg.unwrap_or_else(|| body.chars().take(200).collect()))
}
fn b64(s: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(s.replace(['\n', '\r'], "")).ok()
}

/// Image models: names with "image" (or nano-banana) that take generateContent. Video: "veo" with predictLongRunning.
pub fn classify(body: &str) -> MediaModels {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let mut out = MediaModels::default();
    for m in v.get("models").and_then(|a| a.as_array()).into_iter().flatten() {
        let id = m.get("name").and_then(|n| n.as_str()).unwrap_or("").trim_start_matches("models/").to_string();
        let methods: Vec<&str> = m.get("supportedGenerationMethods").and_then(|a| a.as_array()).into_iter().flatten().filter_map(|x| x.as_str()).collect();
        let label = m.get("displayName").and_then(|n| n.as_str()).filter(|s| !s.trim().is_empty()).unwrap_or(&id).to_string();
        let lower = id.to_lowercase();
        if (lower.contains("image") || lower.contains("nano-banana")) && !lower.starts_with("imagen") && methods.contains(&"generateContent") {
            out.image.push(MediaModel { id: id.clone(), display_name: label.clone() });
        }
        if lower.contains("veo") && methods.contains(&"predictLongRunning") {
            out.video.push(MediaModel { id, display_name: label });
        }
    }
    out.image.sort_by(|a, b| b.id.cmp(&a.id));
    out.video.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

pub fn list_models(key: &str) -> Result<MediaModels, String> {
    let (code, body) = http::get(&url("models?pageSize=1000"), &headers(key), 240)?;
    if !(200..300).contains(&code) {
        return Err(error(code, &body));
    }
    Ok(classify(&body))
}

/// The first image part and any text of a generateContent reply.
pub fn parse_image(body: &str) -> Option<AiImage> {
    let v: Value = serde_json::from_str(body).ok()?;
    let parts = v.get("candidates")?.get(0)?.get("content")?.get("parts")?.as_array()?;
    let mut img = None;
    let mut text = String::new();
    for p in parts {
        if let Some(inline) = p.get("inlineData").or_else(|| p.get("inline_data")) {
            if img.is_none() {
                if let Some(d) = inline.get("data").and_then(|d| d.as_str()).filter(|d| !d.is_empty()) {
                    img = b64(d);
                }
            }
        }
        if let Some(t) = p.get("text").and_then(|t| t.as_str()).filter(|t| !t.trim().is_empty()) {
            text += t;
            text.push(' ');
        }
    }
    img.map(|bytes| AiImage { bytes, note: text.trim().to_string() })
}

pub fn generate_image(key: &str, model: &str, prompt: &str) -> Result<AiImage, String> {
    let body = json!({"contents": [{"parts": [{"text": prompt}]}], "generationConfig": {"responseModalities": ["TEXT", "IMAGE"]}});
    let (code, text) = http::post_json(&url(&format!("models/{model}:generateContent")), &headers(key), &body, 240)?;
    if !(200..300).contains(&code) {
        return Err(error(code, &text));
    }
    parse_image(&text).ok_or_else(|| {
        let fb = serde_json::from_str::<Value>(&text).ok().and_then(|v| v.get("promptFeedback").map(|f| f.to_string()));
        format!("The model answered without an image{}", fb.map(|f| format!(": {f}")).unwrap_or_else(|| ".".into()))
    })
}

pub fn start_video(key: &str, model: &str, prompt: &str) -> Result<String, String> {
    let body = json!({"instances": [{"prompt": prompt}]});
    let (code, text) = http::post_json(&url(&format!("models/{model}:predictLongRunning")), &headers(key), &body, 240)?;
    if !(200..300).contains(&code) {
        return Err(error(code, &text));
    }
    serde_json::from_str::<Value>(&text).ok().and_then(|v| v.get("name")?.as_str().map(String::from)).filter(|n| !n.trim().is_empty()).ok_or_else(|| "No operation name in the reply".into())
}

/// Finds the video in a finished operation: a "uri" under a video object, or inline base64 bytes.
pub fn parse_operation(body: &str) -> VideoJob {
    let Ok(o) = serde_json::from_str::<Value>(body) else { return VideoJob::Failed("Unreadable reply".into()) };
    if let Some(e) = o.get("error").filter(|e| e.is_object()) {
        return VideoJob::Failed(e.get("message").and_then(|m| m.as_str()).map(String::from).unwrap_or_else(|| e.to_string()));
    }
    if !o.get("done").and_then(|d| d.as_bool()).unwrap_or(false) {
        return VideoJob::Running;
    }
    fn find(v: &Value, in_video: bool) -> Option<(Option<String>, Option<String>)> {
        match v {
            Value::Object(m) => {
                if in_video {
                    if let Some(u) = m.get("uri").and_then(|x| x.as_str()).filter(|s| !s.trim().is_empty()) {
                        return Some((Some(u.into()), None));
                    }
                    if let Some(b) = m.get("bytesBase64Encoded").and_then(|x| x.as_str()).filter(|s| !s.trim().is_empty()) {
                        return Some((None, Some(b.into())));
                    }
                }
                m.iter().find_map(|(k, x)| find(x, in_video || k.to_lowercase().contains("video")))
            }
            Value::Array(a) => a.iter().find_map(|x| find(x, in_video)),
            _ => None,
        }
    }
    match o.get("response").and_then(|r| find(r, false)) {
        Some((uri, bytes)) => VideoJob::Ready { uri, bytes: bytes.and_then(|b| b64(&b)) },
        None => VideoJob::Failed(format!(
            "The job finished without a video{}",
            o.get("response").filter(|r| r.is_object()).map(|r| format!(": {}", r.to_string().chars().take(300).collect::<String>())).unwrap_or_else(|| ".".into())
        )),
    }
}

pub fn poll_video(key: &str, operation: &str) -> Result<VideoJob, String> {
    let (code, text) = http::get(&url(operation), &headers(key), 240)?;
    if !(200..300).contains(&code) {
        return Err(error(code, &text));
    }
    Ok(parse_operation(&text))
}

pub fn download(key: &str, uri: &str) -> Result<Vec<u8>, String> {
    let (code, bytes) = http::get_bytes(&url(uri), &headers(key), 240)?;
    if !(200..300).contains(&code) {
        return Err(error(code, &String::from_utf8_lossy(&bytes)));
    }
    if bytes.is_empty() {
        return Err("Empty download".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_images_and_operations_are_parsed() {
        let m = classify(r#"{"models":[{"name":"models/gemini-2.5-flash-image","displayName":"Img","supportedGenerationMethods":["generateContent"]},
            {"name":"models/imagen-4","supportedGenerationMethods":["predict"]},{"name":"models/veo-3","supportedGenerationMethods":["predictLongRunning"]}]}"#);
        assert_eq!(m.image.len(), 1);
        assert_eq!(m.video[0].id, "veo-3");
        let img = parse_image(r#"{"candidates":[{"content":{"parts":[{"text":"ok"},{"inlineData":{"data":"AAEC"}}]}}]}"#).unwrap();
        assert_eq!((img.bytes, img.note.as_str()), (vec![0, 1, 2], "ok"));
        assert_eq!(parse_operation(r#"{"name":"op","done":false}"#), VideoJob::Running);
        assert_eq!(
            parse_operation(r#"{"done":true,"response":{"generateVideoResponse":{"generatedSamples":[{"video":{"uri":"https://x/v.mp4"}}]}}}"#),
            VideoJob::Ready { uri: Some("https://x/v.mp4".into()), bytes: None }
        );
        assert!(matches!(parse_operation(r#"{"error":{"message":"quota"}}"#), VideoJob::Failed(m) if m == "quota"));
    }
}
