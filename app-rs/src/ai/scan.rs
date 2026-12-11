//! Reading a drawing (port of GeminiAiService.extractBlueprintSpecFromImage / parseSpecFromJson and
//! OcrDimensionReader's parsing): the AI returns JSON, which becomes the part spec; nothing absent is passed off as read.

use super::question::{find, re};
use super::{gemini, AiConfig, AiProvider};
use aerofast_engine::catalog::{thread_class_catalog, MaterialInfo, INCH_SIZES, METRIC_SIZES};
use aerofast_engine::drawing_scan::{DetectedDimension, DrawnCutout, DrawnSolid, ExtractedFastenerSpec};
use aerofast_engine::tensile::TensileRange;
use aerofast_engine::{poka_yoke, selection_filter};
use aerofast_engine::{CoatingType, CutoutFrom, FastenerType, PropertyClass, SolidShape, UnitSystem};
use serde_json::Value;

/// The plant's standing requirement, used for anything the drawing does not state.
pub struct Shop {
    pub material_key: String,
    pub property_class: PropertyClass,
    pub coating: CoatingType,
}

pub fn extraction_prompt() -> String {
    let types = FastenerType::VALUES.iter().map(|t| t.name()).collect::<Vec<_>>().join(",");
    let coatings = CoatingType::VALUES.iter().map(|c| c.name()).collect::<Vec<_>>().join(",");
    format!(
        r#"Fastener drawing inspection. Read every callout, title block and note. Return ONLY this JSON:
{{"nominalDiameterMm":number,"pitch":number,"lengthMm":number,"fastenerType":"","unitSystem":"METRIC|INCH",
 "materialKey":"","propertyClass":"","threadClass":"","coating":"",
 "threadLengthMm":number,"shankDiaMm":number,"headAcrossFlatsMm":number,"headDiaMm":number,"headHeightMm":number,
 "flangeDiaMm":number,"flangeThicknessMm":number,"socketSizeMm":number,"socketDepthMm":number,"neckHeightMm":number,
 "nutHeightMm":number,"washerOuterDiaMm":number,"washerInnerDiaMm":number,"washerThicknessMm":number,"radius":number,
 "headDomeRadiusMm":number,"headEdgeHeightMm":number,"tensileMinMpa":number,"tensileMaxMpa":number,"threadLockPatch":false,"quantity":number,
 "solids":[{{"feature":"","shape":"CYLINDER|CONE|HEX|SQUARE|TWELVE_POINT|DOME","d1":number,"d2":number,"lengthMm":number,"threaded":false}}],
 "cutouts":[{{"feature":"","shape":"CYLINDER|CONE|HEX|SQUARE|TWELVE_POINT","d1":number,"d2":number,"lengthMm":number,"count":1,"from":"HEAD_END|POINT_END|THROUGH|CROSS","threaded":false}}],
 "detectedDimensions":[{{"feature":"","nominal":"","tolerance":""}}],"summary":""}}
Rules:
- fastenerType one of: {types}
- coating one of: {coatings}. Cadmium per QQ-P-416: AERO_CAD = Class 1, AERO_CAD_CL2 = Class 2, AERO_CAD_CL3 = Class 3.
- A pan head with a hexalobular (Torx) recess is PAN_HEXALOBULAR. headDomeRadiusMm = crown radius R of a pan head dome; headEdgeHeightMm = height of the pan head's cylindrical edge under the dome.
- tensileMinMpa / tensileMaxMpa = tensile strength from the notes (e.g. "TENSILE STRENGTH = 1000-1240MPa"; ksi × 6.895). threadLockPatch = true when a nylon patch, pellet or locking element is called for. quantity = order quantity (QTY) in the title block or parts list, 0 if not shown.
- materialKey e.g. 10B21, 4140, SS316, A286, Ti-6Al-4V; propertyClass e.g. 8.8, 10.9, A2-70; threadClass e.g. 6g, 6H, 2A, 3A.
- Inch drawings: give every diameter and length in mm and pitch in mm (25.4/TPI).
- threadLengthMm = thread length b; shankDiaMm = plain shank / body diameter; headAcrossFlatsMm = across flats s of a hex or 12-point head, or of a nut;
  headDiaMm = diameter of a round head (socket cap, countersunk, button, carriage, pin, rivet); headHeightMm = head height k (incl. flange);
  flangeDiaMm / flangeThicknessMm = flange or washer-face dc and c; socketSizeMm / socketDepthMm = drive socket key size and depth;
  neckHeightMm = square neck height; nutHeightMm = nut height m; washerOuterDiaMm / washerInnerDiaMm / washerThicknessMm = washer outside Ø, bore Ø, thickness;
  radius = under-head fillet radius. All in mm, 0 if not shown.
- solids: the finished part as a stack of solids along its axis, in order from the head (drive) end to the point end. They must cover the whole
  part once, with no gaps and no overlaps, so their lengthMm add up to the overall length including the head. One entry for each section that
  has its own diameter or shape: head, flange / collar / washer face, neck, plain shank, shoulder, groove or undercut, thread, dog point.
  CYLINDER: d1 = diameter. CONE (countersunk head, taper, chamfer): d1 = diameter at its head-side end, d2 = at its point-side end.
  HEX / TWELVE_POINT: d1 = across flats. SQUARE: d1 = side. DOME (button, mushroom or rivet head): d1 = base diameter, lengthMm = dome height.
  threaded = true for a threaded length (d1 = nominal thread diameter). A nut or a washer is one solid; its hole goes in cutouts.
- cutouts: material removed from those solids: drive socket, nut bore, washer hole, drilled or cross holes, slots. d1 = diameter (across flats of a
  hex socket), lengthMm = depth (the full length for a through hole), count = how many, from = where it enters, threaded = true for a tapped hole.
- solids and cutouts use only dimensions shown on the drawing. If a section's size is not dimensioned, return "solids":[] instead of guessing.
- detectedDimensions: EVERY dimension on the drawing, one entry each, nominal with unit, tolerance exactly as written ("" if none):
  diameters, lengths, thread length, head height, across flats/corners, flange/socket sizes, chamfers, radii, angles, GD&T callouts.
- Only values actually shown; never invent. Use "" (or 0 for numbers) when not shown.
- summary: one sentence."#
    )
}

/// org.json optString: strings as they are, numbers and booleans as text, null/missing as the fallback.
fn opt_string(o: &Value, key: &str, fallback: &str) -> String {
    match o.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Null) | None => fallback.to_string(),
        Some(v) => v.to_string(),
    }
}

fn opt_double(o: &Value, key: &str) -> Option<f64> {
    match o.get(key)? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn opt_bool(o: &Value, key: &str) -> bool {
    match o.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

/// A number the drawing actually showed (above zero), from a JSON number or a string such as "12.5 mm".
fn shown(o: &Value, key: &str) -> Option<f64> {
    match o.get(key)? {
        Value::Null => None,
        Value::Number(n) => n.as_f64().filter(|v| *v > 0.0),
        Value::String(s) => match s.trim().parse::<f64>() {
            Ok(v) => Some(v).filter(|v| *v > 0.0),
            Err(_) => find(r"([0-9]+(?:\.[0-9]+)?)", s).and_then(|(_, _, g)| g[1].as_deref().and_then(|x| x.parse::<f64>().ok())).filter(|v| *v > 0.0),
        },
        _ => None,
    }
}

fn norm_enum(s: &str) -> String {
    let u = s.trim().to_uppercase();
    re(r"[^A-Z0-9]+").replace_all(&u, "_").trim_matches('_').to_string()
}

fn parse_solids(o: &Value) -> (Vec<DrawnSolid>, Vec<DrawnCutout>) {
    let shape = |x: &Value| SolidShape::value_of(&norm_enum(&opt_string(x, "shape", "")));
    let Some(arr) = o.get("solids").and_then(|a| a.as_array()) else { return (vec![], vec![]) };
    let mut solids = Vec::new();
    for x in arr {
        if !x.is_object() {
            return (vec![], vec![]);
        }
        // One unreadable section means the stack no longer covers the part: use none of it
        let (Some(sh), Some(d1), Some(len)) = (shape(x), shown(x, "d1"), shown(x, "lengthMm")) else { return (vec![], vec![]) };
        solids.push(DrawnSolid { feature: opt_string(x, "feature", "").trim().into(), shape: sh, d1_mm: d1, d2_mm: shown(x, "d2").unwrap_or(0.0), length_mm: len, threaded: opt_bool(x, "threaded") });
    }
    let mut cutouts = Vec::new();
    if let Some(cuts) = o.get("cutouts").and_then(|a| a.as_array()) {
        for x in cuts {
            if !x.is_object() {
                continue;
            }
            let (Some(sh), Some(d1), Some(len)) = (shape(x).filter(|s| *s != SolidShape::DOME), shown(x, "d1"), shown(x, "lengthMm")) else { return (vec![], vec![]) };
            let from_raw = re(r"[^A-Z]+").replace_all(&opt_string(x, "from", "HEAD_END").trim().to_uppercase(), "_").trim_matches('_').to_string();
            let from = CutoutFrom::value_of(&from_raw).unwrap_or(CutoutFrom::HEAD_END);
            let count = match x.get("count") {
                Some(Value::Number(n)) => n.as_f64().map(|v| v as i32).unwrap_or(1),
                Some(Value::String(s)) => s.trim().parse().unwrap_or(1),
                _ => 1,
            };
            cutouts.push(DrawnCutout { feature: opt_string(x, "feature", "").trim().into(), shape: sh, d1_mm: d1, d2_mm: shown(x, "d2").unwrap_or(0.0), length_mm: len, count: count.max(1), from, threaded: opt_bool(x, "threaded") });
        }
    }
    (solids, cutouts)
}

fn round(v: f64, decimals: i32) -> f64 {
    let m = 10f64.powi(decimals);
    (v * m).round() / m
}

pub fn parse_spec_from_json(j: &Value, model_name: &str, materials: &[MaterialInfo], shop: &Shop) -> ExtractedFastenerSpec {
    let mut assumed: Vec<String> = Vec::new();
    // Normalise "Hex Bolt" / "hex-bolt" to HEX_BOLT so any of the app's fastener types can be recognised
    let raw_type = norm_enum(&opt_string(j, "fastenerType", ""));
    let fastener_type = FastenerType::VALUES.iter().copied().find(|t| t.name() == raw_type).or_else(|| FastenerType::VALUES.iter().copied().find(|t| norm_enum(t.label()) == raw_type)).unwrap_or_else(|| {
        let t = if raw_type.contains("NUT") { FastenerType::HEX_NUT } else { FastenerType::HEX_BOLT };
        assumed.push(format!(
            "fastener type ({}: {} used)",
            if raw_type.is_empty() { "not on the drawing".to_string() } else { format!("'{raw_type}' not recognised") },
            t.label().split(" (").next().unwrap_or("")
        ));
        t
    });
    let unit = if opt_string(j, "unitSystem", "METRIC").to_uppercase().contains("INCH") { UnitSystem::INCH } else { UnitSystem::METRIC };
    let dia = shown(j, "nominalDiameterMm").unwrap_or_else(|| {
        assumed.push("nominal diameter (not on the drawing: 10 mm used)".into());
        10.0
    });
    let length = shown(j, "lengthMm").unwrap_or_else(|| {
        if !fastener_type.is_nut() && !fastener_type.is_washer() {
            assumed.push("length (not on the drawing: 50 mm used)".into());
        }
        50.0
    });
    let first_min = |n: usize, f: &dyn Fn(usize) -> f64| (0..n).fold((0usize, f64::MAX), |(bi, bd), i| if f(i) < bd { (i, f(i)) } else { (bi, bd) }).0;
    let size_index = if unit == UnitSystem::METRIC {
        first_min(METRIC_SIZES.len(), &|i| (METRIC_SIZES[i].d - dia).abs())
    } else {
        first_min(INCH_SIZES.len(), &|i| (INCH_SIZES[i].d_inch * 25.4 - dia).abs())
    };
    // No pitch on the drawing: the coarse pitch of that size, not one fixed value for every diameter
    let coarse = if unit == UnitSystem::METRIC { METRIC_SIZES[size_index].pitches[0] } else { 25.4 / INCH_SIZES[size_index].tpis[0] as f64 };
    let pitch = shown(j, "pitch").unwrap_or_else(|| {
        if !fastener_type.is_unthreaded() && !fastener_type.is_washer() {
            assumed.push(format!("pitch (not on the drawing: coarse pitch {} mm used)", crate::fmt::d(round(coarse, 3))));
        }
        coarse
    });

    let raw_mat = opt_string(j, "materialKey", "").to_uppercase();
    let material_key = if materials.iter().any(|m| m.key == raw_mat) {
        raw_mat.clone()
    } else if let Some(m) = materials.iter().find(|m| !raw_mat.trim().is_empty() && raw_mat.contains(&m.key)) {
        m.key.clone()
    } else {
        let k = shop.material_key.clone();
        assumed.push(if raw_mat.trim().is_empty() { format!("material (not on the drawing: {k} used)") } else { format!("material ('{raw_mat}' is not in the catalogue: {k} used)") });
        k
    };

    let raw_prop_text = opt_string(j, "propertyClass", "");
    // A tensile band in the notes replaces a property class
    let mut notes = vec![raw_prop_text.clone(), opt_string(j, "summary", "")];
    if let Some(arr) = j.get("detectedDimensions").and_then(|a| a.as_array()) {
        for x in arr.iter().filter(|x| x.is_object()) {
            notes.push(format!("{} {} {}", opt_string(x, "feature", ""), opt_string(x, "nominal", ""), opt_string(x, "tolerance", "")));
        }
    }
    let tensile = TensileRange::of(shown(j, "tensileMinMpa"), shown(j, "tensileMaxMpa")).or_else(|| {
        notes.iter().filter(|n| {
            let u = n.to_uppercase();
            u.contains("TENSILE") || u.contains("MPA") || u.contains("KSI")
        }).find_map(|n| TensileRange::parse(n))
    });
    let patch = opt_bool(j, "threadLockPatch")
        || notes.iter().any(|n| {
            let u = n.to_uppercase();
            u.contains("PATCH") || u.contains("PELLET") || u.contains("LOCKING ELEMENT")
        });
    if raw_prop_text.trim().is_empty() && tensile.is_none() && !fastener_type.is_washer() {
        assumed.push(format!("property class (not on the drawing: {} used)", shop.property_class.label()));
    }
    let rp = raw_prop_text.to_uppercase();
    let has = |s: &str| rp.contains(s);
    let pc = if rp.trim().is_empty() {
        shop.property_class
    } else if has("B7") {
        PropertyClass::ASTM_A193_B7
    } else if has("A574") {
        PropertyClass::ASTM_A574
    } else if has("GRADE 8") || has("GR 8") || has("GR.8") {
        PropertyClass::SAE_GRADE_8
    } else if has("GRADE 5") || has("GR 5") || has("GR.5") {
        PropertyClass::SAE_GRADE_5
    } else if has("GRADE 2") || has("GR 2") || has("GR.2") {
        PropertyClass::SAE_GRADE_2
    } else if has("12.9") {
        PropertyClass::CLASS_12_9
    } else if has("10.9") {
        PropertyClass::CLASS_10_9
    } else if has("9.8") {
        PropertyClass::CLASS_9_8
    } else if has("8.8") {
        PropertyClass::CLASS_8_8
    } else if has("6.8") {
        PropertyClass::CLASS_6_8
    } else if has("5.8") {
        PropertyClass::CLASS_5_8
    } else if has("5.6") {
        PropertyClass::CLASS_5_6
    } else if has("4.8") {
        PropertyClass::CLASS_4_8
    } else if has("4.6") {
        PropertyClass::CLASS_4_6
    } else if (has("A2") || has("A4")) && has("80") {
        PropertyClass::A4_80
    } else if (has("A2") || has("A4")) && has("50") {
        PropertyClass::A2_50
    } else if has("A2") || has("A4") || has("70") {
        PropertyClass::A2_70
    } else if has("1100") || has("TI") {
        PropertyClass::AERO_1100
    } else if has("1380") || has("INCONEL") || has("WASP") {
        PropertyClass::AERO_1380
    } else if tensile.is_some() {
        PropertyClass::MATERIAL_SPEC
    } else {
        assumed.push(format!("property class ('{raw_prop_text}' not recognised: {} used)", shop.property_class.label()));
        shop.property_class
    };

    // No class on the drawing: the governing standard's own class for this part, not 6g on everything
    let raw_tc = {
        let t = opt_string(j, "threadClass", "");
        if t.trim().is_empty() {
            selection_filter::thread_classes(unit, fastener_type, poka_yoke::default_standard(fastener_type, unit)).first().map(|s| s.to_string()).unwrap_or_else(|| "6g".into())
        } else {
            t
        }
    };
    let raw_coating = norm_enum(&opt_string(j, "coating", ""));
    // Cadmium is specified by QQ-P-416 class; read the class from the note when the model gave free text
    let cad_text = std::iter::once(opt_string(j, "coating", "")).chain(notes.iter().cloned()).collect::<Vec<_>>().join(" ").to_uppercase();
    let cad = if !CoatingType::VALUES.iter().any(|c| c.name() == raw_coating) && (cad_text.contains("CADMIUM") || cad_text.contains("QQ-P-416")) {
        Some(if re(r"CLASS\s*2\b").is_match(&cad_text).unwrap_or(false) {
            CoatingType::AERO_CAD_CL2
        } else if re(r"CLASS\s*3\b").is_match(&cad_text).unwrap_or(false) {
            CoatingType::AERO_CAD_CL3
        } else {
            CoatingType::AERO_CAD
        })
    } else {
        None
    };
    let coating = cad
        .or_else(|| {
            if raw_coating.is_empty() {
                None
            } else {
                CoatingType::VALUES.iter().copied().find(|c| c.name() == raw_coating).or_else(|| CoatingType::VALUES.iter().copied().find(|c| norm_enum(c.label()).contains(&raw_coating) || raw_coating.contains(c.name())))
            }
        })
        .unwrap_or_else(|| {
            assumed.push(format!("coating (not on the drawing: {} used)", shop.coating.label()));
            shop.coating
        });
    let summary = opt_string(j, "summary", "Successfully extracted blueprint features.");

    let mut dims = Vec::new();
    if let Some(arr) = j.get("detectedDimensions").and_then(|a| a.as_array()) {
        for x in arr.iter().filter(|x| x.is_object()) {
            let nb = |a: &str, b: &str, fb: &str| {
                let v = opt_string(x, a, "");
                if v.trim().is_empty() {
                    opt_string(x, b, fb)
                } else {
                    v
                }
            };
            let feature = nb("feature", "name", "Dimension");
            let nominal = nb("nominal", "value", "");
            let tolerance = nb("tolerance", "limit", "");
            if !nominal.trim().is_empty() || !feature.trim().is_empty() {
                dims.push(DetectedDimension { feature, nominal, tolerance });
            }
        }
    }
    if dims.is_empty() {
        let d = crate::fmt::d;
        dims.push(DetectedDimension { feature: "Body Diameter".into(), nominal: format!("{} mm", d(dia)), tolerance: "NOM".into() });
        dims.push(DetectedDimension { feature: "Thread Pitch".into(), nominal: format!("{} mm", d(pitch)), tolerance: "REF".into() });
        dims.push(DetectedDimension { feature: "Nominal Length".into(), nominal: format!("{} mm", d(length)), tolerance: "NOM".into() });
    }
    let radius = opt_double(j, "radius").filter(|v| !v.is_nan());
    let g = |k: &str| shown(j, k);
    let (solids, cutouts) = parse_solids(j);
    ExtractedFastenerSpec {
        fastener_type,
        unit_system: unit,
        nominal_size_index: size_index,
        nominal_dia_mm: dia,
        pitch_value: pitch,
        length_mm: length,
        property_class: pc,
        material_key,
        thread_class: raw_tc,
        coating,
        technical_summary: summary,
        detected_dimensions: dims,
        is_ai_vision_extracted: true,
        model_used: model_name.to_string(),
        radius,
        thread_length_mm: g("threadLengthMm"),
        head_across_flats_mm: g("headAcrossFlatsMm"),
        head_height_mm: g("headHeightMm"),
        flange_dia_mm: g("flangeDiaMm"),
        flange_thickness_mm: g("flangeThicknessMm"),
        shank_dia_mm: g("shankDiaMm"),
        head_dia_mm: g("headDiaMm"),
        socket_size_mm: g("socketSizeMm"),
        socket_depth_mm: g("socketDepthMm"),
        neck_height_mm: g("neckHeightMm"),
        nut_height_mm: g("nutHeightMm"),
        washer_outer_dia_mm: g("washerOuterDiaMm"),
        washer_inner_dia_mm: g("washerInnerDiaMm"),
        washer_thickness_mm: g("washerThicknessMm"),
        head_dome_radius_mm: g("headDomeRadiusMm"),
        head_edge_height_mm: g("headEdgeHeightMm"),
        tensile_min_mpa: tensile.as_ref().map(|t| t.min_mpa),
        tensile_max_mpa: tensile.as_ref().map(|t| t.max_mpa),
        thread_lock_patch: patch,
        batch_qty: shown(j, "quantity").map(|v| v as i32).filter(|v| *v > 0),
        assumed,
        solids,
        cutouts,
    }
}

/// The JSON object in a model reply (code fences and text around it removed).
pub fn json_in(reply: &str) -> Option<String> {
    let mut t = reply.trim();
    t = t.strip_prefix("```json").unwrap_or(t).trim();
    t = t.strip_prefix("```").unwrap_or(t).trim();
    t = t.strip_suffix("```").unwrap_or(t).trim();
    let a = t.find('{')?;
    let b = t.rfind('}')?;
    (b > a).then(|| t[a..=b].to_string())
}

/// Blocking: reads the drawing with the configured provider; (spec JSON text, model) or the reason it failed.
pub fn read_drawing(cfg: &AiConfig, image_b64_jpeg: &str) -> Result<(String, String), String> {
    let prompt = extraction_prompt();
    if cfg.provider != AiProvider::Gemini {
        // Another provider reads the drawing only if its model takes images; its own error is passed on otherwise
        let raw = super::chat(cfg, &prompt, Some(image_b64_jpeg), 8192, 0.1)?;
        let text = json_in(&raw).ok_or_else(|| format!("{} ({}) did not return drawing data. Choose a vision model or use Gemini.", cfg.provider.label(), cfg.model))?;
        serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())?;
        return Ok((text, format!("{}: {}", cfg.provider.label(), cfg.model)));
    }
    let body = gemini::body(&prompt, Some(image_b64_jpeg), 0.1, true);
    let mut last = None;
    for model in gemini::MODEL_FALLBACK_CHAIN {
        // Same chain as generate(), but a reply that is not drawing JSON moves on to the next model
        match gemini_one(cfg, model, &body) {
            Ok(text) => match json_in(&text).filter(|t| serde_json::from_str::<Value>(t).is_ok()) {
                Some(j) => return Ok((j, model.to_string())),
                None => last = Some(format!("Model {model} did not return drawing JSON")),
            },
            Err(e) => last = Some(e),
        }
    }
    Err(format!(
        "AI scan failed: {}. Check your internet connection or set a valid Gemini API key (Key button).",
        last.unwrap_or_else(|| "no response from Gemini".into())
    ))
}

fn gemini_one(cfg: &AiConfig, model: &str, body: &Value) -> Result<String, String> {
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={}", cfg.api_key);
    let headers = [("User-Agent".to_string(), "AeroFastPro/1.0".to_string())];
    match super::http::post_json(&url, &headers, body, 90) {
        Err(e) => Err(e),
        Ok((code, text)) if !(200..300).contains(&code) => Err(gemini::describe_http_error(model, code, &text)),
        Ok((_, text)) => gemini::candidate_text(model, &text),
    }
}

/// A number read on the phone from a drawing; the user decides what it measures.
#[derive(Clone, Debug, PartialEq)]
pub struct OcrValue {
    pub value: f64,
    pub pitch: Option<f64>,
    pub source: String,
    pub is_diameter: bool,
}

const THREAD: &str = r"M\s?(\d{1,2}(?:[.,]\d+)?)\s*[xX×]\s*(\d(?:[.,]\d+)?)";
const DIAMETER: &str = r"[Ø⌀Φφ]\s?(\d{1,3}(?:[.,]\d+)?)";
const NUMBER: &str = r"(?<![\d.,])(\d{1,3}(?:[.,]\d{1,3})?)(?![\d])";

/// Numbers and thread callouts in the recognised text lines, without guessing which feature they belong to.
pub fn ocr_values(lines: &[String]) -> Vec<OcrValue> {
    let num = |s: &str| s.replace(',', ".").parse::<f64>().ok();
    let mut keys: Vec<String> = Vec::new();
    let mut out: Vec<OcrValue> = Vec::new();
    let mut put = |k: String, v: OcrValue| {
        if !keys.contains(&k) {
            keys.push(k);
            out.push(v);
        }
    };
    let d = crate::fmt::d;
    for t in lines {
        for c in re(THREAD).captures_iter(t).flatten() {
            if let (Some(dv), Some(pv)) = (c.get(1).and_then(|g| num(g.as_str())), c.get(2).and_then(|g| num(g.as_str()))) {
                put(format!("M{}×{}", d(dv), d(pv)), OcrValue { value: dv, pitch: Some(pv), source: t.clone(), is_diameter: true });
            }
        }
        for c in re(DIAMETER).captures_iter(t).flatten() {
            if let Some(v) = c.get(1).and_then(|g| num(g.as_str())) {
                put(format!("Ø{}", d(v)), OcrValue { value: v, pitch: None, source: t.clone(), is_diameter: true });
            }
        }
        let rest = re(THREAD).replace_all(&re(DIAMETER).replace_all(t, " "), " ").into_owned();
        for c in re(NUMBER).captures_iter(&rest).flatten() {
            if let Some(v) = c.get(1).and_then(|g| num(g.as_str())).filter(|v| (0.3..=500.0).contains(v)) {
                put(d(v), OcrValue { value: v, pitch: None, source: t.clone(), is_diameter: false });
            }
        }
    }
    out
}

/// Valid thread class for the unit and thread kind, or the first offered.
pub fn valid_thread_class(unit: UnitSystem, is_nut: bool, tc: &str) -> String {
    let opts = thread_class_catalog::get_options(unit, is_nut);
    opts.iter().find(|o| **o == tc).or_else(|| opts.iter().find(|o| o.eq_ignore_ascii_case(tc))).or(opts.first()).map(|s| s.to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use aerofast_engine::catalog;

    fn shop() -> Shop {
        Shop { material_key: "4135".into(), property_class: PropertyClass::CLASS_10_9, coating: CoatingType::ZN_NI }
    }

    #[test]
    fn spec_is_read_and_absent_values_are_reported() {
        let j: Value = serde_json::from_str(
            r#"{"nominalDiameterMm":8,"lengthMm":"30 mm","fastenerType":"Socket Head Cap Screw","materialKey":"ti-6al-4v",
            "propertyClass":"","coating":"cadmium","summary":"x","detectedDimensions":[{"feature":"Head","nominal":"13 mm","tolerance":"QQ-P-416 CLASS 2"}],
            "solids":[{"shape":"cylinder","d1":13,"lengthMm":8},{"shape":"CYLINDER","d1":8,"lengthMm":22,"threaded":true}],"quantity":0}"#,
        )
        .unwrap();
        let s = parse_spec_from_json(&j, "m", catalog::materials(), &shop());
        assert_eq!(s.nominal_dia_mm, 8.0);
        assert_eq!(s.length_mm, 30.0);
        assert_eq!(s.pitch_value, 1.25);
        assert!(s.assumed.iter().any(|a| a.starts_with("pitch (not on the drawing: coarse pitch 1.25 mm used)")));
        assert!(s.assumed.iter().any(|a| a.starts_with("fastener type ('SOCKET_HEAD_CAP_SCREW' not recognised")));
        assert!(s.assumed.iter().any(|a| a.starts_with("property class (not on the drawing")));
        assert_eq!(s.coating, CoatingType::AERO_CAD_CL2);
        assert_eq!(s.solids.len(), 2);
        assert_eq!(s.batch_qty, None);
        assert!(json_in("```json\n{\"a\":1}\n```").is_some());
    }

    #[test]
    fn ocr_values_keep_threads_diameters_and_numbers_apart() {
        let v = ocr_values(&["M10x1.5 - 6g  Ø13.2  L=60".to_string(), "60".to_string()]);
        assert_eq!(v[0], OcrValue { value: 10.0, pitch: Some(1.5), source: "M10x1.5 - 6g  Ø13.2  L=60".into(), is_diameter: true });
        assert_eq!((v[1].value, v[1].is_diameter), (13.2, true));
        assert!(v.iter().any(|x| x.value == 60.0 && !x.is_diameter));
        assert_eq!(v.iter().filter(|x| x.value == 60.0).count(), 1);
        assert_eq!(valid_thread_class(UnitSystem::METRIC, false, "6G"), "6g");
    }
}
