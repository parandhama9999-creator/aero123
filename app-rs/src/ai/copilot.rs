//! The Co-Pilot's answer (port of GeminiAiService.askCoPilot): offline knowledge first, then the chosen AI with the
//! app's numbers in the prompt, and the offline answer again (flagged) when the AI cannot be reached.

use super::offline::{self, ApprovedFact};
use super::{gemini, AiConfig, AiProvider};
use crate::fmt::{d, f as n, fg};
use aerofast_engine::calculation::FastenerCalculationResult;
use aerofast_engine::catalog::MaterialInfo;
use aerofast_engine::drawing_scan::{self, ExtractedFastenerSpec};

fn before<'a>(s: &'a str, d: &str) -> &'a str {
    s.split(d).next().unwrap_or(s)
}

/// The scanned drawing as text: what was read, every dimension, and the total volume with its breakdown.
pub fn drawing_context(spec: &ExtractedFastenerSpec, r: &FastenerCalculationResult) -> String {
    let vol = drawing_scan::volume(spec, r);
    let mut s = format!(
        "{}, {}, L {} mm, material {}, class {}, coating {}.\n",
        spec.fastener_type.label(),
        r.thread_label,
        n(spec.length_mm, 2),
        r.material.name,
        before(spec.property_class.label(), " ("),
        spec.coating.label()
    );
    s += &format!("Summary: {}\n", spec.technical_summary);
    s += &format!(
        "TOTAL VOLUME AS PER DRAWING: {} mm³ = {} g; cut-off slug Ø{} × {} mm",
        n(vol.total_mm3, 0),
        n(vol.mass_g(), 2),
        n(vol.wire_dia_mm, 2),
        n(vol.cut_off_length_mm(), 2)
    );
    s += &format!(
        "\nHEAD VOLUME: {} mm³ = {} g; SHANK + THREAD: {} mm³ (head + shank = total)",
        n(vol.head_mm3, 0),
        n(vol.head_mass_g(), 2),
        n(vol.shank_mm3(), 0)
    );
    s += if vol.is_complete() { " (complete: every dimension from the drawing).\n" } else { " (NOT complete, see below).\n" };
    s += &format!("Volume basis: {}.\n", vol.basis.label());
    for it in &vol.items {
        s += &format!("- {}: {} = {} mm³ [{}]\n", it.feature, it.detail, n(it.volume_mm3, 0), it.source.label());
    }
    if !vol.not_on_drawing.is_empty() {
        s += &format!("Not on the drawing, value used instead: {}.\n", vol.not_on_drawing.join("; "));
    }
    if !vol.cautions.is_empty() {
        s += &format!("Not in the volume / to check: {}\n", vol.cautions.join(" "));
    }
    if !spec.assumed.is_empty() {
        s += &format!("Defaults used because the drawing did not show them: {}.\n", spec.assumed.join("; "));
    }
    if !spec.detected_dimensions.is_empty() {
        s += "All dimensions read from the drawing:\n";
        for dd in spec.detected_dimensions.iter().take(60) {
            s += &format!("{}\n", format!("- {}: {} {}", dd.feature, dd.nominal, dd.tolerance).trim_end());
        }
    }
    s
}

/// The Sizing screen's forging results and die stations, so the Co-Pilot explains the same numbers the user sees.
pub fn forging_context(r: &FastenerCalculationResult) -> String {
    let mut s = String::new();
    if let Some(f) = &r.bolt_forging {
        s += &format!("Forging (same values as the Sizing card): thread length b {} mm; ", n(f.thread_length_mm, 1));
        s += &format!("shank Ø{} extruded to blank Ø{} through a 15°/side cone {} mm; ", n(f.shank_dia_mm, 2), n(f.blank_dia_mm, 3), n(f.cone_length_mm, 2));
        s += &format!("stock before extrusion {} mm; length under head before extrusion {} mm; ", n(f.stock_to_extrude_mm, 2), n(f.length_under_head_before_mm, 2));
        if let Some(v) = f.finished_volume_mm3 {
            s += &format!("finished volume {} mm³; ", n(v, 0));
        }
        if let Some(v) = f.cheese_volume_mm3 {
            s += &format!("trim cheese {} mm³; ", n(v, 0));
        }
        if let Some(v) = f.head_stock_mm {
            s += &format!("head stock {} mm; ", n(v, 2));
        }
        if let Some(v) = f.cut_off_length_mm {
            s += &format!("cut-off {} mm", n(v, 2));
        }
        s += &format!(". {}.\n", f.head_note);
    }
    if let Some(p) = &r.heading_plan {
        s += &format!("Die progression ({} stations, slug Ø{} × {} mm):\n", p.stations.len(), n(p.slug_dia_mm, 2), n(p.slug_length_mm, 2));
        for st in &p.stations {
            s += &format!("- {}. {}: {}\n", st.index, st.title, st.operation);
        }
    }
    s
}

/// Asks "why"/"explain": worth the AI even when the offline knowledge has an answer.
pub fn asks_why(q: &str) -> bool {
    super::question::is_match(r"(?i)\b(why|explain|how come|difference|reason)\b|ఎందుకు|వివరించ|क्यों|समझा|por qué|warum|pourquoi|почему|为什么|なぜ", q)
}

pub struct History {
    pub is_user: bool,
    pub text: String,
}

/// Everything the online prompt needs, gathered on the UI thread.
pub struct PromptInput<'a> {
    pub question: &'a str,
    pub current: &'a FastenerCalculationResult,
    pub spec: Option<&'a ExtractedFastenerSpec>,
    pub sizing: Option<&'a FastenerCalculationResult>,
    pub materials: &'a [MaterialInfo],
    pub history: &'a [History],
    /// (code, display name) of the reply language
    pub lang: (&'a str, &'a str),
    pub has_image: bool,
}

pub fn build_prompt(p: &PromptInput) -> String {
    let r = p.current;
    let mut s = String::from("AeroFast AI Co-Pilot expert in aerospace fastener engineering, metallurgy, cold/warm heading, and CNC tooling.\n");
    if let Some(spec) = p.spec {
        s += "PRIMARY INPUT — SCANNED DRAWING. Answer from this first; every calculation below is for this drawn part:\n";
        s += &drawing_context(spec, r);
        if let Some(sz) = p.sizing {
            s += &format!(
                "SECONDARY INPUT — Sizing tab selection (use only if the user asks about it): {} {}, {}.\n",
                sz.fastener_type.label(),
                sz.thread_label,
                sz.material.name
            );
        }
    } else {
        s += "No drawing has been scanned. Input is the Sizing tab selection:\n";
    }
    s += &format!(
        "Active Setup: {} {}, Material: {} (UTS: {} MPa).\n",
        r.fastener_type.label(),
        r.thread_label,
        r.material.name,
        d(r.material.uts)
    );
    let ht = &r.heat_treatment_spec;
    let per = |v: &str| if v.trim().is_empty() { format!("per {}", ht.standard_reference) } else { v.to_string() };
    s += &format!("Dynamic Heat Treatment & Soaking Schedule (AMS 2759 / ISO 898-1 for Ø{}mm):\n", d(r.nominal_dia_mm));
    s += &format!("- Stage 1 Pre-Heat: {} ({})\n", per(&ht.preheat_temp_c), per(&ht.preheat_soak_time));
    s += &format!(
        "- Stage 2 {}: {} ({})\n",
        if ht.is_aging { "Solution" } else { "Austenitize" },
        ht.austenitizing_or_solution_temp_c,
        ht.soaking_time_minutes
    );
    s += &format!("- Stage 3 Quench: {} ({})\n", ht.quench_medium, per(&ht.quench_details));
    s += &format!(
        "- Stage 4 {}: {} ({})\n",
        if ht.is_aging { "Aging" } else { "Temper" },
        ht.tempering_or_aging_temp_c,
        ht.tempering_or_aging_time_hours
    );
    if r.has_hydrogen_embrittlement_risk {
        s += &format!("- Stage 5 Mandatory Hydrogen Bake: {} ({})\n", ht.baking_temp_c, ht.baking_soak_time);
    }
    s += &forging_context(r);

    // The alloy catalogue costs ~2,000 tokens, so only send it when the question is about materials
    let q = p.question.to_lowercase();
    let asks_materials = ["material", "alloy", "steel", "catalog", "grade", "inconel", "titanium", "stainless", "nickel", "list"].iter().any(|w| q.contains(w))
        || p.materials.iter().any(|m| m.key.chars().count() >= 3 && q.contains(&m.key.to_lowercase()));
    if asks_materials {
        s += "\nAPP MATERIAL CATALOG [key] name | UTS MPa | density | km | HT std:\n";
        for m in p.materials {
            s += &format!("[{}] {} | {} | {} | {} | {}\n", m.key, m.name, m.uts as i64, d(m.density), d(m.km), m.heat_treatment_spec.standard_reference);
        }
        s += "For alloys asked about: say which are in the catalog; for missing ones give key, UTS, density, km, cutting speed, HT standard, and note they can be added with '+ Add Material' on the Sizing screen.\n";
    }

    s += "\nACCURACY: Use only the app data above and facts you are certain of from published standards. Never guess or invent a number, limit, clause or standard. ";
    s += "If a value is not in the data and you are not certain, say so plainly and name the document to check (the drawing, the standard, the supplier's certificate). ";
    s += "\nRULES: Answer the actual question first, completely: every key fact, number, limit and standard the user needs, in short bullets. ";
    s += "No introduction, no repetition, no closing offers or questions. Answer general engineering questions even if unrelated to the setup. ";
    s += "Plain text only: no LaTeX, no dollar-sign math, no tables; write units inline (Rm >= 1040 MPa, 200 °C, Ø8.5 mm).\n";

    // Recent conversation, trimmed, so follow-up questions keep their context
    let recent: Vec<&History> = p.history.iter().filter(|m| !m.text.trim().is_empty()).collect();
    let recent = &recent[recent.len().saturating_sub(6)..];
    if !recent.is_empty() {
        s += "\nRECENT CONVERSATION (oldest first):\n";
        for m in recent {
            s += if m.is_user { "User: " } else { "Co-Pilot: " };
            s += &m.text.chars().take(if m.is_user { 300 } else { 500 }).collect::<String>().replace('\n', " ");
            s += "\n";
        }
    }
    let (code, name) = p.lang;
    if code != "en" {
        s += "\nCRITICAL USER LANGUAGE REQUIREMENT:\n";
        s += &format!("The user has configured the application language to: {name} ({code}).\n");
        s += &format!("You MUST respond in {name} ({code})! Translate all your explanations, technical recommendations, process flows, and metallurgy guidance naturally into {name}, while keeping standard fastener specifications (e.g., M10, 6g, ISO 898-1, AMS 2759, 10.9, HRC, MPa, G76, ASTM B850) in clear international engineering notation.\n");
    }
    if p.has_image {
        s += &format!("\n[NEW USER ATTACHED BLUEPRINT/PHOTO]: Inspect image and answer: \"{}\"\n", p.question.trim());
    } else {
        s += &format!("\nUser Query: \"{}\"\n", p.question.trim());
    }
    s
}

/// What to do with a question: answer offline now, or ask the AI (with the offline answer as the fallback).
pub enum Plan {
    Offline(String),
    Online { prompt: String, fallback: offline::KnowledgeAnswer },
}

pub fn plan(p: &PromptInput, facts: &[ApprovedFact], configured: bool) -> Plan {
    let lang = p.lang.0;
    let knowledge = offline::answer(p.question.trim(), Some(p.current), lang, facts, p.materials);
    if !p.has_image {
        if (knowledge.found && !(asks_why(p.question) && configured)) || !configured {
            return Plan::Offline(knowledge.with_sources(lang));
        }
    } else if !configured {
        return Plan::Offline("📷 Offline: reading an attached image needs an AI provider (🔑). Use the AI Scanner tab — it reads the drawing's numbers on the phone without internet.".into());
    }
    Plan::Online { prompt: build_prompt(p), fallback: knowledge }
}

/// Blocking: the provider's answer, or the offline answer flagged with why the AI was not reached.
pub fn ask_online(cfg: &AiConfig, prompt: &str, image_b64_jpeg: Option<&str>, fallback: &offline::KnowledgeAnswer, lang: &str) -> String {
    let (name, result) = if cfg.provider != AiProvider::Gemini {
        (cfg.provider.label().to_string(), super::chat(cfg, prompt, image_b64_jpeg, 4096, 0.3))
    } else {
        ("Gemini".to_string(), gemini::generate(&cfg.api_key, &gemini::body(prompt, image_b64_jpeg, 0.3, false)).map(|(t, _)| t))
    };
    match result {
        Ok(t) => t.trim().to_string(),
        Err(why) => {
            let label = if cfg.provider == AiProvider::Gemini { "Gemini AI".to_string() } else { name.clone() };
            if fallback.found {
                format!("{}\n\n_⚠️ Offline answer — {label} unavailable ({why})._", fallback.with_sources(lang))
            } else {
                format!("⚠️ {name} did not answer: {why}\n\n{}", fallback.with_sources(lang))
            }
        }
    }
}

/// Removes thoughts, headings and LaTeX the AI may add (port of cleanAiMarkdownText).
pub fn clean_ai_text(raw: &str) -> String {
    use super::question::re;
    let mut s = re(r"(?s)<thought>.*?</thought>").replace_all(raw, "").into_owned();
    s = re(r"(^|\n)(#{1,6})\s*").replace_all(&s, "${1}").into_owned();
    let math = re(r"\$([^$]+)\$");
    let mut out = String::new();
    let mut last = 0;
    for c in math.captures_iter(&s).flatten() {
        let m = c.get(0).expect("match");
        out += &s[last..m.start()];
        let mut x = c.get(1).map(|g| g.as_str().to_string()).unwrap_or_default();
        x = re(r"\\text\{([^}]+)\}").replace_all(&x, "${1}").into_owned();
        x = x.replace("\\r_\\varepsilon", "r_ε").replace("\\varepsilon", "ε").replace('\\', "");
        out += &x;
        last = m.end();
    }
    out += &s[last..];
    out.trim().to_string()
}

/// Markdown to plain text for the bubble: "* item" become bullets, emphasis markers dropped (bold cannot be shown).
pub fn plain_markdown(text: &str) -> String {
    use super::question::re;
    text.lines()
        .map(|line| {
            let l = re(r"^(\s*)[*\-+]\s+").replace(line, "${1}• ").into_owned();
            let l = l.replace("**", "").replace("__", "").replace('`', "");
            re(r"(?<![\w*])[*_](\S[^*_]*?)[*_](?![\w*])").replace_all(&l, "${1}").into_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_carries_the_app_numbers_and_language() {
        let r = crate::state::AppState::default().calculate();
        let mats = aerofast_engine::catalog::materials();
        let hist = vec![History { is_user: true, text: "first question".into() }];
        let p = PromptInput { question: "why 4135 for 10.9?", current: &r, spec: None, sizing: None, materials: mats, history: &hist, lang: ("te", "తెలుగు"), has_image: false };
        let s = build_prompt(&p);
        assert!(s.contains("No drawing has been scanned"));
        assert!(s.contains(&r.thread_label));
        assert!(s.contains("APP MATERIAL CATALOG"));
        assert!(s.contains("User: first question"));
        assert!(s.contains("You MUST respond in తెలుగు (te)"));
        assert!(s.ends_with("User Query: \"why 4135 for 10.9?\"\n"));
        assert!(asks_why("why 4135?") && !asks_why("cut off"));
        // Offline: answered from the app without an AI
        match plan(&PromptInput { question: "cut off", ..p }, &[], false) {
            Plan::Offline(t) => assert!(t.contains("కట్ ఆఫ్ పొడవు"), "{t}"),
            _ => panic!("expected offline"),
        }
    }

    #[test]
    fn ai_text_is_cleaned() {
        assert_eq!(clean_ai_text("<thought>x</thought>## Title\nUse $\\text{200 mm}$"), "Title\nUse 200 mm");
        assert_eq!(plain_markdown("* **Bold** item\n- _it_ here"), "• Bold item\n• it here");
        let _ = fg(1.0, 0);
    }
}
