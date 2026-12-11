//! Port of SoftAnnealEngine.kt: the wire-preparation anneal before heading, and the spheroidize furnace cycle.

use crate::catalog::MaterialInfo;
use crate::gen_enums::{AnnealRoute, MaterialFamily, StainlessType};
use crate::jfmt::{self, d as dstr};
use crate::poka_yoke;
use crate::steel;
use crate::tensile::find_numbers;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoftAnnealSpec {
    pub route: AnnealRoute,
    pub in_house_anneal_needed: bool,
    pub supplied_condition: String,
    pub temperature_c: String,
    pub soak_time: String,
    pub cooling_rate: String,
    pub atmosphere: String,
    pub target_uts_mpa: String,
    pub target_hardness_hb: String,
    pub target_hardness_hrb: String,
    pub structure_target: String,
    pub standard_reference: String,
    pub softening_ratio: Option<f64>,
    pub unsourced: Vec<String>,
    pub notes: Vec<String>,
    pub cycle_source: String,
    pub cycle_confidence: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MillAnnealCycle {
    pub temperature_c: &'static str,
    pub hold: &'static str,
    pub cooling: &'static str,
    pub source: &'static str,
    pub confidence: &'static str,
    pub note: &'static str,
    /// Soak the shop runs regardless of section, in hours (None = the 1 h per 25 mm rule).
    pub shop_soak_h: Option<f64>,
}

const HIGH: &str = "High — producer / supplier datasheet";
const MEDIUM: &str = "Medium — consistent secondary sources";
const DISPUTED: &str = "Medium — sources disagree";
const LOW: &str = "Low — verify against GOST / TU before use";

const A286_TEMP: &str = "982 °C (1800 °F) for heading wire — the softest condition (about 620 MPa); 899 °C (1650 °F) leaves the wire stronger";
const A286_SOURCE: &str = "Aircraft Materials; High Temp Metals; Rolled Alloys (AMS 5731 / 5732 / 5737); ATI and Upmet A286 datasheets";
const A286_NOTE: &str = "ATI supplies solution-annealed A286 at 724 MPa (105 ksi) maximum tensile and 90 HRB maximum; Upmet reports about 620 MPa (90 ksi) after 982 °C.";

const fn mc(temperature_c: &'static str, hold: &'static str, cooling: &'static str, source: &'static str, confidence: &'static str, note: &'static str) -> MillAnnealCycle {
    MillAnnealCycle { temperature_c, hold, cooling, source, confidence, note, shop_soak_h: None }
}

pub const MILL_ANNEAL: &[(&str, MillAnnealCycle)] = &[
    ("TI_GR5", mc("704 – 788 °C (1300 – 1450 °F)", "2 h", "Air cool", "Rolled Alloys 6Al-4V datasheet", HIGH, "")),
    ("TI_GR23", mc("704 – 732 °C (1300 – 1350 °F)", "1 – 8 h", "Air cool", "ATI 6-4 ELI datasheet (AMS 4930, annealed)", HIGH, "")),
    ("TI_6242", mc("704 – 843 °C (1300 – 1550 °F)", "", "Air cool", "TIMET 6242 datasheet", HIGH, "Duplex anneal alternative: 899 °C 30 min AC, then 788 °C 15 min AC.")),
    ("TI_GR1", mc("649 – 760 °C (1200 – 1400 °F)", "6 min – 2 h", "Air cool", "Corrosion Materials / Rolled Alloys CP Ti datasheets", HIGH, "")),
    ("VT16", mc("770 – 790 °C", "2 h", "Furnace cool 1 – 5 °C/min to 500 °C, then air", "TsKBA standard process", HIGH, "")),
    ("INCONEL718", MillAnnealCycle {
        temperature_c: "1010 °C (1850 °F) — shop practice, at the top of the AMS 5662 band 927 – 1010 °C",
        hold: "1 h at temperature (shop practice)",
        cooling: "Rapid cool, usually water quench; air cool or faster for thin wire. Never furnace cool",
        source: "Shop practice; AMS 5662 band from the Special Metals INCONEL 718 bulletin, AMS 5662 supplier data sheet, voestalpine 718",
        confidence: HIGH,
        note: concat!(
            "1010 °C is the upper limit of AMS 5662: control the furnace so the load does not overshoot it. ",
            "A slow cool or a hold between about 600 and 1000 °C precipitates γ″ / δ and leaves the wire hard: the usual reason a 718 anneal does not soften. Annealed 718 is about 28 HRC max (voestalpine). Above about 990 – 1010 °C δ dissolves and the grain grows fast."
        ),
        shop_soak_h: Some(1.0),
    }),
    ("A286", mc(A286_TEMP, "1 h", "Water or oil quench", A286_SOURCE, HIGH, A286_NOTE)),
    ("A453_660", mc(A286_TEMP, "1 h", "Water or oil quench", A286_SOURCE, HIGH, A286_NOTE)),
    ("WASPALOY", mc(
        "996 – 1038 °C (1825 – 1900 °F); 1049 °C (1920 °F) quoted for wire",
        "1 – 4 h (Upmet 1 h, Haynes 2 h, Special Metals 4 h)",
        "Rapid: oil or water quench; air cool only for thin wire",
        "Special Metals Waspaloy (heat treatment B); Haynes; Upmet AMS 5706; Alloy Wire",
        HIGH,
        "Heat through 650 – 870 °C as fast as possible to avoid strain-age cracking. A slow cool precipitates γ′ and leaves the wire hard. The γ′ solvus is about 1032 – 1043 °C (1890 – 1910 °F), where grain growth also begins (CarTech).",
    )),
    ("RENE41", mc("1066 – 1080 °C (1950 – 1975 °F)", "4 h", "Air cool", "Alfa Chemistry; High Temp Metals", DISPUTED, "Heat fast through 650 – 870 °C (strain-age cracking). Catalogue hardening cycle tops out at 1120 °C, above these sources.")),
    ("INCONEL625", mc("982 °C typical (Grade 1, 871 °C min)", "", "Air cool", "Langley Alloys; Rickard Metals", DISPUTED, "Grade 1 anneal for cold forming. The catalogue's 1090 – 1150 °C is the Grade 2 solution, which coarsens grain.")),
    ("INCONEL_600", mc("1010 °C (1850 °F)", "15 min", "", "Total Materia (citing Special Metals); Austral Wright", MEDIUM, "Brief exposure to 1040 °C also softens without coarse grain.")),
    ("HASTELLOY_C276", mc("1121 °C (2050 °F)", "", "Water quench (fast air only below 10 mm)", "HPAlloys; AZoM", MEDIUM, "Slow cooling precipitates carbides and destroys corrosion resistance.")),
    ("MONEL_K500", mc("982 – 1038 °C (1800 – 1900 °F)", "", "Water quench", "High Temp Metals; Metal Suppliers Online", MEDIUM, "")),
    ("MP159", mc("1038 – 1052 °C (1900 – 1925 °F)", "4 – 8 h", "Water quench", "Aircraft Materials / UPMET MP159 (AMS 5842)", MEDIUM, "Solution-treated stock is the soft condition; strength comes from work-strengthening plus aging.")),
    ("INCONEL_X750", mc("982 °C ± 14 °C (1800 °F)", "", "Air cool or faster", "Total Materia Inconel X-750", MEDIUM, "")),
    ("TI_BETA_C", mc("788 – 927 °C (1450 – 1700 °F) solution treat", "", "", "Total Materia Ti-3Al-8V-6Cr-4Mo-4Zr", MEDIUM, "Beta alloy: the solution-treated condition is the soft, cold-formable one. Re-solution between blows, age after forming.")),
    ("10KH11N23T3MR", mc("≈ 1000 – 1050 °C (unconfirmed)", "", "Air", "Garbled table in a TsKBA amendment only", LOW, "")),
];

pub fn mill_anneal(key: &str) -> Option<&'static MillAnnealCycle> {
    MILL_ANNEAL.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
}

const A1_PLAIN_CARBON_C: f64 = 723.0;

/// Brinell from tensile strength for steel (ASTM A370 / SAE J417 basis): HB = Rm / 3.38.
pub const HB_PER_MPA: f64 = 3.38;

/// ASTM A370 steel HB -> HRB, piecewise over the annealed range.
pub fn hb_to_hrb(hb: f64) -> Option<f64> {
    const PTS: [(f64, f64); 7] = [(100.0, 56.2), (120.0, 66.7), (140.0, 75.0), (160.0, 83.0), (180.0, 89.0), (200.0, 93.0), (220.0, 97.0)];
    if hb < PTS[0].0 || hb > PTS[PTS.len() - 1].0 {
        return None;
    }
    for i in 0..PTS.len() - 1 {
        let (x0, y0) = PTS[i];
        let (x1, y1) = PTS[i + 1];
        if hb >= x0 && hb <= x1 {
            return Some(y0 + (hb - x0) / (x1 - x0) * (y1 - y0));
        }
    }
    None
}

/// Pulls "480 – 560" out of "480 – 560 MPa (Spheroidized Annealed Wire, >85% globular)".
/// Only numbers before the first "MPa" count, so a standard number in the text ("Rm not published ... AMS 5842")
/// is never read as a strength.
pub fn parse_uts_range(s: &str) -> Option<(f64, f64)> {
    let end = s.to_ascii_uppercase().find("MPA")?;
    let range: Vec<f64> = find_numbers(&s[..end]).into_iter().filter(|&v| v >= 100.0).collect();
    match range.len() {
        0 => None,
        1 => Some((range[0], range[0])),
        _ => Some((range[0], range[1])),
    }
}

fn fmt0(v: f64) -> String {
    jfmt::f(v, 0)
}

/// Kotlin substringAfter / substringBeforeLast: the whole string when the delimiter is missing.
fn substring_after<'a>(s: &'a str, d: &str) -> &'a str {
    s.find(d).map(|i| &s[i + d.len()..]).unwrap_or(s)
}
fn substring_before_last<'a>(s: &'a str, d: &str) -> &'a str {
    s.rfind(d).map(|i| &s[..i]).unwrap_or(s)
}

/// The shop's requirement for headable wire: tensile strength after the anneal, MPa.
pub const HEADING_RM_MIN: f64 = 500.0;
pub const HEADING_RM_MAX: f64 = 700.0;

#[derive(Clone, Copy, PartialEq)]
enum Reach {
    Yes,
    Borderline,
    No,
}

/// Published softest-condition strengths for the grades that sit at or above the requirement, with the source.
const HEADING_REFS: &[(&str, Reach, &str, &str)] = &[
    ("4140", Reach::Yes, "about 630 MPa spheroidize annealed (+AC, 42CrMo4)", "EN 10263-4 grade data (SteelNumber, Matmatch)"),
    ("42CRMO4", Reach::Yes, "about 630 MPa spheroidize annealed (+AC)", "EN 10263-4 grade data (SteelNumber, Matmatch)"),
    ("41CR4", Reach::Yes, "about 620 MPa spheroidize annealed (+AC)", "EN 10263-4 grade data (Matmatch)"),
    ("A286", Reach::Yes, "about 620 MPa after solution treatment at 982 °C; 724 MPa max as supplied", "ATI and Upmet A286 datasheets"),
    ("A453_660", Reach::Yes, "about 620 MPa after solution treatment at 982 °C; 724 MPa max as supplied (A286-type)", "ATI and Upmet A286 datasheets"),
    ("MONEL_K500", Reach::Yes, "about 638 MPa annealed and water quenched", "Special Metals MONEL K-500 datasheet"),
    ("H11_H13", Reach::Borderline, "about 690 MPa annealed (192 – 235 HB), H13 data", "H13 producer datasheets"),
    ("INCOLOY_825", Reach::Borderline, "about 690 – 720 MPa annealed", "Special Metals INCOLOY 825 bulletin; corrosion-alloy data tables"),
    ("4340", Reach::Borderline, "about 690 – 745 MPa annealed (217 HB)", "4340 producer and supplier datasheets"),
    ("DUPLEX_2205", Reach::Borderline, "620 – 655 MPa specified minimum annealed; heats commonly test higher", "Ulbrich, Rolled Alloys, Langley Alloys 2205 datasheets"),
    ("INCONEL718", Reach::No, "790 – 1000 MPa annealed wire (830 – 965 MPa after 980 °C); 788 MPa measured after the shop's 1010 °C / 1 h", "Specialty Metals INCONEL 718 wire and strip datasheets; shop test"),
    ("WASPALOY", Reach::No, "about 890 – 1070 MPa solution annealed", "Haynes Waspaloy datasheet"),
    ("TI_GR5", Reach::No, "above 825 MPa: AMS 4928 annealed sets 825 MPa minimum yield", "SAE AMS 4928"),
    ("17_4PH", Reach::No, "about 1030 MPa in Condition A, and still about 850 MPa over-aged (H1150-M)", "17-4PH producer datasheets (ASTM A564 / AMS 5643)"),
];

/// Supply states that are work-hardened or aged, not annealed: their catalogue Rm is not the soft wire.
const HARD_SUPPLY: &[&str] = &["COLD DRAWN", "HALF-HARD", "HALF HARD", "HARD DRAWN", "STRAIN HARDENED", "FORGED STOCK", "EXTRUDED", "T4", "T6", "T7", "T8", "T9"];

fn supplied_hard(cond_upper: &str) -> bool {
    HARD_SUPPLY.iter().any(|k| {
        cond_upper.match_indices(k).any(|(i, _)| {
            let before = cond_upper[..i].chars().next_back();
            let after = cond_upper[i + k.len()..].chars().next();
            // temper codes as whole words: "T6", "T736", but not inside another word
            !before.is_some_and(|c| c.is_ascii_alphanumeric()) && (k.len() > 2 || !after.is_some_and(|c| c.is_ascii_alphabetic()))
        })
    })
}

/// The soft-anneal card's first line: can this grade be cold forged from wire annealed to the shop's
/// 500 – 700 MPa heading requirement, and how soft does the wire get.
fn heading_requirement_note(material: &MaterialInfo, route: AnnealRoute, uts: Option<(f64, f64)>) -> String {
    let band = format!("{} – {} MPa", fmt0(HEADING_RM_MIN), fmt0(HEADING_RM_MAX));
    if let Some((_, reach, value, source)) = HEADING_REFS.iter().find(|r| r.0.eq_ignore_ascii_case(&material.key)) {
        return match reach {
            Reach::Yes => format!("Cold forging ✔ — the {band} heading requirement is met when the anneal below is run in full: {value} ({source})."),
            Reach::Borderline => format!(
                "Cold forging possible, at the top of the {band} heading band: {value} ({source}). Run the full anneal below, order wire certified ≤ {} MPa, and accept each heat on its certificate.",
                fmt0(HEADING_RM_MAX)
            ),
            Reach::No => format!(
                "Cold forging at {band}: not reachable by annealing — the softest published condition is {value} ({source}). Head warm / hot, choose another grade, or agree a deviation with the customer."
            ),
        };
    }
    let cond = material.raw_material_sourcing_uts_mpa.to_uppercase();
    if cond.contains("NO ANNEAL") {
        return format!(
            "Cold forged / driven as received: the catalogue supplies this grade in its working temper with no anneal ({}). The {band} band is for annealed steel wire and does not apply here.",
            material.raw_material_sourcing_uts_mpa
        );
    }
    let Some((lo, hi)) = uts else {
        return format!("Cold forging: no annealed strength is published for this grade in the catalogue — take it from the wire supplier's certificate and check it against {band}.");
    };
    let range = format!("{} – {} MPa", fmt0(lo), fmt0(hi));
    if route == AnnealRoute::ANNEAL_REQUIRED || supplied_hard(&cond) {
        return format!(
            "Cold forging: the catalogue's {range} is the hard supply state ({}), not annealed wire. Anneal before heading (or buy annealed wire): the annealed wire is softer than this — check its value against {band} on the certificate.",
            if cond.contains('(') { substring_before_last(substring_after(&material.raw_material_sourcing_uts_mpa, "("), ")") } else { material.raw_material_sourcing_uts_mpa.as_str() }
        );
    }
    if hi < HEADING_RM_MIN {
        format!("Cold forging ✔ — very soft: annealed wire {range}, below the {band} band, so it forms even more easily. The finished strength comes from the cold work and any later heat treatment, not from the wire.")
    } else if hi <= HEADING_RM_MAX {
        format!("Cold forging ✔ — annealed wire {range}, within the {band} heading requirement or softer.")
    } else if lo <= HEADING_RM_MAX {
        format!(
            "Cold forging possible: the annealed range {range} runs above {} MPa. Run the full anneal below, order wire certified ≤ {} MPa, and accept each heat on its certificate.",
            fmt0(HEADING_RM_MAX),
            fmt0(HEADING_RM_MAX)
        )
    } else {
        format!(
            "Cold forging at {band}: not reachable by annealing on the catalogue's data — the annealed wire starts at {} MPa and no softer published condition is on file. Head warm / hot, ask the wire supplier for its softest condition, or agree a deviation.",
            fmt0(lo)
        )
    }
}

pub fn build(material: &MaterialInfo) -> SoftAnnealSpec {
    let supplied = material.raw_material_sourcing_uts_mpa.clone();
    let cond = supplied.to_uppercase();
    let family = poka_yoke::material_family(material);
    let solution_temp = material.heat_treatment_spec.austenitizing_or_solution_temp_c.clone();

    let supplied_hard = cond.contains("COLD DRAWN") || cond.contains("HALF-HARD") || cond.contains("HALF HARD");
    use MaterialFamily as MF;
    let route = if supplied_hard {
        AnnealRoute::ANNEAL_REQUIRED
    } else if family == MF::CARBON_ALLOY_STEEL && !steel::can_spheroidise(material) {
        AnnealRoute::SOLUTION_ANNEAL
    } else if family == MF::CARBON_ALLOY_STEEL {
        AnnealRoute::SPHEROIDIZE
    } else if family == MF::STAINLESS {
        AnnealRoute::SOLUTION_ANNEAL
    } else if family == MF::ALUMINUM || cond.contains("CONDITION O") {
        AnnealRoute::O_TEMPER
    } else if family == MF::TITANIUM || family == MF::NICKEL_SUPERALLOY {
        AnnealRoute::MILL_ANNEALED
    } else if family == MF::COPPER_ALLOY {
        AnnealRoute::O_TEMPER
    } else {
        AnnealRoute::MILL_ANNEALED
    };

    let uts = parse_uts_range(&supplied);
    let mut unsourced: Vec<String> = Vec::new();
    let mut notes: Vec<String> = Vec::new();

    let is_steel = family == MF::CARBON_ALLOY_STEEL || family == MF::STAINLESS;
    let mut hb_text = String::new();
    let mut hrb_text = String::new();
    match uts {
        Some((lo_u, hi_u)) if is_steel => {
            let hb_lo = lo_u / HB_PER_MPA;
            let hb_hi = hi_u / HB_PER_MPA;
            hb_text = format!("{} – {} HB (derived: Rm / {})", fmt0(hb_lo), fmt0(hb_hi), dstr(HB_PER_MPA));
            match (hb_to_hrb(hb_lo), hb_to_hrb(hb_hi)) {
                (Some(lo), Some(hi)) => hrb_text = format!("≈ {} – {} HRB (ASTM A370 conversion)", fmt0(lo), fmt0(hi)),
                _ => unsourced.push("Target hardness in HRB — derived HB falls outside the A370 HRB range".into()),
            }
        }
        _ => unsourced.push("Target hardness — no steel Rm/HB correlation for this family; enter per grade".into()),
    }

    let softening = match uts {
        Some((a, b)) if material.post_forging_target_uts_mpa > 0.0 => Some(((a + b) / 2.0) / material.post_forging_target_uts_mpa),
        _ => None,
    };

    let base = |route: AnnealRoute, in_house: bool, temperature_c: String, soak_time: &str, cooling_rate: &str, atmosphere: &str, structure_target: String, standard_reference: String, unsourced: Vec<String>, notes: Vec<String>| SoftAnnealSpec {
        route,
        in_house_anneal_needed: in_house,
        supplied_condition: supplied.clone(),
        temperature_c,
        soak_time: soak_time.into(),
        cooling_rate: cooling_rate.into(),
        atmosphere: atmosphere.into(),
        target_uts_mpa: supplied.clone(),
        target_hardness_hb: hb_text.clone(),
        target_hardness_hrb: hrb_text.clone(),
        structure_target,
        standard_reference,
        softening_ratio: softening,
        unsourced,
        notes,
        cycle_source: String::new(),
        cycle_confidence: String::new(),
    };
    let std_ref = material.heat_treatment_spec.standard_reference.clone();

    let mut spec = match route {
        AnnealRoute::SPHEROIDIZE => {
            let comp = steel::for_material(material);
            let ac1 = comp.as_ref().map(steel::ac1);
            if let (Some(ac1), Some(comp)) = (ac1, comp.as_ref()) {
                notes.push(format!(
                    "A1 = {} °C for this grade, from its nominal composition by Andrews (Mn {}, Ni {}, Si {}, Cr {} %). Plain carbon sits at {} °C: nickel and manganese pull A1 down, silicon and chromium push it up. Confirm against the mill certificate — a heat at the far end of its range moves A1 by a few degrees.",
                    fmt0(ac1), dstr(comp.manganese), dstr(comp.nickel), dstr(comp.silicon), dstr(comp.chromium), fmt0(A1_PLAIN_CARBON_C)
                ));
            } else {
                notes.push(format!(
                    "A1 baseline is {} °C for plain carbon steel; this grade's composition is not on file. Cr, Mo and Si raise A1; Mn and Ni lower it — confirm A1 for this grade before setting the furnace.",
                    fmt0(A1_PLAIN_CARBON_C)
                ));
                unsourced.push("Exact A1 for this grade".into());
            }
            let a1 = ac1.unwrap_or(A1_PLAIN_CARBON_C);
            notes.push(if material.key.eq_ignore_ascii_case("4340") {
                "Softest 4340 for cold forging (published spheroidize cycle): austenitize at 750 °C, furnace cool to 705 °C, then cool at about 3 °C/h to 565 °C (4340 producer datasheet). It takes far longer than the sub-critical soak below.".to_string()
            } else {
                format!(
                    "Softest wire for cold forging — intercritical spheroidize (ASM Handbook Vol. 4A, spheroidizing): heat just above A1, to {} – {} °C, hold until the whole charge is at temperature, then furnace cool very slowly (a few °C per hour) to {} °C, or hold at {} °C, then air. It leaves less hardness than the sub-critical soak below but takes longer, and the slow cool through A1 is essential: cooling fast re-forms hard lamellar pearlite. Prove it on a furnace trial first.",
                    fmt0(a1 + 10.0),
                    fmt0(a1 + 25.0),
                    fmt0(a1 - 60.0),
                    fmt0(a1 - 20.0)
                )
            });
            base(
                route,
                true,
                format!("{} – {} °C (below A1 with a 15 °C margin; A1 = {} °C)", fmt0(a1 - 40.0), fmt0(a1 - 15.0), fmt0(a1)),
                "See the full cycle below — soak is coil-mass driven, not part Ø",
                "Slow furnace cool ≈ 20 °C/h to 550 °C, then still air (published wire practice)",
                "Protective N₂ or endothermic gas — prevent decarburisation of the wire surface",
                if cond.contains("GLOBULAR") { substring_before_last(substring_after(&supplied, "("), ")").to_string() } else { "Spheroidised cementite — globular fraction per EN 10263".into() },
                "EN 10263-2 / EN 10263-4 (steel rod & wire for cold heading)".into(),
                unsourced,
                notes,
            )
        }
        AnnealRoute::SOLUTION_ANNEAL => match poka_yoke::stainless_type(material) {
            Some(StainlessType::MARTENSITIC) => {
                let is431 = format!("{} {}", material.key, material.name).to_uppercase().contains("431");
                notes.push(format!(
                    "Martensitic stainless: the {} on the spec card is the hardening treatment, run after forming. The anneal holds below the critical range and cools slowly — quenching from temperature makes this grade HARD, not soft.",
                    solution_temp
                ));
                if is431 {
                    notes.push("A 431-type never anneals fully soft: its nickel keeps austenite stable, so expect about 230 – 270 HB from the sub-critical treatment.".into());
                }
                base(
                    route,
                    true,
                    if is431 { "620 – 660 °C (sub-critical; full anneal is not effective on a 431-type)".into() } else { format!("845 – 885 °C (full anneal; hardening at {} comes after forming)", solution_temp) },
                    "See the full cycle below",
                    if is431 { "Still air — the sub-critical hold does not re-austenitise" } else { "Furnace cool ≤ 30 °C/h to 600 °C, then air — the slow leg is the anneal" },
                    "Protective atmosphere or vacuum to avoid scaling",
                    "Ferrite with coarse spheroidal carbide — the soft, headable structure".into(),
                    std_ref.clone(),
                    unsourced,
                    notes,
                )
            }
            Some(StainlessType::FERRITIC) => {
                notes.push("Ferritic stainless does not transformation-harden: the anneal only recrystallises the cold work. Cool briskly through 540 – 400 °C — creeping through that band causes 475 °C embrittlement in a 17 % Cr ferritic.".into());
                base(
                    route,
                    true,
                    "705 – 790 °C (recrystallisation anneal)".into(),
                    "See the full cycle below",
                    "Air cool; pass 540 – 400 °C briskly (475 °C embrittlement)",
                    "Protective atmosphere to keep the surface bright",
                    "Recrystallised ferrite, fine equiaxed grain".into(),
                    std_ref.clone(),
                    unsourced,
                    notes,
                )
            }
            _ => {
                notes.push("Austenitic grades are solution annealed, not spheroidised — the goal is the opposite: dissolve carbides and cool fast enough to keep them in solution.".into());
                base(
                    route,
                    true,
                    solution_temp.clone(),
                    "Hold until fully solutioned, then cool without delay",
                    "Rapid — water quench or forced gas; slow cooling sensitises the grain boundaries",
                    "Bright-anneal (H₂/N₂) or vacuum to avoid scaling",
                    "Carbide-free austenite, uniform grain size".into(),
                    std_ref.clone(),
                    unsourced,
                    notes,
                )
            }
        },
        AnnealRoute::O_TEMPER => {
            unsourced.push("Anneal temperature and soak — not in the catalogue for this family".into());
            notes.push("Non-ferrous anneal runs far below steel temperatures. Take the cycle from the supplier datasheet.".into());
            base(
                route,
                !cond.contains("CONDITION O") && !cond.contains("NO ANNEAL"),
                String::new(),
                "",
                "Controlled slow cool to the fully soft condition",
                "Protective or air, per supplier",
                "Fully recrystallised, O temper".into(),
                "Supplier datasheet".into(),
                unsourced,
                notes,
            )
        }
        AnnealRoute::MILL_ANNEALED => {
            notes.push("Bought already annealed — verify the condition on the mill certificate. The cycle shown is the mill anneal, for re-annealing between blows.".into());
            if family == MF::NICKEL_SUPERALLOY {
                notes.push("No spheroidize anneal exists for this alloy: it is austenitic (no ferrite / cementite to ball up) and hardens by precipitation. The solution anneal with a fast cool IS its softest condition.".into());
            }
            let mill = mill_anneal(&material.key);
            match mill {
                None => unsourced.push("Mill-anneal cycle — not researched for this grade".into()),
                Some(m) => {
                    if m.hold.trim().is_empty() {
                        unsourced.push("Hold time — not stated in the source".into());
                    }
                    if m.cooling.trim().is_empty() {
                        unsourced.push("Cooling — not stated in the source".into());
                    }
                    if m.confidence == LOW {
                        unsourced.push("Confirm the anneal cycle against the GOST / TU for this grade".into());
                    }
                    if !m.note.trim().is_empty() {
                        notes.push(m.note.into());
                    }
                }
            }
            let is_ti = family == MF::TITANIUM;
            let mut s = base(
                route,
                false,
                mill.map(|m| m.temperature_c.to_string()).unwrap_or_else(|| "N/A — supplied annealed".into()),
                mill.map(|m| m.hold).unwrap_or("N/A"),
                mill.map(|m| m.cooling).unwrap_or("N/A"),
                if mill.is_none() {
                    "N/A"
                } else if is_ti {
                    "Vacuum or argon — air above ~600 °C forms alpha-case, which cracks on heading"
                } else {
                    "Vacuum, argon or protective gas"
                },
                "As supplied — confirm against the mill certificate".into(),
                std_ref.clone(),
                unsourced,
                notes,
            );
            s.cycle_source = mill.map(|m| m.source.to_string()).unwrap_or_default();
            s.cycle_confidence = mill.map(|m| m.confidence.to_string()).unwrap_or_default();
            s
        }
        AnnealRoute::ANNEAL_REQUIRED => {
            notes.push(if family == MF::CARBON_ALLOY_STEEL {
                "The catalogue lists this wire as cold drawn / half-hard, which is not a headable condition. Either source spheroidize-annealed wire, or anneal before heading.".to_string()
            } else {
                format!(
                    "The catalogue lists this wire in the cold-drawn condition. For {} that is the work-strengthened delivery state, not a headable condition, and it is NOT spheroidize annealed: the soft condition is the solution-treated one. Source solution-treated stock, or take the solution cycle from the alloy's own AMS specification before forming.",
                    material.name
                )
            });
            unsourced.push("Anneal cycle — none in the catalogue, because this grade is listed in the hard condition".into());
            base(route, true, String::new(), "", "", "", "Spheroidised cementite before heading".into(), "EN 10263".into(), unsourced, notes)
        }
    };

    spec.notes.insert(0, heading_requirement_note(material, route, uts));
    if let Some(sr) = softening {
        if sr < 0.75 && material.flow_stress_coeff_k >= material.post_forging_target_uts_mpa {
            spec.notes.push(format!(
                "Flow-stress check: wire anneals to {} % of the finished UTS, but K ({} MPa) is at or above the finished UTS ({} MPa). Forging tonnage may be overstated — verify K was measured on annealed wire.",
                fmt0(sr * 100.0),
                fmt0(material.flow_stress_coeff_k),
                fmt0(material.post_forging_target_uts_mpa)
            ));
        }
    }
    spec
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnealStage {
    pub name: String,
    pub detail: String,
    pub hours_low: f64,
    pub hours_high: f64,
}

impl AnnealStage {
    fn new(name: impl Into<String>, detail: impl Into<String>, lo: f64, hi: f64) -> Self {
        AnnealStage { name: name.into(), detail: detail.into(), hours_low: lo, hours_high: hi }
    }
    pub fn hours_text(&self) -> String {
        if (self.hours_high - self.hours_low).abs() < 0.05 {
            format!("{} h", jfmt::f(self.hours_low, 1))
        } else {
            format!("{} – {} h", jfmt::f(self.hours_low, 1), jfmt::f(self.hours_high, 1))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnealCycle {
    pub stages: Vec<AnnealStage>,
    pub charge_tonnes: f64,
    pub soak_temp_c: String,
    pub basis: String,
    pub sources: Vec<String>,
    pub cautions: Vec<String>,
}

impl AnnealCycle {
    pub fn total_low(&self) -> f64 {
        self.stages.iter().map(|s| s.hours_low).sum()
    }
    pub fn total_high(&self) -> f64 {
        self.stages.iter().map(|s| s.hours_high).sum()
    }
    pub fn total_text(&self) -> String {
        format!("{} – {} h", jfmt::f(self.total_low(), 1), jfmt::f(self.total_high(), 1))
    }
    pub fn hours_per_tonne(&self) -> String {
        if self.charge_tonnes <= 0.0 {
            String::new()
        } else {
            format!("{} h/t", jfmt::f((self.total_low() + self.total_high()) / 2.0 / self.charge_tonnes, 1))
        }
    }
}

pub const DEFAULT_CHARGE_TONNES: f64 = 10.0;

const SOURCES: [&str; 5] = [
    "Lin et al., AISI 1022 cold-heading wire, Taguchi study: 695 – 705 °C, 7 – 8 h soak, 7.5 – 8.5 h furnace cool (optimum 700 °C, 8 h cool)",
    "CN102876859A (screw wire): 710 – 730 °C for 5 – 8 h under inert gas, cool ≈ 20 °C/h to ≈ 550 °C, then ≈ 80 °C/h to ≈ 400 °C, then air",
    "CN109593929B (cold-forging steel): 650 – 690 °C held 6 – 20 h, hold set by section thickness",
    "Singh et al. (AIST), SCM435 wire rod in a bell furnace: whole cycle ≈ 21 – 22 h; alloy grades soak up to 10 h",
    "Bell-furnace practice: a coil stack takes 13 – 25 h to reach 720 °C depending on coil weight, height and position in the stack",
];

fn heat_up_hours(tonnes: f64) -> (f64, f64) {
    let t = jfmt::clamp(tonnes, 1.0, 40.0);
    (jfmt::clamp(4.0 + 0.30 * t, 4.0, 16.0), jfmt::clamp(6.0 + 0.45 * t, 6.0, 25.0))
}

/// The spheroidize furnace cycle; None for any grade that is not spheroidize annealed.
pub fn spheroidize(material: &MaterialInfo, charge_tonnes: f64, wire_dia_mm: f64) -> Option<AnnealCycle> {
    if poka_yoke::material_family(material) != MaterialFamily::CARBON_ALLOY_STEEL || !steel::can_spheroidise(material) {
        return None;
    }
    let ac1 = steel::ac1_for(material).unwrap_or(steel::A1_PLAIN_CARBON_C);
    let soak_lo = ac1 - 40.0;
    let soak_hi = ac1 - 15.0;
    let (heat_lo, heat_hi) = heat_up_hours(charge_tonnes);
    let (hold_lo, hold_hi) = steel::soak_hours(material, wire_dia_mm);
    let slow_cool_to = 550.0;
    let fast_cool_to = 400.0;
    let slow_hours = (soak_lo - slow_cool_to) / 20.0;
    let fast_hours = (slow_cool_to - fast_cool_to) / 80.0;
    let unload_lo = jfmt::clamp(1.0 + 0.08 * charge_tonnes, 1.0, 5.0);
    let unload_hi = jfmt::clamp(2.0 + 0.12 * charge_tonnes, 2.0, 7.0);
    let stages = vec![
        AnnealStage::new("1. Charge & purge", "Load the stack, seal the bell, purge to the protective atmosphere before any heat goes in", 0.5, 1.0),
        AnnealStage::new(
            "2. Heat to soak",
            format!("Ramp to {} – {} °C under N₂ / endothermic gas. Charge-driven: a full stack takes 13 – 25 h, a light one far less", fmt0(soak_lo), fmt0(soak_hi)),
            heat_lo,
            heat_hi,
        ),
        AnnealStage::new("3. Equalise", "Hold until the coldest coil in the stack reaches temperature — the control thermocouple leads the charge, so time from the load couple, not the setpoint", 1.0, 2.0),
        AnnealStage::new(
            "4. Soak (spheroidise)",
            format!(
                "Hold just below A1 to break the lamellar pearlite into globular cementite. This is the stage that decides the structure: too short leaves lamellae, too long coarsens the carbide{}",
                if wire_dia_mm > 0.0 { format!(". Soak adjusted for Ø {} mm wire", jfmt::f(wire_dia_mm, 1)) } else { String::new() }
            ),
            hold_lo,
            hold_hi,
        ),
        AnnealStage::new(
            format!("5. Controlled cool to {} °C", fmt0(slow_cool_to)),
            "≈ 20 °C/h, as in the published wire cycles. A soak below A1 forms no austenite, so this leg is the safeguard: any coil that ran over A1 re-transforms to globular carbide instead of new lamellar pearlite",
            slow_hours,
            slow_hours,
        ),
        AnnealStage::new(format!("6. Cool to {} °C", fmt0(fast_cool_to)), "≈ 80 °C/h below 550 °C; nothing is gained by holding the charge hot", fast_hours, fast_hours),
        AnnealStage::new(
            "7. Cool under cover & unload",
            format!("Stay under the protective atmosphere below {} °C until safe to strip, then still air. Opening hot scales and decarburises the wire surface", fmt0(fast_cool_to)),
            unload_lo,
            unload_hi,
        ),
    ];
    Some(AnnealCycle {
        stages,
        charge_tonnes,
        soak_temp_c: format!("{} – {} °C", fmt0(soak_lo), fmt0(soak_hi)),
        basis: format!("Published bell-furnace cycles for cold-heading wire, with the charge-driven stages scaled to {} t", jfmt::f(charge_tonnes, 1)),
        sources: SOURCES.iter().map(|s| s.to_string()).collect(),
        cautions: vec![
            "A starting schedule for a furnace trial, not a released process. Prove it on the furnace's own load thermocouple before running production.".into(),
            "Soak and ramp are set by coil mass, stack height and position in the stack — not by the part diameter. Two coils in one stack do not see the same cycle.".into(),
            "The soak band is set 40 to 15 °C under this grade's own A1, worked out from its nominal composition. A mill certificate at the far end of the range shifts A1 by a few degrees, so check it: soaking above A1 austenitises and undoes the anneal.".into(),
        ],
    })
}
