//! Tab 8, Quality systems for the current part.

use crate::draw::{Canvas, Rgba};
use crate::fmt::{d, f, num};
use crate::{App, CheckItem, CheckPhase, Kv, PpapEl, QCardV, Quality, Theme};
use aerofast_engine::calculation::FastenerCalculationResult;
use aerofast_engine::quality;
use aerofast_engine::{production_report, UnitSystem};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::collections::BTreeSet;
use std::rc::Rc;

#[derive(Default)]
pub struct Local {
    apqp_done: BTreeSet<String>,
    triggers: BTreeSet<usize>,
    torque_for: Option<String>,
    loaded: bool,
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}
fn kv(k: &str, v: impl Into<String>, tone: i32) -> Kv {
    Kv { k: k.into(), v: v.into().into(), tone }
}
fn card(header: &str, title: &str, tone: i32, rows: Vec<Kv>, note: &str, bullets: Vec<String>) -> QCardV {
    QCardV {
        header: header.into(),
        title: title.into(),
        tone,
        rows: model(rows),
        note: note.into(),
        bullets: model(bullets.into_iter().map(SharedString::from).collect()),
    }
}
fn n(s: SharedString) -> Option<f64> {
    num(&s.replace(',', "."))
}
fn trimmed(v: f64, dp: usize) -> String {
    f(v, dp).trim_end_matches('0').trim_end_matches('.').to_string()
}

fn control_plan_text(r: &FastenerCalculationResult, rows: &[quality::ControlPlanRow]) -> String {
    let mut s = format!(
        "CONTROL PLAN (production)\n{}  {} x {} mm  {}  {}\n★ = special characteristic (apply your customer's symbol)\n\n",
        r.fastener_type.label(),
        r.thread_label,
        f(r.length_mm, 1),
        r.material.key,
        r.coating.label()
    );
    for row in rows {
        s += &format!(
            "{} | {}{} ({})\n   Spec: {}\n   Method: {}\n   Sample / frequency: {}\n   Control: {}\n   Reaction: {}\n",
            row.step,
            if row.special { "★ " } else { "" },
            row.characteristic,
            if row.is_product { "product" } else { "process" },
            row.spec,
            row.method,
            row.sampling,
            row.control,
            row.reaction
        );
    }
    s
}

pub fn refresh(app: &App, r: &FastenerCalculationResult) {
    let q = app.ui.global::<Quality>();
    let mut lo = app.quality.borrow_mut();
    let st = app.state.borrow();
    if !lo.loaded {
        lo.loaded = true;
        q.set_csr(st.quality.csr.clone().into());
        q.set_part_no(st.quality.part_no.clone().into());
        q.set_rev(st.quality.rev.clone().into());
        q.set_customer(st.quality.customer.clone().into());
    }
    // Torque inputs start from the part each time the part changes
    let key = format!("{}|{}|{}", r.thread_label, r.material.key, r.yield_strength_mpa);
    if lo.torque_for.as_deref() != Some(&key) {
        lo.torque_for = Some(key);
        q.set_t_d(trimmed(r.nominal_dia_mm, 3).into());
        q.set_t_p(trimmed(r.pitch_mm, 4).into());
        q.set_t_rp(f(r.yield_strength_mpa, 0).into());
        q.set_t_dw(r.head_dimensions.as_ref().map(|h| f(h.bearing_dia_dw, 2)).unwrap_or_default().into());
        q.set_t_dh(quality::clearance_hole_medium(r.nominal_dia_mm).map(|v| f(v, 1)).unwrap_or_default().into());
    }
    q.set_part(format!("{} × {} mm  •  {}", r.thread_label, f(r.length_mm, 1), r.fastener_type.label()).into());
    let sec = q.get_section();
    let mut intro = String::new();
    let mut cards: Vec<QCardV> = Vec::new();
    let mut after: Vec<QCardV> = Vec::new();
    q.set_cap_cards(model(vec![]));
    q.set_show_histogram(false);
    q.set_cap_note("".into());
    match sec {
        0 => {
            intro = "Built from this part's process route, tolerances and tests. ★ marks characteristics customers usually flag as special; use your customer's symbol. Sample sizes and frequencies are your plant's decision (PFMEA / customer).".into();
            let mut step = String::new();
            for row in quality::control_plan(r) {
                let header = if row.step != step {
                    step = row.step.clone();
                    step.to_uppercase()
                } else {
                    String::new()
                };
                cards.push(card(
                    &header,
                    &format!("{}{}", if row.special { "★ " } else { "" }, row.characteristic),
                    if row.special { 5 } else { 1 },
                    vec![
                        kv(if row.is_product { "Product spec" } else { "Process spec" }, row.spec.clone(), 0),
                        kv("Method", row.method.clone(), 0),
                        kv("Sample / freq.", row.sampling.clone(), 0),
                        kv("Control", row.control.clone(), 0),
                        kv("Reaction plan", row.reaction.clone(), 0),
                    ],
                    "",
                    vec![],
                ));
            }
        }
        1 => {
            intro = "AIAG APQP phases and outputs, filled in for this part. Tick items as your team completes them (ticks are not saved).".into();
            let phases = quality::apqp(r)
                .into_iter()
                .map(|ph| CheckPhase {
                    title: ph.title.clone().into(),
                    items: model(
                        ph.items
                            .iter()
                            .map(|(i, dt)| {
                                let key = format!("{}{}", ph.title, i);
                                CheckItem { done: lo.apqp_done.contains(&key), key: key.into(), title: i.clone().into(), detail: dt.clone().into() }
                            })
                            .collect(),
                    ),
                })
                .collect();
            q.set_apqp(model(phases));
        }
        2 => {
            let level = q.get_level().clamp(1, 5);
            q.set_level_note(
                match level {
                    1 => "Level 1: warrant only (and appearance report if applicable).",
                    2 => "Level 2: warrant with product samples and limited supporting data.",
                    3 => "Level 3: warrant with product samples and complete supporting data (the usual default).",
                    4 => "Level 4: warrant and other requirements as defined by the customer.",
                    _ => "Level 5: warrant with samples and complete data, reviewed at the supplier's plant.",
                }
                .into(),
            );
            q.set_elements(model(
                quality::ppap_elements(r)
                    .iter()
                    .map(|e| PpapEl {
                        code: e.levels.split(' ').nth(level as usize - 1).unwrap_or("").into(),
                        name: format!("{}. {}", e.no, e.name).into(),
                        detail: e.for_this_part.clone().into(),
                    })
                    .collect(),
            ));
            q.set_reasons(model(quality::PSW_REASONS.iter().map(|s| SharedString::from(*s)).collect()));
        }
        3 => {
            let values = quality::parse_values(&q.get_data());
            let (lsl, usl) = (n(q.get_lsl()), n(q.get_usl()));
            match quality::capability(&values, lsl, usl) {
                None => q.set_cap_note("Enter at least 2 measurements.".into()),
                Some(c) => {
                    let grade = |v: Option<f64>| match v {
                        None => 0,
                        Some(x) if x >= 1.67 => 3,
                        Some(x) if x >= 1.33 => 8,
                        _ => 5,
                    };
                    let opt = |v: Option<f64>, none: &str| v.map(|x| f(x, 2)).unwrap_or_else(|| none.to_string());
                    q.set_cap_cards(model(vec![card(
                        "",
                        &format!("Results (n = {})", c.n),
                        0,
                        vec![
                            kv("Mean", f(c.mean, 4), 0),
                            kv("Min / max", format!("{} / {}", f(c.min, 4), f(c.max, 4)), 0),
                            kv("σ within (MR̄ / 1.128)", f(c.sigma_within, 5), 0),
                            kv("σ overall (n − 1)", f(c.sigma_overall, 5), 0),
                            kv("Cp", opt(c.cp, "needs both limits"), 0),
                            kv("Cpk", opt(c.cpk, "–"), grade(c.cpk)),
                            kv("Pp", opt(c.pp, "needs both limits"), 0),
                            kv("Ppk", opt(c.ppk, "–"), grade(c.ppk)),
                            kv("Expected out of spec", format!("{} PPM (normal model)", f(c.ppm_outside, 0)), 0),
                            kv("Measured out of spec", format!("{} of {}", c.out_of_spec_count, c.n), if c.out_of_spec_count > 0 { 5 } else { 0 }),
                        ],
                        "PPAP initial study: Ppk > 1.67 acceptable, 1.33–1.67 may be acceptable, < 1.33 not acceptable. Cp/Cpk assume a stable process: check the data on a control chart first. At least 25 subgroups / 100 readings are usual for a study.",
                        vec![],
                    )]));
                    if let Some(img) = histogram(app, &values, lsl, usl) {
                        q.set_histogram(img);
                        q.set_show_histogram(true);
                    }
                }
            }
        }
        4 => {
            q.set_t_intro(
                format!(
                    "Torque-controlled tightening to ν × Rp0.2 including thread torsion (VDI 2230 Part 1). Filled from the part: Rp0.2 min of the strength class, bearing diameter dw from the standard, ISO 273 medium clearance hole dh.{}",
                    if r.unit_system != UnitSystem::METRIC { " This part is inch: the formula is the same in mm; check d and P." } else { "" }
                )
                .into(),
            );
            let v: Vec<Option<f64>> = [q.get_t_d(), q.get_t_p(), q.get_t_rp(), q.get_t_mug(), q.get_t_muk(), q.get_t_dw(), q.get_t_dh(), q.get_t_nu()].into_iter().map(n).collect();
            let t = if v.iter().any(|x| x.is_none()) {
                None
            } else {
                let v: Vec<f64> = v.into_iter().map(|x| x.unwrap()).collect();
                quality::torque_tension(v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7])
            };
            match t {
                None => after.push(card("", "", 0, vec![], "Check the inputs: dw must be larger than dh, ν between 0 and 1.", vec![])),
                Some(t) => {
                    let mut rows = vec![
                        kv("Assembly preload FM", format!("{} kN", f(t.preload_kn, 1)), 3),
                        kv("Tightening torque MA", format!("{} N·m", f(t.torque_nm, 1)), 3),
                        kv("Nut factor K = MA / (FM·d)", f(t.nut_factor_k, 3), 0),
                        kv("Torque split", format!("thread {} %, head {} %, pitch {} %", f(t.thread_friction_pct, 0), f(t.head_friction_pct, 0), f(t.pitch_pct, 0)), 0),
                        kv("d2 / d3 / As", format!("{} / {} mm / {} mm²", f(t.d2_mm, 3), f(t.d3_mm, 3), f(t.stress_area_mm2, 1)), 0),
                        kv("Dkm (head friction diameter)", format!("{} mm", f(t.dkm_mm, 2)), 0),
                    ];
                    if r.proof_load_kn > 0.0 && !r.fastener_type.is_nut() {
                        rows.push(kv("Proof load of this part", format!("{} kN (FM is {} % of it)", f(r.proof_load_kn, 1), f(t.preload_kn / r.proof_load_kn * 100.0, 0)), 0));
                    }
                    after.push(card("", "Result", 0, rows, "Checked against VDI 2230 Table A1: M10, µ = 0.12 gives FM 29.6 / 43.4 / 50.8 kN for 8.8 / 10.9 / 12.9. The tightening tool's scatter (αA) and embedding losses are not included: size the joint with full VDI 2230 for safety parts.", vec![]));
                }
            }
        }
        5 => {
            let mut rows = vec![kv("Coating", r.coating.label(), 0), kv("Specification", r.coating.spec_standard(), 0)];
            if r.pre_plate_pitch_allowance_um > 0.0 {
                rows.push(kv("Thread allowance used", format!("{} µm on pitch diameter", f(r.pre_plate_pitch_allowance_um, 1)), 0));
            }
            rows.extend(quality::coating_thickness_methods(r.coating).into_iter().map(|(k, v)| kv(&k, v, 0)));
            cards.push(card("", "Coating thickness verification", 0, rows, "Measure on the reference area given by the coating standard or the drawing; threads and recesses read low or high on most gauges.", vec![]));
            let hy = r.has_hydrogen_embrittlement_risk;
            let mut rows = vec![
                kv("Salt spray", "ISO 9227 NSS / ASTM B117", 0),
                kv("Requirement", "Hours to white and red corrosion: from your drawing or customer coating spec", 0),
                kv(
                    "Hydrogen risk",
                    if hy { format!("YES: bake {}, {}", r.heat_treatment_spec.baking_temp_c, r.heat_treatment_spec.baking_soak_time) } else { "No bake required for this part".into() },
                    if hy { 5 } else { 3 },
                ),
            ];
            if hy {
                rows.push(kv("Verification", "ISO 15330 sustained load test; ASTM F1940 process control", 0));
            }
            cards.push(card("", "Corrosion and embrittlement", 0, rows, "", vec![]));
            cards.push(card("", "Mechanical and other tests", 0, quality::TEST_METHODS.iter().map(|(k, v)| kv(k, *v, 0)).collect(), "", vec![]));
        }
        6 => {
            cards.push(card(
                "",
                "GD&T on fasteners (ISO 1101 / ASME Y14.5)",
                0,
                quality::GDT.iter().map(|(s, feat, m)| kv(&format!("{s} — {feat}"), *m, 0)).collect(),
                "Typical geometric tolerances on fasteners and how they are checked. Values come from the drawing or ISO 4759-1 for the product grade.",
                vec![],
            ));
            cards.push(card(
                "",
                "Reading a customer drawing",
                0,
                vec![],
                "The AI Scanner tab reads dimensions from a photo of the drawing; check every value against the drawing.",
                [
                    "Title block: material, strength class, coating, standard, drawing revision and general tolerances",
                    "Ballooned characteristics: every dimension, note and spec gets a number for the dimensional report",
                    "Special characteristic symbols: these go to the control plan with tighter controls",
                    "Datums: inspect from the datum the drawing names (usually the thread axis), not from a convenient face",
                    "Notes: hydrogen bake, thread locking, cleanliness, packaging and customer specifications",
                ]
                .iter()
                .map(|s| format!("• {s}"))
                .collect(),
            ));
            cards.push(card(
                "",
                "Measurement system",
                0,
                vec![
                    kv("Gauge R&R", "< 10 % acceptable; 10–30 % may be acceptable; > 30 % not acceptable (AIAG MSA)", 0),
                    kv("Distinct categories", "ndc ≥ 5", 0),
                    kv("Resolution", "Gauge resolution at most 1/10 of the tolerance", 0),
                ],
                "",
                vec![],
            ));
        }
        7 => {
            let o = {
                let down = if q.get_l_down().trim().is_empty() { Some(0.0) } else { n(q.get_l_down()) };
                match (n(q.get_l_planned()), down, n(q.get_l_cycle()), n(q.get_l_total()), n(q.get_l_good())) {
                    (Some(a), Some(b), Some(c), Some(dd), Some(e)) => quality::oee(a, b, c, dd, e),
                    _ => None,
                }
            };
            match o {
                None => {
                    q.set_oee(model(vec![]));
                    q.set_oee_note("Enter planned time, ideal cycle time and part counts (good ≤ total).".into());
                }
                Some(o) => {
                    q.set_oee(model(vec![
                        kv("Availability", format!("{} %", f(o.availability * 100.0, 1)), 0),
                        kv("Performance", format!("{} %", f(o.performance * 100.0, 1)), if o.performance > 1.0 { 5 } else { 0 }),
                        kv("Quality", format!("{} %", f(o.quality * 100.0, 1)), 0),
                        kv("OEE", format!("{} %", f(o.oee() * 100.0, 1)), 3),
                    ]));
                    q.set_oee_note(if o.performance > 1.0 { "Performance above 100 %: the ideal cycle time is set too slow." } else { "" }.into());
                }
            }
            let dp = match (n(q.get_l_defects()), n(q.get_l_units()), n(q.get_l_opp())) {
                (Some(a), Some(b), Some(c)) => quality::dpmo(a, b, c),
                _ => None,
            };
            q.set_sigma(model(match dp {
                None => vec![],
                Some(x) => vec![
                    kv("DPMO / PPM", f(x, 0), 0),
                    kv("Sigma level (1.5 σ shift)", quality::sigma_level(x).map(|s| f(s, 2)).unwrap_or_else(|| if x <= 0.0 { "no defects".into() } else { "–".into() }), 3),
                ],
            }));
            after.push(card("", "DMAIC", 0, quality::DMAIC.iter().map(|(k, v)| kv(k, *v, 0)).collect(), "", vec![]));
            after.push(card("", "8 wastes in a fastener plant", 0, quality::WASTES.iter().map(|(k, v)| kv(k, *v, 0)).collect(), "", vec![]));
            after.push(card("", "Error-proofing", 0, vec![], "Poka-yoke checks for this part are on the Sizing tab and in the 8D / PFMEA tab.", vec![]));
        }
        8 => {
            q.set_triggers(model(quality::CHANGE_TRIGGERS.iter().map(|s| SharedString::from(*s)).collect()));
            q.set_triggers_on(model((0..quality::CHANGE_TRIGGERS.len()).map(|i| lo.triggers.contains(&i)).collect()));
            q.set_ecn_needed(!lo.triggers.is_empty());
        }
        _ => {
            let mut rows = vec![
                kv("Product standard", format!("{} ({})", r.standard.code(), r.standard.label()), 0),
                kv("Thread", format!("{} {}", r.thread_label, r.thread_class), 0),
                kv("Strength", r.tensile_range.as_ref().map(|t| t.label()).or(r.property_class.map(|p| p.label().to_string())).unwrap_or_else(|| "per material spec".into()), 0),
                kv("Coating", r.coating.spec_standard(), 0),
            ];
            if !quality::hex_bolt_tolerances(r).is_empty() {
                rows.push(kv("Product grade (ISO 4759-1)", if quality::product_grade_a(r) { "A" } else { "B" }, 0));
            }
            cards.push(card("", "This part", 0, rows, "", vec![]));
            let mut jis: Vec<Kv> = quality::JIS_EQUIVALENTS.iter().map(|(a, b)| kv(a, *b, 0)).collect();
            let old: Vec<Kv> = quality::JIS_OLD_ACROSS_FLATS
                .iter()
                .map(|(dd, j, i)| kv(&format!("M{}", *dd as i64), format!("old JIS s = {} mm, ISO s = {} mm", *j as i64, *i as i64), if *dd == r.nominal_dia_mm { 5 } else { 0 }))
                .collect();
            jis.extend(old);
            cards.push(card("", "JIS ↔ ISO equivalents", 0, jis, "Current JIS fastener standards adopt the ISO text. Old JIS hex sizes (JIS B 1180 annex) differ in across flats (last rows).", vec![]));
            cards.push(card(
                "",
                "Process sequence for this part",
                0,
                vec![],
                "",
                production_report::process_sequence(r).iter().enumerate().map(|(i, s)| format!("{}. {s}", (i + 1) * 10)).collect(),
            ));
        }
    }
    q.set_intro(intro.into());
    q.set_cards(model(cards));
    q.set_after(model(after));
}

fn histogram(app: &App, values: &[f64], lsl: Option<f64>, usl: Option<f64>) -> Option<slint::Image> {
    if values.len() < 5 {
        return None;
    }
    let lo = values.iter().copied().chain(lsl).fold(f64::INFINITY, f64::min);
    let hi = values.iter().copied().chain(usl).fold(f64::NEG_INFINITY, f64::max);
    if hi <= lo {
        return None;
    }
    let bins = 30;
    let mut counts = vec![0usize; bins];
    for v in values {
        counts[(((v - lo) / (hi - lo) * bins as f64) as usize).min(bins - 1)] += 1;
    }
    let max_count = (*counts.iter().max().unwrap_or(&1)).max(1);
    let sf = app.ui.window().scale_factor();
    let w = ((app.ui.window().size().width as f32 / sf - 50.0).max(100.0) * sf) as u32;
    let h = (110.0 * sf) as u32;
    let mut cv = Canvas::new(w, h);
    let t = app.ui.global::<Theme>();
    let bar = super::tooling::rgba(t.get_accent()).alpha(0.75);
    let red = Rgba::argb(0xFFDC2626);
    let (wf, hf) = (w as f32, h as f32);
    let bw = wf / bins as f32;
    for (i, c) in counts.iter().enumerate() {
        let bh = hf * *c as f32 / max_count as f32;
        cv.rect(i as f32 * bw + 1.0, hf - bh, bw - 2.0, bh, bar);
    }
    let x = |v: f64| ((v - lo) / (hi - lo) * wf as f64) as f32;
    for lim in [lsl, usl].into_iter().flatten() {
        cv.line(x(lim), 0.0, x(lim), hf, red, 3.0);
    }
    Some(cv.to_slint_image())
}

fn save_prefs(app: &App) {
    let q = app.ui.global::<Quality>();
    {
        let mut st = app.state.borrow_mut();
        st.quality.csr = q.get_csr().to_string();
        st.quality.part_no = q.get_part_no().to_string();
        st.quality.rev = q.get_rev().to_string();
        st.quality.customer = q.get_customer().to_string();
    }
    app.save();
}

pub fn wire(app: &Rc<App>) {
    let q = app.ui.global::<Quality>();
    macro_rules! on {
        ($setter:ident, |$app:ident $(, $arg:ident : $t:ty)*| $body:block) => {{
            let me = Rc::downgrade(app);
            q.$setter(move |$($arg: $t),*| {
                if let Some($app) = me.upgrade() $body
            });
        }};
    }
    on!(on_section_chosen, |app, i: i32| {
        app.ui.global::<Quality>().set_section(i);
        app.refresh();
    });
    on!(on_changed, |app| {
        let sec = app.ui.global::<Quality>().get_section();
        if sec == 2 {
            save_prefs(&app);
        }
        app.refresh();
    });
    on!(on_toggle_apqp, |app, key: SharedString| {
        {
            let mut lo = app.quality.borrow_mut();
            let k = key.to_string();
            if !lo.apqp_done.remove(&k) {
                lo.apqp_done.insert(k);
            }
        }
        app.refresh();
    });
    on!(on_level_chosen, |app, l: i32| {
        app.ui.global::<Quality>().set_level(l);
        app.refresh();
    });
    on!(on_reason_chosen, |app, i: i32| {
        app.ui.global::<Quality>().set_reason(i);
    });
    on!(on_toggle_trigger, |app, i: i32| {
        {
            let mut lo = app.quality.borrow_mut();
            let i = i as usize;
            if !lo.triggers.remove(&i) {
                lo.triggers.insert(i);
            }
        }
        app.refresh();
    });
    on!(on_share, |app| {
        let Some(r) = app.result() else { return };
        let q = app.ui.global::<Quality>();
        let lo = app.quality.borrow();
        let (subject, text) = match q.get_section() {
            0 => (format!("Control plan {}", r.thread_label), control_plan_text(&r, &quality::control_plan(&r))),
            1 => (
                format!("APQP {}", r.thread_label),
                quality::apqp(&r)
                    .iter()
                    .map(|ph| {
                        format!(
                            "{}\n{}",
                            ph.title.to_uppercase(),
                            ph.items.iter().map(|(i, dt)| format!(" [{}] {i}: {dt}", if lo.apqp_done.contains(&format!("{}{}", ph.title, i)) { "x" } else { " " })).collect::<Vec<_>>().join("\n")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n"),
            ),
            2 => {
                let pn = q.get_part_no().to_string();
                let reason = quality::PSW_REASONS.get(q.get_reason() as usize).copied().unwrap_or(quality::PSW_REASONS[0]);
                (
                    format!("PSW {}", if pn.trim().is_empty() { r.thread_label.clone() } else { pn.clone() }),
                    quality::psw(&r, &pn, &q.get_rev(), &q.get_customer(), q.get_level(), reason, &q.get_csr()),
                )
            }
            5 => {
                let mut s = format!("TEST PLAN {} {} x {} mm\n\n", r.fastener_type.label(), r.thread_label, f(r.length_mm, 1));
                s += &format!("Coating: {} ({})\n", r.coating.label(), r.coating.spec_standard());
                for (k, v) in quality::coating_thickness_methods(r.coating) {
                    s += &format!(" {k}: {v}\n");
                }
                s += "Salt spray: ISO 9227 NSS / ASTM B117, hours per drawing / customer spec\n";
                if r.has_hydrogen_embrittlement_risk {
                    s += &format!("Hydrogen: bake {}, {}; ISO 15330 / ASTM F1940\n", r.heat_treatment_spec.baking_temp_c, r.heat_treatment_spec.baking_soak_time);
                }
                s.push('\n');
                for (k, v) in quality::TEST_METHODS {
                    s += &format!("{k}: {v}\n");
                }
                (format!("Test plan {}", r.thread_label), s)
            }
            _ => {
                let number = q.get_e_number().to_string();
                let trig: Vec<usize> = lo.triggers.iter().copied().collect();
                (
                    format!("ECN {}", if number.trim().is_empty() { r.thread_label.clone() } else { number.clone() }),
                    quality::ecn(&r, &number, &q.get_e_from(), &q.get_e_to(), &q.get_e_desc(), &q.get_e_why(), &trig, &q.get_csr()),
                )
            }
        };
        crate::platform::share_text(&subject, &text);
        let _ = d(0.0);
    });
}
