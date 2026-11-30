//! Tab 5, AI Co-Pilot (port of AiCoPilotScreen.kt and KnowledgeDialog.kt).

use crate::ai::copilot::{self, History, Plan, PromptInput};
use crate::ai::offline::{self, ApprovedFact};
use crate::ai::{self as ai_mod};
use crate::attach;
use crate::fmt::{d, fg};
use crate::l10n::{self, LANGUAGES};
use crate::platform::Outcome;
use crate::state::ChatMessage;
use crate::{App, ChatMsgV, CoPilot, FactV, Shell};
use aerofast_engine::calculation::FastenerCalculationResult;
use aerofast_engine::drawing_scan;
use image::RgbaImage;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::rc::Rc;

struct Msg {
    id: String,
    is_user: bool,
    text: String,
    image: Option<slint::Image>,
    /// Answered by an online AI: it can be checked and saved as an approved fact
    from_ai: bool,
    question: String,
}

#[derive(Default)]
pub struct Local {
    msgs: Vec<Msg>,
    lang: Option<String>,
    attached: Option<(RgbaImage, String)>,
    loading: bool,
}

const SUGGESTIONS: [&str; 7] = [
    "🛡️ Poka-Yoke De-embrittlement Baking Protocol (ASTM F1940)",
    "🛡️ Poka-Yoke VDI 2230 Bolted Joint Over-Torque Safeguard",
    "🛡️ Poka-Yoke ISO 1502 GO/NO-GO Ring Gauge Limits",
    "Check list of materials & supported alloys",
    "Inspect blueprint callouts (OD, ID, tolerances)",
    "Heading die: ASP30 vs GT55?",
    "Turning blank formula explanation?",
];

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_millis() as i64).unwrap_or(0)
}

fn new_id() -> String {
    // Time plus a counter: unique within the app, like the original's random UUIDs
    thread_local!(static N: std::cell::Cell<u64> = const { std::cell::Cell::new(0) });
    let n = N.with(|c| {
        c.set(c.get() + 1);
        c.get()
    });
    format!("{:x}-{n:x}", now_ms())
}

fn greeting(lang: &str) -> String {
    l10n::COPILOT_GREETING[l10n::lang_index(lang)].to_string()
}

pub fn facts(app: &App) -> Vec<ApprovedFact> {
    let enc = app.state.borrow().approved_facts.clone();
    if enc.is_empty() {
        return vec![];
    }
    serde_json::from_str(&crate::platform::decrypt(&enc)).unwrap_or_default()
}

fn store_facts(app: &App, list: &[ApprovedFact]) {
    let json = serde_json::to_string(list).unwrap_or_else(|_| "[]".into());
    app.state.borrow_mut().approved_facts = crate::platform::encrypt(&json);
    app.save();
}

/// The scanned drawing's calculation, when a drawing was scanned (the Co-Pilot's primary input).
pub fn scan_calculation(app: &App) -> Option<FastenerCalculationResult> {
    let st = app.state.borrow();
    let spec = st.scanned_spec.as_ref()?;
    Some(drawing_scan::calculate(spec, st.header_choice(), st.shop.batch_qty))
}

fn persist(app: &App) {
    let lo = app.copilot.borrow();
    let list: Vec<ChatMessage> = lo.msgs.iter().map(|m| ChatMessage { id: m.id.clone(), is_user: m.is_user, text: m.text.clone(), timestamp: 0 }).collect();
    drop(lo);
    app.state.borrow_mut().chat_messages = list;
    app.save();
}

fn show(app: &App) {
    let c = app.ui.global::<CoPilot>();
    let lo = app.copilot.borrow();
    let rows: Vec<ChatMsgV> = lo
        .msgs
        .iter()
        .map(|m| ChatMsgV {
            id: m.id.clone().into(),
            is_user: m.is_user,
            text: if m.is_user { m.text.clone().into() } else { copilot::plain_markdown(&copilot::clean_ai_text(&m.text)).into() },
            from_ai: m.from_ai,
            has_image: m.image.is_some(),
            image: m.image.clone().unwrap_or_default(),
        })
        .collect();
    c.set_messages(ModelRc::new(VecModel::from(rows)));
    c.set_loading(lo.loading);
    match &lo.attached {
        Some((img, name)) => {
            c.set_attached_name(name.clone().into());
            c.set_attached_thumb(attach::to_slint(img));
        }
        None => {
            c.set_attached_name("".into());
            c.set_attached_thumb(slint::Image::default());
        }
    }
    c.set_scroll_to_end(c.get_scroll_to_end() + 1);
}

fn show_facts(app: &App) {
    let c = app.ui.global::<CoPilot>();
    let mut list = facts(app);
    list.sort_by(|a, b| b.added_at.cmp(&a.added_at));
    let rows: Vec<FactV> = list
        .iter()
        .map(|f| FactV { id: f.id.to_string().into(), q: f.question.clone().into(), a: f.answer.clone().into(), source: format!("{} · {}", f.source, offline::date_of(f.added_at)).into() })
        .collect();
    c.set_facts(ModelRc::new(VecModel::from(rows)));
}

pub fn refresh(app: &App, r: &FastenerCalculationResult) {
    let c = app.ui.global::<CoPilot>();
    let lang = app.state.borrow().language.clone();
    let li = l10n::lang_index(&lang);
    {
        // Messages are rebuilt when the language changes (as the original keys them on the language)
        let mut lo = app.copilot.borrow_mut();
        if lo.lang.as_deref() != Some(lang.as_str()) {
            lo.lang = Some(lang.clone());
            let saved = app.state.borrow().chat_messages.clone();
            lo.msgs = if saved.is_empty() {
                vec![Msg { id: new_id(), is_user: false, text: greeting(&lang), image: None, from_ai: false, question: String::new() }]
            } else {
                saved.into_iter().map(|m| Msg { id: m.id, is_user: m.is_user, text: m.text, image: None, from_ai: false, question: String::new() }).collect()
            };
        }
    }
    c.set_placeholder(l10n::t("ask_copilot_placeholder", li).into());
    c.set_new_chat_label(l10n::t("new_chat", li).into());
    c.set_suggestions(ModelRc::new(VecModel::from(SUGGESTIONS.iter().map(|s| SharedString::from(*s)).collect::<Vec<_>>())));
    let scan = scan_calculation(app);
    let spec = app.state.borrow().scanned_spec.clone();
    let line = match (&scan, &spec) {
        (Some(sr), Some(sp)) => format!(
            "Drawing: {} {} • {} mm³",
            sr.thread_label,
            sr.fastener_type.label().split(" (").next().unwrap_or(""),
            fg(drawing_scan::volume(sp, sr).total_mm3, 0)
        ),
        _ => format!("No drawing scanned — tap to open the AI Scanner. Using Sizing: {} ({})", r.thread_label, r.material.name),
    };
    c.set_has_drawing(scan.is_some());
    c.set_context_line(line.into());
    c.set_offline_only(app.state.borrow().ai.offline_only);
    show(app);
}

fn send(app: &App, user_text: &str) {
    let trimmed = user_text.trim().to_string();
    let (attached, loading) = {
        let lo = app.copilot.borrow();
        (lo.attached.as_ref().map(|a| a.0.clone()), lo.loading)
    };
    if (trimmed.is_empty() && attached.is_none()) || loading {
        return;
    }
    let Some(sizing) = app.result() else { return };
    let prompt_q = if trimmed.is_empty() { "Analyze attached technical blueprint / photo for fastener dimensions, thread pitch, and material alloy.".to_string() } else { trimmed.clone() };
    let history: Vec<History> = app.copilot.borrow().msgs.iter().map(|m| History { is_user: m.is_user, text: m.text.clone() }).collect();
    {
        let mut lo = app.copilot.borrow_mut();
        lo.msgs.push(Msg { id: new_id(), is_user: true, text: prompt_q.clone(), image: attached.as_ref().map(attach::to_slint), from_ai: false, question: String::new() });
        lo.attached = None;
        lo.loading = true;
    }
    app.ui.global::<CoPilot>().set_input("".into());
    persist(app);

    let scan = scan_calculation(app);
    let spec = app.state.borrow().scanned_spec.clone();
    let current = scan.clone().unwrap_or_else(|| (*sizing).clone());
    let (lang, materials, cfg, configured) = {
        let st = app.state.borrow();
        (st.language.clone(), crate::materials::all(&st.custom_materials, &st.preset_keys), st.ai.load(), st.ai.is_configured())
    };
    let lang_name = LANGUAGES.get(l10n::lang_index(&lang)).map(|l| l.1).unwrap_or("English");
    let facts = facts(app);
    let input = PromptInput {
        question: &prompt_q,
        current: &current,
        spec: spec.as_ref().filter(|_| scan.is_some()),
        sizing: scan.as_ref().map(|_| &*sizing),
        materials: &materials,
        history: &history,
        lang: (&lang, lang_name),
        has_image: attached.is_some(),
    };
    match copilot::plan(&input, &facts, configured) {
        Plan::Offline(text) => finish(app, text, false, &prompt_q),
        Plan::Online { prompt, fallback } => {
            show(app);
            let offline_text = fallback.with_sources(&lang);
            let q = prompt_q.clone();
            ai_mod::http::bg(
                move || {
                    let img = attached.as_ref().map(attach::jpeg_b64);
                    copilot::ask_online(&cfg, &prompt, img.as_deref(), &fallback, &lang)
                },
                move |app, reply| {
                    // Offline answers carry their own source; anything else that is not an error came from the AI
                    let from_ai = reply != offline_text && !reply.contains("Offline answer") && !reply.starts_with("⚠️") && !reply.starts_with("📷");
                    finish(app, reply, from_ai, &q);
                },
            );
        }
    }
}

fn finish(app: &App, text: String, from_ai: bool, question: &str) {
    {
        let mut lo = app.copilot.borrow_mut();
        lo.msgs.push(Msg { id: new_id(), is_user: false, text, image: None, from_ai, question: question.to_string() });
        lo.loading = false;
    }
    persist(app);
    show(app);
}

fn attach_outcome(app: &App, o: Outcome) {
    match o {
        Outcome::File { name, mime, bytes } => {
            let camera = name == "camera.jpg";
            match attach::load(&bytes, &name, &mime, &app.cache_dir().join("attach.pdf"), 0) {
                Ok(p) => {
                    let label = if camera {
                        format!("Camera Photo ({}x{})", p.image.width(), p.image.height())
                    } else if p.is_pdf {
                        format!("{} (PDF Page 1)", p.name)
                    } else {
                        p.name.clone()
                    };
                    app.copilot.borrow_mut().attached = Some((p.image, label));
                    show(app);
                }
                Err(e) if camera => app.toast(&format!("Could not read the camera photo: {e}")),
                Err(e) => app.toast(&format!("Could not open document: {e}")),
            }
        }
        Outcome::Cancelled(Some(why)) if !why.trim().is_empty() => app.toast(&why),
        _ => {}
    }
}

fn json_str(s: &str) -> String {
    // org.json's quoting, which also escapes '/'
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o += "\\\"",
            '\\' => o += "\\\\",
            '/' => o += "\\/",
            '\n' => o += "\\n",
            '\r' => o += "\\r",
            '\t' => o += "\\t",
            c if (c as u32) < 0x20 => o += &format!("\\u{:04x}", c as u32),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn json_num(v: f64) -> String {
    if v.is_finite() && v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        d(v)
    }
}

/// The spec as JSON for CAD tools (same keys and order as the original).
pub fn cad_json(r: &FastenerCalculationResult, timestamp: i64) -> String {
    let fields: Vec<(&str, String)> = vec![
        ("tool", json_str("AeroFast Pro Thread Master")),
        ("timestamp", timestamp.to_string()),
        ("fastener_type", json_str(r.fastener_type.label())),
        ("standard", json_str(r.standard.label())),
        ("thread_label", json_str(&r.thread_label)),
        ("nominal_dia_mm", json_num(r.nominal_dia_mm)),
        ("pitch_mm", json_num(r.pitch_mm)),
        ("length_mm", json_num(r.length_mm)),
        ("thread_length_mm", json_num(r.thread_length_mm)),
        ("material_name", json_str(&r.material.name)),
        ("material_uts_mpa", json_num(r.material.uts)),
        ("material_km", json_num(r.material.km)),
        ("coating", json_str(r.coating.label())),
        ("turning_blank_dia_mm", json_num(r.blank_target_dia)),
        ("blank_tolerance_half_mm", json_num(r.blank_tol_half)),
        ("blank_upper_limit_mm", json_num(r.blank_upper_limit)),
        ("blank_lower_limit_mm", json_num(r.blank_lower_limit)),
        ("pitch_sweet_spot_mm", json_num(r.pitch_dia_sweet)),
        ("pitch_min_mm", json_num(r.pitch_dia_min)),
        ("pitch_max_mm", json_num(r.pitch_dia_max)),
        ("forging_tonnage", json_num(r.forging_tonnage)),
        ("recommended_machine", json_str(&r.recommended_machine)),
        ("hydrogen_embrittlement_risk", r.has_hydrogen_embrittlement_risk.to_string()),
        ("unit_price", json_num(r.final_unit_price)),
        ("currency", json_str(&r.currency_symbol)),
    ];
    let body: Vec<String> = fields.iter().map(|(k, v)| format!("  {}: {v}", json_str(k))).collect();
    format!("{{\n{}\n}}", body.join(",\n"))
}

pub fn wire(app: &Rc<App>) {
    let c = app.ui.global::<CoPilot>();
    macro_rules! on {
        ($setter:ident, |$app:ident $(, $arg:ident : $t:ty)*| $body:block) => {{
            let me = Rc::downgrade(app);
            c.$setter(move |$($arg: $t),*| {
                if let Some($app) = me.upgrade() $body
            });
        }};
    }
    on!(on_send, |app, text: SharedString| {
        send(&app, &text);
    });
    on!(on_new_chat, |app| {
        let lang = app.state.borrow().language.clone();
        {
            let mut lo = app.copilot.borrow_mut();
            lo.msgs = vec![Msg { id: new_id(), is_user: false, text: greeting(&lang), image: None, from_ai: false, question: String::new() }];
            lo.attached = None;
        }
        app.ui.global::<CoPilot>().set_input("".into());
        persist(&app);
        show(&app);
        app.toast("New AI Co-Pilot chat session started.");
    });
    on!(on_refresh, |app| {
        persist(&app);
        app.toast("AI Co-Pilot chat refreshed & synced.");
    });
    on!(on_export_json, |app| {
        let r = scan_calculation(&app).or_else(|| app.result().map(|r| (*r).clone()));
        if let Some(r) = r {
            crate::platform::share_text("Export AeroFast Spec JSON", &cad_json(&r, now_ms()));
        }
    });
    on!(on_open_scanner, |app| {
        app.ui.global::<Shell>().set_tab(3);
    });
    on!(on_mic, |app| {
        let weak = Rc::downgrade(&app);
        let ok = crate::platform::speech("Speak your fastener question...", move |t| {
            if let (Some(app), Some(t)) = (weak.upgrade(), t) {
                if !t.trim().is_empty() {
                    app.ui.global::<CoPilot>().set_input(t.into());
                }
            }
        });
        if !ok {
            app.toast("Voice input not supported on this device.");
        }
    });
    on!(on_camera, |app| {
        let weak = Rc::downgrade(&app);
        crate::platform::take_photo(move |o| {
            if let Some(app) = weak.upgrade() {
                attach_outcome(&app, o);
            }
        });
    });
    on!(on_attach, |app| {
        let weak = Rc::downgrade(&app);
        crate::platform::pick_file(&["application/pdf", "image/*"], move |o| {
            if let Some(app) = weak.upgrade() {
                attach_outcome(&app, o);
            }
        });
    });
    on!(on_clear_attachment, |app| {
        app.copilot.borrow_mut().attached = None;
        show(&app);
    });
    on!(on_save_fact, |app, id: SharedString| {
        let lo = app.copilot.borrow();
        if let Some(m) = lo.msgs.iter().find(|m| m.id == id.as_str()) {
            let c = app.ui.global::<CoPilot>();
            c.set_fact_q(m.question.clone().into());
            c.set_fact_a(m.text.clone().into());
            c.set_fact_src("".into());
            drop(lo);
            show_facts(&app);
            app.ui.global::<CoPilot>().set_knowledge_open(true);
        }
    });
    on!(on_open_knowledge, |app| {
        let c = app.ui.global::<CoPilot>();
        c.set_offline_only(app.state.borrow().ai.offline_only);
        show_facts(&app);
        c.set_knowledge_open(true);
    });
    on!(on_offline_toggled, |app, on: bool| {
        app.state.borrow_mut().ai.offline_only = on;
        app.save();
    });
    on!(on_add_fact, |app| {
        let c = app.ui.global::<CoPilot>();
        let (q, a, s) = (c.get_fact_q().trim().to_string(), c.get_fact_a().trim().to_string(), c.get_fact_src().trim().to_string());
        if q.is_empty() || a.is_empty() || s.is_empty() {
            return;
        }
        let now = now_ms();
        let mut list = facts(&app);
        list.push(ApprovedFact { id: now, question: q, answer: a, source: s, added_at: now });
        store_facts(&app, &list);
        c.set_fact_q("".into());
        c.set_fact_a("".into());
        c.set_fact_src("".into());
        show_facts(&app);
    });
    on!(on_delete_fact, |app, id: SharedString| {
        let id: i64 = id.parse().unwrap_or(-1);
        let list: Vec<ApprovedFact> = facts(&app).into_iter().filter(|f| f.id != id).collect();
        store_facts(&app, &list);
        show_facts(&app);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cad_json_keeps_the_original_keys_and_quoting() {
        let r = crate::state::AppState::default().calculate();
        let j = cad_json(&r, 123);
        assert!(j.starts_with("{\n  \"tool\": \"AeroFast Pro Thread Master\",\n  \"timestamp\": 123,"));
        assert!(j.contains("\"nominal_dia_mm\": 10,"));
        assert!(j.contains("ISO 4014 \\/ DIN 931"));
        assert!(j.ends_with("\n}"));
        assert!(serde_json::from_str::<serde_json::Value>(&j).is_ok());
    }
}
