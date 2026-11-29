//! The material list the app works with: the engine's catalogue, the preset alloys a user can add from the
//! catalogue dialog, and alloys the user types in (validated before they can be used).

use aerofast_engine::catalog::{self, HeatTreatmentSpec, MaterialInfo};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// Pre-engineered alloys that are not in the default catalogue but can be added from the catalogue dialog.
pub static CANDIDATES: LazyLock<Vec<MaterialInfo>> =
    LazyLock::new(|| serde_json::from_str(include_str!("custom_candidates.json")).expect("custom_candidates.json"));

/// User-entered alloy properties.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomMaterialInput {
    pub key: String,
    pub name: String,
    pub uts_mpa: f64,
    pub yield_mpa: f64,
    pub density: f64,
    pub km: f64,
    pub vc: f64,
    pub is_aero: bool,
    pub hardness: String,
    pub standard: String,
}

/// Problems with the input; empty means it is safe to register.
pub fn validate(input: &CustomMaterialInput) -> Vec<String> {
    let mut e = Vec::new();
    let key_ok = (2..=20).contains(&input.key.len()) && input.key.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    if !key_ok {
        e.push("Alloy code: 2–20 characters, A–Z, 0–9 or _".to_string());
    }
    if catalog::material(&input.key).is_some() {
        e.push(format!("Alloy code {} is a built-in material and cannot be overwritten", input.key));
    }
    if input.name.trim().is_empty() {
        e.push("Enter the full material name".into());
    }
    if !(100.0..=2500.0).contains(&input.uts_mpa) {
        e.push("UTS must be 100–2500 MPa".into());
    }
    if input.yield_mpa <= 0.0 || input.yield_mpa >= input.uts_mpa {
        e.push("Yield must be above 0 and below UTS".into());
    } else if input.yield_mpa < 0.3 * input.uts_mpa {
        e.push("Yield below 30% of UTS is not realistic for a fastener alloy".into());
    }
    if !(1.5..=20.0).contains(&input.density) {
        e.push("Density must be 1.5–20 g/cm³".into());
    }
    if !(0.0..=0.05).contains(&input.km) {
        e.push("km blank factor must be 0–0.05".into());
    }
    if !(5.0..=600.0).contains(&input.vc) {
        e.push("Cutting speed Vc must be 5–600 m/min".into());
    }
    if input.standard.trim().is_empty() {
        e.push("Enter the material/heat-treatment specification".into());
    }
    e
}

pub fn build(input: &CustomMaterialInput) -> MaterialInfo {
    let per = format!("Per {}", input.standard);
    let mut ht = HeatTreatmentSpec::new(
        &per,
        &per,
        &per,
        &per,
        &per,
        if input.hardness.trim().is_empty() { &per } else { &input.hardness },
        input.uts_mpa >= 1000.0,
        "190°C – 220°C for 8 to 24 hrs if electroplated (ISO 4042)",
        &input.standard,
    );
    // No invented temperatures: a custom alloy's cycle must come from its specification
    ht.preheat_temp_c = per.clone();
    ht.preheat_soak_time = per.clone();
    ht.atmosphere = per.clone();
    ht.quench_details = per.clone();
    ht.cooling_method = per.clone();
    ht.target_uts_mpa = format!("{} MPa", input.uts_mpa as i64);
    MaterialInfo {
        key: input.key.clone(),
        name: input.name.trim().to_string(),
        density: input.density,
        uts: input.uts_mpa,
        vc: input.vc,
        feed: if input.is_aero { 0.12 } else { 0.18 },
        doc: if input.is_aero { 0.8 } else { 1.5 },
        rate_inr: 500.0,
        km: input.km,
        is_aero: input.is_aero,
        has_high_hardness: input.uts_mpa >= 1000.0,
        heading_spm: if input.is_aero { 60 } else { 100 },
        insert_spec: if input.is_aero { "CNMG 120408-SM (ISO S)" } else { "CNMG 120408-PM (ISO P)" }.into(),
        heat_treatment: format!("Per {} (custom alloy - define the cycle on the traveller).", input.standard),
        lubrication_coating: "Per material supplier recommendation.".into(),
        die_tooling: "GT55 Carbide + ASP30 Punch.".into(),
        raw_material_sourcing_uts_mpa: per.clone(),
        post_forging_target_uts_mpa: input.uts_mpa,
        yield_strength_mpa: input.yield_mpa,
        min_elongation_pct: 12.0,
        reduction_of_area_z_pct: 40.0,
        flow_stress_coeff_k: input.uts_mpa * 1.15,
        strain_hardening_n: 0.15,
        heat_treatment_spec: ht,
        estimated_from: None,
        data_sources: Vec::new(),
    }
}

/// Every material available now: the catalogue, then the user's own alloys and the presets they added.
pub fn all(custom: &[CustomMaterialInput], presets: &[String]) -> Vec<MaterialInfo> {
    let mut v: Vec<MaterialInfo> = catalog::materials().to_vec();
    for c in custom {
        if !v.iter().any(|m| m.key == c.key) {
            v.push(build(c));
        }
    }
    for p in CANDIDATES.iter().filter(|m| presets.contains(&m.key)) {
        if !v.iter().any(|m| m.key == p.key) {
            v.push(p.clone());
        }
    }
    v
}

pub fn find(key: &str, custom: &[CustomMaterialInput], presets: &[String]) -> Option<MaterialInfo> {
    catalog::material(key)
        .cloned()
        .or_else(|| custom.iter().find(|c| c.key == key).map(build))
        .or_else(|| CANDIDATES.iter().find(|m| m.key == key && presets.contains(&m.key)).cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_load_and_custom_alloys_validate() {
        assert_eq!(CANDIDATES.len(), 3);
        let mut c = CustomMaterialInput {
            key: "MYALLOY".into(),
            name: "My alloy".into(),
            uts_mpa: 900.0,
            yield_mpa: 700.0,
            density: 7.85,
            km: 0.02,
            vc: 120.0,
            is_aero: false,
            hardness: String::new(),
            standard: "ACME 1".into(),
        };
        assert!(validate(&c).is_empty(), "{:?}", validate(&c));
        c.key = "4135".into();
        assert!(!validate(&c).is_empty());
        assert_eq!(all(&[], &["INVAR36".into()]).len(), catalog::materials().len() + 1);
    }
}
