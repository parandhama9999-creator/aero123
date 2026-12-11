//! The Sizing tab's exports: the parametric DXF (port of CadDxfGenerator.kt) and the inspection traveler
//! (port of InspectionReportGenerator.kt). Calculated values only; the traveler is not a test certificate.

use crate::fmt::d;
use aerofast_engine::calculation::FastenerCalculationResult;
use aerofast_engine::poka_yoke;

fn round(v: f64, dp: i32) -> f64 {
    let m = 10f64.powi(dp);
    (v * m).round() / m
}

/// "yyyy-MM-dd HH:mm:ss" (UTC).
fn timestamp() -> String {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_millis() as i64).unwrap_or(0);
    let s = ms.div_euclid(1000).rem_euclid(86_400);
    format!("{} {:02}:{:02}:{:02}", crate::ai::offline::date_of(ms), s / 3600, (s % 3600) / 60, s % 60)
}

pub fn dxf(r: &FastenerCalculationResult) -> String {
    let (dd, p, l, lt, blank) = (r.nominal_dia_mm, r.pitch_mm, r.length_mm, r.thread_length_mm, r.blank_target_dia);
    // Head from the standard's dimension table where the app has one; the generic proportions only as a fallback
    let hw = r.head_dimensions.as_ref().map(|h| h.across_flats_s).unwrap_or(dd * 1.5);
    let hh = r.head_dimensions.as_ref().map(|h| h.head_height_k).unwrap_or(dd * 0.7);
    let mut s = String::from("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n0\nENDSEC\n");
    s += "0\nSECTION\n2\nTABLES\n0\nENDSEC\n";
    s += "0\nSECTION\n2\nENTITIES\n";
    s += &format!("0\nLINE\n8\nAXIS\n10\n0.0\n20\n-{}\n30\n0.0\n11\n0.0\n21\n{}\n31\n0.0\n", d(hh + 5.0), d(l + 5.0));
    s += &format!("0\nLINE\n8\nOUTLINE\n10\n0.0\n20\n0.0\n30\n0.0\n11\n{}\n21\n0.0\n", d(hw / 2.0));
    s += &format!("0\nLINE\n8\nOUTLINE\n10\n{}\n20\n0.0\n30\n0.0\n11\n{}\n21\n{}\n31\n0.0\n", d(hw / 2.0), d(hw / 2.0), d(hh));
    s += &format!("0\nLINE\n8\nOUTLINE\n10\n{}\n20\n{}\n30\n0.0\n11\n{}\n21\n{}\n31\n0.0\n", d(hw / 2.0), d(hh), d(dd / 2.0), d(hh));
    s += &format!("0\nLINE\n8\nOUTLINE\n10\n{}\n20\n{}\n30\n0.0\n11\n{}\n21\n{}\n31\n0.0\n", d(dd / 2.0), d(hh), d(dd / 2.0), d(l));
    s += &format!("0\nLINE\n8\nOUTLINE\n10\n{}\n20\n{}\n30\n0.0\n11\n0.0\n21\n{}\n31\n0.0\n", d(dd / 2.0), d(l), d(l));
    let mut z = l - lt;
    while z < l - p {
        s += &format!("0\nLINE\n8\nTHREADS\n10\n{}\n20\n{}\n30\n0.0\n11\n{}\n21\n{}\n31\n0.0\n", d(dd / 2.0), d(z), d(blank / 2.0), d(z + p / 2.0));
        s += &format!("0\nLINE\n8\nTHREADS\n10\n{}\n20\n{}\n30\n0.0\n11\n{}\n21\n{}\n31\n0.0\n", d(blank / 2.0), d(z + p / 2.0), d(dd / 2.0), d(z + p));
        z += p;
    }
    s += "0\nENDSEC\n0\nEOF\n\n";
    s += "========================================================\n";
    s += "         AEROFAST PRO - CAD & DXF PARAMETRIC SPEC       \n";
    s += "========================================================\n";
    s += &format!(" Generated Timestamp: {}\n", timestamp());
    s += &format!(" Part Name      : {}\n", r.thread_label);
    s += &format!(" Standard       : {} ({})\n", r.standard.code(), r.standard.label());
    s += &format!(" Nominal Diameter: {} mm\n", d(dd));
    s += &format!(" Pitch          : {} mm\n", d(p));
    s += &format!(" Total Length   : {} mm\n", d(l));
    s += &format!(" Thread Length  : {} mm\n", d(lt));
    s += &format!(" Pre-Roll Blank : {} mm\n", d(blank));
    s += &format!(" Head Width A/F : {} mm\n", d(round(hw, 2)));
    s += &format!(" Head Height    : {} mm\n", d(round(hh, 2)));
    s += &format!(" Material Grade : {}\n", r.material.name);
    s += "========================================================\n";
    s
}

pub fn inspection(r: &FastenerCalculationResult) -> String {
    let ht = &r.heat_treatment_spec;
    let c = &r.currency_symbol;
    let line = "--------------------------------------------------------\n";
    let mut s = String::new();
    s += "========================================================\n";
    s += "         AEROFAST PRO - INSPECTION TRAVELER & MTC       \n";
    s += "       MATERIAL TEST CERTIFICATE & QUALITY RECORD       \n";
    s += "========================================================\n";
    s += &format!(" Generated Date: {}\n", timestamp());
    s += " Standard Compliance: ISO 898-1 / AS9100D / AMS Spec\n";
    s += line;
    s += "\n1. PART & SPECIFICATION IDENTIFICATION\n";
    s += line;
    s += &format!(" Fastener Type    : {}\n", r.fastener_type.label());
    s += &format!(" Product Standard : {} ({})\n", r.standard.code(), r.standard.label());
    s += &format!(" Thread Designation: {}\n", r.thread_label);
    s += &format!(" Nominal Diameter : {} mm\n", d(r.nominal_dia_mm));
    s += &format!(" Pitch            : {} mm\n", d(r.pitch_mm));
    s += &format!(" Shank Length     : {} mm (Thread Length: {} mm)\n", d(r.length_mm), d(r.thread_length_mm));
    s += &format!(" Tolerance Class  : {}\n", r.thread_class);
    s += &format!(" Batch Quantity   : {} pcs\n\n", r.batch_qty);
    s += "2. MATERIAL & METALLURGY REQUIREMENTS (attach mill MTC)\n";
    s += line;
    s += &format!(" Material Grade   : {}\n", r.material.name);
    s += &format!(" Raw Wire Sourcing: {}\n", r.raw_material_sourcing_uts);
    s += &format!(" Target UTS       : {} MPa\n", d(r.post_forging_target_uts_mpa));
    s += &format!(" Min Yield Strength: {} MPa\n", d(r.yield_strength_mpa));
    s += &format!(" Material Density : {} g/cm³\n", d(r.material.density));
    s += &format!(" Surface Coating  : {} ({})\n\n", r.coating.label(), r.coating_spec_text);
    s += "3. MECHANICAL LOAD & TORQUE CAPACITIES\n";
    s += line;
    s += &format!(" Tensile Stress Area (As): {} mm²\n", d(r.stress_area_as_mm2));
    s += &format!(" Tensile Breaking Load  : {} kN\n", d(r.tensile_breaking_load_kn));
    s += &format!(" Proof Load Capacity    : {} kN\n", d(r.proof_load_kn));
    s += &format!(" Recommended Clamp Load : {} kN\n", d(round(r.proof_load_kn * 0.75, 2)));
    s += &format!(" Tightening Torque      : {} N·m\n\n", d(round(r.proof_load_kn * 0.75 * r.nominal_dia_mm * 0.2, 1)));
    s += "4. HEAT TREATMENT & POKA-YOKE QUALITY GATES\n";
    s += line;
    s += &format!(" Austenitizing Temp : {}\n", ht.austenitizing_or_solution_temp_c);
    s += &format!(" Soaking Time     : {}\n", ht.soaking_time_minutes);
    s += &format!(" Quench Medium    : {}\n", ht.quench_medium);
    s += &format!(" Tempering / Aging: {} for {}\n", ht.tempering_or_aging_temp_c, ht.tempering_or_aging_time_hours);
    s += &format!(" Target Hardness  : {}\n", ht.target_hardness_hrc);
    s += &format!(
        " Hydrogen Baking  : {}\n\n",
        if r.has_hydrogen_embrittlement_risk { format!("MANDATORY -> {}", ht.hydrogen_baking_cycle) } else { "EXEMPT / NOT REQUIRED".into() }
    );
    s += "4B. ENGINEERING POKA-YOKE GATE\n";
    s += line;
    s += &poka_yoke::report_section(&r.poka_yoke_issues);
    s += "\n";
    s += "5. SHOP-FLOOR TOOLING SUMMARY\n";
    s += line;
    s += &format!(" Pre-Roll Blank Dia: {} mm (Tol: ±{})\n", d(r.blank_target_dia), d(r.blank_tol_half));
    s += &format!(" Recommended Mach : {}\n", r.recommended_machine);
    s += &format!(" Die/Punch Steels : {}\n", r.material.die_tooling);
    s += &format!(" Lubrication      : {}\n\n", r.material.lubrication_coating);
    s += "6. COMMERCIAL QUOTATION SUMMARY\n";
    s += line;
    s += &format!(" Material Cost    : {c}{}\n", d(r.cost_raw_material));
    s += &format!(" Forging/Heading  : {c}{}\n", d(r.cost_forging_heading));
    s += &format!(" Heat Treatment   : {c}{}\n", d(r.cost_heat_treatment));
    s += &format!(" Inspection / NDT : {c}{}\n", d(r.cost_inspection_ndt));
    s += &format!(" Final Unit Price : {c}{}\n", d(r.final_unit_price));
    s += &format!(" Total Batch Price: {c}{}\n\n", d(r.batch_total_price));
    s += "========================================================\n";
    // The app calculates specifications; it never certifies parts it has not measured
    s += if r.is_release_blocked() { " STATUS: RELEASE BLOCKED BY POKA-YOKE (see section 4B)\n" } else { " STATUS: ENGINEERING SPECIFICATION - attach measured results before release\n" };
    s += " INSPECTED BY: ______________________  Date: __________\n";
    s += "========================================================\n";
    s += "\nNOTE: Generated by AeroFast Pro as an engineering reference. Verify against the current standard, the customer drawing and the qualified process before release.\n";
    s
}

fn safe(label: &str) -> String {
    label.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
}

pub fn share_dxf(app: &crate::App, r: &FastenerCalculationResult) {
    let dir = app.cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let p = dir.join(format!("AeroFast_CAD_Model_{}.dxf", safe(&r.thread_label)));
    if std::fs::write(&p, dxf(r)).is_ok() {
        crate::platform::share_files(&[p], "application/dxf", &format!("AeroFast Pro CAD DXF Model - {}", r.thread_label));
    }
}

pub fn share_inspection(app: &crate::App, r: &FastenerCalculationResult) {
    let dir = app.cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let p = dir.join(format!("AeroFast_Inspection_Traveler_{}.txt", safe(&r.thread_label)));
    if std::fs::write(&p, inspection(r)).is_ok() {
        crate::platform::share_files(&[p], "text/plain", &format!("AeroFast Pro Inspection Traveler - {}", r.thread_label));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dxf_and_traveler_are_complete() {
        let r = crate::state::AppState::default().calculate();
        let x = dxf(&r);
        assert!(x.starts_with("0\nSECTION\n2\nHEADER\n9\n$ACADVER"));
        assert!(x.contains("0\nENDSEC\n0\nEOF\n"));
        assert!(x.contains(" Nominal Diameter: 10.0 mm"));
        let t = inspection(&r);
        assert!(t.contains("4B. ENGINEERING POKA-YOKE GATE"));
        assert!(t.contains(" Pitch            : 1.5 mm"));
        assert!(t.trim_end().ends_with("qualified process before release."));
    }
}
