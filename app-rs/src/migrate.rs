//! First start after updating from the earlier app on the same phone: its settings are in Android's shared
//! preferences files (XML) next to the app's files folder. They are read once, so the user keeps their part,
//! language, shop defaults, machine setup and custom alloys. The AI key was stored encrypted by the old app and
//! cannot be read back; it has to be entered again.

use crate::materials::CustomMaterialInput;
use crate::state::{AppState, ChatMessage};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
enum PrefValue {
    Str(String),
    Num(f64),
    Bool(bool),
    Set(Vec<String>),
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';') else { break };
        let ent = &rest[1..end];
        match ent {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            e if e.starts_with("#x") => out.extend(u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32)),
            e if e.starts_with('#') => out.extend(e[1..].parse::<u32>().ok().and_then(char::from_u32)),
            _ => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let i = tag.find(&key)? + key.len();
    let j = tag[i..].find('"')? + i;
    Some(&tag[i..j])
}

/// Parses a SharedPreferences XML file into name → value.
fn parse_prefs(xml: &str) -> HashMap<String, PrefValue> {
    let mut map = HashMap::new();
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        let Some(close) = rest.find('>') else { break };
        let tag = &rest[..close];
        let kind = tag.split_whitespace().next().unwrap_or("");
        let Some(name) = attr(tag, "name").map(unescape) else {
            continue;
        };
        match kind {
            "string" => {
                if tag.ends_with('/') {
                    map.insert(name, PrefValue::Str(String::new()));
                } else if let Some(end) = rest.find("</string>") {
                    map.insert(name, PrefValue::Str(unescape(&rest[close + 1..end])));
                    rest = &rest[end..];
                }
            }
            "int" | "long" | "float" => {
                if let Some(v) = attr(tag, "value").and_then(|v| v.parse().ok()) {
                    map.insert(name, PrefValue::Num(v));
                }
            }
            "boolean" => {
                map.insert(name, PrefValue::Bool(attr(tag, "value") == Some("true")));
            }
            "set" => {
                let mut items = Vec::new();
                if let Some(end) = rest.find("</set>") {
                    let mut inner = &rest[close + 1..end];
                    while let Some(a) = inner.find("<string>") {
                        let Some(b) = inner.find("</string>") else { break };
                        items.push(unescape(&inner[a + 8..b]));
                        inner = &inner[b + 9..];
                    }
                    rest = &rest[end..];
                }
                map.insert(name, PrefValue::Set(items));
            }
            _ => {}
        }
    }
    map
}

fn read(dir: &Path, file: &str) -> HashMap<String, PrefValue> {
    std::fs::read_to_string(dir.join(format!("{file}.xml"))).map(|s| parse_prefs(&s)).unwrap_or_default()
}

fn s(m: &HashMap<String, PrefValue>, k: &str) -> Option<String> {
    match m.get(k) {
        Some(PrefValue::Str(v)) => Some(v.clone()),
        _ => None,
    }
}
fn n(m: &HashMap<String, PrefValue>, k: &str) -> Option<f64> {
    match m.get(k) {
        Some(PrefValue::Num(v)) => Some(*v),
        _ => None,
    }
}

/// Reads the earlier app's settings; None when there are none (a fresh install).
pub fn from_shared_prefs(files_dir: &Path) -> Option<AppState> {
    let prefs_dir = files_dir.parent()?.join("shared_prefs");
    if !prefs_dir.is_dir() {
        return None;
    }
    let mut st = AppState::default();
    let local = read(&prefs_dir, "aerofast_local_storage");
    if let Some(json) = s(&local, "aerofast_app_data") {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json) {
            let gs = |k: &str| v[k].as_str().map(String::from);
            let gf = |k: &str| v[k].as_f64();
            if let Some(x) = gs("fastenerType") { st.fastener_type = x; }
            if let Some(x) = gs("unitSystem") { st.unit_system = x; }
            if let Some(x) = gs("standard") { st.standard = x; }
            if let Some(x) = v["sizeIndex"].as_u64() { st.size_index = x as usize; }
            if let Some(x) = gf("sizeDiaMm") { st.size_dia_mm = x; }
            if let Some(x) = gf("pitchValue") { st.pitch_value = x; }
            if let Some(x) = gf("lengthMm") { st.length_mm = x; }
            if let Some(x) = gf("customThreadLengthMm") { st.custom_thread_length_mm = x; }
            if let Some(x) = gf("tensileMinMpa") { st.tensile_min_mpa = x; }
            if let Some(x) = gf("tensileMaxMpa") { st.tensile_max_mpa = x; }
            if let Some(x) = v["threadLockPatch"].as_bool() { st.thread_lock_patch = x; }
            if let Some(x) = gf("millCertRmMpa") { st.mill_cert_rm_mpa = x; }
            if let Some(x) = gf("millCertHrb") { st.mill_cert_hrb = x; }
            if let Some(x) = gf("wireDiaMm") { st.wire_dia_mm = x; }
            if let Some(x) = gs("headerChoice") { st.header_choice = x; }
            if let Some(x) = gs("propClass") { st.prop_class = x; }
            if let Some(x) = gs("materialKey") { st.material_key = x; }
            if let Some(x) = gs("threadClass") { st.thread_class = x; }
            if let Some(x) = gs("coating") { st.coating = x; }
            if let Some(x) = v["batchQty"].as_i64() { st.batch_qty = x as i32; }
            if let Some(x) = v["currencyIsUsd"].as_bool() { st.currency_is_usd = x; }
            if let Some(x) = gf("cncHourRate") { st.cnc_hour_rate = x; }
            if let Some(x) = gf("htRatePerKg") { st.ht_rate_per_kg = x; }
            if let Some(x) = gf("marginPct") { st.margin_pct = x; }
            if let Some(x) = gs("fontOption") { st.font_option = x; }
            if let Some(x) = gs("currentTier") { st.current_tier = x; }
            st.last_scanned_blueprint = gs("lastScannedBlueprint").filter(|x| !x.is_empty());
            if let Some(arr) = v["chatMessages"].as_array() {
                st.chat_messages = arr
                    .iter()
                    .filter_map(|m| {
                        Some(ChatMessage {
                            id: m["id"].as_str().unwrap_or_default().to_string(),
                            is_user: m["isUser"].as_bool()?,
                            text: m["text"].as_str()?.to_string(),
                            timestamp: m["timestamp"].as_i64().unwrap_or(0),
                        })
                    })
                    .collect();
            }
        }
    }
    let app = read(&prefs_dir, "aerofast_prefs");
    if let Some(code) = s(&app, "aerofast_language_code") {
        st.language = code;
    }
    if let Some(PrefValue::Bool(ok)) = app.get("disclaimer_ok_v1") {
        st.disclaimer_ok = *ok;
    }
    let shop = read(&prefs_dir, "aerofast_shop_defaults");
    if let Some(x) = s(&shop, "material") { st.shop.material_key = x; }
    if let Some(x) = s(&shop, "class") { st.shop.property_class = x; }
    if let Some(x) = s(&shop, "coating") { st.shop.coating = x; }
    if let Some(x) = n(&shop, "batch").filter(|b| *b > 0.0) { st.shop.batch_qty = x as i32; }
    let mach = read(&prefs_dir, "aerofast_machine_setup");
    let g = |k: &str| n(&mach, k).filter(|v| *v > 0.0);
    st.machine.die_case_od_mm = g("dieCaseOd");
    st.machine.die_case_length_mm = g("dieCaseLen");
    st.machine.punch_case_od_mm = g("punchCaseOd");
    st.machine.punch_case_length_mm = g("punchCaseLen");
    st.machine.ko_stroke_mm = g("koStroke");
    st.machine.insert_od_mm = g("insertOd");
    st.machine.open_extrusion_limit_pct = g("openExtrusionLimit");
    st.machine.die_angle_deg = g("dieAngle");
    st.machine.land_length_mm = g("landLength");
    let cm = read(&prefs_dir, "aerofast_custom_materials");
    if let Some(json) = s(&cm, "materials_v1") {
        if let Ok(serde_json::Value::Array(arr)) = serde_json::from_str::<serde_json::Value>(&json) {
            st.custom_materials = arr
                .iter()
                .filter_map(|o| {
                    Some(CustomMaterialInput {
                        key: o["key"].as_str()?.into(),
                        name: o["name"].as_str()?.into(),
                        uts_mpa: o["uts"].as_f64()?,
                        yield_mpa: o["yield"].as_f64()?,
                        density: o["density"].as_f64()?,
                        km: o["km"].as_f64()?,
                        vc: o["vc"].as_f64()?,
                        is_aero: o["aero"].as_bool().unwrap_or(false),
                        hardness: o["hardness"].as_str().unwrap_or_default().into(),
                        standard: o["standard"].as_str().unwrap_or_default().into(),
                    })
                })
                .collect();
        }
    }
    if let Some(PrefValue::Set(keys)) = cm.get("preset_keys_v1") {
        st.preset_keys = keys.clone();
    }
    Some(st)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_earlier_app_settings() {
        let root = std::env::temp_dir().join(format!("aerofast-migrate-{}", std::process::id()));
        let prefs = root.join("shared_prefs");
        std::fs::create_dir_all(&prefs).unwrap();
        std::fs::create_dir_all(root.join("files")).unwrap();
        std::fs::write(
            prefs.join("aerofast_local_storage.xml"),
            r#"<?xml version='1.0' encoding='utf-8' standalone='yes' ?>
<map>
    <string name="aerofast_app_data">{&quot;fastenerType&quot;:&quot;FLANGE_BOLT&quot;,&quot;lengthMm&quot;:45.5,&quot;materialKey&quot;:&quot;A286&quot;,&quot;chatMessages&quot;:[{&quot;id&quot;:&quot;1&quot;,&quot;isUser&quot;:true,&quot;text&quot;:&quot;hi &amp; bye&quot;,&quot;timestamp&quot;:5}]}</string>
</map>"#,
        )
        .unwrap();
        std::fs::write(
            prefs.join("aerofast_prefs.xml"),
            r#"<map><string name="aerofast_language_code">te</string><boolean name="disclaimer_ok_v1" value="true" /></map>"#,
        )
        .unwrap();
        std::fs::write(
            prefs.join("aerofast_custom_materials.xml"),
            r#"<map><set name="preset_keys_v1"><string>INVAR36</string></set></map>"#,
        )
        .unwrap();
        std::fs::write(prefs.join("aerofast_machine_setup.xml"), r#"<map><float name="dieCaseOd" value="60.0" /></map>"#).unwrap();
        let st = from_shared_prefs(&root.join("files")).unwrap();
        assert_eq!(st.fastener_type, "FLANGE_BOLT");
        assert_eq!(st.length_mm, 45.5);
        assert_eq!(st.material_key, "A286");
        assert_eq!(st.language, "te");
        assert!(st.disclaimer_ok);
        assert_eq!(st.chat_messages[0].text, "hi & bye");
        assert_eq!(st.preset_keys, vec!["INVAR36".to_string()]);
        assert_eq!(st.machine.die_case_od_mm, Some(60.0));
        let _ = std::fs::remove_dir_all(root);
    }
}
