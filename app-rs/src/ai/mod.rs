//! AI providers (port of AiProviders.kt): which provider answers, its address, model and key, and the
//! OpenAI-format client used for OpenRouter, DeepSeek and other compatible gateways.

pub mod copilot;
pub mod gemini;
pub mod http;
pub mod media;
pub mod offline;
pub mod question;
pub mod scan;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiProvider {
    Gemini,
    OpenRouter,
    DeepSeek,
    Custom,
}

impl AiProvider {
    pub const ALL: [AiProvider; 4] = [AiProvider::Gemini, AiProvider::OpenRouter, AiProvider::DeepSeek, AiProvider::Custom];

    pub fn name(self) -> &'static str {
        match self {
            AiProvider::Gemini => "GEMINI",
            AiProvider::OpenRouter => "OPENROUTER",
            AiProvider::DeepSeek => "DEEPSEEK",
            AiProvider::Custom => "CUSTOM",
        }
    }
    pub fn from_name(s: &str) -> AiProvider {
        AiProvider::ALL.into_iter().find(|p| p.name() == s).unwrap_or(AiProvider::Gemini)
    }
    pub fn label(self) -> &'static str {
        match self {
            AiProvider::Gemini => "Google Gemini",
            AiProvider::OpenRouter => "OpenRouter",
            AiProvider::DeepSeek => "DeepSeek",
            AiProvider::Custom => "Custom (OpenAI-compatible)",
        }
    }
    pub fn default_base_url(self) -> &'static str {
        match self {
            AiProvider::Gemini => "https://generativelanguage.googleapis.com",
            AiProvider::OpenRouter => "https://openrouter.ai/api/v1",
            AiProvider::DeepSeek => "https://api.deepseek.com",
            AiProvider::Custom => "",
        }
    }
    pub fn suggested_model(self) -> &'static str {
        match self {
            AiProvider::Gemini => "",
            AiProvider::OpenRouter => "openrouter/free",
            AiProvider::DeepSeek => "deepseek-flash",
            AiProvider::Custom => "auto",
        }
    }
    pub fn note(self) -> &'static str {
        match self {
            AiProvider::Gemini => "Reads drawings, answers the Co-Pilot. Key from Google AI Studio.",
            AiProvider::OpenRouter => "Models ending in “:free” cost nothing but are rate-limited; “openrouter/free” lets OpenRouter pick a free one. Key from openrouter.ai.",
            AiProvider::DeepSeek => "Paid per token. Text only (cannot read drawing images). Load models to see the current names.",
            AiProvider::Custom => "Any OpenAI-compatible /v1 endpoint, e.g. a FreeLLMAPI gateway you host (model “auto”). The address must start with https://.",
        }
    }
}

/// Saved AI settings. Keys are stored encrypted (Android Keystore); `keys` holds the cipher text.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AiPrefs {
    pub provider: String,
    pub base: BTreeMap<String, String>,
    pub model: BTreeMap<String, String>,
    pub keys: BTreeMap<String, String>,
    pub offline_only: bool,
    /// Images & Video tab: chosen Gemini media models
    pub image_model: String,
    pub video_model: String,
    /// Keys the phone could not encrypt: kept in memory until the app closes, never written to storage
    #[serde(skip)]
    pub session_keys: BTreeMap<String, String>,
    /// Decrypted keys by cipher text, so the Keystore is asked once rather than on every screen refresh
    #[serde(skip)]
    plain: std::cell::RefCell<BTreeMap<String, String>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AiConfig {
    pub provider: AiProvider,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AiModelInfo {
    pub id: String,
    pub free: bool,
}

impl AiPrefs {
    pub fn active(&self) -> AiProvider {
        AiProvider::from_name(&self.provider)
    }
    /// Saved values for a provider (the Settings form), with the key decrypted.
    pub fn load_for(&self, p: AiProvider) -> AiConfig {
        let nonblank = |m: &BTreeMap<String, String>| m.get(p.name()).filter(|s| !s.trim().is_empty()).cloned();
        AiConfig {
            provider: p,
            base_url: nonblank(&self.base).unwrap_or_else(|| p.default_base_url().into()),
            model: nonblank(&self.model).unwrap_or_else(|| p.suggested_model().into()),
            api_key: self
                .keys
                .get(p.name())
                .map(|c| self.plain.borrow_mut().entry(c.clone()).or_insert_with(|| crate::platform::decrypt(c).trim().to_string()).clone())
                .filter(|k| !k.is_empty())
                .or_else(|| self.session_keys.get(p.name()).cloned())
                .unwrap_or_default(),
        }
    }
    pub fn load(&self) -> AiConfig {
        self.load_for(self.active())
    }
    /// Saves the provider's settings; Err when the phone could not store the key (it is then not kept).
    pub fn save(&mut self, cfg: &AiConfig) -> Result<(), String> {
        let n = cfg.provider.name().to_string();
        self.provider = n.clone();
        self.base.insert(n.clone(), cfg.base_url.trim().into());
        self.model.insert(n.clone(), cfg.model.trim().into());
        let key = cfg.api_key.trim();
        self.session_keys.remove(&n);
        if key.is_empty() {
            self.keys.remove(&n);
            return Ok(());
        }
        let enc = crate::platform::encrypt(key);
        // Read it back: a key that cannot be decrypted would silently switch the AI off
        if enc.is_empty() || enc.starts_with("ERR:") || crate::platform::decrypt(&enc) != key {
            self.keys.remove(&n);
            self.session_keys.insert(n, key.to_string());
            let why = enc.strip_prefix("ERR:").unwrap_or("the phone's Keystore did not return a usable value");
            return Err(format!("⚠️ The key could not be stored securely on this phone ({why}). It is used until you close the app, then you need to paste it again."));
        }
        self.keys.insert(n, enc);
        Ok(())
    }
    pub fn gemini_key(&self) -> String {
        self.load_for(AiProvider::Gemini).api_key
    }
    /// True when the active provider can be called (and offline-only is off).
    pub fn is_configured(&self) -> bool {
        if self.offline_only {
            return false;
        }
        let c = self.load();
        if c.provider == AiProvider::Gemini {
            has_live_key(&c.api_key)
        } else {
            is_usable(&c)
        }
    }
    /// Short label of what is answering, for the screens.
    pub fn describe(&self) -> String {
        if self.offline_only {
            return "Offline knowledge only".into();
        }
        let c = self.load();
        if c.provider == AiProvider::Gemini {
            "Gemini".into()
        } else {
            format!("{}: {}", c.provider.label(), c.model)
        }
    }
}

pub fn has_live_key(key: &str) -> bool {
    !key.trim().is_empty() && key != "MY_GEMINI_API_KEY" && key != "PASTE_YOUR_ACTUAL_API_KEY_HERE"
}

pub fn is_usable(cfg: &AiConfig) -> bool {
    match cfg.provider {
        AiProvider::Gemini => !cfg.api_key.trim().is_empty(),
        AiProvider::Custom => base_url_problem(&cfg.base_url).is_none() && !cfg.model.trim().is_empty(),
        _ => !cfg.api_key.trim().is_empty() && base_url_problem(&cfg.base_url).is_none() && !cfg.model.trim().is_empty(),
    }
}

/// Why an address cannot be used, or None. Plain http is refused: the app allows encrypted traffic only.
pub fn base_url_problem(url: &str) -> Option<String> {
    let u = url.trim();
    if u.is_empty() {
        Some("Enter the provider's base address (ending in /v1 for most gateways).".into())
    } else if !u.starts_with("https://") {
        Some("The address must start with https:// — the app sends keys and drawings over encrypted connections only.".into())
    } else if u.chars().count() < 12 {
        Some("The address looks incomplete.".into())
    } else {
        None
    }
}

pub fn endpoint(base: &str, path: &str) -> String {
    format!("{}{}", base.trim().trim_end_matches('/'), path)
}

/// One user message: text, plus a JPEG image for vision models.
pub fn build_chat_body(model: &str, prompt: &str, image_b64_jpeg: Option<&str>, max_tokens: i32, temperature: f64) -> Value {
    let content = match image_b64_jpeg {
        None => json!(prompt),
        Some(img) => json!([
            {"type": "text", "text": prompt},
            {"type": "image_url", "image_url": {"url": format!("data:image/jpeg;base64,{img}")}}
        ]),
    };
    json!({
        "model": model.trim(),
        "messages": [{"role": "user", "content": content}],
        "max_tokens": max_tokens,
        "temperature": temperature
    })
}

/// The reply text, or the provider's own error message.
pub fn parse_chat_response(body: &str) -> Result<String, String> {
    let o: Value = serde_json::from_str(body).map_err(|e| format!("Unreadable provider reply: {e}"))?;
    if let Some(err) = o.get("error").filter(|e| e.is_object()) {
        return Err(err.get("message").and_then(|m| m.as_str()).map(String::from).unwrap_or_else(|| err.to_string()));
    }
    let Some(msg) = o.get("choices").and_then(|c| c.get(0)).and_then(|c| c.get("message")).filter(|m| m.is_object()) else {
        return Err("The provider returned no answer.".into());
    };
    let text = match msg.get("content") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.get("text").and_then(|t| t.as_str())).collect::<String>(),
        _ => String::new(),
    };
    let text = text.trim().to_string();
    if text.is_empty() {
        Err("The provider returned an empty answer.".into())
    } else {
        Ok(text)
    }
}

/// Model ids from GET /models; OpenRouter marks free ones with “:free” or zero prompt and completion prices.
pub fn parse_models(body: &str) -> Vec<AiModelInfo> {
    let Ok(o) = serde_json::from_str::<Value>(body) else { return vec![] };
    let Some(arr) = o.get("data").and_then(|d| d.as_array()) else { return vec![] };
    let price = |v: Option<&Value>| -> Option<f64> {
        match v? {
            Value::String(s) => s.parse().ok(),
            Value::Number(n) => n.as_f64(),
            _ => None,
        }
    };
    let mut out: Vec<AiModelInfo> = arr
        .iter()
        .filter_map(|m| {
            let id = m.get("id")?.as_str()?.to_string();
            if id.trim().is_empty() {
                return None;
            }
            let pr = m.get("pricing").filter(|p| p.is_object());
            let zero = pr.is_some_and(|p| price(p.get("prompt")) == Some(0.0) && price(p.get("completion")) == Some(0.0));
            Some(AiModelInfo { free: id.ends_with(":free") || zero, id })
        })
        .collect();
    out.sort_by(|a, b| (!a.free, &a.id).cmp(&(!b.free, &b.id)));
    out
}

fn headers(cfg: &AiConfig) -> Vec<(String, String)> {
    let mut h = vec![("User-Agent".to_string(), "AeroFastPro/1.0".to_string())];
    if !cfg.api_key.trim().is_empty() {
        h.push(("Authorization".into(), format!("Bearer {}", cfg.api_key.trim())));
    }
    if cfg.provider == AiProvider::OpenRouter {
        h.push(("X-Title".into(), "AeroFast Pro".into()));
    }
    h
}

/// OpenAI-format chat completion (blocking; call from a worker thread).
pub fn chat(cfg: &AiConfig, prompt: &str, image_b64_jpeg: Option<&str>, max_tokens: i32, temperature: f64) -> Result<String, String> {
    if let Some(p) = base_url_problem(&cfg.base_url) {
        return Err(p);
    }
    if cfg.model.trim().is_empty() {
        return Err("Choose a model in Settings.".into());
    }
    let body = build_chat_body(&cfg.model, prompt, image_b64_jpeg, max_tokens, temperature);
    let label = cfg.provider.label();
    match http::post_json(&endpoint(&cfg.base_url, "/chat/completions"), &headers(cfg), &body, 120) {
        Err(e) => Err(format!("{label} not reached: {e}")),
        Ok((code, text)) if !(200..300).contains(&code) => {
            let reason = parse_chat_response(&text).err().filter(|r| !r.trim().is_empty()).unwrap_or_else(|| text.chars().take(200).collect());
            Err(format!("{label} ({}) HTTP {code}: {reason}", cfg.model))
        }
        Ok((_, text)) => parse_chat_response(&text).map_err(|e| format!("{label} ({}): {e}", cfg.model)),
    }
}

pub fn list_models(cfg: &AiConfig) -> Result<Vec<AiModelInfo>, String> {
    if let Some(p) = base_url_problem(&cfg.base_url) {
        return Err(p);
    }
    match http::get(&endpoint(&cfg.base_url, "/models"), &headers(cfg), 60) {
        Err(e) => Err(format!("Model list not reached: {e}")),
        Ok((code, text)) if !(200..300).contains(&code) => Err(format!("HTTP {code}: {}", text.chars().take(200).collect::<String>())),
        Ok((_, text)) => Ok(parse_models(&text)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_reply_and_models_are_parsed() {
        assert_eq!(parse_chat_response(r#"{"choices":[{"message":{"content":" hi "}}]}"#).unwrap(), "hi");
        assert_eq!(parse_chat_response(r#"{"choices":[{"message":{"content":[{"text":"a"},{"text":"b"}]}}]}"#).unwrap(), "ab");
        assert_eq!(parse_chat_response(r#"{"error":{"message":"bad key"}}"#).unwrap_err(), "bad key");
        assert!(parse_chat_response(r#"{"choices":[]}"#).is_err());
        let m = parse_models(r#"{"data":[{"id":"b"},{"id":"a:free"},{"id":"c","pricing":{"prompt":"0","completion":"0"}}]}"#);
        assert_eq!(m.iter().map(|x| (x.id.as_str(), x.free)).collect::<Vec<_>>(), vec![("a:free", true), ("c", true), ("b", false)]);
    }

    #[test]
    fn settings_round_trip() {
        assert!(base_url_problem("http://x.example/v1").is_some());
        assert!(base_url_problem("https://x.example/v1").is_none());
        let mut p = AiPrefs::default();
        assert!(!p.is_configured());
        p.save(&AiConfig { provider: AiProvider::Gemini, base_url: AiProvider::Gemini.default_base_url().into(), model: String::new(), api_key: "k123".into() }).unwrap();
        assert_eq!(p.gemini_key(), "k123");
        assert!(p.is_configured());
        p.offline_only = true;
        assert!(!p.is_configured());
        assert_eq!(p.describe(), "Offline knowledge only");
    }
}
