//! Tab 3, HT & Forging.

use super::progression;
use crate::draw::Canvas;
use crate::fmt::{d, fg};
use crate::{App, CycStage, CycleV, FStage, Forging, HtStage, Line, RouteV, Stat3};
use aerofast_engine::calculation::FastenerCalculationResult;
use aerofast_engine::catalog::{MaterialInfo, PROCESS_ROUTES};
use aerofast_engine::soft_anneal::{self, AnnealStage};
use aerofast_engine::{heading, heat_treat_cycle, poka_yoke, HeaderRoute, MaterialFamily};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::rc::Rc;

const MARTENSITIC_STAINLESS: [&str; 4] = ["SS410", "20X13", "30X13", "14KH17N2"];
const CHARGES: [f64; 5] = [2.0, 5.0, 10.0, 20.0, 30.0];
const HRCS: [i32; 5] = [35, 40, 45, 50, 53];

pub struct Local {
    charge: usize,
    hard_sel: usize,
    hrc_sel: usize,
    prog_width: f32,
}

impl Default for Local {
    fn default() -> Self {
        Local { charge: 2, hard_sel: 0, hrc_sel: 2, prog_width: 0.0 }
    }
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}
fn sv(v: impl IntoIterator<Item = String>) -> ModelRc<SharedString> {
    model(v.into_iter().map(SharedString::from).collect())
}
fn stage(stage: impl Into<String>, temp: impl Into<String>, soak: impl Into<String>, sub: impl Into<String>, warn: bool) -> HtStage {
    HtStage { stage: stage.into().into(), temp: temp.into().into(), soak: soak.into().into(), sub: sub.into().into(), warn }
}
fn cycle(title: &str, stages: &[AnnealStage], total: String, basis: &str, cautions: &[String], sources: &[String]) -> CycleV {
    CycleV {
        show: true,
        title: title.into(),
        stages: model(stages.iter().map(|s| CycStage { name: s.name.clone().into(), detail: s.detail.clone().into(), hours: s.hours_text().into() }).collect()),
        total: total.into(),
        basis: basis.into(),
        cautions: sv(cautions.to_vec()),
        sources: sv(sources.to_vec()),
    }
}
fn no_cycle() -> CycleV {
    CycleV { show: false, title: "".into(), stages: model(vec![]), total: "".into(), basis: "".into(), cautions: sv(vec![]), sources: sv(vec![]) }
}
fn line(text: impl Into<String>, kind: i32, tone: i32) -> Line {
    Line { text: text.into().into(), kind, tone }
}
fn given(v: &str) -> bool {
    !v.trim().is_empty() && !v.trim().starts_with("N/A")
}

/// Highest HRC of the alloy's catalogue heat treatment; None when its hardness is only below the HRC scale.
pub fn max_catalogue_hrc(m: &MaterialInfo) -> Option<f64> {
    let t = &m.heat_treatment_spec.target_hardness_hrc;
    let mut best: Option<f64> = None;
    let mut i = 0;
    let b = t.as_bytes();
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        // number [– number] HRC
        let num = |i: &mut usize| -> f64 {
            let s = *i;
            while *i < b.len() && (b[*i].is_ascii_digit() || b[*i] == b'.') {
                *i += 1;
            }
            t[s..*i].parse().unwrap_or(0.0)
        };
        let a = num(&mut i);
        let mut j = i;
        while j < b.len() && b[j] == b' ' {
            j += 1;
        }
        let mut hi = a;
        let rest = &t[j..];
        let dash = if rest.starts_with('–') { Some('–'.len_utf8()) } else if rest.starts_with('-') { Some(1) } else { None };
        if let Some(dl) = dash {
            let mut k = j + dl;
            while k < b.len() && b[k] == b' ' {
                k += 1;
            }
            if k < b.len() && b[k].is_ascii_digit() {
                let mut kk = k;
                hi = num(&mut kk);
                j = kk;
                while j < b.len() && b[j] == b' ' {
                    j += 1;
                }
            }
        }
        if t[j..].starts_with("HRC") {
            best = Some(best.map_or(hi, |x: f64| x.max(hi)));
        }
        i = j.max(i + 1);
    }
    best
}

fn hrc_text(v: f64) -> String {
    if v % 1.0 == 0.0 {
        format!("{}", v as i64)
    } else {
        d(v)
    }
}

enum HardnessRoute {
    QuenchTemper,
    SolutionAge,
    ColdWorked,
}

fn failures(route: &HardnessRoute, std: &str) -> Vec<(&'static str, &'static str, String)> {
    match route {
        HardnessRoute::QuenchTemper => vec![
            ("Low Hardness", "Slack Quenching / Slow Cooling Rate", "• Check quench oil temperature (must be 40–60°C).\n• Verify oil agitation pump and circulation.\n• Increase austenitizing temp by 10–20°C to ensure full carbide dissolution.".into()),
            ("Soft Surface", "Surface Decarburization (Soft Skin)", "• Grind 0.2mm off surface and re-test core hardness.\n• If core is hard, raise the furnace C-potential to match the steel carbon content (see atmosphere spec above) — never above it (carburizing is forbidden by ISO 898-1).\n• Check endothermic generator gas dew point.".into()),
            ("Over-Tempered", "Over-Tempering (Temp Set Too High)", "• Recalibrate tempering furnace thermocouple.\n• Over-tempered parts must be re-austenitized, re-quenched, and re-tempered at lower temperature.".into()),
        ],
        HardnessRoute::SolutionAge => vec![
            ("Low Hardness", "Incomplete Solution Treatment or Under-Aging", format!("• Verify solution temperature and soak against {std}.\n• Check quench delay and quench rate (aluminium is very sensitive to quench delay).\n• Verify aging temperature and time; under-aged parts can be given the remaining aging time.")),
            ("Surface Defect", "Surface Reaction During Heat Treatment", "• Check furnace vacuum level or argon purity and dew point.\n• Titanium picks up oxygen as a hard, brittle alpha case; nickel alloys oxidise. Remove the affected layer by an approved process and re-test.\n• Never heat titanium or nickel alloys in endothermic gas.".into()),
            ("Over-Aged", "Aging Temperature or Time Too High", format!("• Recalibrate the aging furnace thermocouple.\n• Over-aged parts cannot be corrected by more aging: re-solution treat, quench and re-age per {std}.")),
        ],
        HardnessRoute::ColdWorked => vec![
            ("Low Hardness", "Too Little Cold Work or Soft Wire", "• Check the incoming wire UTS against the raw wire sourcing spec.\n• Check the drawing reduction and heading strain of the process.\n• A stress relief run too hot softens cold-formed parts: keep it within the stated range.".into()),
            ("Soft Surface", "Decarburized Wire From the Mill", "• Take a micro-section and measure the decarburized depth.\n• Check the mill certificate; reject coils outside the decarburization limit of the product standard.".into()),
            ("Too Hard", "Excess Cold Work, Stress Relief Skipped", "• Confirm the stress relief was run when the drawing requires it.\n• Check the wire was supplied in the specified (annealed) condition.".into()),
        ],
    }
}

pub fn refresh(app: &App, r: &FastenerCalculationResult) {
    let f = app.ui.global::<Forging>();
    let lo = app.forging.borrow();
    let all_materials = app.state.borrow().materials();

    f.set_risks(sv(r.forging_risks.clone()));
    f.set_recs(sv(r.forging_recommendations.clone()));
    f.set_raw_uts(r.raw_material_sourcing_uts.clone().into());
    f.set_target_label(if r.fastener_type.is_nut() { "Mating Bolt Min UTS:" } else { "Finished Fastener Target UTS:" }.into());
    let uts = if r.fastener_type.is_washer() { r.material.post_forging_target_uts_mpa } else { r.post_forging_target_uts_mpa };
    f.set_target_uts(format!("{} MPa (Min)", uts as i64).into());
    f.set_yield(format!("Yield: {} MPa", r.yield_strength_mpa as i64).into());
    let m = |c: &str, v: String, s: &str| Stat3 { caption: c.into(), value: v.into(), sub: s.into(), tone: 0 };
    f.set_metrics(model(vec![
        m("Flow Stress (σf)", format!("{} MPa", r.flow_stress_mpa as i64), "During heading"),
        m("Tensile Area (As)", format!("{} mm²", d(r.stress_area_as_mm2)), "ISO 898-1 root"),
        m("Proof Load (Fp)", format!("{} kN", d(r.proof_load_kn)), "Non-destructive"),
        m("Breaking Load (Fm)", format!("{} kN", d(r.tensile_breaking_load_kn)), "Tensile test min"),
    ]));
    f.set_ductility(
        format!(
            "Elongation (A): {}  •  Reduction of Area (Z): {}",
            if r.min_elongation_pct > 0.0 { format!("min {}%", r.min_elongation_pct as i64) } else { "not specified (full-size test)".into() },
            if r.reduction_of_area_z_pct > 0.0 { format!("min {}%", r.reduction_of_area_z_pct as i64) } else { "not specified".into() }
        )
        .into(),
    );

    // Soft anneal
    match &r.soft_anneal_spec {
        None => f.set_show_anneal(false),
        Some(spec) => {
            f.set_show_anneal(true);
            f.set_anneal_sub(format!("{} • {}", spec.route.label(), r.material.name).into());
            f.set_anneal_badge(if spec.in_house_anneal_needed { "ANNEAL REQUIRED" } else { "SUPPLIED ANNEALED" }.into());
            f.set_anneal_needed(spec.in_house_anneal_needed);
            f.set_anneal_purpose(spec.route.purpose().into());
            let mut stages = Vec::new();
            if !spec.temperature_c.trim().is_empty() && !spec.temperature_c.starts_with("N/A") {
                stages.push(stage(
                    if spec.in_house_anneal_needed { "Anneal cycle" } else { "Mill anneal — re-anneal between blows" },
                    spec.temperature_c.clone(),
                    spec.soak_time.clone(),
                    format!("Cooling: {}  •  Atmosphere: {}", spec.cooling_rate, spec.atmosphere),
                    false,
                ));
            }
            let sub: Vec<&str> = [spec.target_hardness_hrb.as_str(), spec.structure_target.as_str()].into_iter().filter(|s| !s.trim().is_empty()).collect();
            stages.push(stage("Incoming wire condition", spec.target_uts_mpa.clone(), spec.target_hardness_hb.clone(), sub.join("  •  "), false));
            f.set_anneal_stages(model(stages));
            f.set_anneal_source(if spec.cycle_source.trim().is_empty() { String::new() } else { format!("Source: {}  •  {}", spec.cycle_source, spec.cycle_confidence) }.into());
            f.set_anneal_source_low(spec.cycle_confidence.starts_with("Low"));
            f.set_anneal_softening(
                spec.softening_ratio
                    .map(|x| format!("Wire anneals to {} % of the finished UTS ({} MPa)", (x * 100.0) as i64, r.material.post_forging_target_uts_mpa as i64))
                    .unwrap_or_default()
                    .into(),
            );
            let cyc = soft_anneal::spheroidize(&r.material, CHARGES[lo.charge.min(CHARGES.len() - 1)], r.wire_dia_mm);
            f.set_charge(lo.charge as i32);
            match (&cyc, spec.in_house_anneal_needed) {
                (Some(c), true) => {
                    f.set_show_charge(true);
                    f.set_anneal_cycle(cycle("COMPLETE CYCLE — DOOR TO DOOR", &c.stages, format!("{}  •  {}", c.total_text(), c.hours_per_tonne()), &c.basis, &c.cautions, &c.sources));
                }
                (None, _) => {
                    f.set_show_charge(false);
                    // Aluminium and copper: the O-temper cycle is built here
                    f.set_anneal_cycle(match heat_treat_cycle::soft_anneal(&r.material, r.wire_dia_mm) {
                        Some(nf) => cycle(&nf.title.to_uppercase(), &nf.stages, nf.total_text(), &nf.basis, &nf.cautions, &nf.sources),
                        None => no_cycle(),
                    });
                }
                _ => {
                    f.set_show_charge(false);
                    f.set_anneal_cycle(no_cycle());
                }
            }
            f.set_anneal_unsourced(sv(spec.unsourced.clone()));
            f.set_anneal_notes(sv(spec.notes.clone()));
            f.set_anneal_std(spec.standard_reference.clone().into());
        }
    }

    // Die progression
    let plan = r.heading_plan.as_ref();
    f.set_has_plan(plan.is_some());
    f.set_prog_title(plan.map(|p| format!("CUT-OFF + {}", p.machine_description().to_uppercase())).unwrap_or_else(|| "NO HEADING PROGRESSION".into()).into());
    f.set_prog_peak(format!("Peak blow: {} T", d(r.forging_tonnage)).into());
    if let Some(p) = plan {
        let nut_or_press = p.route == HeaderRoute::NUT_FORMER || p.route == HeaderRoute::PRESS;
        f.set_show_header_choice(!nut_or_press);
        f.set_prog_reason(p.route_reason.clone().into());
        let sf = app.ui.window().scale_factor();
        let width = if lo.prog_width > 1.0 { lo.prog_width } else { app.ui.window().size().width as f32 / sf - 42.0 };
        let max_h = p.stations.iter().map(|s| s.height_mm()).fold(0.0, f64::max);
        let max_w = p.stations.iter().map(|s| s.max_width_mm()).fold(0.0, f64::max);
        let aspect = (max_h / max_w) as f32;
        let column = (width / p.stations.len() as f32).min(width / 4.0);
        let height = (column * 0.8 * aspect + 58.0).clamp(132.0, 250.0);
        f.set_prog_height(height);
        let mut cv = Canvas::new((width * sf) as u32, (height * sf) as u32);
        progression::draw(&mut cv, p, 9.0 * sf, true);
        f.set_prog_image(cv.to_slint_image());
        let mut lines = Vec::new();
        for st in &p.stations {
            lines.push(line(
                format!("{}  {} — L {} · {} · V {} mm³", progression::station_code(st, p.route), st.title, fg(st.height_mm(), 1), progression::station_feature_label(st), fg(st.volume_mm3(), 0)),
                3,
                if st.is_peak_blow { 8 } else { 6 },
            ));
            if let (Some(bore), Some(stock)) = (st.die_bore_mm(), st.in_die_dia_mm()) {
                lines.push(line(format!("     die bore Ø{} = stock Ø{} + {} stage clearance", fg(bore, 2), fg(stock, 2), fg(bore - stock, 3)), 5, 6));
            }
        }
        for op in &p.off_header_ops {
            lines.push(line(format!("OFF  {} — {}", op.title, op.operation), 3, 6));
        }
        let vol_ok = p.max_volume_error() < 0.005;
        let scrap: f64 = p.stations.iter().map(|s| s.scrap_mm3).sum();
        lines.push(line(
            if vol_ok {
                format!("✔ Volume conserved: slug {} mm³ at every station{}", fg(p.slug_volume_mm3, 0), if scrap > 0.0 { format!(" (incl. {} mm³ pierce scrap)", fg(scrap, 0)) } else { String::new() })
            } else {
                format!("✖ Volume mismatch {} % between stations", fg(p.max_volume_error() * 100.0, 2))
            },
            4,
            if vol_ok { 7 } else { 5 },
        ));
        lines.push(line(
            format!(
                "Head volume {} mm³ · shank + thread {} mm³ · total part {} mm³ · slug {} mm³",
                fg(r.head_volume_mm3(), 0),
                fg(r.shank_volume_mm3(), 0),
                fg(r.part_volume_mm3(), 0),
                fg(p.slug_volume_mm3, 0)
            ),
            1,
            0,
        ));
        let ld_ok = r.upset_ld_ratio <= heading::SINGLE_BLOW_LD;
        let blows = match p.upset_blows {
            0 => "  (no head upset)".to_string(),
            1 => "  (≤ 2.3: single blow)".to_string(),
            n => format!("  (> 2.3: {} cone pre-upset)", n - 1),
        };
        lines.push(line(format!("Head stock L/D: {}{}   ·   Ø{}×{}mm slug", d(r.upset_ld_ratio), blows, d(r.wire_dia_mm), d(r.cut_off_length_mm)), 4, if ld_ok || p.upset_blows > 1 { 7 } else { 5 }));
        for n in &p.notes {
            lines.push(line(format!("⚠ {n}"), 2, 5));
        }
        f.set_prog_lines(model(lines));
    }

    // Heat treatment schedule
    let ht = &r.heat_treatment_spec;
    f.set_ht_sub(format!("Dynamic Soaking Times for Ø{} mm • {}", d(r.nominal_dia_mm), r.material.name).into());
    f.set_ht_std(ht.standard_reference.clone().into());
    let hardened = given(&ht.austenitizing_or_solution_temp_c);
    let family = poka_yoke::material_family(&r.material);
    let qt = family == MaterialFamily::CARBON_ALLOY_STEEL || MARTENSITIC_STAINLESS.contains(&r.material.key.as_str());
    let mut n = 0;
    let mut title = |t: &str| {
        n += 1;
        format!("Stage {n}: {t}")
    };
    let dash = |s: &str| if s.trim().is_empty() { "—".to_string() } else { s.to_string() };
    let mut st = Vec::new();
    if given(&ht.preheat_temp_c) {
        st.push(stage(title("Pre-Heating / Stress Relief"), ht.preheat_temp_c.clone(), dash(&ht.preheat_soak_time), "Thermal equalization to relieve cold heading stress", false));
    }
    if hardened {
        st.push(stage(
            title(if qt && !ht.is_aging { "Austenitizing" } else { "Solution Treatment" }),
            ht.austenitizing_or_solution_temp_c.clone(),
            dash(&ht.soaking_time_minutes),
            format!("Atmosphere: {}", if ht.atmosphere.trim().is_empty() { format!("per {}", ht.standard_reference) } else { ht.atmosphere.clone() }),
            false,
        ));
        if given(&ht.quench_medium) {
            st.push(stage(title("Quenching Protocol"), ht.quench_medium.clone(), "Quench", ht.quench_details.clone(), false));
        }
    } else {
        let t = if ht.austenitizing_or_solution_temp_c.trim().is_empty() { "Not hardened".to_string() } else { ht.austenitizing_or_solution_temp_c.clone() };
        st.push(stage(title("Hardening"), t, "—", "Strength comes from cold working: no austenitize or quench", false));
    }
    if given(&ht.tempering_or_aging_temp_c) {
        let name = if !hardened {
            "Stress Relief (optional)"
        } else if qt && !ht.is_aging {
            "Tempering Cycle"
        } else if ht.is_aging {
            "Precipitation Aging"
        } else {
            "Aging / Post-Treatment"
        };
        st.push(stage(title(name), ht.tempering_or_aging_temp_c.clone(), dash(&ht.tempering_or_aging_time_hours), format!("Target Hardness: {}", ht.target_hardness_hrc), false));
    } else {
        st.push(stage(title("Target Hardness"), ht.target_hardness_hrc.clone(), "—", "", false));
    }
    if r.has_hydrogen_embrittlement_risk {
        st.push(stage(title("Mandatory Hydrogen De-Embrittlement Baking"), ht.baking_temp_c.clone(), ht.baking_soak_time.clone(), ht.hydrogen_baking_cycle.clone(), true));
    } else {
        st.push(stage(title("Hydrogen De-Embrittlement Baking"), "Not required", "—", format!("Exempt for {} coating on {}", r.coating.label(), r.material.name), false));
    }
    f.set_ht_stages(model(st));
    let hc = heat_treat_cycle::quench_temper(&r.material, r.wire_dia_mm, Some(ht)).or_else(|| heat_treat_cycle::precipitation_harden(&r.material, r.wire_dia_mm));
    f.set_ht_cycle(match hc {
        Some(c) => cycle("COMPLETE CYCLE — DOOR TO DOOR", &c.stages, c.total_text(), &c.basis, &c.cautions, &c.sources),
        None => no_cycle(),
    });

    // Forging stages and tonnage
    f.set_stages_title(plan.map(|p| format!("CUT-OFF + {}-DIE PROGRESSIVE FORGING & TONNAGE", p.die_stations())).unwrap_or_else(|| "PRESS BLANKING SEQUENCE".into()).into());
    f.set_stages(model(r.forging_stages.iter().map(|s| FStage { num: s.stage_number.to_string().into(), title: s.title.clone().into(), desc: s.description.clone().into() }).collect()));
    f.set_area_red(format!("{}%", d(r.area_reduction_pct)).into());
    f.set_area_sub(format!("Ø{} → Ø{}", d(r.wire_dia_mm), d(r.blank_target_dia)).into());
    f.set_tonnage(format!("{} T", d(r.forging_tonnage)).into());
    f.set_machine(r.recommended_machine.clone().into());
    f.set_die_steels(format!("Die & Punch Steels: {}", r.material.die_tooling).into());
    f.set_lube(format!("Heading lubricant: {}  •  Final coating: {}", r.material.lubrication_coating, r.coating.label()).into());
    f.set_routes(model(
        PROCESS_ROUTES
            .iter()
            .map(|p| RouteV {
                name: p.category_name.into(),
                grades: p.applicable_grades.into(),
                behavior: p.metallurgical_behavior.into(),
                sequence: p.sequence_steps.into(),
                gate: p.poka_yoke_quality_gate.into(),
            })
            .collect(),
    ));

    // Hardness diagnostics
    let route = if !given(&ht.austenitizing_or_solution_temp_c) {
        HardnessRoute::ColdWorked
    } else if qt {
        HardnessRoute::QuenchTemper
    } else {
        HardnessRoute::SolutionAge
    };
    let fl = failures(&route, &ht.standard_reference);
    let sel = lo.hard_sel.min(fl.len() - 1);
    f.set_hard_target(format!("Target Hardness Spec: {}. If actual test fails, select symptom:", ht.target_hardness_hrc).into());
    f.set_hard_labels(sv(fl.iter().map(|x| x.0.to_string())));
    f.set_hard_sel(sel as i32);
    f.set_hard_cause(format!("Root Cause: {}", fl[sel].1).into());
    f.set_hard_actions(fl[sel].2.clone().into());

    // Customer spec feasibility
    let target = HRCS[lo.hrc_sel.min(HRCS.len() - 1)];
    let mat = &r.material;
    let max_hrc = max_catalogue_hrc(mat);
    let reach = max_hrc.map(|h| format!("up to {} HRC", hrc_text(h))).unwrap_or_else(|| format!("below the HRC scale ({})", mat.heat_treatment_spec.target_hardness_hrc));
    let mut alts: Vec<(String, f64)> = all_materials.iter().filter_map(|m| max_catalogue_hrc(m).map(|h| (m.name.clone(), h))).filter(|(_, h)| *h >= target as f64).collect();
    alts.sort_by(|a, b| a.1.total_cmp(&b.1));
    let alternatives = {
        let s: Vec<String> = alts.iter().take(3).map(|(n, h)| format!("{n} ({} HRC)", hrc_text(*h))).collect();
        if s.is_empty() { "no catalogue alloy reaches it".to_string() } else { s.join(", ") }
    };
    let feasible = max_hrc.is_some_and(|h| target as f64 <= h);
    f.set_hrc_sel(lo.hrc_sel as i32);
    f.set_feas_info(format!("Customer target: {target} HRC  •  {} reaches {reach} with its catalogue heat treatment ({})", mat.name, mat.heat_treatment_spec.standard_reference).into());
    f.set_feasible(feasible);
    f.set_feas_text(
        if feasible {
            format!("{target} HRC is inside the catalogue range of {} ({reach}). Its standard hardening / aging cycle applies.", mat.name)
        } else {
            format!(
                "• {} reaches {reach}; forcing it to {target} HRC risks embrittlement and cracking.\n• Raise an engineering deviation or reject, or change to an alloy that reaches it: {alternatives}.",
                mat.name
            )
        }
        .into(),
    );
}

pub fn wire(app: &Rc<App>) {
    let f = app.ui.global::<Forging>();
    let me = Rc::downgrade(app);
    f.on_charge_chosen(move |i| {
        if let Some(app) = me.upgrade() {
            app.forging.borrow_mut().charge = i.max(0) as usize;
            app.refresh();
        }
    });
    let me = Rc::downgrade(app);
    f.on_hard_chosen(move |i| {
        if let Some(app) = me.upgrade() {
            app.forging.borrow_mut().hard_sel = i.max(0) as usize;
            app.refresh();
        }
    });
    let me = Rc::downgrade(app);
    f.on_hrc_chosen(move |i| {
        if let Some(app) = me.upgrade() {
            app.forging.borrow_mut().hrc_sel = i.max(0) as usize;
            app.refresh();
        }
    });
    let me = Rc::downgrade(app);
    f.on_prog_size(move |w| {
        if let Some(app) = me.upgrade() {
            let changed = (app.forging.borrow().prog_width - w).abs() > 0.5;
            if changed {
                app.forging.borrow_mut().prog_width = w;
                app.refresh();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_hrc_ranges() {
        let mut m = aerofast_engine::catalog::material("4135").unwrap().clone();
        m.heat_treatment_spec.target_hardness_hrc = "32 – 39 HRC (Class 10.9)".into();
        assert_eq!(max_catalogue_hrc(&m), Some(39.0));
        m.heat_treatment_spec.target_hardness_hrc = "HRB 80 – 95".into();
        assert_eq!(max_catalogue_hrc(&m), None);
        m.heat_treatment_spec.target_hardness_hrc = "36-44 HRC".into();
        assert_eq!(max_catalogue_hrc(&m), Some(44.0));
    }
}
