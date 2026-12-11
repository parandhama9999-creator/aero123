//! Tab 1, Sizing: fills the Slint screen from the calculation and turns the user's picks into state changes.

use crate::fmt::{d, f, fg, gi, length_label, num, trim_zeros};
use crate::{App, Kv, Line, PyIssue, Sizing, Stat3, Triple3, WireRow};
use aerofast_engine::calculation::{self, FastenerCalculationResult};
use aerofast_engine::catalog::{self, thread_class_catalog, INCH_LENGTHS, INCH_SIZES, METRIC_LENGTHS, METRIC_SIZES};
use aerofast_engine::tensile::{hardness_conversion, joint_grip};
use aerofast_engine::thread::thread_rolling_blank;
use aerofast_engine::*;
use aerofast_engine::{bolt_forging, poka_yoke, raw_material, selection_filter};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

const NOT_APPLICABLE_THREAD: &str = "N/A — no thread";
const NOT_APPLICABLE_WASHER: &str = "N/A — washer (graded by hardness)";

/// What the Sizing tab remembers while the app runs (filters, half-typed fields); not saved.
pub struct Local {
    type_category: usize,
    class_group: ClassGroup,
    mat_group: MaterialGroup,
    mat_class_only: bool,
    len_text: String,
    b_text: String,
    cert_rm: String,
    cert_hrb: String,
    rm_min: String,
    rm_max: String,
    gauge_target: f64,
    gauge_value: f64,
    gauge_text: String,
    grip_text: String,
    raw_dias: String,
    raw_dias_wire: f64,
    coil_kg: String,
    // The lists behind the open dropdowns, so a pick maps back to the right item
    visible_types: Vec<FastenerType>,
    valid_classes: Vec<PropertyClass>,
    filtered_materials: Vec<String>,
    thread_classes: Vec<&'static str>,
    grip_suggested: Option<f64>,
    // Part drawing
    view: Option<super::blueprint::View2d>,
    bp_size: (f32, f32),
    size_3d: (f32, f32),
    rot_x: f32,
    rot_y: f32,
    scale_3d: f32,
}

impl Default for Local {
    fn default() -> Self {
        Local {
            type_category: 0,
            class_group: ClassGroup::ALL,
            mat_group: MaterialGroup::ALL,
            mat_class_only: false,
            len_text: String::new(),
            b_text: String::new(),
            cert_rm: String::new(),
            cert_hrb: String::new(),
            rm_min: String::new(),
            rm_max: String::new(),
            gauge_target: f64::NAN,
            gauge_value: 0.0,
            gauge_text: String::new(),
            grip_text: String::new(),
            raw_dias: String::new(),
            raw_dias_wire: f64::NAN,
            coil_kg: "1000".into(),
            visible_types: Vec::new(),
            valid_classes: Vec::new(),
            filtered_materials: Vec::new(),
            thread_classes: Vec::new(),
            grip_suggested: None,
            view: None,
            bp_size: (0.0, 0.0),
            size_3d: (0.0, 0.0),
            rot_x: -20.0,
            rot_y: 35.0,
            scale_3d: 1.0,
        }
    }
}

fn sv(v: impl IntoIterator<Item = String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(v.into_iter().map(SharedString::from).collect::<Vec<_>>()))
}
fn bv(v: Vec<bool>) -> ModelRc<bool> {
    ModelRc::new(VecModel::from(v))
}
fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}
fn line(text: impl Into<String>, kind: i32, tone: i32) -> Line {
    Line { text: text.into().into(), kind, tone }
}
fn kv(k: &str, v: impl Into<String>, tone: i32) -> Kv {
    Kv { k: k.into(), v: v.into().into(), tone }
}
fn stat(caption: &str, value: impl Into<String>, sub: impl Into<String>, tone: i32) -> Stat3 {
    Stat3 { caption: caption.into(), value: value.into().into(), sub: sub.into().into(), tone }
}

fn type_categories() -> Vec<String> {
    let mut v = vec!["All".to_string()];
    for t in FastenerType::VALUES {
        let c = t.category().to_string();
        if !v.contains(&c) {
            v.push(c);
        }
    }
    v
}

fn inch_input(inch: bool, mm: f64) -> String {
    if inch {
        f(mm / 25.4, 3).trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        f(mm, 2).trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Puts the result and the selection on the Sizing screen.
fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn refresh(app: &App, r: &FastenerCalculationResult) {
    let st = app.state.borrow();
    let mut lo = app.sizing.borrow_mut();
    let s = app.ui.global::<Sizing>();
    let ft = st.fastener_type();
    let unit = st.unit();
    let inch = unit == UnitSystem::INCH;
    let applied = st.applied_spec.as_ref();

    // Poka-yoke gate
    let issues = &r.poka_yoke_issues;
    let count = |sev: PokaYokeSeverity| issues.iter().filter(|i| i.severity == sev).count();
    let (critical, mandatory, warnings) = (count(PokaYokeSeverity::CRITICAL), count(PokaYokeSeverity::MANDATORY), count(PokaYokeSeverity::WARNING));
    let pl = |n: usize, one: &str, many: &str| if n > 1 { many.to_string() } else { one.to_string() };
    let (level, status) = if critical > 0 {
        (3, format!("⛔ RELEASE BLOCKED — {critical} critical poka-yoke failure{}", pl(critical, "", "s")))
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

    // 1 – 2: type (with category filter) and unit
    let cats = type_categories();
    lo.type_category = lo.type_category.min(cats.len() - 1);
    let cat = cats[lo.type_category].clone();
    lo.visible_types = FastenerType::VALUES.iter().copied().filter(|t| cat == "All" || t.category() == cat).collect();
    s.set_type_filters(sv(cats.clone()));
    s.set_type_filters_on(bv(cats.iter().map(|c| *c == cat).collect()));
    s.set_type_label(format!("1. Fastener Type ({} of {})", lo.visible_types.len(), FastenerType::VALUES.len()).into());
    s.set_type_text(ft.label().into());
    s.set_type_items(sv(lo.visible_types.iter().map(|t| t.label().to_string())));
    s.set_unit_text(unit.label().into());
    s.set_unit_items(sv(UnitSystem::VALUES.iter().map(|u| u.label().to_string())));

    // 3 – 4: standard and size
    s.set_standard_text(st.standard().label().into());
    s.set_standard_items(sv(ProductStandard::VALUES.iter().map(|p| p.label().to_string())));
    let size_labels: Vec<String> = if inch { INCH_SIZES.iter().map(|z| z.label.to_string()).collect() } else { METRIC_SIZES.iter().map(|z| z.label.to_string()).collect() };
    s.set_size_text(match applied {
        Some(a) => format!("Custom Ø{} mm (Scan)", d(a.nominal_dia_mm)),
        None => size_labels.get(st.size_index).cloned().unwrap_or_else(|| size_labels[0].clone()),
    }
    .into());
    s.set_size_items(sv(size_labels));
    s.set_custom_scan(applied.map(|a| format!("Custom Ø{}mm", d(a.nominal_dia_mm))).unwrap_or_default().into());

    // 5 – 6: pitch and length
    let threaded = selection_filter::has_thread(ft);
    let pitch_list: Vec<String> = if !threaded {
        vec![NOT_APPLICABLE_THREAD.into()]
    } else if !inch {
        let m = METRIC_SIZES.get(st.size_index).unwrap_or(&METRIC_SIZES[catalog::default_size_index(UnitSystem::METRIC)]);
        m.pitches.iter().enumerate().map(|(i, p)| format!("{} mm ({})", d(*p), if i == 0 { "Coarse" } else { "Fine" })).collect()
    } else {
        let z = INCH_SIZES.get(st.size_index).unwrap_or(&INCH_SIZES[catalog::default_size_index(UnitSystem::INCH)]);
        z.tpis
            .iter()
            .enumerate()
            .map(|(i, tpi)| {
                let series = if i == 0 && z.has_unc {
                    "UNC"
                } else if i == 0 || (i == 1 && z.has_unc) {
                    "UNF"
                } else {
                    "UNS"
                };
                format!("{tpi} TPI ({series})")
            })
            .collect()
    };
    let prefix = if !inch { format!("{} mm", d(st.pitch_value)) } else { format!("{} TPI", st.pitch_value as i64) };
    s.set_pitch_label(if inch { "5. Pitch (TPI)" } else { "5. Pitch (mm)" }.into());
    s.set_pitch_text(if !threaded { NOT_APPLICABLE_THREAD.to_string() } else { pitch_list.iter().find(|p| p.starts_with(&format!("{prefix} "))).cloned().unwrap_or(prefix) }.into());
    s.set_pitch_items(sv(pitch_list));
    let lengths = if inch { INCH_LENGTHS } else { METRIC_LENGTHS };
    s.set_length_text(length_label(inch, st.length_mm).into());
    s.set_length_items(sv(lengths.iter().map(|l| length_label(inch, *l))));

    // Customer L and b
    let threaded_shank = threaded && !ft.is_nut() && !ft.is_stud() && !poka_yoke::is_fully_threaded(ft);
    let unit_tag = if inch { "in" } else { "mm" };
    let to_mm = |v: f64| if inch { v * 25.4 } else { v };
    if let Some(v) = num(&lo.len_text) {
        if (to_mm(v) - st.length_mm).abs() > 1e-6 {
            lo.len_text.clear();
        }
    }
    if st.custom_thread_length_mm <= 0.0 {
        if num(&lo.b_text).is_some_and(|v| v > 0.0) {
            lo.b_text.clear();
        }
    } else if num(&lo.b_text).is_none_or(|v| (to_mm(v) - st.custom_thread_length_mm).abs() > 1e-6) {
        lo.b_text = inch_input(inch, st.custom_thread_length_mm);
    }
    let auto_b = applied.and_then(|a| a.thread_length_mm).unwrap_or_else(|| poka_yoke::thread_length_b(ft, unit, r.nominal_dia_mm, st.length_mm));
    set_text(&s.get_len_input(), &lo.len_text, |t| s.set_len_input(t));
    s.set_len_label(format!("Custom L ({unit_tag})").into());
    s.set_len_placeholder(inch_input(inch, st.length_mm).into());
    s.set_show_b(threaded_shank);
    set_text(&s.get_b_input(), &lo.b_text, |t| s.set_b_input(t));
    s.set_b_label(format!("Thread length b ({unit_tag})").into());
    s.set_b_placeholder(format!("auto {}", inch_input(inch, auto_b)).into());
    s.set_lengths_hint(
        if threaded_shank {
            format!(
                "Type the customer's L and b from the drawing. Leave b blank to use the {}.",
                if applied.and_then(|a| a.thread_length_mm).is_some() { "scanned drawing" } else { "standard rule" }
            )
        } else {
            "Type any length from the customer drawing, or pick one from the list.".to_string()
        }
        .into(),
    );

    // 7 – 8: property class and material, with their filter chips
    let graded = selection_filter::uses_property_class(ft);
    s.set_graded(graded);
    let class_groups = selection_filter::class_groups(ft);
    if !class_groups.contains(&lo.class_group) {
        lo.class_group = ClassGroup::ALL;
    }
    s.set_class_filters(sv(class_groups.iter().map(|g| g.label().to_string())));
    s.set_class_filters_on(bv(class_groups.iter().map(|g| *g == lo.class_group).collect()));
    let all_materials = st.materials();
    let groups = selection_filter::material_groups(&all_materials);
    let pc = st.property_class();
    let fits = format!("Fits {} only", pc.label().split(" (").next().unwrap_or(""));
    let mut alloy_filters: Vec<String> = groups.iter().map(|g| g.label().to_string()).collect();
    let mut alloy_on: Vec<bool> = groups.iter().map(|g| *g == lo.mat_group).collect();
    if graded {
        alloy_filters.push(fits);
        alloy_on.push(lo.mat_class_only);
    }
    s.set_alloy_filters(sv(alloy_filters));
    s.set_alloy_filters_on(bv(alloy_on));
    lo.valid_classes = selection_filter::property_classes(ft, unit, lo.class_group, "");
    s.set_class_label(if graded { format!("7. Property Class ({})", lo.valid_classes.len()) } else { "7. Property Class".into() }.into());
    s.set_class_text(if graded { pc.label() } else { NOT_APPLICABLE_WASHER }.into());
    s.set_class_items(if graded { sv(lo.valid_classes.iter().map(|c| c.label().to_string())) } else { sv([NOT_APPLICABLE_WASHER.to_string()]) });
    let filtered = selection_filter::materials(&all_materials, lo.mat_group, if graded { Some(pc) } else { None }, 10.0, lo.mat_class_only && graded, "");
    lo.filtered_materials = filtered.iter().map(|m| m.key.clone()).collect();
    let cur = st.material();
    s.set_material_text(format!("{} (k_m={})", cur.name, d(cur.km)).into());
    s.set_material_items(sv(filtered.iter().map(|m| format!("{} (k_m={})", m.name, d(m.km)))));

    // Mill certificate wire
    s.set_show_mill(!ft.is_washer());
    if st.mill_cert().is_none() && (num(&lo.cert_rm).is_some() || num(&lo.cert_hrb).is_some()) {
        lo.cert_rm.clear();
        lo.cert_hrb.clear();
    }
    set_text(&s.get_mill_rm(), &lo.cert_rm, |t| s.set_mill_rm(t));
    set_text(&s.get_mill_hrb(), &lo.cert_hrb, |t| s.set_mill_hrb(t));
    match &r.wire_check {
        Some(wc) => {
            let (icon, tone) = match wc.verdict {
                WireVerdict::HEADABLE => ("✅", 3),
                WireVerdict::SOFTER_THAN_RANGE => ("ℹ️", 1),
                WireVerdict::TOO_HARD => ("⛔", 5),
                _ => ("⚠️", 2),
            };
            s.set_mill_msg(format!("{icon} {}", wc.message).into());
            s.set_mill_tone(tone);
        }
        None => {
            s.set_mill_msg(format!("Headable range for {} (catalogue): {}", r.material.key, r.material.raw_material_sourcing_uts_mpa).into());
            s.set_mill_tone(6);
        }
    }

    // Drawing tensile band
    let tr = st.tensile_range();
    match &tr {
        None => {
            if num(&lo.rm_min).is_some() {
                lo.rm_min.clear();
                lo.rm_max.clear();
            }
        }
        Some(t) => {
            if num(&lo.rm_min) != Some(t.min_mpa) {
                lo.rm_min = (t.min_mpa as i64).to_string();
                lo.rm_max = (t.max_mpa as i64).to_string();
            }
        }
    }
    set_text(&s.get_rm_min(), &lo.rm_min, |t| s.set_rm_min(t));
    set_text(&s.get_rm_max(), &lo.rm_max, |t| s.set_rm_max(t));
    s.set_rm_msg(
        tr.as_ref()
            .map(|t| {
                format!(
                    "{} replaces the property class: loads, hardness {}–{} HRC and temper follow it.",
                    t.label(),
                    f(hardness_conversion::hrc_for(t.min_mpa), 0),
                    f(hardness_conversion::hrc_for(t.max_mpa), 0)
                )
            })
            .unwrap_or_default()
            .into(),
    );
    s.set_show_patch(threaded && !ft.is_nut());
    s.set_patch(st.thread_lock_patch);

    // 9 – 10: thread class, coating, batch
    lo.thread_classes = thread_class_catalog::get_options(unit, ft.is_nut()).to_vec();
    s.set_thread_class_text(if threaded { thread_class_catalog::get_label(&st.thread_class) } else { NOT_APPLICABLE_THREAD.into() }.into());
    s.set_thread_class_items(if threaded { sv(lo.thread_classes.iter().map(|c| thread_class_catalog::get_label(c))) } else { sv([NOT_APPLICABLE_THREAD.to_string()]) });
    s.set_coating_text(st.coating().label().into());
    s.set_coating_items(sv(CoatingType::VALUES.iter().map(|c| c.label().to_string())));
    if num(&s.get_batch()).map(|v| v as i32) != Some(st.batch_qty) {
        s.set_batch(st.batch_qty.to_string().into());
    }

    // Thread and shank lengths (bolts and screws)
    shank_card(&st, &mut lo, &s, r);

    // Pre-roll blank and the gauge
    let unthreaded = r.fastener_type.is_unthreaded();
    s.set_show_blank(!unthreaded);
    s.set_blank_badge(if r.is_internal_nut { "INTERNAL NUT TAP DRILL SIZING" } else { "AUTHORITATIVE PRE-ROLL BLANK" }.into());
    s.set_blank_title(if r.is_internal_nut { "Nut Boring / Tap Drill Dia (D_drill)" } else { "Optimised Blank Diameter (D_blank)" }.into());
    s.set_blank_value(format!("Ø{} mm", d(r.blank_target_dia)).into());
    let tc = r.thread_class.to_uppercase();
    s.set_blank_jroot(
        if tc.contains("MJ") || tc.contains("UNJ") {
            let (a, b) = thread_rolling_blank::controlled_root_delta_range(r.pitch_mm);
            format!("incl. +{} mm J-root blank correction ({}–{} over the R band)", f(thread_rolling_blank::controlled_root_delta_mid(r.pitch_mm), 3), f(a, 3), f(b, 3))
        } else {
            String::new()
        }
        .into(),
    );
    s.set_blank_sub(format!("{} • ±{} mm", r.thread_label, d(r.blank_tol_half)).into());
    s.set_blank_limits(model(vec![
        stat("UPPER LIMIT", format!("{} mm", d(r.blank_upper_limit)), "100% GO Free", 3),
        stat("TARGET NOMINAL", format!("{} mm", d(r.blank_target_dia)), "94% Crest Fill", 1),
        stat("LOWER LIMIT", format!("{} mm", d(r.blank_lower_limit)), "NO-GO ≤ 1.5 Turns", 5),
    ]));
    if lo.gauge_target != r.blank_target_dia {
        lo.gauge_target = r.blank_target_dia;
        lo.gauge_value = r.blank_target_dia;
        lo.gauge_text = d(r.blank_target_dia);
    }
    let span = (0.04f64).max(r.blank_tol_half * 2.4);
    s.set_gauge_min((r.blank_target_dia - span) as f32);
    s.set_gauge_max((r.blank_target_dia + span) as f32);
    gauge(&lo, &s, r);
    s.set_gauge_lo(format!("Min NO-GO: {}mm", d(r.blank_lower_limit)).into());
    s.set_gauge_nom(format!("Nominal: {}mm", d(r.blank_target_dia)).into());
    s.set_gauge_hi(format!("Max GO: {}mm", d(r.blank_upper_limit)).into());

    // Thread limits
    limits(&st, &mut lo, &s, r);

    // Part drawing
    s.set_bp_title(format!("2D CAD BLUEPRINT: {}", r.fastener_type.label().to_uppercase()).into());
    let dark = app.ui.global::<crate::Theme>().get_is_dark();
    let v = *lo.view.get_or_insert(super::blueprint::View2d { scale: 1.0, pan_x: 0.0, pan_y: 0.0, rotation: 0.0, bright: !dark });
    drop(lo);
    drop(st);
    let _ = v;
    render_drawing(app, r);
}

/// Draws the part (2D or 3D, whichever is shown) at the size Slint gave it, in device pixels.
pub fn render_drawing(app: &App, r: &FastenerCalculationResult) {
    let s = app.ui.global::<Sizing>();
    {
        // Sizes recorded by the canvases themselves (they can appear before the callbacks are connected)
        let mut lo = app.sizing.borrow_mut();
        if s.get_bp_w() > 1.0 {
            lo.bp_size = (s.get_bp_w(), s.get_bp_h());
        }
        if s.get_w3d() > 1.0 {
            lo.size_3d = (s.get_w3d(), s.get_h3d());
        }
    }
    let lo = app.sizing.borrow();
    let sf = app.ui.window().scale_factor();
    if let Some(v) = lo.view {
        s.set_bp_zoom_text(format!("{}%", (v.scale * 100.0).round() as i32).into());
        s.set_bp_angle(v.rotation);
        s.set_bp_bright(v.bright);
        if !s.get_view_3d() && lo.bp_size.0 > 1.0 {
            let (w, h) = ((lo.bp_size.0 * sf) as u32, (lo.bp_size.1 * sf) as u32);
            s.set_drawing(super::blueprint::draw_2d(r, w, h, &v).to_slint_image());
        }
    }
    if s.get_view_3d() && lo.size_3d.0 > 1.0 {
        let (w, h) = ((lo.size_3d.0 * sf) as u32, (lo.size_3d.1 * sf) as u32);
        s.set_drawing_3d(super::blueprint::draw_3d(r, w, h, lo.rot_x, lo.rot_y, lo.scale_3d).to_slint_image());
    }
}

fn redraw(app: &App) {
    if let Some(r) = app.result() {
        render_drawing(app, &r);
    }
}

fn set_text(current: &SharedString, want: &str, set: impl FnOnce(SharedString)) {
    if current.as_str() != want {
        set(want.into());
    }
}

fn gauge(lo: &Local, s: &Sizing, r: &FastenerCalculationResult) {
    let status = calculation::evaluate_shop_gauge(lo.gauge_value, r.blank_target_dia, r.blank_upper_limit, r.blank_lower_limit, r.blank_tol_half);
    let (tone, badge) = match status {
        GaugeStatus::IDEAL_PASS => (3, "IDEAL PASS (94% Fill)"),
        GaugeStatus::TIGHT_HIGH => (4, "TIGHT / HIGH"),
        GaugeStatus::LOOSE_LOW => (4, "LOOSE / LOW"),
        GaugeStatus::SCRAP_GO_BINDS => (5, "SCRAP (GO Gauge Binds)"),
        _ => (5, "SCRAP (NO-GO > 1.5 Turns)"),
    };
    s.set_gauge_tone(tone);
    s.set_gauge_badge(badge.into());
    let (mn, mx) = (s.get_gauge_min(), s.get_gauge_max());
    s.set_gauge_value((lo.gauge_value as f32).clamp(mn, mx));
    set_text(&s.get_gauge_text(), &lo.gauge_text, |t| s.set_gauge_text(t));
}

fn shank_card(st: &crate::state::AppState, lo: &mut Local, s: &Sizing, r: &FastenerCalculationResult) {
    let ft = st.fastener_type();
    let unit = st.unit();
    let inch = unit == UnitSystem::INCH;
    let show = selection_filter::has_thread(ft) && !ft.is_nut() && !ft.is_stud();
    s.set_show_shank_card(show);
    s.set_header_options(sv(HeaderChoice::VALUES.iter().map(|h| h.label().to_string())));
    s.set_header_choice(HeaderChoice::VALUES.iter().position(|h| *h == st.header_choice()).unwrap_or(0) as i32);
    match &r.heading_plan {
        Some(p) => {
            s.set_header_note(format!("→ {}: {}", p.machine_description(), p.route_reason).into());
            s.set_header_note_tone(if p.feasibility_issue.is_some() { 5 } else { 6 });
        }
        None => s.set_header_note("".into()),
    }
    if !show {
        return;
    }
    let length = st.length_mm;
    let d_mm = r.nominal_dia_mm;
    let pitch_mm = if !inch { st.pitch_value } else { 25.4 / st.pitch_value };
    let scan = st.applied_spec.as_ref();
    let custom_b = Some(st.custom_thread_length_mm).filter(|v| *v > 0.0);
    let b_min = custom_b.or(scan.and_then(|a| a.thread_length_mm)).unwrap_or_else(|| poka_yoke::thread_length_b(ft, unit, d_mm, length));
    let full_thread = poka_yoke::is_fully_threaded(ft) || b_min + 2.0 * pitch_mm >= length;
    let b_rule = if custom_b.is_some() {
        "customer value (typed)".to_string()
    } else if scan.and_then(|a| a.thread_length_mm).is_some() {
        "drawing (AI scan)".to_string()
    } else if inch && (ft == FastenerType::SHCS || ft == FastenerType::HEXALOBULAR_SCREW) {
        "2D + 1/2\" (ASME B18.3)".into()
    } else if inch {
        if length <= 152.4 { "2D + 1/4\" (L ≤ 6\")" } else { "2D + 1/2\" (L > 6\")" }.into()
    } else if ft == FastenerType::SHCS || ft == FastenerType::HEXALOBULAR_SCREW {
        "2d + 12 (ISO 4762)".into()
    } else if length <= 125.0 {
        "2d + 6 (L ≤ 125)".into()
    } else if length <= 200.0 {
        "2d + 12 (125 < L ≤ 200)".into()
    } else {
        "2d + 25 (L > 200)".into()
    };
    let mm = |v: f64| f(v, 1);
    s.set_shank_title(format!("THREAD & SHANK LENGTH (L = {} mm)", mm(length)).into());
    let mut a: Vec<Line> = Vec::new();
    let plan2 = r.heading_plan.as_ref();
    let two_blow = plan2.is_some_and(|p| p.route == HeaderRoute::TWO_BLOW);
    if let (true, Some(p)) = (two_blow, plan2) {
        a.push(line(format!("Wire Ø          : {} mm", f(p.slug_dia_mm, 2)), 1, 0));
        a.push(line(format!("Cut-off length  : {} mm", f(p.slug_length_mm, 2)), 1, 1));
        a.push(line(format!("Slug = finished : {} mm³ = {} g (formed head, no trim cheese)", f(p.slug_volume_mm3, 0), f(r.gross_weight_grams, 2)), 1, 0));
        for stn in p.stations.iter().skip(1) {
            a.push(line(format!("{}: {}", stn.title, stn.operation), 2, 0));
        }
    }
    let mut b: Vec<Line> = Vec::new();
    let mut show_flange = false;
    if full_thread {
        a.push(line(format!("Full thread: {} mm (no plain shank)", mm(length)), 1, 0));
        if !poka_yoke::is_fully_threaded(ft) {
            a.push(line("L ≤ b + 2P, so this length is made fully threaded (e.g. ISO 4017 instead of ISO 4014).", 2, 0));
        }
    } else {
        a.push(line(format!("Thread length b : min {}  max {} mm", mm(b_min), mm(b_min + 2.0 * pitch_mm)), 1, 0));
        a.push(line(format!("Plain shank     : min {}  max {} mm", mm(length - b_min - 2.0 * pitch_mm), mm(length - b_min)), 1, 0));
        a.push(line(format!("b = {b_rule} = {} mm min; max adds 2P ({} mm). Shank + thread = L.", mm(b_min), mm(2.0 * pitch_mm)), 2, 0));

        let is_flange = ft == FastenerType::FLANGE_BOLT;
        let head_model = bolt_forging::applies(ft);
        let density = st.material().density;
        let mf = &st.manual_flange;
        let flange = if is_flange {
            Some(bolt_forging::resolve_flange(
                d_mm,
                scan.and_then(|x| x.flange_dia_mm).or(mf.dc_for(d_mm)),
                scan.and_then(|x| x.head_height_mm).or(mf.k_for(d_mm)),
                scan.and_then(|x| x.head_across_flats_mm).or(mf.s_for(d_mm)),
                scan.and_then(|x| x.flange_thickness_mm).or(mf.c_for(d_mm)),
            ))
        } else {
            None
        };
        let forging = |bb: f64| {
            bolt_forging::compute(
                ft,
                unit,
                d_mm,
                pitch_mm,
                length,
                r.blank_target_dia,
                r.wire_dia_mm,
                if head_model { r.head_dimensions.as_ref() } else { None },
                density,
                Some(bb),
                scan.and_then(|x| x.shank_dia_mm),
                if is_flange { flange.as_ref().and_then(|g| g.s) } else { scan.and_then(|x| x.head_across_flats_mm) },
                if is_flange { flange.as_ref().and_then(|g| g.k) } else { scan.and_then(|x| x.head_height_mm) },
                flange.as_ref().and_then(|g| g.dc),
                flange.as_ref().and_then(|g| g.c),
            )
        };
        let f1 = forging(b_min);
        let f2 = forging(b_min + 2.0 * pitch_mm);
        let n = |v: f64| f(v, 2);
        if f1.shank_dia_mm > f1.blank_dia_mm && !two_blow {
            a.push(line(format!("BEFORE EXTRUSION (Ø{} → Ø{}, 15°/side)", n(f1.shank_dia_mm), f(f1.blank_dia_mm, 3)), 0, 0));
            a.push(line(format!("Cone length     : {} mm", n(f1.cone_length_mm)), 1, 0));
            a.push(line(format!("Stock to extrude: {} – {} mm", n(f1.stock_to_extrude_mm), n(f2.stock_to_extrude_mm)), 1, 0));
            a.push(line(format!("Length under head before extrusion: {} – {} mm", n(f1.length_under_head_before_mm), n(f2.length_under_head_before_mm)), 1, 0));
            a.push(line("Range is for b min → b + 2P. L_pre = (A_blank·b + V_cone) / A_shank.", 2, 0));
        }
        if head_model {
            a.push(line(if two_blow { "HEAD (formed in the punch on the 1-die 2-blow header: no trim)" } else { "HEAD STOCK & TRIM CHEESE" }, 0, 0));
            if is_flange {
                a.push(line("dc, k, s pre-filled from the drawing or DIN 6921 (1983, supplier tables). Enter flange thickness c from the drawing; the die progression uses these values.", 2, 0));
                show_flange = true;
            }
            if !two_blow {
                b.push(line(f1.head_note.clone(), 3, 0));
            }
            let dens = f1.density_g_per_mm3;
            if let (Some(fin), Some(ch), Some(hs), Some(c1), Some(c2), false) =
                (f1.finished_volume_mm3, f1.cheese_volume_mm3, f1.head_stock_mm, f1.cut_off_length_mm, f2.cut_off_length_mm, two_blow)
            {
                b.push(line(format!("Finished volume : {} mm³ = {} g", f(fin, 0), n(fin * dens)), 1, 0));
                b.push(line(format!("Slug (+ cheese) : {} mm³ = {} g", f(fin + ch, 0), n((fin + ch) * dens)), 1, 0));
                b.push(line(format!("Head stock      : {} mm of Ø{}", n(hs), n(f1.shank_dia_mm)), 1, 0));
                b.push(line(format!("Trim cheese     : {} mm³ = {} g", f(ch, 0), n(ch * dens)), 1, 0));
                b.push(line(format!("Cut-off length  : {} – {} mm", n(c1), n(c2)), 1, 1));
                b.push(line(format!("The die progression (HT & Forging) uses the b-min value: {} mm.", n(r.heading_plan.as_ref().map(|p| p.slug_length_mm).unwrap_or(0.0))), 2, 0));
            }
        }
    }
    s.set_shank_lines(model(a));
    s.set_shank_lines2(model(b));
    s.set_show_flange(show_flange);
    if show_flange {
        let mf = &st.manual_flange;
        set_text(&s.get_flange_dc(), &mf.dc, |t| s.set_flange_dc(t));
        set_text(&s.get_flange_k(), &mf.k, |t| s.set_flange_k(t));
        set_text(&s.get_flange_s(), &mf.s, |t| s.set_flange_s(t));
        set_text(&s.get_flange_c(), &mf.c, |t| s.set_flange_c(t));
    }

    // Aerospace grip check
    let grip = joint_grip::applies_to(ft);
    s.set_show_grip(grip);
    lo.grip_suggested = None;
    if grip {
        let len_t = |v: f64| if inch { format!("{}\" ({} mm)", f(v / 25.4, 3), f(v, 1)) } else { format!("{} mm", f(v, 1)) };
        s.set_grip_label(format!("Joint stack ({})", if inch { "in" } else { "mm" }).into());
        set_text(&s.get_grip_stack(), &lo.grip_text, |t| s.set_grip_stack(t));
        let mut lines = Vec::new();
        let mut set_txt = String::new();
        if let Some(stack) = num(&lo.grip_text).filter(|v| *v > 0.0).map(|v| if inch { v * 25.4 } else { v }) {
            let g = joint_grip::check(unit, length, b_min.min(length), 2.0 * pitch_mm, stack);
            lines.push(line(format!("Grip min (L − b − 2P): {}", len_t(g.grip_min_mm)), 1, 0));
            lines.push(line(format!("Joint stack         : {}", len_t(g.stack_mm)), 1, 0));
            let (tone, msg) = match g.status {
                GripStatus::THREADS_IN_JOINT => (5, format!("✗ Threads enter the joint by {}. Threads must not carry shear or bearing; use a longer grip.", len_t(g.threads_in_joint_mm()))),
                GripStatus::EXCESS_GRIP => (
                    2,
                    format!("⚠ Grip is {} longer than the stack. The nut would run onto the shank before clamping; add washers under the nut or use a shorter grip.", len_t(g.excess_mm())),
                ),
                _ => (3, format!("✓ The plain shank carries the whole stack. Take up the {} extra grip with a washer under the nut.", len_t(g.excess_mm()))),
            };
            lines.push(line(msg, 4, tone));
            if g.status != GripStatus::OK {
                set_txt = format!("Set L = {} (grip in {} steps + b + 2P)", len_t(g.suggested_length_mm), if inch { "1/16\"" } else { "1 mm" });
                lo.grip_suggested = Some(g.suggested_length_mm);
            }
        }
        s.set_grip_lines(model(lines));
        s.set_grip_set_text(set_txt.into());
    }
}

fn limits(st: &crate::state::AppState, lo: &mut Local, s: &Sizing, r: &FastenerCalculationResult) {
    let unthreaded = r.fastener_type.is_unthreaded();
    s.set_limits_badge(if unthreaded { "RIVET — NO THREAD" } else { "ISO 965 / ASME B1.1 / AS8879 LIMITS" }.into());
    s.set_limits_title(if unthreaded { "Head & shank geometry (thread limits not applicable)".to_string() } else { format!("Authoritative Thread Diameter Limits ({})", r.thread_class) }.into());
    s.set_threaded(!unthreaded);
    let t3 = |a_cap: &str, a: String, a_tone: i32, b_cap: &str, b: String, b_tone: i32, c_cap: &str, c: String, c_tone: i32| Triple3 {
        a_cap: a_cap.into(),
        a: a.into(),
        a_tone,
        b_cap: b_cap.into(),
        b: b.into(),
        b_tone,
        c_cap: c_cap.into(),
        c: c.into(),
        c_tone,
    };
    if !unthreaded {
        s.set_major_title(if r.is_internal_nut { "MAJOR DIAMETER (D)" } else { "MAJOR DIAMETER (d)" }.into());
        s.set_major_dev(format!("es/EI: {}{} mm", if r.fundamental_deviation_mm >= 0.0 { "+" } else { "" }, d(r.fundamental_deviation_mm)).into());
        s.set_major(t3("MIN", format!("Ø{} mm", d(r.major_dia_min)), 0, "MEAN", format!("Ø{} mm", d(r.major_dia_mean)), 1, "MAX", format!("Ø{} mm", d(r.major_dia_max)), 0));
        s.set_pitch_title(if r.is_internal_nut { "PITCH DIAMETER (D2) • 62% SWEET-SPOT" } else { "PITCH DIAMETER (d2) • 38% SWEET-SPOT" }.into());
        s.set_pitch_tol(format!("Tol: {} µm", ((r.pitch_dia_max - r.pitch_dia_min) * 1000.0) as i64).into());
        s.set_pitchd(t3("MIN (NO-GO)", format!("Ø{} mm", d(r.pitch_dia_min)), 5, "SWEET-SPOT", format!("Ø{} mm", d(r.pitch_dia_sweet)), 1, "MAX (GO)", format!("Ø{} mm", d(r.pitch_dia_max)), 3));
        s.set_minor_title(if r.is_internal_nut { "MINOR DIAMETER / TAP DRILL BORE (D1)" } else { "MINOR ROOT DIAMETER (d1 / d3)" }.into());
        s.set_minor_root(match (r.root_radius_min_mm, r.root_radius_max_mm) {
            (Some(a), Some(b)) => format!("Root: R{}–R{} mm", d(a), d(b)).into(),
            (Some(a), None) => format!("Root: R{}–Rnull mm", d(a)).into(),
            _ => "".into(),
        });
        s.set_minor_before(t3(
            "MIN",
            format!("Ø{} mm", d(r.minor_dia_min)),
            0,
            "SWEET SPOT",
            format!("Ø{} mm", f((r.minor_dia_min + r.minor_dia_max) / 2.0, 3)),
            7,
            "MAX",
            format!("Ø{} mm", d(r.minor_dia_max)),
            0,
        ));
        let growth = r.coating.thickness_max_um() * 2.0 / 1000.0;
        let ext = !r.is_internal_nut;
        if growth > 0.001 {
            s.set_plating_title(format!("AFTER PLATING ({} +{}µm ×2 flanks)", r.coating.code(), f(r.coating.thickness_max_um(), 0)).into());
            let (pmin, pmax) = if ext { (r.minor_dia_min + growth, r.minor_dia_max + growth) } else { (r.minor_dia_min - growth, r.minor_dia_max - growth) };
            s.set_minor_after(t3(
                "MIN",
                format!("Ø{} mm", f(pmin, 3)),
                8,
                "GROWTH",
                format!("{}{} µm", if ext { "+" } else { "-" }, f(growth * 1000.0, 1)),
                8,
                "MAX",
                format!("Ø{} mm", f(pmax, 3)),
                8,
            ));
        } else {
            s.set_plating_title("".into());
        }
        s.set_comp_title(format!("PLATING COMPENSATION ({})", r.coating.code()).into());
        s.set_comp_text(r.coating_spec_text.clone().into());
        s.set_comp_value(format!("-{} µm (4×t)", d(r.pre_plate_pitch_allowance_um)).into());
    }
    match &r.head_dimensions {
        Some(hd) => {
            s.set_show_dims(true);
            s.set_dims_title(format!("NOMINAL DIMENSIONS ({})", hd.source).into());
            s.set_dims(model(vec![
                // Rounded to 0.01 mm first: table interpolation leaves values like 9.200000000000001
                kv("S (AF)", format!("{} mm", d(round2(hd.across_flats_s))), 0),
                kv("k (Head)", format!("{} mm", d(round2(hd.head_height_k))), 0),
                kv("m (Nut)", format!("{} mm", d(round2(hd.nut_height_m))), 0),
                kv("dw (Brg)", format!("{} mm", d(round2(hd.bearing_dia_dw))), 0),
            ]));
            s.set_dims_interpolated(!hd.is_table);
        }
        None => s.set_show_dims(false),
    }
    let part_g = r.part_volume_mm3() / 1000.0 * r.material.density;
    s.set_volumes(model(vec![
        stat("HEAD", format!("{} mm³", fg(r.head_volume_mm3(), 0)), format!("{} g", fg(r.head_weight_grams(), 2)), 0),
        stat("SHANK + THREAD", format!("{} mm³", fg(r.shank_volume_mm3(), 0)), format!("{} g", fg(r.shank_weight_grams(), 2)), 0),
        stat("TOTAL PART", format!("{} mm³", fg(r.part_volume_mm3(), 0)), format!("{} g", fg(part_g, 2)), 1),
    ]));
    let ft = st.fastener_type();
    s.set_volume_note(
        if ft.is_nut() || ft.is_washer() {
            "A nut / washer is formed entirely above the die face, so the head volume is the whole part."
        } else {
            "Head volume is the stock gathered above the die face (it sets the upset L/D); head + shank = total."
        }
        .into(),
    );

    // Raw material for the run, across the diameters this shop stocks
    let suggested = raw_material::suggested_diameters(r.blank_target_dia, r.wire_dia_mm);
    if lo.raw_dias_wire != r.wire_dia_mm {
        lo.raw_dias_wire = r.wire_dia_mm;
        lo.raw_dias = suggested.iter().map(|v| trim_zeros(*v)).collect::<Vec<_>>().join(", ");
    }
    let parsed = raw_material::parse_diameters(&lo.raw_dias);
    let dias = if parsed.is_empty() { suggested } else { parsed };
    let gross_vol = if r.material.density > 0.0 { r.gross_weight_grams / r.material.density * 1000.0 } else { 0.0 };
    let plan = raw_material::plan(gross_vol, r.material.density, st.batch_qty, &dias, r.head_volume_mm3(), None, Some(r.blank_target_dia));
    s.set_show_raw(plan.is_some());
    if let Some(plan) = plan {
        let coil = num(&lo.coil_kg).unwrap_or(0.0);
        set_text(&s.get_raw_dias(), &lo.raw_dias, |t| s.set_raw_dias(t));
        set_text(&s.get_raw_coil(), &lo.coil_kg, |t| s.set_raw_coil(t));
        s.set_raw_title(format!("RAW MATERIAL FOR {} PIECES", gi(st.batch_qty as i64)).into());
        s.set_raw_stats(model(vec![
            stat("TOTAL WEIGHT", format!("{} kg", fg(plan.batch_weight_kg, 1)), "", 1),
            stat("PER PIECE", format!("{} g", fg(plan.gross_weight_per_piece_g, 2)), "", 0),
            stat("PIECES / TONNE", gi(plan.pieces_per_tonne as i64), "", 0),
        ]));
        let best = plan.recommended().map(|o| o.wire_dia_mm);
        let rows = plan
            .options
            .iter()
            .map(|o| {
                let is_best = Some(o.wire_dia_mm) == best;
                let mut detail: Vec<String> = Vec::new();
                if let Some(role) = &o.role {
                    detail.push(role.clone());
                }
                if let (Some(b), Some(ld)) = (o.blows, o.upset_ld) {
                    detail.push(format!("L/D {} → {b} blow{}", f(ld, 2), if b > 1 { "s" } else { "" }));
                }
                detail.push(format!("die bore Ø{} (+{} clearance)", f(o.first_die_bore_mm, 2), f(o.first_die_bore_mm - o.wire_dia_mm, 3)));
                WireRow {
                    dia: format!("{}{}", trim_zeros(o.wire_dia_mm), if is_best { " *" } else { "" }).into(),
                    cutoff: f(o.cut_off_length_mm, 1).into(),
                    kgm: f(o.kg_per_metre, 3).into(),
                    length: format!("{} m", fg(o.batch_length_m, 0)).into(),
                    coils: if coil > 0.0 { raw_material::coils_needed(o.batch_weight_kg, coil).to_string() } else { "-".into() }.into(),
                    detail: detail.join(" · ").into(),
                    cautions: sv(o.cautions.clone()),
                    best: is_best,
                    feasible: o.feasible(),
                }
            })
            .collect();
        s.set_raw_rows(model(rows));
        s.set_raw_note(
            "The weight of a run does not change with the wire Ø -- the part volume is fixed. Only the length changes, and with it the cut-off and the number of blows. * marks the shortest workable cut-off. Gross weight carries the 4 % process allowance. Stage clearance runs 0.02 mm on small work to 0.09 mm on large, scaled by diameter."
                .into(),
        );
    }
    s.set_bottom_stats(model(vec![
        stat("Net/Gross Wt", format!("{}g / {}g", d(r.net_weight_grams), d(r.gross_weight_grams)), "", 0),
        stat("Cut Slug L0", format!("{} mm", d(r.cut_off_length_mm)), "", 0),
        stat("Upset L/D", d(r.upset_ld_ratio), "", 2),
    ]));
    let part = r.fastener_type;
    let target_uts = if part.is_washer() {
        format!("{} MPa (Min)", r.material.post_forging_target_uts_mpa as i64)
    } else {
        format!("{} MPa (Min)  •  Yield: {} MPa", r.post_forging_target_uts_mpa as i64, r.yield_strength_mpa as i64)
    };
    let target_hardness = if part.is_washer() {
        r.material.heat_treatment_spec.target_hardness_hrc.clone()
    } else if let (true, Some(pc)) = (part.is_nut(), r.property_class) {
        if poka_yoke::is_commercial_class(pc) {
            let ng = poka_yoke::nut_class_for(pc);
            if ng.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                format!("Per nut class {ng} (ISO 898-2)")
            } else {
                format!("Per nut grade: {ng}")
            }
        } else {
            r.heat_treatment_spec.target_hardness_hrc.clone()
        }
    } else {
        r.heat_treatment_spec.target_hardness_hrc.clone()
    };
    s.set_sourcing(model(vec![
        kv("Raw Sourcing Wire UTS:", r.raw_material_sourcing_uts.clone(), 2),
        kv(if part.is_nut() { "Mating Bolt Min UTS:" } else { "Finished Fastener Target UTS:" }, target_uts, 3),
        kv("Target Hardness (HRC / HRB):", target_hardness, 3),
        kv(
            "Tensile Proof Load / Break:",
            format!("Fp: {} kN  •  Fm: {} kN (UTS: {} MPa)", d(r.proof_load_kn), d(r.tensile_breaking_load_kn), r.post_forging_target_uts_mpa as i64),
            3,
        ),
    ]));
}

/// A pick from one of the Sizing dropdowns. Returns false when the key is not a Sizing one.
pub fn on_pick(app: &App, key: &str, idx: usize) -> bool {
    if !key.starts_with("sz.") {
        return false;
    }
    let lo = app.sizing.borrow();
    let mut st = app.state.borrow_mut();
    let unit = st.unit();
    let ft = st.fastener_type();
    let threaded = selection_filter::has_thread(ft);
    match key {
        "sz.type" => {
            let Some(&t) = lo.visible_types.get(idx) else { return true };
            st.fastener_type = t.name().into();
            st.wire_dia_mm = 0.0;
            st.applied_spec = None;
            st.custom_thread_length_mm = 0.0;
            let std = poka_yoke::default_standard(t, unit);
            st.standard = std.name().into();
            st.thread_class = selection_filter::thread_classes(unit, t, std).first().copied().unwrap_or("6g").into();
        }
        "sz.unit" => {
            let Some(&u) = UnitSystem::VALUES.get(idx) else { return true };
            st.unit_system = u.name().into();
            st.size_index = catalog::default_size_index(u);
            st.wire_dia_mm = 0.0;
            st.pitch_value = if u == UnitSystem::METRIC { 1.5 } else { 16.0 };
            st.length_mm = if u == UnitSystem::METRIC { 60.0 } else { 50.8 };
            st.custom_thread_length_mm = 0.0;
            let std = poka_yoke::default_standard(ft, u);
            st.standard = std.name().into();
            st.thread_class = selection_filter::thread_classes(u, ft, std).first().copied().unwrap_or("6g").into();
            st.applied_spec = None;
        }
        "sz.standard" => {
            if let Some(p) = ProductStandard::VALUES.get(idx) {
                st.standard = p.name().into();
                st.applied_spec = None;
            }
        }
        "sz.size" => {
            st.size_index = idx;
            st.wire_dia_mm = 0.0;
            st.custom_thread_length_mm = 0.0;
            st.pitch_value = if unit == UnitSystem::METRIC {
                METRIC_SIZES.get(idx).unwrap_or(&METRIC_SIZES[catalog::default_size_index(UnitSystem::METRIC)]).pitches[0]
            } else {
                INCH_SIZES.get(idx).unwrap_or(&INCH_SIZES[catalog::default_size_index(UnitSystem::INCH)]).tpis[0] as f64
            };
            st.applied_spec = None;
        }
        "sz.pitch" => {
            if threaded {
                if unit == UnitSystem::METRIC {
                    let m = METRIC_SIZES.get(st.size_index).unwrap_or(&METRIC_SIZES[catalog::default_size_index(UnitSystem::METRIC)]);
                    if let Some(p) = m.pitches.get(idx) {
                        st.pitch_value = *p;
                    }
                } else {
                    let z = INCH_SIZES.get(st.size_index).unwrap_or(&INCH_SIZES[catalog::default_size_index(UnitSystem::INCH)]);
                    if let Some(t) = z.tpis.get(idx) {
                        st.pitch_value = *t as f64;
                    }
                }
                st.applied_spec = None;
            }
        }
        "sz.length" => {
            let lengths = if unit == UnitSystem::INCH { INCH_LENGTHS } else { METRIC_LENGTHS };
            if let Some(l) = lengths.get(idx) {
                st.length_mm = *l;
            }
        }
        "sz.class" => {
            if selection_filter::uses_property_class(ft) {
                if let Some(pc) = lo.valid_classes.get(idx) {
                    st.prop_class = pc.name().into();
                    st.applied_spec = None;
                }
            }
        }
        "sz.material" => {
            if let Some(k) = lo.filtered_materials.get(idx) {
                st.material_key = k.clone();
                st.applied_spec = None;
            }
        }
        "sz.threadclass" => {
            if threaded {
                if let Some(c) = lo.thread_classes.get(idx) {
                    st.thread_class = (*c).into();
                    st.applied_spec = None;
                }
            }
        }
        "sz.coating" => {
            if let Some(c) = CoatingType::VALUES.get(idx) {
                st.coating = c.name().into();
            }
        }
        _ => return true,
    }
    drop(st);
    drop(lo);
    app.changed();
    true
}

/// Connects the Sizing screen's callbacks.
pub fn wire(app: &std::rc::Rc<App>) {
    let s = app.ui.global::<Sizing>();
    macro_rules! on {
        ($setter:ident, |$app:ident $(, $arg:ident : $t:ty)*| $body:block) => {{
            let me = std::rc::Rc::downgrade(app);
            s.$setter(move |$($arg: $t),*| {
                if let Some($app) = me.upgrade() $body
            });
        }};
    }
    on!(on_type_filter, |app, i: i32| {
        app.sizing.borrow_mut().type_category = i as usize;
        app.refresh();
    });
    on!(on_class_filter, |app, i: i32| {
        let ft = app.state.borrow().fastener_type();
        if let Some(g) = selection_filter::class_groups(ft).get(i as usize) {
            app.sizing.borrow_mut().class_group = *g;
        }
        app.refresh();
    });
    on!(on_alloy_filter, |app, i: i32| {
        let groups = selection_filter::material_groups(&app.state.borrow().materials());
        {
            let mut lo = app.sizing.borrow_mut();
            match groups.get(i as usize) {
                Some(g) => {
                    lo.mat_class_only = false;
                    lo.mat_group = *g;
                }
                None => lo.mat_class_only = !lo.mat_class_only,
            }
        }
        app.refresh();
    });
    on!(on_clear_scan, |app| {
        app.state.borrow_mut().applied_spec = None;
        app.changed();
    });
    on!(on_len_edited, |app, t: SharedString| {
        app.sizing.borrow_mut().len_text = t.to_string();
        let inch = app.state.borrow().unit() == UnitSystem::INCH;
        if let Some(v) = num(&t) {
            let mm = if inch { v * 25.4 } else { v };
            if v > 0.0 && mm <= 2000.0 {
                app.state.borrow_mut().length_mm = mm;
                app.changed();
            }
        }
    });
    on!(on_b_edited, |app, t: SharedString| {
        app.sizing.borrow_mut().b_text = t.to_string();
        let inch = app.state.borrow().unit() == UnitSystem::INCH;
        let v = num(&t).filter(|v| *v > 0.0).map(|v| if inch { v * 25.4 } else { v });
        app.state.borrow_mut().custom_thread_length_mm = v.unwrap_or(0.0);
        app.changed();
    });
    on!(on_mill_edited, |app| {
        let s = app.ui.global::<Sizing>();
        let (rm, hrb) = (s.get_mill_rm().to_string(), s.get_mill_hrb().to_string());
        {
            let mut lo = app.sizing.borrow_mut();
            lo.cert_rm = rm.clone();
            lo.cert_hrb = hrb.clone();
        }
        let mut st = app.state.borrow_mut();
        st.mill_cert_rm_mpa = num(&rm).unwrap_or(0.0);
        st.mill_cert_hrb = num(&hrb).unwrap_or(0.0);
        drop(st);
        app.changed();
    });
    on!(on_rm_edited, |app| {
        let s = app.ui.global::<Sizing>();
        let (a, b) = (s.get_rm_min().to_string(), s.get_rm_max().to_string());
        {
            let mut lo = app.sizing.borrow_mut();
            lo.rm_min = a.clone();
            lo.rm_max = b.clone();
        }
        let mn = num(&a).filter(|v| *v >= 200.0);
        let tr = aerofast_engine::tensile::TensileRange::of(mn, num(&b));
        let mut st = app.state.borrow_mut();
        st.tensile_min_mpa = tr.as_ref().map(|t| t.min_mpa).unwrap_or(0.0);
        st.tensile_max_mpa = tr.as_ref().map(|t| t.max_mpa).unwrap_or(0.0);
        drop(st);
        app.changed();
    });
    on!(on_patch_toggled, |app, v: bool| {
        app.state.borrow_mut().thread_lock_patch = v;
        app.changed();
    });
    on!(on_batch_edited, |app, t: SharedString| {
        if let Ok(q) = t.trim().parse::<i32>() {
            if q > 0 {
                app.state.borrow_mut().batch_qty = q;
                app.changed();
            }
        }
    });
    on!(on_header_chosen, |app, i: i32| {
        if let Some(h) = HeaderChoice::VALUES.get(i as usize) {
            app.state.borrow_mut().header_choice = h.name().into();
            app.changed();
        }
    });
    on!(on_flange_edited, |app| {
        let s = app.ui.global::<Sizing>();
        {
            let mut st = app.state.borrow_mut();
            st.manual_flange.dc = s.get_flange_dc().to_string();
            st.manual_flange.k = s.get_flange_k().to_string();
            st.manual_flange.s = s.get_flange_s().to_string();
            st.manual_flange.c = s.get_flange_c().to_string();
        }
        app.changed();
    });
    on!(on_grip_edited, |app, t: SharedString| {
        app.sizing.borrow_mut().grip_text = t.to_string();
        app.refresh();
    });
    on!(on_grip_set, |app| {
        let sug = app.sizing.borrow().grip_suggested;
        if let Some(l) = sug {
            app.state.borrow_mut().length_mm = l;
            app.changed();
        }
    });
    on!(on_raw_edited, |app| {
        let s = app.ui.global::<Sizing>();
        {
            let mut lo = app.sizing.borrow_mut();
            lo.raw_dias = s.get_raw_dias().to_string();
            lo.coil_kg = s.get_raw_coil().chars().filter(|c| c.is_ascii_digit()).take(5).collect();
        }
        app.refresh();
    });
    on!(on_gauge_moved, |app, v: f32| {
        {
            let mut lo = app.sizing.borrow_mut();
            lo.gauge_value = v as f64;
            lo.gauge_text = d(((v as f64) * 1000.0).round() / 1000.0);
        }
        if let Some(r) = app.result() {
            gauge(&app.sizing.borrow(), &app.ui.global::<Sizing>(), &r);
        }
    });
    on!(on_gauge_typed, |app, t: SharedString| {
        {
            let mut lo = app.sizing.borrow_mut();
            lo.gauge_text = t.to_string();
            if let Some(v) = num(&t) {
                lo.gauge_value = v;
            }
        }
        if let Some(r) = app.result() {
            gauge(&app.sizing.borrow(), &app.ui.global::<Sizing>(), &r);
        }
    });
    on!(on_add_alloy, |app| {
        super::catalog::open(&app);
    });
    on!(on_view_changed, |app| {
        redraw(&app);
    });
    on!(on_bp_size, |app, w: f32, h: f32| {
        app.sizing.borrow_mut().bp_size = (w, h);
        redraw(&app);
    });
    on!(on_size_3d, |app, w: f32, h: f32| {
        app.sizing.borrow_mut().size_3d = (w, h);
        redraw(&app);
    });
    on!(on_bp_zoom, |app, dir: i32| {
        if let Some(v) = app.sizing.borrow_mut().view.as_mut() {
            v.scale = (v.scale + 0.25 * dir as f32).clamp(0.4, 4.0);
        }
        redraw(&app);
    });
    on!(on_bp_rotate90, |app| {
        if let Some(v) = app.sizing.borrow_mut().view.as_mut() {
            v.rotation = (((v.rotation / 90.0).round() * 90.0 + 90.0) % 360.0).max(0.0);
        }
        redraw(&app);
    });
    on!(on_bp_paper, |app| {
        if let Some(v) = app.sizing.borrow_mut().view.as_mut() {
            v.bright = !v.bright;
        }
        redraw(&app);
    });
    on!(on_bp_reset, |app| {
        if let Some(v) = app.sizing.borrow_mut().view.as_mut() {
            v.scale = 1.0;
            v.pan_x = 0.0;
            v.pan_y = 0.0;
            v.rotation = 0.0;
        }
        redraw(&app);
    });
    on!(on_bp_angle_changed, |app, a: f32| {
        if let Some(v) = app.sizing.borrow_mut().view.as_mut() {
            v.rotation = a;
        }
        redraw(&app);
    });
    on!(on_bp_pan, |app, dx: f32, dy: f32| {
        let sf = app.ui.window().scale_factor();
        if let Some(v) = app.sizing.borrow_mut().view.as_mut() {
            v.pan_x += dx * sf;
            v.pan_y += dy * sf;
        }
        redraw(&app);
    });
    on!(on_bp_pinch, |app, z: f32| {
        if let Some(v) = app.sizing.borrow_mut().view.as_mut() {
            v.scale = (v.scale * z).clamp(0.3, 5.0);
        }
        redraw(&app);
    });
    on!(on_drag_3d, |app, dx: f32, dy: f32| {
        let sf = app.ui.window().scale_factor();
        {
            let mut lo = app.sizing.borrow_mut();
            lo.rot_y += dx * sf * 0.4;
            lo.rot_x = (lo.rot_x - dy * sf * 0.4).clamp(-85.0, 85.0);
        }
        redraw(&app);
    });
    on!(on_pinch_3d, |app, z: f32| {
        {
            let mut lo = app.sizing.borrow_mut();
            lo.scale_3d = (lo.scale_3d * z).clamp(0.5, 2.5);
        }
        redraw(&app);
    });
    on!(on_export_dxf, |app| {
        if let Some(r) = app.result() {
            crate::reports::share_dxf(&app, &r);
        }
    });
    on!(on_export_report, |app| {
        if let Some(r) = app.result() {
            crate::reports::share_inspection(&app, &r);
        }
    });
    on!(on_copy_spec, |app| {
        if let Some(r) = app.result() {
            let spec = format!(
                "{} × {}mm ({}) | Blank: Ø{}mm (GO: {}, NO-GO: {}) | Sweet-Spot: Ø{}mm",
                r.thread_label,
                r.length_mm as i64,
                r.material.name,
                d(r.blank_target_dia),
                d(r.blank_upper_limit),
                d(r.blank_lower_limit),
                d(r.pitch_dia_sweet)
            );
            crate::platform::copy_text("Spec", &spec);
            app.toast("Copied Shop Spec to Clipboard!");
        }
    });
}
