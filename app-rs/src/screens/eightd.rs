//! Tab 6, 8D NPD Engine: 8D & PFMEA reports built only from the user's inputs or the active part.
//! Reports live for the session, as in the original app.

use crate::fmt::{d, f};
use crate::{App, EightD, ReportV};
use aerofast_engine::calculation::FastenerCalculationResult;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::rc::Rc;

#[derive(Clone, Debug)]
pub struct Fmea {
    pub process_step: String,
    pub failure_mode: String,
    pub effect: String,
    pub s: i32,
    pub cause: String,
    pub o: i32,
    pub control: String,
    pub d: i32,
    pub action: String,
    pub rs: i32,
    pub ro: i32,
    pub rd: i32,
}

impl Fmea {
    pub fn rpn(&self) -> i32 {
        self.s * self.o * self.d
    }
    pub fn revised_rpn(&self) -> i32 {
        self.rs * self.ro * self.rd
    }
    /// Risk reduction shown on the card (never below 0).
    pub fn reduction_pct(&self) -> i32 {
        if self.rpn() > 0 {
            (((1.0 - self.revised_rpn() as f64 / self.rpn() as f64) * 100.0) as i32).max(0)
        } else {
            0
        }
    }
}

#[derive(Clone, Debug)]
pub struct Report {
    pub id: String,
    pub title: String,
    pub fastener_type: String,
    pub material: String,
    pub category: String,
    pub severity: String,
    pub summary: String,
    pub d1: String,
    pub d2: String,
    pub d3: String,
    pub d4: String,
    pub whys: Vec<String>,
    pub d5: String,
    pub d6: String,
    pub d7: String,
    pub d8: String,
    pub pfmea: Fmea,
}

#[derive(Default)]
pub struct Local {
    reports: Vec<Report>,
}

// Form fields the original screen keeps at fixed values (no input boxes for them)
const CONTROL: &str = "Manual end-of-line visual sampling check";
const REVISED: (i32, i32, i32) = (9, 1, 2);
const TEAM: &str = "Lead NPD Metallurgist, Process Engineer, Toolroom Manager, Quality Lead";
const CONTAINMENT: &str = "100% Quarantine of lot, 100% wedge tensile testing gate, customer alert bulletin";
const WHYS: [&str; 5] = [
    "Why 1: High stress concentration at tool corner radius",
    "Why 2: Tool recess radius R0.2mm too sharp for high strength alloy",
    "Why 3: EDM wire cut left 15µm untempered re-cast white layer",
    "Why 4: Toolroom omitted post-EDM stress relief tempering",
    "Why 5 (Root Cause): Tooling routing sheet lacked mandatory double-temper post-EDM step",
];

/// Last four digits of the current time in milliseconds, as the original report ids use.
fn stamp() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|t| t.as_millis())
        .unwrap_or(0)
        .to_string();
    ms[ms.len().saturating_sub(4)..].to_string()
}

pub struct FormInput<'a> {
    pub step: &'a str,
    pub mode: &'a str,
    pub effect: &'a str,
    pub cause: &'a str,
    pub action: &'a str,
    pub s: i32,
    pub o: i32,
    pub d: i32,
}

/// Builds a report from the custom form, or the message explaining why it can't.
pub fn from_form(r: &FastenerCalculationResult, inp: &FormInput, id_stamp: &str) -> Result<Report, String> {
    if inp.step.trim().is_empty() || inp.mode.trim().is_empty() {
        return Err("Please enter a Process Step and Defect / Failure Mode.".into());
    }
    let (s, o, dd) = (inp.s, inp.o, inp.d);
    let (rev_s, rev_o, rev_d) = REVISED;
    // AIAG-VDA FMEA: process controls lower Occurrence/Detection, never Severity (only a design change can)
    if rev_s < s {
        return Err(format!(
            "⛔ Revised Severity ({rev_s}) is lower than initial ({s}). Severity only drops with a design change — set revised S = {s} or describe the design change."
        ));
    }
    if rev_o > o || rev_d > dd {
        return Err("⛔ Revised Occurrence/Detection cannot be worse than the initial rating after a corrective action.".into());
    }
    let severity = if s >= 8 {
        "CRITICAL"
    } else if s >= 6 {
        "MAJOR"
    } else {
        "MINOR"
    };
    let ft = r.fastener_type.label();
    let mat = &r.material.name;
    Ok(Report {
        id: format!("8D-INPUT-{id_stamp}"),
        title: format!("{} ({ft})", inp.mode),
        fastener_type: ft.into(),
        material: mat.clone(),
        category: "Input-Driven NPD".into(),
        severity: severity.into(),
        summary: format!("User Input Defect: {} on {} for {} ({mat}).", inp.mode, inp.step, r.thread_label),
        d1: TEAM.into(),
        d2: format!("5W2H Analysis: Defect '{}' observed during {}. Failure effect: {}.", inp.mode, inp.step, inp.effect),
        d3: CONTAINMENT.into(),
        d4: format!("Root Cause Mechanism: {}.", inp.cause),
        whys: WHYS.iter().filter(|w| !w.trim().is_empty()).map(|w| w.to_string()).collect(),
        d5: format!("Planned permanent corrective action: {}.", inp.action),
        // D6–D8 are evidence and sign-off steps: the app never fills them with results that have not happened
        d6: "PENDING — record the validation lot size, test results and Cpk (target ≥ 1.67) after implementation.".into(),
        d7: format!(
            "Planned poka-yoke / preventive control: {}. PFMEA target: RPN {} → {} (verify after implementation).",
            inp.action,
            s * o * dd,
            rev_s * rev_o * rev_d
        ),
        d8: "OPEN — awaiting team closure sign-off after D6 evidence is recorded.".into(),
        pfmea: Fmea {
            process_step: inp.step.into(),
            failure_mode: inp.mode.into(),
            effect: inp.effect.into(),
            s,
            cause: inp.cause.into(),
            o,
            control: CONTROL.into(),
            d: dd,
            action: inp.action.into(),
            rs: rev_s,
            ro: rev_o,
            rd: rev_d,
        },
    })
}

/// Template report generated from the active part's calculation.
pub fn from_active(r: &FastenerCalculationResult, id_stamp: &str) -> Report {
    let nut = r.fastener_type.is_nut();
    let defect = if nut {
        "Thread Pitch Tap Interference / Expansion".to_string()
    } else {
        "Heading Recess Corner Cracking & Pitch Diameter Growth".to_string()
    };
    let step = if nut {
        "Internal Thread Tapping & Plating".to_string()
    } else {
        format!("Cold Heading & Thread Rolling ({})", r.recommended_machine)
    };
    let s = if r.post_forging_target_uts_mpa >= 1000.0 { 9 } else { 7 };
    let (o, dd) = (5, 4);
    let mat = &r.material.name;
    let rm = r.post_forging_target_uts_mpa as i32;
    Report {
        id: format!("8D-ACTIVE-{id_stamp}"),
        title: format!("8D & PFMEA: {} - {}", r.fastener_type.label(), r.thread_label),
        fastener_type: r.fastener_type.label().into(),
        material: mat.clone(),
        category: "Active Part Auto-Gen".into(),
        severity: if s >= 8 { "CRITICAL" } else { "MAJOR" }.into(),
        summary: format!(
            "Active Part Input ({}, {mat}, Coating {}): {defect} during {step}.",
            r.thread_label,
            r.coating.label()
        ),
        d1: "Active NPD Project Lead, Fastener Metallurgist, Machine Setup Engineer, Quality Auditor".into(),
        d2: format!(
            "5W2H: {defect} detected during trial lot run of {} ({mat}, Rm min {rm} MPa) on {}.",
            r.thread_label, r.recommended_machine
        ),
        d3: format!(
            "100% sorting of current batch ({} pcs). Set 100% Go/No-Go thread ring gauge inspection gate.",
            r.batch_qty
        ),
        d4: "High material yield deformation strain combined with tool thermal buildup during high-speed production.".into(),
        whys: vec![
            format!("Why 1: Why did {defect} occur? -> High deformation stress on {mat} (Rm min {rm} MPa)."),
            format!(
                "Why 2: Why was stress elevated? -> Blank turning diameter target Ø{} mm experienced tool thermal expansion.",
                f(r.blank_target_dia, 3)
            ),
            "Why 3: Why was heat generation high? -> Cutting / rolling speed exceeded thermal dissipation threshold.".into(),
            "Why 4: Why was speed unadjusted? -> Machine CNC macro lacked material-specific speed compensation.".into(),
            "Why 5 (Root Cause): Control plan lacked active temperature feedback Poka-Yoke interlock.".into(),
        ],
        d5: format!(
            "Proposed: apply the pre-plate pitch allowance ({} µm), upgrade the insert to ASP30 / GT55 carbide, and add high-pressure coolant.",
            d(r.pre_plate_pitch_allowance_um)
        ),
        d6: "PENDING — run a validation lot, record failures found and the measured Cpk (target ≥ 1.67).".into(),
        d7: "Proposed: in-process laser micrometer interlock on the blank diameter; update PFMEA and control plan after validation.".into(),
        d8: "OPEN — template generated from the active part; requires team review and sign-off.".into(),
        pfmea: Fmea {
            process_step: step,
            failure_mode: defect,
            effect: "Part dimensional rejection & assembly line stoppage".into(),
            s,
            cause: "Material high strain deformation & tool thermal expansion".into(),
            o,
            control: "Manual micrometer sampling every 100 pcs".into(),
            d: dd,
            action: "ASP30 tool insert + 80 bar ester oil cooling + laser micrometer interlock".into(),
            rs: s,
            ro: 1,
            rd: 2,
        },
    }
}

/// Plain-text report for sharing.
pub fn export_text(r: &Report) -> String {
    let p = &r.pfmea;
    // The original divides as doubles and truncates (no clamp here, unlike the card)
    let reduction = ((1.0 - p.revised_rpn() as f64 / p.rpn() as f64) * 100.0) as i32;
    format!(
        "====================================================
AEROFAST PRO - INPUT-DRIVEN 8D & PFMEA REPORT
====================================================
REPORT ID: {}
PART TITLE: {}
FASTENER TYPE: {} | MATERIAL: {}
SEVERITY: {}
DEFECT SUMMARY: {}

----------------------------------------------------
100% GENUINE PFMEA MATRIX ANALYSIS (AIAG-VDA)
----------------------------------------------------
Process Step: {}
Failure Mode: {}
Failure Effect: {}
Initial Ratings: S={} | O={} | D={}
INITIAL RPN: {} (S x O x D)

Potential Cause: {}
Current Control: {}

Action Taken / Poka-Yoke: {}
Revised Ratings: S'={} | O'={} | D'={}
REVISED RPN: {} (RISK REDUCTION: {}%)

----------------------------------------------------
8D STEPS BREAKDOWN (100% ENGINEERED SOLUTIONS)
----------------------------------------------------
D1: TEAM CHAMPIONS
{}

D2: PROBLEM DESCRIPTION (5W2H)
{}

D3: IMMEDIATE CONTAINMENT ACTIONS (ICA)
{}

D4: ROOT CAUSE ANALYSIS & 5-WHY TREE
{}
5-WHY CHAIN:
{}

D5: PERMANENT CORRECTIVE ACTIONS (PCA - 100% SOLUTION)
{}

D6: IMPLEMENTATION & VALIDATION RESULTS
{}

D7: PREVENTIVE ACTIONS & POKA-YOKE CONTROLS
{}

D8: TEAM RECOGNITION & CLOSURE
{}
====================================================
AeroFast Pro Senior NPD & Engineering Knowledge Engine",
        r.id,
        r.title,
        r.fastener_type,
        r.material,
        r.severity,
        r.summary,
        p.process_step,
        p.failure_mode,
        p.effect,
        p.s,
        p.o,
        p.d,
        p.rpn(),
        p.cause,
        p.control,
        p.action,
        p.rs,
        p.ro,
        p.rd,
        p.revised_rpn(),
        reduction,
        r.d1,
        r.d2,
        r.d3,
        r.d4,
        r.whys.join("\n"),
        r.d5,
        r.d6,
        r.d7,
        r.d8
    )
}

fn matches(r: &Report, q: &str) -> bool {
    if q.trim().is_empty() {
        return true;
    }
    let q = q.to_lowercase();
    [&r.title, &r.summary, &r.pfmea.process_step, &r.pfmea.failure_mode]
        .iter()
        .any(|s| s.to_lowercase().contains(&q))
}

fn view(r: &Report) -> ReportV {
    let p = &r.pfmea;
    ReportV {
        id: r.id.clone().into(),
        title: r.title.clone().into(),
        severity: r.severity.clone().into(),
        category: r.category.clone().into(),
        summary: r.summary.clone().into(),
        step: p.process_step.clone().into(),
        mode: p.failure_mode.clone().into(),
        effect: p.effect.clone().into(),
        s: p.s,
        o: p.o,
        d: p.d,
        rs: p.rs,
        ro: p.ro,
        rd: p.rd,
        rpn: p.rpn(),
        revised_rpn: p.revised_rpn(),
        reduction: p.reduction_pct(),
        action: p.action.clone().into(),
        d1: r.d1.clone().into(),
        d2: r.d2.clone().into(),
        d3: r.d3.clone().into(),
        d4: r.d4.clone().into(),
        whys: ModelRc::new(VecModel::from(r.whys.iter().map(|w| SharedString::from(w.as_str())).collect::<Vec<_>>())),
        d5: r.d5.clone().into(),
        d6: r.d6.clone().into(),
        d7: r.d7.clone().into(),
        d8: r.d8.clone().into(),
    }
}

fn show_list(app: &App) {
    let e = app.ui.global::<EightD>();
    let q = e.get_search().to_string();
    let lo = app.eightd.borrow();
    let rows: Vec<ReportV> = lo.reports.iter().filter(|r| matches(r, &q)).map(view).collect();
    e.set_reports(ModelRc::new(VecModel::from(rows)));
}

pub fn refresh(app: &App, r: &FastenerCalculationResult) {
    let e = app.ui.global::<EightD>();
    e.set_part(format!("{} ({}, {})", r.thread_label, r.material.name, r.fastener_type.label()).into());
}

pub fn wire(app: &Rc<App>) {
    let e = app.ui.global::<EightD>();
    macro_rules! on {
        ($setter:ident, |$app:ident $(, $arg:ident : $t:ty)*| $body:block) => {{
            let me = Rc::downgrade(app);
            e.$setter(move |$($arg: $t),*| {
                if let Some($app) = me.upgrade() $body
            });
        }};
    }
    on!(on_gen_active, |app| {
        let Some(r) = app.result() else { return };
        let rep = from_active(&r, &stamp());
        app.ui.global::<EightD>().set_expanded(rep.id.clone().into());
        app.eightd.borrow_mut().reports.insert(0, rep);
        show_list(&app);
        app.toast("8D & PFMEA Generated from Active Fastener Inputs!");
    });
    on!(on_save, |app| {
        let Some(r) = app.result() else { return };
        let e = app.ui.global::<EightD>();
        let (step, mode, effect, cause, action) = (e.get_step(), e.get_mode(), e.get_effect(), e.get_cause(), e.get_action());
        let inp = FormInput {
            step: &step,
            mode: &mode,
            effect: &effect,
            cause: &cause,
            action: &action,
            s: e.get_sev().round() as i32,
            o: e.get_occ().round() as i32,
            d: e.get_det().round() as i32,
        };
        match from_form(&r, &inp, &stamp()) {
            Err(msg) => app.toast(&msg),
            Ok(rep) => {
                e.set_expanded(rep.id.clone().into());
                e.set_show_form(false);
                app.eightd.borrow_mut().reports.insert(0, rep);
                show_list(&app);
                app.toast("New Input-Driven 8D & PFMEA Report Created!");
            }
        }
    });
    on!(on_searched, |app| {
        show_list(&app);
    });
    on!(on_toggle, |app, id: SharedString| {
        let e = app.ui.global::<EightD>();
        e.set_expanded(if e.get_expanded() == id { SharedString::new() } else { id });
    });
    on!(on_share, |app, id: SharedString| {
        let lo = app.eightd.borrow();
        if let Some(rep) = lo.reports.iter().find(|r| r.id == id.as_str()) {
            crate::platform::share_text(&format!("Share 8D Report ({})", rep.id), &export_text(rep));
        }
    });
    on!(on_delete, |app, id: SharedString| {
        app.eightd.borrow_mut().reports.retain(|r| r.id != id.as_str());
        let e = app.ui.global::<EightD>();
        if e.get_expanded() == id {
            e.set_expanded(SharedString::new());
        }
        show_list(&app);
        app.toast("Report deleted.");
    });
    on!(on_mic, |app, target: i32| {
        let weak = Rc::downgrade(&app);
        let ok = crate::platform::speech("Dictate 8D / PFMEA detail...", move |text| {
            let (Some(app), Some(t)) = (weak.upgrade(), text) else { return };
            if t.trim().is_empty() {
                return;
            }
            let e = app.ui.global::<EightD>();
            let t: SharedString = t.into();
            match target {
                0 => e.set_step(t),
                1 => e.set_mode(t),
                2 => e.set_effect(t),
                3 => e.set_cause(t),
                _ => e.set_action(t),
            }
            app.toast("Voice dictated successfully!");
        });
        if !ok {
            app.toast("Speech recognition not available on this device.");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_rules_follow_aiag_vda() {
        let r = crate::state::AppState::default().calculate();
        let mut inp = FormInput { step: "Heading", mode: "Crack", effect: "e", cause: "c", action: "a", s: 9, o: 6, d: 5 };
        let rep = from_form(&r, &inp, "1234").unwrap();
        assert_eq!(rep.id, "8D-INPUT-1234");
        assert_eq!(rep.severity, "CRITICAL");
        assert_eq!(rep.pfmea.rpn(), 270);
        assert_eq!(rep.pfmea.revised_rpn(), 18);
        assert_eq!(rep.pfmea.reduction_pct(), 93);
        // Revised S stays 9, so an initial S of 10 would need a design change
        inp.s = 10;
        assert!(from_form(&r, &inp, "1").unwrap_err().contains("Severity only drops"));
        inp.s = 7;
        inp.o = 1;
        inp.d = 1;
        assert!(from_form(&r, &inp, "1").unwrap_err().contains("cannot be worse"));
        inp.step = " ";
        assert!(from_form(&r, &inp, "1").unwrap_err().starts_with("Please enter"));
    }

    #[test]
    fn active_report_and_export() {
        let r = crate::state::AppState::default().calculate();
        let rep = from_active(&r, "0042");
        assert!(rep.id.starts_with("8D-ACTIVE-"));
        assert_eq!(rep.whys.len(), 5);
        let t = export_text(&rep);
        assert!(t.starts_with("====="));
        assert!(t.contains("REPORT ID: 8D-ACTIVE-0042"));
        assert!(t.ends_with("AeroFast Pro Senior NPD & Engineering Knowledge Engine"));
    }
}
