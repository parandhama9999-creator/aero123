//! Everything the user has chosen, saved on the phone between sessions, and the calculation it drives.

use aerofast_engine::calculation::{self, CalcInput, FastenerCalculationResult};
use aerofast_engine::catalog::{self, MaterialInfo};
use aerofast_engine::drawing_scan::ExtractedFastenerSpec;
use aerofast_engine::part_geometry::DrawingGeometry;
use aerofast_engine::tensile::{MillCert, TensileRange};
use aerofast_engine::tooling::MachineSetup;
use aerofast_engine::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub is_user: bool,
    pub text: String,
    pub timestamp: i64,
}

/// Flange values typed on the Sizing card (from the drawing), tied to the bolt size they were entered for.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ManualFlange {
    pub dia_mm: f64,
    pub dc: String,
    pub k: String,
    pub s: String,
    pub c: String,
}

impl ManualFlange {
    fn value(&self, text: &str, for_dia: f64) -> Option<f64> {
        if (self.dia_mm - for_dia).abs() < 1e-6 {
            text.trim().parse::<f64>().ok().filter(|v| *v > 0.0)
        } else {
            None
        }
    }
    pub fn dc_for(&self, d: f64) -> Option<f64> {
        self.value(&self.dc, d)
    }
    pub fn k_for(&self, d: f64) -> Option<f64> {
        self.value(&self.k, d)
    }
    pub fn s_for(&self, d: f64) -> Option<f64> {
        self.value(&self.s, d)
    }
    pub fn c_for(&self, d: f64) -> Option<f64> {
        self.value(&self.c, d)
    }
}

/// The plant's standing defaults for anything a drawing does not state.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ShopDefaults {
    pub material_key: String,
    pub property_class: String,
    pub coating: String,
    pub batch_qty: i32,
}

impl Default for ShopDefaults {
    fn default() -> Self {
        ShopDefaults { material_key: "4135".into(), property_class: "CLASS_10_9".into(), coating: "ZN_NI".into(), batch_qty: 10000 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppState {
    pub fastener_type: String,
    pub unit_system: String,
    pub standard: String,
    pub size_index: usize,
    /// Nominal diameter in mm; restores the size even when the size list changes. 0 = saved by an older version.
    pub size_dia_mm: f64,
    pub pitch_value: f64,
    pub length_mm: f64,
    /// Customer thread length b in mm; 0 = use the drawing or the standard rule.
    pub custom_thread_length_mm: f64,
    /// Drawing tensile band in MPa; 0 = use the property class.
    pub tensile_min_mpa: f64,
    pub tensile_max_mpa: f64,
    pub thread_lock_patch: bool,
    /// Mill certificate wire Rm (MPa) and hardness (HRB); 0 = not entered.
    pub mill_cert_rm_mpa: f64,
    pub mill_cert_hrb: f64,
    /// Wire diameter chosen on the Tooling tab; 0 = automatic.
    pub wire_dia_mm: f64,
    pub header_choice: String,
    pub prop_class: String,
    pub material_key: String,
    pub thread_class: String,
    pub coating: String,
    pub batch_qty: i32,
    pub currency_is_usd: bool,
    pub cnc_hour_rate: f64,
    pub ht_rate_per_kg: f64,
    pub margin_pct: f64,
    pub font_option: String,
    pub theme_mode: String,
    pub language: String,
    pub current_tier: String,
    pub disclaimer_ok: bool,
    pub last_scanned_blueprint: Option<String>,
    pub chat_messages: Vec<ChatMessage>,
    pub manual_flange: ManualFlange,
    pub shop: ShopDefaults,
    pub machine: MachineSetup,
    /// The drawing applied on the Sizing tab, if any
    pub applied_spec: Option<ExtractedFastenerSpec>,
    /// The last scanned drawing (Scanner tab, Co-Pilot input)
    pub scanned_spec: Option<ExtractedFastenerSpec>,
    /// Alloys the user typed in, and preset alloys added from the catalogue
    pub custom_materials: Vec<crate::materials::CustomMaterialInput>,
    pub preset_keys: Vec<String>,
    /// Quality tab: PSW header and customer-specific requirements
    pub quality: QualityPrefs,
    /// AI provider, addresses, models and keys (keys encrypted with the phone's Keystore)
    pub ai: crate::ai::AiPrefs,
    /// The user's approved facts (JSON, encrypted with the phone's Keystore)
    pub approved_facts: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct QualityPrefs {
    pub csr: String,
    pub part_no: String,
    pub rev: String,
    pub customer: String,
}

impl Default for AppState {
    fn default() -> Self {
        let shop = ShopDefaults::default();
        AppState {
            fastener_type: "HEX_BOLT".into(),
            unit_system: "METRIC".into(),
            standard: "ISO_4014".into(),
            size_index: catalog::default_size_index(UnitSystem::METRIC),
            size_dia_mm: 10.0,
            pitch_value: 1.5,
            length_mm: 60.0,
            custom_thread_length_mm: 0.0,
            tensile_min_mpa: 0.0,
            tensile_max_mpa: 0.0,
            thread_lock_patch: false,
            mill_cert_rm_mpa: 0.0,
            mill_cert_hrb: 0.0,
            wire_dia_mm: 0.0,
            header_choice: "AUTO".into(),
            prop_class: shop.property_class.clone(),
            material_key: shop.material_key.clone(),
            thread_class: "6g".into(),
            coating: shop.coating.clone(),
            batch_qty: shop.batch_qty,
            currency_is_usd: false,
            cnc_hour_rate: 750.0,
            ht_rate_per_kg: 180.0,
            margin_pct: 22.0,
            font_option: "ROBOTO_MONO".into(),
            theme_mode: "INDUSTRIAL_LIGHT".into(),
            language: "en".into(),
            current_tier: "FREE".into(),
            disclaimer_ok: false,
            last_scanned_blueprint: None,
            chat_messages: Vec::new(),
            manual_flange: ManualFlange::default(),
            shop,
            machine: MachineSetup::default(),
            applied_spec: None,
            scanned_spec: None,
            custom_materials: Vec::new(),
            preset_keys: Vec::new(),
            quality: QualityPrefs::default(),
            ai: Default::default(),
            approved_facts: String::new(),
        }
    }
}

pub const FONT_OPTIONS: &[(&str, &str, &str)] = &[
    ("ROBOTO_MONO", "Roboto Mono (Technical)", "🔤"),
    ("INTER", "Inter (Clean Modern)", "🔡"),
    ("MONTSERRAT", "Montserrat (Geometric)", "🔲"),
    ("OSWALD", "Oswald (Condensed Eng)", "📐"),
    ("PLAYFAIR", "Playfair (Precision Serif)", "📰"),
    ("OPEN_SANS", "Open Sans (Clean Sans)", "💬"),
    ("POPPINS", "Poppins (Modern Sans)", "✨"),
    ("LATO", "Lato (Humanist Sans)", "📝"),
    ("FIRA_CODE", "Fira Code (Developer Mono)", "💻"),
    ("CINZEL", "Cinzel (Classic Trajan)", "🏛️"),
    ("SPACE_MONO", "Space Mono (Futuristic)", "🚀"),
    ("ROBOTO", "Roboto (Standard)", "📱"),
    ("SYSTEM_MONO", "System Monospace", "⚙️"),
    ("SYSTEM_SANS", "System Sans-Serif", "📲"),
    ("SYSTEM_SERIF", "System Serif", "📖"),
];

pub const THEME_MODES: &[(&str, &str, &str)] = &[
    ("INDUSTRIAL_LIGHT", "Bright Industrial", "☀️"),
    ("BLUEPRINT_CAD", "Blueprint CAD", "📐"),
    ("MACHINIST_GOLD", "Machinist Gold", "⚙️"),
    ("CYBER_EMERALD", "Cyber Emerald", "🟩"),
    ("AERO_TITANIUM", "Aero Titanium", "✈️"),
];

impl AppState {
    pub fn fastener_type(&self) -> FastenerType {
        FastenerType::value_of(&self.fastener_type).unwrap_or(FastenerType::HEX_BOLT)
    }
    pub fn unit(&self) -> UnitSystem {
        UnitSystem::value_of(&self.unit_system).unwrap_or(UnitSystem::METRIC)
    }
    pub fn standard(&self) -> ProductStandard {
        ProductStandard::value_of(&self.standard).unwrap_or(ProductStandard::ISO_4014)
    }
    pub fn property_class(&self) -> PropertyClass {
        PropertyClass::value_of(&self.prop_class).unwrap_or(PropertyClass::CLASS_10_9)
    }
    pub fn coating(&self) -> CoatingType {
        CoatingType::value_of(&self.coating).unwrap_or(CoatingType::ZN_NI)
    }
    pub fn header_choice(&self) -> HeaderChoice {
        HeaderChoice::value_of(&self.header_choice).unwrap_or(HeaderChoice::AUTO)
    }
    /// The selected material, or 10B21 when the saved key is no longer in the catalogue.
    pub fn material(&self) -> MaterialInfo {
        crate::materials::find(&self.material_key, &self.custom_materials, &self.preset_keys)
            .unwrap_or_else(|| catalog::material("10B21").cloned().expect("10B21 in the catalogue"))
    }
    pub fn material_missing(&self) -> bool {
        crate::materials::find(&self.material_key, &self.custom_materials, &self.preset_keys).is_none()
    }
    pub fn materials(&self) -> Vec<MaterialInfo> {
        crate::materials::all(&self.custom_materials, &self.preset_keys)
    }
    pub fn tensile_range(&self) -> Option<TensileRange> {
        TensileRange::of(Some(self.tensile_min_mpa).filter(|v| *v > 0.0), Some(self.tensile_max_mpa).filter(|v| *v > 0.0))
    }
    pub fn mill_cert(&self) -> Option<MillCert> {
        MillCert::of(Some(self.mill_cert_rm_mpa).filter(|v| *v > 0.0), Some(self.mill_cert_hrb).filter(|v| *v > 0.0))
    }
    pub fn open_limit(&self) -> f64 {
        self.machine.open_limit()
    }

    /// The Sizing selection as the engine's input, exactly as the app has always built it.
    pub fn calc_input(&self) -> CalcInput {
        let ft = self.fastener_type();
        let unit = self.unit();
        let applied = self.applied_spec.as_ref();
        let sizing_d = applied.map(|s| s.nominal_dia_mm).unwrap_or_else(|| catalog::diameter_mm(unit, self.size_index));
        let mut drawing = applied.map(|s| s.geometry()).unwrap_or_default();
        // A thread length typed on the Sizing card overrides the scanned one
        if self.custom_thread_length_mm > 0.0 {
            drawing.thread_length_mm = Some(self.custom_thread_length_mm);
        }
        if ft == FastenerType::FLANGE_BOLT {
            let mf = &self.manual_flange;
            drawing = DrawingGeometry {
                across_flats_mm: drawing.across_flats_mm.or(mf.s_for(sizing_d)),
                head_height_mm: drawing.head_height_mm.or(mf.k_for(sizing_d)),
                flange_dia_mm: drawing.flange_dia_mm.or(mf.dc_for(sizing_d)),
                flange_thickness_mm: drawing.flange_thickness_mm.or(mf.c_for(sizing_d)),
                ..drawing
            };
        }
        let mut c = CalcInput::new(ft, unit, self.standard(), self.size_index, self.pitch_value, self.length_mm, &self.thread_class, self.material(), self.coating(), self.batch_qty);
        c.currency_is_usd = self.currency_is_usd;
        c.cnc_hour_rate_inr = self.cnc_hour_rate;
        c.ht_rate_per_kg_inr = self.ht_rate_per_kg;
        c.margin_pct = self.margin_pct;
        c.custom_nominal_dia_mm = applied.map(|s| s.nominal_dia_mm);
        c.extracted_radius = applied.and_then(|s| s.radius);
        c.property_class = Some(self.property_class());
        c.drawing = drawing;
        c.tensile_range = self.tensile_range();
        c.thread_lock_patch = self.thread_lock_patch;
        c.mill_cert = self.mill_cert();
        c.wire_dia_override_mm = Some(self.wire_dia_mm).filter(|v| *v > 0.0);
        c.open_extrusion_limit_pct = self.open_limit();
        c.header_choice = self.header_choice();
        c
    }

    pub fn calculate(&self) -> FastenerCalculationResult {
        calculation::calculate(&self.calc_input())
    }

    /// Restores the size from the saved diameter, so a change in the size list cannot shift it.
    fn fix_size(&mut self) {
        let u = self.unit();
        self.size_index = if self.size_dia_mm > 0.0 { catalog::size_index_for(u, self.size_dia_mm) } else { catalog::migrate_legacy_size_index(u, self.size_index) };
    }
}

/// Where the app keeps its files: the app's private storage on the phone.
pub struct Store {
    dir: PathBuf,
}

const STATE_FILE: &str = "aerofast_state.json";

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Store {
        let dir = dir.into();
        let _ = std::fs::create_dir_all(&dir);
        Store { dir }
    }
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn load(&self) -> AppState {
        let path = self.dir.join(STATE_FILE);
        let mut st = match std::fs::read_to_string(&path) {
            Ok(s) => serde_json::from_str::<AppState>(&s).unwrap_or_else(|_| {
                // Keep the unreadable file instead of overwriting it with defaults on the next save
                let _ = std::fs::copy(&path, self.dir.join(format!("{STATE_FILE}.unreadable")));
                AppState::default()
            }),
            // First start of this version: take over what the previous app saved on this phone
            Err(_) => crate::migrate::from_shared_prefs(&self.dir).unwrap_or_default(),
        };
        st.fix_size();
        st
    }

    pub fn save(&self, st: &AppState) {
        let mut st = st.clone();
        st.size_dia_mm = catalog::diameter_mm(st.unit(), st.size_index);
        if let Ok(json) = serde_json::to_string(&st) {
            // Write then rename, so a crash mid-write never leaves a broken file
            let tmp = self.dir.join(format!("{STATE_FILE}.tmp"));
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, self.dir.join(STATE_FILE));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_calculates_m10_hex_bolt() {
        let st = AppState::default();
        let r = st.calculate();
        assert_eq!(r.material.key, "4135");
        assert!((r.nominal_dia_mm - 10.0).abs() < 1e-9);
    }

    #[test]
    fn state_round_trips() {
        let dir = std::env::temp_dir().join(format!("aerofast-test-{}", std::process::id()));
        let store = Store::new(&dir);
        let mut st = AppState::default();
        st.length_mm = 45.0;
        st.language = "te".into();
        store.save(&st);
        let back = store.load();
        assert_eq!(back.length_mm, 45.0);
        assert_eq!(back.language, "te");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod removed_fields_test {
    #[test]
    fn old_state_with_media_models_still_loads() {
        let json = r#"{"ai":{"provider":"Gemini","offlineOnly":true,"imageModel":"x","videoModel":"y"}}"#;
        let st: super::AppState = serde_json::from_str(json).expect("old file loads");
        assert!(st.ai.offline_only);
    }
}
