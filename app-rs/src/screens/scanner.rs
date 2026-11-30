//! Tab 4, AI Scanner (port of AiScannerScreen.kt): reads a drawing with the AI or on-phone OCR, and gives the
//! total volume as per drawing, the production summary and the same release gate as the Sizing tab.

use crate::ai::scan::{self, OcrValue, Shop};
use crate::attach::{self, Picture};
use crate::draw::{Align, Canvas, Font, Rgba};
use crate::fmt::{d, f, fg};
use crate::l10n;
use crate::platform::Outcome;
use crate::{App, Kv, OcrRow, Part3, PyIssue, Scanner, Shell, VolItem};
use aerofast_engine::calculation::{self, CalcInput, FastenerCalculationResult};
use aerofast_engine::catalog::{self, METRIC_SIZES};
use aerofast_engine::drawing_scan::{self, DetectedDimension, ExtractedFastenerSpec};
use aerofast_engine::{bolt_forging, poka_yoke, production_report};
use aerofast_engine::{CoatingType, FastenerType, MaterialFamily, PokaYokeSeverity, PropertyClass, UnitSystem, VolumeBasis};
use image::RgbaImage;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::path::PathBuf;
use std::rc::Rc;

struct Attached {
    image: RgbaImage,
    name: String,
    size: String,
    is_pdf: bool,
    page: usize,
    pages: usize,
    /// The saved PDF, for turning pages
    pdf: Option<PathBuf>,
}

#[derive(Default)]
pub struct Local {
    att: Option<Attached>,
    ocr: Vec<OcrValue>,
    roles: Vec<usize>,
    error: String,
    analyzing: bool,
    outline_for: String,
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}
fn kv(k: impl Into<String>, v: impl Into<String>, tone: i32) -> Kv {
    Kv { k: k.into().into(), v: v.into().into(), tone }
}
fn before<'a>(s: &'a str, d: &str) -> &'a str {
    s.split(d).next().unwrap_or(s)
}

const OCR_ROLES: [&str; 17] = [
    "—",
    "Nominal d",
    "Length L",
    "Thread length b",
    "Shank Ø",
    "Across flats s",
    "Head Ø dk",
    "Head height k",
    "Flange Ø dc",
    "Flange thickness c",
    "Socket key s",
    "Socket depth t",
    "Square neck f",
    "Nut height m",
    "Washer outside Ø",
    "Washer bore Ø",
    "Washer thickness",
];

/// The three built-in sample drawings: (key, title, standard, d, pitch, L, material, class, thread class, coating, Rm, hardness).
struct Sample {
    key: &'static str,
    title: &'static str,
    standard: &'static str,
    d: f64,
    pitch: f64,
    length: f64,
    material: &'static str,
    class: &'static str,
    thread_class: &'static str,
    coating: &'static str,
    uts: i32,
    hardness: &'static str,
}

const SAMPLES: [Sample; 3] = [
    Sample { key: "M8_SHCS", title: "M8x1.25 Aerospace SHCS", standard: "DIN 912 / ISO 4762", d: 8.0, pitch: 1.25, length: 45.0, material: "Ti-6Al-4V", class: "AERO_1100", thread_class: "4h6h", coating: "PASSIVATION", uts: 1100, hardness: "36 HRC" },
    Sample { key: "M12_FLANGE_BOLT", title: "M12x1.75 Flange Bolt", standard: "ISO 4162 / EN 1665", d: 12.0, pitch: 1.75, length: 65.0, material: "4140", class: "10.9", thread_class: "6g", coating: "ZN_NI", uts: 1040, hardness: "32-39 HRC" },
    Sample { key: "HALF_INCH_INCONEL_STUD", title: "1/2-20 Aircraft Stud", standard: "MS21250 / AS8879", d: 12.7, pitch: 1.27, length: 75.0, material: "INCONEL718", class: "AERO_1380", thread_class: "3A", coating: "CADMIUM", uts: 1380, hardness: "44 HRC" },
];

/// The sample drawing picture (port of createSampleBlueprintBitmap).
fn sample_picture(s: &Sample) -> RgbaImage {
    let (w, h) = (1400u32, 900u32);
    let (wf, hf) = (w as f32, h as f32);
    let mut cv = Canvas::new(w, h);
    cv.clear(Rgba::argb(0xFF0F172A));
    let grid = Rgba::argb(0xFF1E293B);
    let mut x = 0.0;
    while x < wf {
        cv.line(x, 0.0, x, hf, grid, 1.0);
        x += 40.0;
    }
    let mut y = 0.0;
    while y < hf {
        cv.line(0.0, y, wf, y, grid, 1.0);
        y += 40.0;
    }
    let sky = Rgba::argb(0xFF38BDF8);
    cv.stroke_rect(20.0, 20.0, wf - 40.0, hf - 40.0, sky, 3.0);
    cv.stroke_rect(24.0, 24.0, wf - 48.0, hf - 48.0, sky, 1.0);
    let (tbx, tby) = (wf - 480.0, hf - 180.0);
    cv.rect(tbx, tby, wf - 24.0 - tbx, hf - 24.0 - tby, Rgba::argb(0xFF1E3A8A));
    cv.stroke_rect(tbx, tby, wf - 24.0 - tbx, hf - 24.0 - tby, sky, 1.0);
    let white = Rgba::argb(0xFFFFFFFF);
    let sub = Rgba::argb(0xFFBAE6FD);
    let note = Rgba::argb(0xFFFDE047);
    let t = |cv: &mut Canvas, s: &str, x: f32, y: f32, size: f32, bold: bool, c: Rgba| {
        cv.text(s, x, y, size, if bold { Font::SansBold } else { Font::Sans }, Align::Left, c);
    };
    t(&mut cv, "AEROSPACE FASTENER SPECIFICATION", tbx + 16.0, tby + 32.0, 20.0, true, white);
    t(&mut cv, &format!("PART: {}", s.title), tbx + 16.0, tby + 62.0, 24.0, true, note);
    t(&mut cv, &format!("STD: {} | ALLOY: {}", s.standard, s.material), tbx + 16.0, tby + 92.0, 15.0, false, sub);
    t(&mut cv, &format!("CLASS: {} | FINISH: {}", s.class, s.coating), tbx + 16.0, tby + 120.0, 15.0, false, sub);
    t(&mut cv, &format!("DWG NO: AF-{}-{} | SHT 1 OF 1", s.d as i32, s.material), tbx + 16.0, tby + 146.0, 15.0, false, sub);

    let part = Rgba::argb(0xFFE0E7FF);
    let fill = Rgba::argb(0xFF1E293B);
    let cy = 400.0;
    let sx = 200.0;
    let head_w = 140.0;
    let head_h = s.d as f32 * 14.0;
    let shank_l = s.length as f32 * 12.0;
    let shank_h = s.d as f32 * 8.5;
    cv.rect(sx, cy - head_h / 2.0, head_w, head_h, fill);
    cv.stroke_rect(sx, cy - head_h / 2.0, head_w, head_h, part, 3.0);
    cv.rect(sx + head_w, cy - shank_h / 2.0, shank_l, shank_h, fill);
    cv.stroke_rect(sx + head_w, cy - shank_h / 2.0, shank_l, shank_h, part, 3.0);
    let thread_l = shank_l * 0.7;
    let mut tx = sx + head_w + (shank_l - thread_l);
    while tx < sx + head_w + shank_l {
        cv.line(tx, cy - shank_h / 2.0 + 4.0, tx + 6.0, cy + shank_h / 2.0 - 4.0, Rgba::argb(0xFF94A3B8), 1.5);
        tx += 14.0;
    }
    let x0 = sx + head_w;
    cv.line(x0 + 50.0, cy + shank_h / 2.0 + 10.0, x0 + 50.0, cy + shank_h / 2.0 + 70.0, sky, 2.0);
    cv.line(x0 + 150.0, cy + shank_h / 2.0 + 10.0, x0 + 150.0, cy + shank_h / 2.0 + 70.0, sky, 2.0);
    t(&mut cv, &format!("Ø{} {} (Pitch: {}mm)", d(s.d), s.thread_class, d(s.pitch)), x0 + 30.0, cy + shank_h / 2.0 + 100.0, 24.0, true, note);
    cv.line(x0, cy - head_h / 2.0 - 30.0, x0, cy - head_h / 2.0 - 70.0, sky, 2.0);
    cv.line(x0 + shank_l, cy - head_h / 2.0 - 30.0, x0 + shank_l, cy - head_h / 2.0 - 70.0, sky, 2.0);
    cv.line(x0, cy - head_h / 2.0 - 50.0, x0 + shank_l, cy - head_h / 2.0 - 50.0, sky, 2.0);
    t(&mut cv, &format!("LENGTH L = {} mm ±0.3", d(s.length)), x0 + shank_l / 2.0 - 120.0, cy - head_h / 2.0 - 60.0, 24.0, true, note);
    t(&mut cv, "ENGINEERING DRAWING CALLOUTS:", 50.0, 60.0, 20.0, true, white);
    t(&mut cv, &format!("1. THREAD: M{} x {} - {} per ISO 965 / ASME B1.13M", d(s.d), d(s.pitch), s.thread_class), 50.0, 90.0, 15.0, false, sub);
    t(&mut cv, &format!("2. MATERIAL: {} (AMS / ISO Grade, Min UTS: {} MPa)", s.material, s.uts), 50.0, 116.0, 15.0, false, sub);
    t(&mut cv, &format!("3. HEAT TREATMENT: Austenitize/Solution per AMS 2759 | Target Hardness: {}", s.hardness), 50.0, 142.0, 15.0, false, sub);
    t(&mut cv, &format!("4. FINISH: {} Electrodeposit per AMS 2417 (5-8 µm)", s.coating), 50.0, 168.0, 15.0, false, sub);
    t(&mut cv, "5. DE-EMBRITTLEMENT BAKING: 190°C–200°C for 8–24 Hours post-plating mandatory", 50.0, 194.0, 15.0, false, sub);
    RgbaImage::from_raw(w, h, cv.to_rgba()).unwrap_or_default()
}

fn sample_spec(s: &Sample, idx: usize) -> ExtractedFastenerSpec {
    let fastener_type = match idx {
        0 => FastenerType::SHCS,
        1 => FastenerType::FLANGE_BOLT,
        _ => FastenerType::STUD,
    };
    let size_index = (0..METRIC_SIZES.len()).fold((0usize, f64::MAX), |(bi, bd), i| {
        let dd = (METRIC_SIZES[i].d - s.d).abs();
        if dd < bd {
            (i, dd)
        } else {
            (bi, bd)
        }
    });
    blank_spec(
        fastener_type,
        UnitSystem::METRIC,
        size_index.0,
        s.d,
        s.pitch,
        s.length,
        PropertyClass::CLASS_10_9,
        s.material,
        "6g",
        CoatingType::ZN_NI,
        &format!("Sample Aerospace Blueprint verified per {}.", s.title),
        vec![
            DetectedDimension { feature: "Nominal Diameter".into(), nominal: format!("{} mm", d(s.d)), tolerance: "±0.05 mm".into() },
            DetectedDimension { feature: "Thread Pitch".into(), nominal: format!("{} mm", d(s.pitch)), tolerance: "ISO 6H/6g".into() },
            DetectedDimension { feature: "Shank Length".into(), nominal: format!("{} mm", d(s.length)), tolerance: "±0.2 mm".into() },
        ],
        true,
        "Sample Spec (built-in)",
    )
}

#[allow(clippy::too_many_arguments)]
fn blank_spec(
    fastener_type: FastenerType,
    unit: UnitSystem,
    size_index: usize,
    dia: f64,
    pitch: f64,
    length: f64,
    pc: PropertyClass,
    material: &str,
    tc: &str,
    coating: CoatingType,
    summary: &str,
    dims: Vec<DetectedDimension>,
    ai: bool,
    model: &str,
) -> ExtractedFastenerSpec {
    ExtractedFastenerSpec {
        fastener_type,
        unit_system: unit,
        nominal_size_index: size_index,
        nominal_dia_mm: dia,
        pitch_value: pitch,
        length_mm: length,
        property_class: pc,
        material_key: material.into(),
        thread_class: tc.into(),
        coating,
        technical_summary: summary.into(),
        detected_dimensions: dims,
        is_ai_vision_extracted: ai,
        model_used: model.into(),
        radius: None,
        thread_length_mm: None,
        head_across_flats_mm: None,
        head_height_mm: None,
        flange_dia_mm: None,
        flange_thickness_mm: None,
        shank_dia_mm: None,
        head_dia_mm: None,
        socket_size_mm: None,
        socket_depth_mm: None,
        neck_height_mm: None,
        nut_height_mm: None,
        washer_outer_dia_mm: None,
        washer_inner_dia_mm: None,
        washer_thickness_mm: None,
        head_dome_radius_mm: None,
        head_edge_height_mm: None,
        tensile_min_mpa: None,
        tensile_max_mpa: None,
        thread_lock_patch: false,
        batch_qty: None,
        assumed: vec![],
        solids: vec![],
        cutouts: vec![],
    }
}

fn shop(app: &App) -> Shop {
    let st = app.state.borrow();
    Shop {
        material_key: st.shop.material_key.clone(),
        property_class: PropertyClass::value_of(&st.shop.property_class).unwrap_or(PropertyClass::CLASS_10_9),
        coating: CoatingType::value_of(&st.shop.coating).unwrap_or(CoatingType::ZN_NI),
    }
}

fn size_text(n: usize) -> String {
    let b = n as f64;
    if b >= 1024.0 * 1024.0 {
        format!("{} MB", f(b / (1024.0 * 1024.0), 1))
    } else if b >= 1024.0 {
        format!("{} KB", f(b / 1024.0, 1))
    } else if n > 0 {
        format!("{n} B")
    } else {
        String::new()
    }
}

// --- Scan cache (30 days, encrypted on the phone) ---

fn cache_path(app: &App) -> PathBuf {
    app.store.dir().join("aerofast_scan_cache.bin")
}
fn cache_load(app: &App) -> serde_json::Map<String, serde_json::Value> {
    std::fs::read_to_string(cache_path(app))
        .ok()
        .and_then(|enc| serde_json::from_str(&crate::platform::decrypt(&enc)).ok())
        .unwrap_or_default()
}
fn cache_get(app: &App, fp: &str) -> Option<String> {
    let mut m = cache_load(app);
    let e = m.get(fp)?.clone();
    let t = e.get("_timestamp").and_then(|v| v.as_i64()).unwrap_or(0);
    if now_ms() - t > 30 * 24 * 3600 * 1000 {
        m.remove(fp);
        cache_store(app, &m);
        return None;
    }
    e.get("_spec").map(|s| s.to_string())
}
fn cache_put(app: &App, fp: &str, spec_json: &str) {
    let Ok(spec) = serde_json::from_str::<serde_json::Value>(spec_json) else { return };
    let mut m = cache_load(app);
    m.insert(fp.into(), serde_json::json!({"_timestamp": now_ms(), "_spec": spec}));
    cache_store(app, &m);
}
fn cache_store(app: &App, m: &serde_json::Map<String, serde_json::Value>) {
    let enc = crate::platform::encrypt(&serde_json::Value::Object(m.clone()).to_string());
    let _ = std::fs::write(cache_path(app), enc);
}
fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_millis() as i64).unwrap_or(0)
}

/// The scanned part's calculation (shop batch when the drawing gives none).
fn scan_result(app: &App, spec: &ExtractedFastenerSpec) -> FastenerCalculationResult {
    let st = app.state.borrow();
    drawing_scan::calculate(spec, st.header_choice(), st.shop.batch_qty)
}

fn show_attachment(app: &App) {
    let s = app.ui.global::<Scanner>();
    let lo = app.scanner.borrow();
    match &lo.att {
        Some(a) => {
            s.set_has_attachment(true);
            s.set_file_name(a.name.clone().into());
            s.set_file_size(a.size.clone().into());
            s.set_is_pdf(a.is_pdf);
            s.set_page(a.page as i32);
            s.set_pages(a.pages as i32);
            s.set_preview(attach::to_slint(&a.image));
        }
        None => {
            s.set_has_attachment(false);
            s.set_preview(slint::Image::default());
        }
    }
    s.set_analyzing(lo.analyzing);
    s.set_error(lo.error.clone().into());
    let rows: Vec<OcrRow> = lo
        .ocr
        .iter()
        .zip(lo.roles.iter())
        .map(|(v, r)| OcrRow {
            text: format!(
                "{} mm",
                if let Some(p) = v.pitch {
                    format!("M{} × {}", d(v.value), d(p))
                } else if v.is_diameter {
                    format!("Ø{}", d(v.value))
                } else {
                    d(v.value)
                }
            )
            .into(),
            source: v.source.chars().take(40).collect::<String>().into(),
            role: OCR_ROLES[*r].into(),
        })
        .collect();
    s.set_ocr(model(rows));
    s.set_ocr_can_use(lo.roles.iter().any(|r| *r != 0));
}

pub fn refresh(app: &App, current: &FastenerCalculationResult) {
    let s = app.ui.global::<Scanner>();
    let li = l10n::lang_index(&app.state.borrow().language);
    s.set_upload_label(l10n::t("pdf_or_image", li).into());
    s.set_camera_label(l10n::t("camera_scan", li).into());
    s.set_analyze_label(l10n::t("analyze_blueprint", li).into());
    s.set_key_ok(app.state.borrow().ai.is_configured());
    // Shop defaults
    let (mats, sh, batch) = {
        let st = app.state.borrow();
        (crate::materials::all(&st.custom_materials, &st.preset_keys), shop(app), st.shop.batch_qty)
    };
    let mat = mats.iter().find(|m| m.key == sh.material_key);
    s.set_shop_line(format!("{} · {} · {} · {} pcs", sh.material_key, sh.property_class.label(), sh.coating.label(), batch).into());
    s.set_shop_material(mat.map(|m| format!("{} — {}", m.key, m.name)).unwrap_or_else(|| sh.material_key.clone()).into());
    s.set_shop_material_items(model(mats.iter().map(|m| SharedString::from(format!("{} — {}", m.key, m.name))).collect()));
    s.set_shop_class(sh.property_class.label().into());
    s.set_shop_class_items(model(PropertyClass::VALUES.iter().map(|p| SharedString::from(p.label())).collect()));
    s.set_shop_coating(sh.coating.label().into());
    s.set_shop_coating_items(model(CoatingType::VALUES.iter().map(|c| SharedString::from(c.label())).collect()));
    if !s.get_shop_editing() {
        s.set_shop_batch(batch.to_string().into());
    }
    s.set_ocr_roles(model(OCR_ROLES.iter().map(|r| SharedString::from(*r)).collect()));
    s.set_ocr_intro(
        format!(
            "No Gemini key, so the drawing was read as text only. Type, material, class and coating are taken from your current Sizing selection ({}). Add a key for full automatic reading.",
            before(current.fastener_type.label(), " (")
        )
        .into(),
    );
    show_attachment(app);

    let spec = app.state.borrow().scanned_spec.clone();
    let Some(spec) = spec else {
        s.set_has_spec(false);
        return;
    };
    s.set_has_spec(true);
    let r = scan_result(app, &spec);
    show_summary(app, &spec, &r);
    show_volume(app, &spec, &r);
    show_spec(app, &spec, &r, &mats);
}

fn show_summary(app: &App, spec: &ExtractedFastenerSpec, r: &FastenerCalculationResult) {
    let s = app.ui.global::<Scanner>();
    let sm = production_report::summary(r);
    let critical = r.critical_issues().len();
    let mandatory = r.poka_yoke_issues.iter().filter(|i| i.severity == PokaYokeSeverity::MANDATORY).count();
    let warnings = r.poka_yoke_issues.iter().filter(|i| i.severity == PokaYokeSeverity::WARNING).count();
    s.set_ps_title(format!("PRODUCTION SUMMARY — {} x {} mm", r.thread_label, fg(r.length_mm, 1)).into());
    s.set_ps_sub(
        format!("{} · {} · {} · {} pcs", r.material.key, r.property_class.map(|p| p.label().to_string()).unwrap_or_else(|| "material spec".into()), r.coating.label(), sm.batch_qty).into(),
    );
    let mut rows = Vec::new();
    if let Some(p) = &r.heading_plan {
        rows.push(kv("Machine        ", p.machine_description(), if p.feasibility_issue.is_some() { 5 } else { 0 }));
    }
    rows.push(kv("Wire Ø         ", format!("{} mm", fg(sm.wire_dia_mm, 2)), 0));
    rows.push(kv("Cut-off length ", format!("{} mm", fg(sm.cut_off_length_mm, 2)), 1));
    rows.push(kv("Finished weight", format!("{} g", fg(sm.finished_weight_g, 3)), 0));
    rows.push(kv("Slug weight    ", format!("{} g (scrap {} %)", fg(sm.slug_weight_g, 3), fg(sm.scrap_pct(), 1)), 0));
    rows.push(kv("Per 1000 pcs   ", format!("{} kg", fg(sm.finished_kg_per1000, 2)), 0));
    rows.push(kv("Batch finished ", format!("{} kg", fg(sm.batch_finished_kg, 1)), 0));
    rows.push(kv("Raw material   ", format!("{} kg", fg(sm.batch_raw_material_kg, 1)), 0));
    s.set_ps_rows(model(rows));
    let (status, tone) = if critical > 0 {
        (format!("✗ Standard check: {critical} critical item(s) — not releasable as drawn"), 2)
    } else if mandatory > 0 {
        (format!("⚠ Standard check: {mandatory} mandatory control(s), {warnings} warning(s)"), 1)
    } else if warnings > 0 {
        (format!("✓ Standard check passed with {warnings} warning(s) to review"), 0)
    } else {
        ("✓ Standard check: all rules passed".into(), 0)
    };
    s.set_ps_status(status.into());
    s.set_ps_tone(tone);
    s.set_ps_defaults(if spec.assumed.is_empty() { String::new() } else { format!("Defaults used (not on the drawing): {}", spec.assumed.join("; ")) }.into());
}

fn volume_text(spec: &ExtractedFastenerSpec, vol: &drawing_scan::DrawingVolume, material_name: &str, status: &str) -> String {
    let mut s = format!("{} — total volume as per drawing (AeroFast Pro)\n", spec.fastener_type.label());
    s += &format!("Total volume: {} mm³ = {} cm³\n", fg(vol.total_mm3, 0), fg(vol.total_mm3 / 1000.0, 3));
    s += &format!(
        "Head volume : {} mm³{}\n",
        fg(vol.head_mm3, 0),
        if vol.head_is_scaled { " (head share of the standard shape applied to the scanned total)" } else { "" }
    );
    s += &format!("Shank + thread volume: {} mm³\n", fg(vol.shank_mm3(), 0));
    s += &format!("Weight: {} g ({material_name}, {} g/cm³)\n", fg(vol.mass_g(), 2), d(vol.density_g_per_cm3));
    s += &format!("Cut-off: Ø{} × {} mm\n", fg(vol.wire_dia_mm, 2), fg(vol.cut_off_length_mm(), 2));
    s += &format!("Basis: {}\n{status}\n", vol.basis.label());
    for it in &vol.items {
        s += &format!("- {}: {} = {} mm³ [{}]\n", it.feature, it.detail, fg(it.volume_mm3, 0), it.source.label());
    }
    for t in &vol.not_on_drawing {
        s += &format!("Not on drawing: {t}\n");
    }
    for t in &vol.cautions {
        s += &format!("Note: {t}\n");
    }
    s
}

fn volume_status(vol: &drawing_scan::DrawingVolume) -> (String, i32) {
    if vol.total_mm3 <= 0.0 {
        ("NOT CALCULATED — see the notes below".into(), 2)
    } else if vol.is_complete() {
        ("COMPLETE — every dimension in this volume is from the drawing".into(), 0)
    } else if !vol.not_on_drawing.is_empty() {
        (format!("NOT COMPLETE — {} dimension(s) are not on the drawing; the value used is listed below", vol.not_on_drawing.len()), 3)
    } else {
        ("CHECK — read the notes below before using this volume".into(), 3)
    }
}

fn show_volume(app: &App, spec: &ExtractedFastenerSpec, r: &FastenerCalculationResult) {
    let s = app.ui.global::<Scanner>();
    let vol = drawing_scan::volume(spec, r);
    let mat = &r.material.name;
    s.set_vol_total(format!("{} mm³", fg(vol.total_mm3, 0)).into());
    s.set_vol_sub(format!("= {} cm³  •  {} g  ({mat}, {} g/cm³)", fg(vol.total_mm3 / 1000.0, 3), fg(vol.mass_g(), 2), d(vol.density_g_per_cm3)).into());
    let part = |t: &str, v: f64, tone: i32| Part3 { title: t.into(), volume: format!("{} mm³", fg(v, 0)).into(), grams: format!("{} g", fg(v / 1000.0 * vol.density_g_per_cm3, 2)).into(), tone };
    s.set_vol_parts(model(vec![part("HEAD", vol.head_mm3, 1), part("SHANK + THREAD", vol.shank_mm3(), 0), part("TOTAL", vol.total_mm3, 2)]));
    s.set_vol_head_note(
        if vol.head_is_scaled {
            "Head volume is the head share of this type's standard shape applied to the scanned total; head + shank = total."
        } else {
            "Head volume is the material above the die face; head + shank = total."
        }
        .into(),
    );
    s.set_vol_cutoff(
        format!(
            "Cut-off slug: Ø{} × {} mm{}",
            fg(vol.wire_dia_mm, 2),
            fg(vol.cut_off_length_mm(), 2),
            if vol.scrap_mm3 > 0.5 { format!("  (includes {} mm³ trim / pierce scrap)", fg(vol.scrap_mm3, 0)) } else { String::new() }
        )
        .into(),
    );
    let (status, tone) = volume_status(&vol);
    s.set_vol_status(status.into());
    s.set_vol_tone(tone);
    s.set_vol_basis(vol.basis.label().into());
    s.set_vol_items(model(
        vol.items
            .iter()
            .map(|it| VolItem {
                feature: it.feature.clone().into(),
                detail: format!("{}  •  {}", it.detail, it.source.label()).into(),
                volume: format!("{}{} mm³", if it.volume_mm3 < 0.0 { "− " } else { "" }, fg(it.volume_mm3.abs(), 0)).into(),
                negative: it.volume_mm3 < 0.0,
            })
            .collect(),
    ));
    s.set_vol_cross(if vol.basis == VolumeBasis::SOLIDS { format!("Cross-check — standard shape of this fastener type: {} mm³", fg(vol.model_volume_mm3, 0)) } else { String::new() }.into());
    s.set_vol_not_on(model(vol.not_on_drawing.iter().map(|t| SharedString::from(t.as_str())).collect()));
    s.set_vol_cautions(model(vol.cautions.iter().map(|t| SharedString::from(t.as_str())).collect()));
    s.set_vol_from(if vol.from_drawing.is_empty() { String::new() } else { format!("FROM THE DRAWING ({}): {}", vol.from_drawing.len(), vol.from_drawing.join("  •  ")) }.into());
    // The part outline, drawn at the card's size
    match &vol.outline {
        Some(o) => {
            s.set_has_outline(true);
            let w = s.get_outline_w();
            let key = format!("{w}|{}|{}", o.height_mm(), o.max_width_mm());
            if w > 2.0 && app.scanner.borrow().outline_for != key {
                app.scanner.borrow_mut().outline_for = key;
                let sf = app.ui.window().scale_factor();
                let (pw, ph) = ((w * sf) as u32, (190.0 * sf) as u32);
                let mut cv = Canvas::new(pw.max(1), ph.max(1));
                let pad = (6.0 * sf) as i32;
                let mut inner = Canvas::new((pw as i32 - 2 * pad).max(1) as u32, (ph as i32 - 2 * pad).max(1) as u32);
                super::progression::draw_part(&mut inner, o, 9.0 * sf);
                cv.clear(super::progression::colors::BACKGROUND);
                cv.draw_canvas(&inner, pad, pad, 1.0);
                s.set_vol_outline(cv.to_slint_image());
            }
        }
        None => s.set_has_outline(false),
    }
}

fn show_spec(app: &App, spec: &ExtractedFastenerSpec, r: &FastenerCalculationResult, mats: &[aerofast_engine::catalog::MaterialInfo]) {
    let s = app.ui.global::<Scanner>();
    let t = spec.fastener_type;
    s.set_spec_summary(spec.technical_summary.clone().into());
    let mut rows = vec![kv("Type", t.label(), 0), kv("Diameter", format!("{} mm", d(spec.nominal_dia_mm)), 0)];
    if !t.is_unthreaded() && !t.is_washer() {
        rows.push(kv("Pitch", format!("{} mm", d(spec.pitch_value)), 0));
    }
    if !t.is_nut() && !t.is_washer() {
        rows.push(kv("Length", format!("{} mm", d(spec.length_mm)), 0));
    }
    rows.push(kv("Material", spec.material_key.clone(), 0));
    if !t.is_washer() {
        rows.push(kv("Property Class", spec.property_class.label(), 0));
    }
    if !t.is_unthreaded() && !t.is_washer() {
        rows.push(kv("Thread Class", spec.thread_class.clone(), 0));
    }
    rows.push(kv("Coating", spec.coating.label(), 0));
    s.set_spec_rows(model(rows));
    s.set_spec_assumed(if spec.assumed.is_empty() { String::new() } else { format!("Not on the drawing — default used: {}", spec.assumed.join("; ")) }.into());

    // Forging data straight from the drawing
    let material = mats.iter().find(|m| m.key == spec.material_key).cloned().or_else(|| catalog::material("10B21").cloned());
    if let (true, Some(material)) = (bolt_forging::applies(t), material.clone()) {
        let pitch_mm = if spec.unit_system == UnitSystem::METRIC { spec.pitch_value } else if spec.pitch_value > 3.0 { 25.4 / spec.pitch_value } else { spec.pitch_value };
        let mut c = CalcInput::new(t, spec.unit_system, poka_yoke::default_standard(t, spec.unit_system), spec.nominal_size_index, spec.pitch_value, spec.length_mm, &spec.thread_class, material.clone(), spec.coating, 1);
        c.custom_nominal_dia_mm = Some(spec.nominal_dia_mm);
        c.property_class = Some(spec.property_class);
        c.drawing = spec.geometry();
        let calc = calculation::calculate(&c);
        let fl = (t == FastenerType::FLANGE_BOLT).then(|| bolt_forging::resolve_flange(spec.nominal_dia_mm, spec.flange_dia_mm, spec.head_height_mm, spec.head_across_flats_mm, spec.flange_thickness_mm));
        let fr = bolt_forging::compute(
            t,
            spec.unit_system,
            spec.nominal_dia_mm,
            pitch_mm,
            spec.length_mm,
            calc.blank_target_dia,
            calc.wire_dia_mm,
            calc.head_dimensions.as_ref(),
            material.density,
            spec.thread_length_mm,
            spec.shank_dia_mm,
            fl.and_then(|g| g.s).or(spec.head_across_flats_mm),
            fl.and_then(|g| g.k).or(spec.head_height_mm),
            fl.and_then(|g| g.dc),
            fl.and_then(|g| g.c),
        );
        let src = |b: bool| if b { "drawing" } else { "standard" };
        let mut rows = Vec::new();
        if let Some(v) = fr.finished_volume_mm3 {
            rows.push(kv("Finished volume", format!("{} mm³ = {} g", f(v, 0), f(v * fr.density_g_per_mm3, 2)), 0));
        }
        if let Some(v) = fr.cheese_volume_mm3 {
            rows.push(kv("Trim cheese", format!("{} mm³ = {} g", f(v, 0), f(v * fr.density_g_per_mm3, 2)), 0));
        }
        if let Some(v) = fr.head_stock_mm {
            rows.push(kv("Head stock", format!("{} mm of Ø{}", f(v, 2), f(fr.shank_dia_mm, 2)), 0));
        }
        rows.push(kv(format!("Thread length b ({})", src(fr.thread_from_drawing)), format!("{} mm", f(fr.thread_length_mm, 1)), 0));
        rows.push(kv(format!("Shank Ø ({}) → blank Ø", src(fr.shank_from_drawing)), format!("{} → {} mm", f(fr.shank_dia_mm, 2), f(fr.blank_dia_mm, 3)), 0));
        rows.push(kv("Cone 15°/side", format!("{} mm", f(fr.cone_length_mm, 2)), 0));
        rows.push(kv("Stock to extrude", format!("{} mm", f(fr.stock_to_extrude_mm, 2)), 0));
        rows.push(kv("Length under head before extrusion", format!("{} mm", f(fr.length_under_head_before_mm, 2)), 0));
        if let Some(v) = fr.cut_off_length_mm {
            rows.push(kv("Cut-off length", format!("{} mm", f(v, 2)), 0));
        }
        s.set_has_forging(true);
        s.set_forging_rows(model(rows));
        s.set_forging_note(format!("{} ({})", fr.head_note, src(fr.head_from_drawing)).into());
        s.set_forging_missing(if fr.missing.is_empty() { String::new() } else { format!("Not on drawing (standard value used where one exists): {}", fr.missing.join(", ")) }.into());
    } else {
        s.set_has_forging(false);
    }
    s.set_dims(model(
        spec.detected_dimensions
            .iter()
            .map(|dd| kv(if dd.feature.trim().is_empty() { "Dimension".to_string() } else { dd.feature.clone() }, [dd.nominal.as_str(), dd.tolerance.as_str()].iter().filter(|x| !x.trim().is_empty()).cloned().collect::<Vec<_>>().join("  "), 0))
            .collect(),
    ));
    s.set_read_by(format!("Read by: {}", spec.model_used).into());

    // Release gate and process flow
    let issues = &r.poka_yoke_issues;
    let critical = r.critical_issues().len();
    let mandatory = issues.iter().filter(|i| i.severity == PokaYokeSeverity::MANDATORY).count();
    let warnings = issues.iter().filter(|i| i.severity == PokaYokeSeverity::WARNING).count();
    let pl = |n: usize, one: &'static str, many: &'static str| if n == 1 { one } else { many };
    let (level, status) = if critical > 0 {
        (3, format!("⛔ RELEASE BLOCKED — {critical} CRITICAL ISSUE{}", pl(critical, "", "S")))
    } else if mandatory > 0 {
        (2, format!("⚠️ RELEASE WITH {mandatory} MANDATORY CONTROL{}", pl(mandatory, "", "S")))
    } else if warnings > 0 {
        (1, format!("ℹ️ OK — {warnings} item{} need engineering sign-off", pl(warnings, "", "s")))
    } else {
        (0, "✅ ALL POKA-YOKE CHECKS PASSED".to_string())
    };
    s.set_py_level(level);
    s.set_py_status(status.into());
    s.set_py_issues(model(
        issues
            .iter()
            .map(|i| PyIssue {
                severity: i.severity.name().into(),
                title: i.title.clone().into(),
                detail: i.detail.clone().into(),
                fix: i.fix.clone().into(),
                level: match i.severity {
                    PokaYokeSeverity::CRITICAL => 3,
                    PokaYokeSeverity::MANDATORY => 2,
                    _ => 1,
                },
            })
            .collect(),
    ));
    let m = material.unwrap_or_else(|| r.material.clone());
    // Aluminium and copper alloys are headed cold; titanium, nickel and high-strength aerospace steels are headed warm
    let method = match poka_yoke::material_family(&m) {
        MaterialFamily::ALUMINUM | MaterialFamily::COPPER_ALLOY => "Cold heading from annealed wire",
        MaterialFamily::TITANIUM | MaterialFamily::NICKEL_SUPERALLOY => "Warm heading — temperature per the alloy's forging specification",
        _ => {
            if calculation::is_warm_headed(&m, spec.nominal_dia_mm) {
                "Warm heading — temperature per the alloy's forging specification"
            } else if m.is_aero {
                "Cold heading from fully spheroidize-annealed wire"
            } else {
                "Multi-station cold heading"
            }
        }
    };
    s.set_flow(model(vec![
        format!("1. Forging Method: {method}").into(),
        format!("2. Input Wire Sourcing: {} • Density: {} g/cm³", m.raw_material_sourcing_uts_mpa, d(m.density)).into(),
        format!("3. Surface Lubrication: {}", m.lubrication_coating).into(),
        format!("4. Heat Treatment: {}", m.heat_treatment).into(),
        format!("5. Tooling Steels: {}", m.die_tooling).into(),
    ]));
}

fn set_attachment(app: &App, p: Picture, size: String, pdf: Option<PathBuf>) {
    let mut lo = app.scanner.borrow_mut();
    lo.att = Some(Attached { image: p.image, name: p.name, size, is_pdf: p.is_pdf, page: p.page, pages: p.pages, pdf });
    lo.error.clear();
}

fn on_file(app: &App, o: Outcome, from_camera: bool) {
    match o {
        Outcome::File { name, mime, bytes } => {
            let pdf_path = app.cache_dir().join("scan.pdf");
            match attach::load(&bytes, &name, &mime, &pdf_path, 0) {
                Ok(mut p) => {
                    let pdf = p.is_pdf.then(|| pdf_path.clone());
                    let size = if from_camera { "Camera Photo".to_string() } else { size_text(bytes.len()) };
                    if from_camera {
                        p.name = format!("Camera Photo ({}x{})", p.image.width(), p.image.height());
                    }
                    set_attachment(app, p, size, pdf);
                    refresh_ui(app);
                    if from_camera {
                        analyze(app);
                    }
                }
                Err(e) => {
                    if from_camera {
                        app.toast("Could not read the camera photo");
                    } else {
                        app.scanner.borrow_mut().error = e;
                        refresh_ui(app);
                    }
                }
            }
        }
        Outcome::Cancelled(Some(why)) if !why.trim().is_empty() => app.toast(&why),
        _ => {}
    }
}

fn refresh_ui(app: &App) {
    if let Some(r) = app.result() {
        refresh(app, &r);
    }
}

fn set_scanned(app: &App, spec: Option<ExtractedFastenerSpec>) {
    app.state.borrow_mut().scanned_spec = spec;
    app.save();
    app.refresh();
}

fn analyze(app: &App) {
    let Some(img) = app.scanner.borrow().att.as_ref().map(|a| a.image.clone()) else { return };
    {
        let mut lo = app.scanner.borrow_mut();
        lo.analyzing = true;
        lo.error.clear();
        lo.ocr.clear();
        lo.roles.clear();
    }
    refresh_ui(app);
    let (configured, cfg) = {
        let st = app.state.borrow();
        (st.ai.is_configured(), st.ai.load())
    };
    if !configured {
        // No AI key: read the numbers on the phone and let the user say what each one is
        let png = encode_png(&img);
        crate::ai::http::bg(
            move || crate::platform::ocr_lines(&png).map(|l| scan::ocr_values(&l)),
            |app, res| {
                {
                    let mut lo = app.scanner.borrow_mut();
                    lo.analyzing = false;
                    match res {
                        Ok(vals) if vals.is_empty() => lo.error = "No numbers could be read from this image. Try a sharper photo, or add a Gemini key (Key button) for full AI reading.".into(),
                        Ok(vals) => {
                            lo.roles = vec![0; vals.len()];
                            lo.ocr = vals;
                        }
                        Err(e) => lo.error = format!("On-phone text reading failed: {e}"),
                    }
                }
                set_scanned(app, None);
            },
        );
        return;
    }
    let fp = attach::fingerprint(&img);
    if let Some(cached) = cache_get(app, &fp) {
        if let Ok(j) = serde_json::from_str::<serde_json::Value>(&cached) {
            let mats = {
                let st = app.state.borrow();
                crate::materials::all(&st.custom_materials, &st.preset_keys)
            };
            app.scanner.borrow_mut().analyzing = false;
            set_scanned(app, Some(scan::parse_spec_from_json(&j, "Cached (Zero API)", &mats, &shop(app))));
            return;
        }
    }
    let is_gemini = cfg.provider == crate::ai::AiProvider::Gemini;
    crate::ai::http::bg(
        move || {
            let b64 = attach::jpeg_b64(&img);
            let res = scan::read_drawing(&cfg, &b64);
            // A text-only provider cannot read the image: offer the on-phone reading so the user can still assign the values
            let ocr = if res.is_err() && !is_gemini { crate::platform::ocr_lines(&encode_png(&img)).ok().map(|l| scan::ocr_values(&l)).filter(|v| !v.is_empty()) } else { None };
            (res, ocr)
        },
        move |app, (res, ocr)| {
            app.scanner.borrow_mut().analyzing = false;
            match res {
                Ok((json, model)) => {
                    cache_put(app, &fp, &json);
                    let mats = {
                        let st = app.state.borrow();
                        crate::materials::all(&st.custom_materials, &st.preset_keys)
                    };
                    let spec = serde_json::from_str::<serde_json::Value>(&json).map(|j| scan::parse_spec_from_json(&j, &model, &mats, &shop(app)));
                    match spec {
                        Ok(s) => set_scanned(app, Some(s)),
                        Err(e) => {
                            app.scanner.borrow_mut().error = e.to_string();
                            refresh_ui(app);
                        }
                    }
                }
                Err(e) => {
                    {
                        let mut lo = app.scanner.borrow_mut();
                        match ocr {
                            Some(vals) => {
                                lo.error = format!("{e} — the numbers below were read on the phone instead; assign what each one is.");
                                lo.roles = vec![0; vals.len()];
                                lo.ocr = vals;
                            }
                            None => lo.error = e,
                        }
                    }
                    refresh_ui(app);
                }
            }
        },
    );
}

fn encode_png(img: &RgbaImage) -> Vec<u8> {
    let mut out = Vec::new();
    let _ = image::DynamicImage::ImageRgba8(img.clone()).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png);
    out
}

/// The spec from the numbers the user assigned (type from Sizing; material, class and coating from the shop defaults).
fn ocr_spec(app: &App, current: &FastenerCalculationResult) -> Option<ExtractedFastenerSpec> {
    let lo = app.scanner.borrow();
    let pick = |role: &str| {
        let ri = OCR_ROLES.iter().position(|r| *r == role)?;
        lo.roles.iter().position(|r| *r == ri).map(|i| &lo.ocr[i])
    };
    let dv = pick("Nominal d");
    let unit = current.unit_system;
    let d_mm = dv.map(|v| v.value).unwrap_or(current.nominal_dia_mm);
    let assigned: Vec<(usize, usize)> = lo.roles.iter().enumerate().filter(|(_, r)| **r != 0).map(|(i, r)| (i, *r)).collect();
    let sh = shop(app);
    let mut s = blank_spec(
        current.fastener_type,
        unit,
        catalog::size_index_for(unit, d_mm),
        d_mm,
        dv.and_then(|v| v.pitch).unwrap_or(current.pitch_mm),
        pick("Length L").map(|v| v.value).unwrap_or(current.length_mm),
        sh.property_class,
        &sh.material_key,
        &current.thread_class,
        sh.coating,
        &format!("Read on phone (OCR); {} value(s) assigned by you. Type from your Sizing selection; material, class and coating from your shop defaults.", assigned.len()),
        assigned
            .iter()
            .map(|(i, r)| DetectedDimension { feature: OCR_ROLES[*r].into(), nominal: format!("{} mm", d(lo.ocr[*i].value)), tolerance: lo.ocr[*i].source.chars().take(30).collect() })
            .collect(),
        false,
        "On-phone OCR + your assignment",
    );
    let v = |role: &str| pick(role).map(|x| x.value);
    s.thread_length_mm = v("Thread length b");
    s.shank_dia_mm = v("Shank Ø");
    s.head_across_flats_mm = v("Across flats s");
    s.head_height_mm = v("Head height k");
    s.flange_dia_mm = v("Flange Ø dc");
    s.flange_thickness_mm = v("Flange thickness c");
    s.head_dia_mm = v("Head Ø dk");
    s.socket_size_mm = v("Socket key s");
    s.socket_depth_mm = v("Socket depth t");
    s.neck_height_mm = v("Square neck f");
    s.nut_height_mm = v("Nut height m");
    s.washer_outer_dia_mm = v("Washer outside Ø");
    s.washer_inner_dia_mm = v("Washer bore Ø");
    s.washer_thickness_mm = v("Washer thickness");
    // Values you did not assign come from the Sizing selection, not from this drawing
    if dv.is_none() {
        s.assumed.push(format!("nominal diameter (not assigned: {} mm from Sizing used)", d(current.nominal_dia_mm)));
    }
    if pick("Length L").is_none() {
        s.assumed.push(format!("length (not assigned: {} mm from Sizing used)", d(current.length_mm)));
    }
    Some(s)
}

/// Puts the scanned part on the Sizing tab (port of MainActivity's onApplyExtractedSpec).
fn apply(app: &App, spec: &ExtractedFastenerSpec) {
    {
        let mut st = app.state.borrow_mut();
        st.applied_spec = Some(spec.clone());
        st.fastener_type = spec.fastener_type.name().into();
        st.unit_system = spec.unit_system.name().into();
        st.size_index = spec.nominal_size_index;
        st.wire_dia_mm = 0.0; // a chosen wire belongs to the old size
        // The scanner reports pitch in mm; inch sizes are selected by TPI, so snap to the size's nearest standard TPI
        st.pitch_value = if spec.unit_system == UnitSystem::INCH {
            let tpi = if (0.01..=5.0).contains(&spec.pitch_value) { 25.4 / spec.pitch_value } else { spec.pitch_value };
            catalog::INCH_SIZES
                .get(spec.nominal_size_index)
                .and_then(|z| z.tpis.iter().min_by(|a, b| (**a as f64 - tpi).abs().partial_cmp(&(**b as f64 - tpi).abs()).unwrap_or(std::cmp::Ordering::Equal)))
                .map(|t| *t as f64)
                .unwrap_or(tpi)
        } else {
            spec.pitch_value
        };
        st.length_mm = spec.length_mm;
        // The drawing's own thread length takes over from any typed value
        st.custom_thread_length_mm = 0.0;
        st.tensile_min_mpa = spec.tensile_min_mpa.unwrap_or(0.0);
        st.tensile_max_mpa = spec.tensile_max_mpa.unwrap_or(0.0);
        st.thread_lock_patch = spec.thread_lock_patch;
        if let Some(b) = spec.batch_qty {
            st.batch_qty = b;
        }
        st.prop_class = spec.property_class.name().into();
        st.material_key = spec.material_key.clone();
        st.thread_class = scan::valid_thread_class(spec.unit_system, spec.fastener_type.is_nut(), &spec.thread_class);
        st.coating = spec.coating.name().into();
        st.standard = poka_yoke::default_standard(spec.fastener_type, spec.unit_system).name().into();
        st.last_scanned_blueprint = Some(format!("{} ({}, M{}mm)", spec.fastener_type.label(), spec.material_key, d(spec.nominal_dia_mm)));
    }
    app.ui.global::<Shell>().set_tab(0);
    app.changed();
}

pub fn on_pick(app: &App, key: &str, idx: usize) -> bool {
    if let Some(i) = key.strip_prefix("scan.ocr.") {
        if let Ok(i) = i.parse::<usize>() {
            if let Some(r) = app.scanner.borrow_mut().roles.get_mut(i) {
                *r = idx.min(OCR_ROLES.len() - 1);
            }
            show_attachment(app);
        }
        return true;
    }
    match key {
        "scan.mat" => {
            let mats = {
                let st = app.state.borrow();
                crate::materials::all(&st.custom_materials, &st.preset_keys)
            };
            if let Some(m) = mats.get(idx) {
                app.state.borrow_mut().shop.material_key = m.key.clone();
            }
        }
        "scan.class" => {
            if let Some(p) = PropertyClass::VALUES.get(idx) {
                app.state.borrow_mut().shop.property_class = p.name().into();
            }
        }
        "scan.coat" => {
            if let Some(c) = CoatingType::VALUES.get(idx) {
                app.state.borrow_mut().shop.coating = c.name().into();
            }
        }
        _ => return false,
    }
    app.save();
    app.refresh();
    true
}

pub fn wire(app: &Rc<App>) {
    let s = app.ui.global::<Scanner>();
    macro_rules! on {
        ($setter:ident, |$app:ident $(, $arg:ident : $t:ty)*| $body:block) => {{
            let me = Rc::downgrade(app);
            s.$setter(move |$($arg: $t),*| {
                if let Some($app) = me.upgrade() $body
            });
        }};
    }
    on!(on_open_settings, |app| {
        super::settings::open(&app);
    });
    on!(on_shop_batch_edited, |app| {
        if let Ok(b) = app.ui.global::<Scanner>().get_shop_batch().trim().parse::<i32>() {
            if b > 0 {
                app.state.borrow_mut().shop.batch_qty = b;
                app.save();
                app.refresh();
            }
        }
    });
    on!(on_upload, |app| {
        let weak = Rc::downgrade(&app);
        crate::platform::pick_file(&["application/pdf", "image/*"], move |o| {
            if let Some(app) = weak.upgrade() {
                on_file(&app, o, false);
            }
        });
    });
    on!(on_camera, |app| {
        let weak = Rc::downgrade(&app);
        crate::platform::take_photo(move |o| {
            if let Some(app) = weak.upgrade() {
                on_file(&app, o, true);
            }
        });
    });
    on!(on_sample, |app, i: i32| {
        let i = (i.max(0) as usize).min(SAMPLES.len() - 1);
        let sm = &SAMPLES[i];
        {
            let mut lo = app.scanner.borrow_mut();
            lo.att = Some(Attached { image: sample_picture(sm), name: format!("CAD_{}.pdf", sm.key), size: "184 KB".into(), is_pdf: true, page: 0, pages: 1, pdf: None });
            lo.error.clear();
            lo.ocr.clear();
            lo.roles.clear();
        }
        set_scanned(&app, Some(sample_spec(sm, i)));
    });
    on!(on_clear, |app| {
        {
            let mut lo = app.scanner.borrow_mut();
            lo.att = None;
            lo.error.clear();
        }
        set_scanned(&app, None);
    });
    on!(on_page_step, |app, step: i32| {
        let (pdf, name, page) = {
            let lo = app.scanner.borrow();
            let Some(a) = &lo.att else { return };
            (a.pdf.clone(), a.name.clone(), a.page as i32 + step)
        };
        if let Some(path) = pdf {
            match attach::load_pdf_page(&path, &name, page.max(0) as usize) {
                Ok(p) => {
                    let size = app.scanner.borrow().att.as_ref().map(|a| a.size.clone()).unwrap_or_default();
                    set_attachment(&app, p, size, Some(path));
                }
                Err(e) => app.scanner.borrow_mut().error = e,
            }
            refresh_ui(&app);
        }
    });
    on!(on_outline_resized, |app| {
        // Drawn once the card has its size (a timer avoids redrawing inside layout)
        let weak = Rc::downgrade(&app);
        slint::Timer::single_shot(std::time::Duration::from_millis(1), move || {
            if let Some(app) = weak.upgrade() {
                refresh_ui(&app);
            }
        });
    });
    on!(on_analyze, |app| {
        analyze(&app);
    });
    on!(on_ocr_use, |app| {
        let Some(cur) = app.result() else { return };
        if let Some(spec) = ocr_spec(&app, &cur) {
            {
                let mut lo = app.scanner.borrow_mut();
                lo.ocr.clear();
                lo.roles.clear();
            }
            set_scanned(&app, Some(spec));
        }
    });
    on!(on_share_report, |app| {
        let Some(spec) = app.state.borrow().scanned_spec.clone() else { return };
        let r = scan_result(&app, &spec);
        share_report(&app, &r, Some(&spec));
    });
    on!(on_copy_volume, |app| {
        let Some(spec) = app.state.borrow().scanned_spec.clone() else { return };
        let r = scan_result(&app, &spec);
        let vol = drawing_scan::volume(&spec, &r);
        crate::platform::copy_text("Volume", &volume_text(&spec, &vol, &r.material.name, &volume_status(&vol).0));
        app.toast("Volume copied");
    });
    on!(on_copy_dims, |app| {
        let Some(spec) = app.state.borrow().scanned_spec.clone() else { return };
        let mut text = format!("{} — dimensions extracted by AeroFast Pro\n", spec.fastener_type.label());
        for dd in &spec.detected_dimensions {
            text += format!("{}: {} {}", dd.feature, dd.nominal, dd.tolerance).trim();
            text.push('\n');
        }
        crate::platform::copy_text("Dimensions", &text);
        app.toast("Dimensions copied");
    });
    on!(on_ask_copilot, |app| {
        app.ui.global::<Shell>().set_tab(4);
    });
    on!(on_apply, |app| {
        let Some(spec) = app.state.borrow().scanned_spec.clone() else { return };
        apply(&app, &spec);
        app.toast("Applied specs to Sizing & Heat Treatment!");
    });
}

/// Local date and time "yyyy-MM-dd HH:mm" (UTC on the desktop build).
pub fn stamp() -> String {
    let ms = now_ms();
    let date = crate::ai::offline::date_of(ms);
    let secs = ms.div_euclid(1000);
    let hm = secs.rem_euclid(86_400);
    format!("{date} {:02}:{:02}", hm / 3600, (hm % 3600) / 60)
}

/// The production report as a text file in the share sheet (port of ProductionReportShare).
pub fn share_report(app: &App, r: &FastenerCalculationResult, spec: Option<&ExtractedFastenerSpec>) {
    let text = production_report::build(r, spec, &stamp());
    let raw = format!("AFP_Production_{}x{}", r.thread_label, r.length_mm as i64);
    let name: String = raw.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect::<String>() + ".txt";
    let dir = app.cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(name);
    match std::fs::write(&path, &text) {
        Ok(()) => crate::platform::share_files(&[path], "text/plain", &format!("Production report - {} x {} mm", r.thread_label, d(r.length_mm))),
        Err(e) => app.toast(&format!("Could not share the report: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_draw_and_calculate() {
        for (i, s) in SAMPLES.iter().enumerate() {
            let img = sample_picture(s);
            assert_eq!(img.dimensions(), (1400, 900));
            let spec = sample_spec(s, i);
            assert_eq!(spec.model_used, "Sample Spec (built-in)");
            let r = drawing_scan::calculate(&spec, aerofast_engine::HeaderChoice::AUTO, 10000);
            assert!(r.cut_off_length_mm > 0.0);
            let vol = drawing_scan::volume(&spec, &r);
            assert!(!volume_text(&spec, &vol, &r.material.name, "x").is_empty());
        }
        assert_eq!(size_text(2048), "2.0 KB");
        assert_eq!(stamp().len(), 16);
    }
}
