//! Answers without the internet, only from what the app itself holds: its calculations, its data tables, its
//! poka-yoke rules and the user's approved facts (port of OfflineKnowledge.kt). Anything else is declined, never guessed.

use super::question::{self, has, ParsedQuestion};
use crate::fmt::f as n;
use aerofast_engine::calculation::{self, CalcInput, FastenerCalculationResult};
use aerofast_engine::catalog::{self, MaterialInfo, INCH_SIZES, METRIC_SIZES};
use aerofast_engine::tensile::hardness_conversion;
use aerofast_engine::{poka_yoke, production_report, selection_filter, soft_anneal};
use aerofast_engine::{AnnealRoute, CoatingType, FastenerType, PokaYokeSeverity, ProductStandard, PropertyClass, UnitSystem};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A fact the user has checked and approved, with where it comes from.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ApprovedFact {
    pub id: i64,
    #[serde(rename = "q")]
    pub question: String,
    #[serde(rename = "a")]
    pub answer: String,
    #[serde(rename = "s")]
    pub source: String,
    #[serde(rename = "t")]
    pub added_at: i64,
}

fn tokens(s: &str) -> BTreeSet<String> {
    s.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '.'))
        .filter(|t| t.chars().count() >= 2)
        .map(String::from)
        .collect()
}

/// The fact whose question the user's question covers best: most of its words present, at least two (or all of a short one).
pub fn best_match<'a>(question: &str, facts: &'a [ApprovedFact]) -> Option<&'a ApprovedFact> {
    let q = tokens(question);
    if q.is_empty() {
        return None;
    }
    let mut best: Option<(&ApprovedFact, f64)> = None;
    for f in facts {
        let ft = tokens(&f.question);
        if ft.is_empty() {
            continue;
        }
        let hit = ft.iter().filter(|t| q.contains(*t)).count();
        let score = hit as f64 / ft.len() as f64;
        if hit >= 2.min(ft.len()) && score >= 0.6 && best.is_none_or(|(_, s)| score > s) {
            best = Some((f, score));
        }
    }
    best.map(|b| b.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum KTopic {
    CutOff,
    Weight,
    RawMaterial,
    Blank,
    Thread,
    Loads,
    Hardness,
    HeatTreat,
    Anneal,
    Coating,
    Bake,
    Process,
    Stations,
    Machine,
    Status,
    Density,
    Strength,
    Pitch,
    Standard,
    Cost,
    Can,
    Help,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KnowledgeAnswer {
    pub text: String,
    pub sources: Vec<String>,
    pub found: bool,
}

impl KnowledgeAnswer {
    /// The answer with its sources, as shown in the Co-Pilot.
    pub fn with_sources(&self, lang: &str) -> String {
        if self.sources.is_empty() {
            self.text.clone()
        } else {
            format!("{}\n\n{}: {}", self.text, source_label(lang), self.sources.join("; "))
        }
    }
}

/// Text in the user's language. The order is the original's: en, te, hi, es, de, fr, ru, zh, ja.
#[allow(non_snake_case)]
fn L(lang: &str, s: [&str; 9]) -> String {
    let i = match lang {
        "te" => 1,
        "hi" => 2,
        "es" => 3,
        "de" => 4,
        "fr" => 5,
        "ru" => 6,
        "zh" => 7,
        "ja" => 8,
        _ => 0,
    };
    s[i].to_string()
}

fn before<'a>(s: &'a str, d: &str) -> &'a str {
    s.split(d).next().unwrap_or(s)
}

pub fn source_label(l: &str) -> String {
    L(l, ["Source", "మూలం", "स्रोत", "Fuente", "Quelle", "Source", "Источник", "来源", "出典"])
}

pub fn not_found(l: &str) -> String {
    L(l, [
        "This is not in the offline knowledge base, so I will not guess. Check the drawing or the standard, or add it with 📚 as an approved fact.",
        "ఇది ఆఫ్‌లైన్ నాలెడ్జ్‌లో లేదు, కాబట్టి నేను ఊహించి చెప్పను. డ్రాయింగ్ లేదా స్టాండర్డ్ చూడండి, లేదా 📚 తో ఆమోదించిన ఫ్యాక్ట్‌గా జోడించండి.",
        "यह ऑफ़लाइन नॉलेज में नहीं है, इसलिए मैं अनुमान नहीं लगाऊँगा। ड्रॉइंग या मानक देखें, या 📚 से स्वीकृत तथ्य के रूप में जोड़ें।",
        "Esto no está en la base de conocimiento sin conexión, así que no voy a adivinar. Consulte el plano o la norma, o añádalo con 📚 como dato aprobado.",
        "Das steht nicht in der Offline-Wissensbasis, daher rate ich nicht. Prüfen Sie Zeichnung oder Norm, oder fügen Sie es mit 📚 als geprüfte Angabe hinzu.",
        "Ce n'est pas dans la base de connaissances hors ligne, je ne vais donc pas deviner. Consultez le plan ou la norme, ou ajoutez-le avec 📚 comme fait approuvé.",
        "Этого нет в офлайн-базе знаний, поэтому я не буду угадывать. Проверьте чертёж или стандарт либо добавьте это через 📚 как подтверждённый факт.",
        "离线知识库中没有这项内容，我不会猜测。请查看图纸或标准，或通过 📚 将其添加为已确认的事实。",
        "これはオフライン知識ベースにないため、推測では答えません。図面や規格を確認するか、📚 で承認済みの情報として追加してください。",
    ])
}

pub fn help(l: &str) -> String {
    L(l, [
        "Offline knowledge (no internet): ask about cut-off, weight, raw material, blank, thread limits, loads, hardness, heat treatment, anneal, coating, bake, process, die stations, machine, standard check or cost — for the current part or another size (e.g. \"M12 x 80 weight\"). Also a material (4140), a class (10.9), a coating (Zn-Ni), a size (M12), a standard, or \"can I …\" checks. Add your own facts with 📚.",
        "ఆఫ్‌లైన్ నాలెడ్జ్ (ఇంటర్నెట్ లేకుండా): కట్ ఆఫ్, బరువు, ముడి పదార్థం, బ్లాంక్, థ్రెడ్ లిమిట్స్, లోడ్స్, హార్డ్‌నెస్, హీట్ ట్రీట్‌మెంట్, అనీల్, కోటింగ్, బేక్, ప్రాసెస్, డై స్టేషన్లు, మెషిన్, స్టాండర్డ్ చెక్, ధర గురించి అడగండి — ప్రస్తుత పార్ట్ లేదా వేరే సైజ్ (ఉదా: \"M12 x 80 బరువు\"). మెటీరియల్ (4140), క్లాస్ (10.9), కోటింగ్ (Zn-Ni), సైజ్ (M12), స్టాండర్డ్, లేదా \"చేయవచ్చా\" చెక్‌లు కూడా. మీ సొంత ఫ్యాక్ట్స్ 📚 తో జోడించండి.",
        "ऑफ़लाइन नॉलेज (बिना इंटरनेट): कट ऑफ, वजन, कच्चा माल, ब्लैंक, थ्रेड लिमिट, लोड, कठोरता, हीट ट्रीटमेंट, एनील, कोटिंग, बेक, प्रक्रिया, डाई स्टेशन, मशीन, स्टैंडर्ड जांच या लागत पूछें — मौजूदा पार्ट या दूसरा साइज़ (जैसे \"M12 x 80 वजन\")। मटेरियल (4140), क्लास (10.9), कोटिंग (Zn-Ni), साइज़ (M12), मानक, या \"कर सकते हैं?\" जांच भी। अपने तथ्य 📚 से जोड़ें।",
        "Conocimiento sin conexión: pregunte por corte, peso, materia prima, diámetro de rodado, límites de rosca, cargas, dureza, tratamiento térmico, recocido, recubrimiento, deshidrogenado, proceso, estaciones, máquina, verificación o coste — de la pieza actual u otra medida (p. ej. \"M12 x 80 peso\"). También un material (4140), una clase (10.9), un recubrimiento (Zn-Ni), una medida (M12), una norma o \"¿puedo…?\". Añada sus datos con 📚.",
        "Offline-Wissen: fragen Sie nach Ablänge, Gewicht, Rohmaterial, Rollrohling, Gewindegrenzmaßen, Kräften, Härte, Wärmebehandlung, Weichglühen, Beschichtung, Wasserstoff-Tempern, Ablauf, Stufen, Maschine, Normprüfung oder Kosten — für das aktuelle Teil oder eine andere Größe (z. B. \"M12 x 80 Gewicht\"). Auch Werkstoff (4140), Klasse (10.9), Beschichtung (Zn-Ni), Größe (M12), Norm oder \"darf ich …\". Eigene Angaben mit 📚.",
        "Connaissances hors ligne : demandez longueur de coupe, poids, matière, ébauche de roulage, limites de filetage, charges, dureté, traitement thermique, recuit, revêtement, dégazage, gamme, postes, machine, contrôle ou coût — pour la pièce actuelle ou une autre taille (ex. \"M12 x 80 poids\"). Aussi un matériau (4140), une classe (10.9), un revêtement (Zn-Ni), une taille (M12), une norme ou \"puis-je…\". Ajoutez vos faits avec 📚.",
        "Офлайн-знания: спросите про длину отрезки, вес, сырьё, заготовку под накатку, пределы резьбы, нагрузки, твёрдость, термообработку, отжиг, покрытие, обезводороживание, процесс, переходы, оборудование, проверку или стоимость — для текущей детали или другого размера (например, \"M12 x 80 вес\"). Также материал (4140), класс (10.9), покрытие (Zn-Ni), размер (M12), стандарт или \"можно ли…\". Свои факты — через 📚.",
        "离线知识（无需联网）：可询问下料长度、重量、原材料、滚丝坯径、螺纹极限、载荷、硬度、热处理、退火、涂层、除氢烘烤、工艺、工位、设备、标准检查或成本——针对当前零件或其他规格（如\"M12 x 80 重量\"）。也可查询材料（4140）、等级（10.9）、涂层（Zn-Ni）、规格（M12）、标准或\"可以…吗\"。用 📚 添加您自己的事实。",
        "オフライン知識（インターネット不要）：切断長、重量、原材料、転造ブランク、ねじ限界、荷重、硬さ、熱処理、焼なまし、表面処理、ベーキング、工程、ステーション、設備、規格チェック、コストを質問できます——現在の部品または別サイズ（例：\"M12 x 80 重量\"）。材料（4140）、強度区分（10.9）、表面処理（Zn-Ni）、サイズ（M12）、規格、\"できますか\" も可。独自の情報は 📚 で追加。",
    ])
}

const TOPIC_WORDS: &[(KTopic, &[&str])] = &[
    (KTopic::CutOff, &["cut off", "cut-off", "cutoff", "cut length", "slug length", "కట్ ఆఫ్", "కటాఫ్", "కట్ఆఫ్", "కట్ లెంగ్త్", "कट ऑफ", "कटऑफ", "कट लेंथ", "longitud de corte", "corte", "ablänge", "schnittlänge", "longueur de coupe", "отрезк", "下料", "切断"]),
    (KTopic::Weight, &["weight", "heavy", "mass", "grams", "బరువు", "వెయిట్", "वजन", "वज़न", "peso", "gewicht", "poids", "вес", "重量", "重さ"]),
    (KTopic::RawMaterial, &["raw material", "wire", "kg", "kilo", "coil", "ముడి పదార్థం", "వైర్", "కాయిల్", "కిలో", "कच्चा माल", "तार", "किलो", "materia prima", "alambre", "rohmaterial", "draht", "fil machine", "сырьё", "сырье", "проволок", "原材料", "线材", "線材"]),
    (KTopic::Blank, &["blank", "rolling", "బ్లాంక్", "రోలింగ్", "ब्लैंक", "रोलिंग", "rodado", "rollier", "roulage", "накат", "滚丝", "転造"]),
    (KTopic::Thread, &["pitch diameter", "pitch dia", "major dia", "minor dia", "major diameter", "minor diameter", "thread limit", "thread limits", "thread class", "gauge", "go no go", "పిచ్ డయా", "మేజర్", "మైనర్", "థ్రెడ్ లిమిట్", "గేజ్", "मेजर", "माइनर", "गेज", "diámetro medio", "flankendurchmesser", "diamètre sur flancs", "средний диаметр", "中径", "有効径"]),
    (KTopic::Loads, &["proof load", "breaking load", "load", "loads", "stress area", "kn", "ప్రూఫ్ లోడ్", "బ్రేకింగ్ లోడ్", "లోడ్", "प्रूफ लोड", "ब्रेकिंग लोड", "लोड", "carga", "prüfkraft", "bruchkraft", "charge d'épreuve", "charge de rupture", "нагрузк", "载荷", "荷重"]),
    (KTopic::Hardness, &["hardness", "hrc", "hrb", "hv", "హార్డ్‌నెస్", "హార్డ్నెస్", "కఠినత్వం", "कठोरता", "हार्डनेस", "dureza", "härte", "dureté", "твердост", "硬度", "硬さ"]),
    (KTopic::HeatTreat, &["heat treat", "heat treatment", "harden", "hardening", "quench", "temper", "tempering", "austenit", "హీట్ ట్రీట్", "హీట్ ట్రీట్‌మెంట్", "టెంపర్", "క్వెంచ్", "हीट ट्रीट", "हीट ट्रीटमेंट", "टेम्पर", "tratamiento térmico", "temple", "revenido", "wärmebehandlung", "härten", "anlassen", "traitement thermique", "trempe", "revenu", "термообработ", "закалк", "отпуск", "热处理", "淬火", "回火", "熱処理", "焼入れ", "焼戻し"]),
    (KTopic::Anneal, &["anneal", "annealing", "spheroid", "spheroidize", "అనీల్", "అనీలింగ్", "స్ఫెరాయిడ్", "एनील", "एनीलिंग", "recocido", "glühen", "weichglühen", "recuit", "отжиг", "退火", "焼なまし"]),
    (KTopic::Coating, &["coating", "plating", "plate", "plated", "finish", "కోటింగ్", "ప్లేటింగ్", "कोटिंग", "प्लेटिंग", "recubrimiento", "beschichtung", "revêtement", "покрыти", "涂层", "电镀", "表面処理", "めっき"]),
    (KTopic::Bake, &["bake", "baking", "hydrogen", "embrittlement", "బేక్", "బేకింగ్", "హైడ్రోజన్", "बेक", "बेकिंग", "हाइड्रोजन", "deshidrogen", "wasserstoff", "hydrogène", "водород", "除氢", "水素"]),
    (KTopic::Process, &["process", "sequence", "route", "steps", "operations", "ప్రాసెస్", "ప్రక్రియ", "క్రమం", "ఆపరేషన్", "प्रक्रिया", "क्रम", "proceso", "secuencia", "prozess", "ablauf", "processus", "gamme", "процесс", "последовательност", "工艺", "工序", "工程順"]),
    (KTopic::Stations, &["station", "stations", "die progression", "dies", "stage", "stages", "blow", "blows", "డై ప్రోగ్రెషన్", "స్టేషన్", "స్టేజ్", "డైస్", "डाई प्रोग्रेशन", "स्टेशन", "estación", "estaciones", "stufe", "stufen", "poste", "postes", "переход", "工位", "ステーション"]),
    (KTopic::Machine, &["machine", "header", "former", "మెషిన్", "మెషీన్", "హెడర్", "मशीन", "हेडर", "máquina", "maschine", "presse", "станок", "автомат", "设备", "冷镦机", "設備", "圧造機"]),
    (KTopic::Status, &["status", "poka", "poka-yoke", "check", "problem", "problems", "issue", "issues", "release", "స్టేటస్", "సమస్య", "సమస్యలు", "చెక్", "स्टेटस", "समस्या", "जांच", "estado", "problema", "prüfung", "problème", "проверк", "проблем", "状态", "问题", "状態", "問題"]),
    (KTopic::Density, &["density", "g/cm3", "సాంద్రత", "డెన్సిటీ", "घनत्व", "डेंसिटी", "densidad", "dichte", "densité", "плотност", "密度"]),
    (KTopic::Strength, &["tensile", "yield", "strength", "uts", "rm", "proof stress", "టెన్సైల్", "స్ట్రెంగ్త్", "యీల్డ్", "बल", "तन्य", "स्ट्रेंथ", "यील्ड", "resistencia", "zugfestigkeit", "streckgrenze", "résistance", "прочност", "текучест", "强度", "抗拉", "屈服", "強さ", "引張", "降伏"]),
    (KTopic::Pitch, &["pitch", "pitches", "tpi", "threads per inch", "పిచ్", "पिच", "टीपीआई", "paso", "steigung", "pas", "шаг", "螺距", "ピッチ"]),
    (KTopic::Standard, &["standard", "which standard", "iso", "din", "asme", "స్టాండర్డ్", "मानक", "स्टैंडर्ड", "norma", "norm", "norme", "стандарт", "标准", "規格"]),
    (KTopic::Cost, &["cost", "price", "quotation", "quote", "ధర", "ఖర్చు", "కోటేషన్", "कीमत", "लागत", "कोटेशन", "precio", "coste", "costo", "preis", "kosten", "prix", "coût", "цена", "стоимост", "价格", "成本", "価格", "コスト"]),
    (KTopic::Can, &["can i", "can we", "is it ok", "is it allowed", "allowed", "possible", "should i", "safe to", "చేయవచ్చా", "వాడవచ్చా", "పర్వాలేదా", "సాధ్యమా", "చేయొచ్చా", "कर सकते", "चलेगा", "सकता है", "ठीक है", "puedo", "se puede", "darf", "kann ich", "zulässig", "puis-je", "peut-on", "можно", "可以吗", "能否", "できますか", "可能"]),
    (KTopic::Help, &["help", "what can you do", "hello", "hi", "hey", "నమస్కారం", "సహాయం", "హలో", "नमस्ते", "मदद", "hola", "ayuda", "hallo", "hilfe", "bonjour", "aide", "привет", "помощь", "你好", "帮助", "こんにちは", "ヘルプ"]),
];

pub fn topics(question: &str) -> BTreeSet<KTopic> {
    let t = format!(" {} ", question.to_lowercase());
    let mut found: BTreeSet<KTopic> = TOPIC_WORDS.iter().filter(|(_, w)| w.iter().any(|x| has(&t, x))).map(|(k, _)| *k).collect();
    if found.contains(&KTopic::Thread) {
        found.remove(&KTopic::Pitch); // "pitch diameter" is a thread limit, not the pitch list
    }
    if found.contains(&KTopic::Loads) && t.contains("proof stress") {
        found.remove(&KTopic::Loads);
    }
    found
}

const PART_TOPICS: [KTopic; 16] = [
    KTopic::CutOff,
    KTopic::Weight,
    KTopic::RawMaterial,
    KTopic::Blank,
    KTopic::Thread,
    KTopic::Loads,
    KTopic::Hardness,
    KTopic::HeatTreat,
    KTopic::Anneal,
    KTopic::Coating,
    KTopic::Bake,
    KTopic::Process,
    KTopic::Stations,
    KTopic::Machine,
    KTopic::Status,
    KTopic::Cost,
];
const CARD_TOPICS: [KTopic; 9] = [KTopic::Strength, KTopic::Hardness, KTopic::Density, KTopic::Coating, KTopic::Bake, KTopic::Pitch, KTopic::Standard, KTopic::HeatTreat, KTopic::Anneal];

/// The current part recalculated with only what the question changes; drawing dimensions are kept unless the size changes.
pub fn recalc(base: &FastenerCalculationResult, i: &ParsedQuestion, materials: &[MaterialInfo]) -> FastenerCalculationResult {
    let unit = i.unit.unwrap_or(base.unit_system);
    let ty = i.fastener_type.unwrap_or(base.fastener_type);
    let size_changed = i.dia_mm.is_some() || unit != base.unit_system;
    let dims = size_changed || ty != base.fastener_type || i.length_mm.is_some();
    let d = i.dia_mm.unwrap_or_else(|| if unit != base.unit_system { catalog::diameter_mm(unit, catalog::default_size_index(unit)) } else { base.nominal_dia_mm });
    let idx = catalog::size_index_for(unit, d);
    let pitch = if let Some(p) = i.pitch {
        p
    } else if size_changed {
        if unit == UnitSystem::METRIC {
            METRIC_SIZES[idx].pitches[0]
        } else {
            INCH_SIZES[idx].tpis[0] as f64
        }
    } else if unit == UnitSystem::INCH {
        25.4 / base.pitch_mm
    } else {
        base.pitch_mm
    };
    let std = if ty != base.fastener_type || unit != base.unit_system { poka_yoke::default_standard(ty, unit) } else { base.standard };
    let tc = if ty != base.fastener_type || unit != base.unit_system {
        selection_filter::thread_classes(unit, ty, std).first().map(|s| s.to_string()).unwrap_or_default()
    } else {
        base.thread_class.clone()
    };
    let material = i.material_key.as_ref().and_then(|k| materials.iter().find(|m| &m.key == k)).cloned().unwrap_or_else(|| base.material.clone());
    let mut c = CalcInput::new(ty, unit, std, idx, pitch, i.length_mm.unwrap_or(base.length_mm), &tc, material, i.coating.unwrap_or(base.coating), i.batch_qty.unwrap_or(base.batch_qty));
    c.custom_nominal_dia_mm = if size_changed { None } else { Some(base.nominal_dia_mm) };
    c.property_class = i.property_class.or(base.property_class);
    c.drawing = if dims {
        aerofast_engine::part_geometry::DrawingGeometry { thread_length_mm: i.thread_length_mm, ..Default::default() }
    } else {
        let mut g = base.drawing.clone();
        if i.thread_length_mm.is_some() {
            g.thread_length_mm = i.thread_length_mm;
        }
        g
    };
    c.tensile_range = if i.property_class.is_some() { None } else { i.tensile_range.clone().or(base.tensile_range.clone()) };
    c.thread_lock_patch = i.thread_lock_patch.unwrap_or(base.thread_lock_patch);
    // The certificate belongs to the wire on the job: another grade has no certificate yet
    c.mill_cert = if i.material_key.is_none() || i.material_key.as_deref() == Some(base.material.key.as_str()) { base.mill_cert.clone() } else { None };
    // A chosen wire belongs to this size and type only
    c.wire_dia_override_mm = if size_changed || ty != base.fastener_type { None } else { base.wire_dia_override_mm };
    c.open_extrusion_limit_pct = base.open_extrusion_limit_pct;
    c.header_choice = i.header_choice.unwrap_or(base.header_choice);
    calculation::calculate(&c)
}

// Designations of standards and materials: ISO 4014, DIN 931, ASME B18.2.1, NAS1352, AMS 6304, ASTM A193, SAE 1045, Inconel 625 …
const CODE_PATTERNS: [&str; 8] = [
    r"(?i)(?<![\p{L}\d])(iso|din|bs|jis|gb|nf|uni)\s?-?\s?\d{2,5}(?:[-/:.]\d+)*(?![\p{L}\d])",
    r"(?i)(?<![\p{L}\d])asme\s?b\s?\d+(?:\.\d+)+",
    r"(?i)(?<![\p{L}\d])(nasm|nas|ams|bac[a-z]?|abs)\s?-?\s?\d{2,6}[a-z]?(?:[-/]\d+)?(?![\p{L}\d])",
    r"(?i)(?<![\p{L}\d])astm\s?[a-f]\s?\d{2,4}[a-z]?(?![\p{L}\d])",
    r"(?i)(?<![\p{L}\d])(sae|aisi|uns)\s?[a-z]?\d{4,5}(?![\p{L}\d])",
    r"(?i)(?<![\p{L}\d])(inconel|monel|hastelloy|waspaloy|incoloy|nimonic|haynes)\s?[a-z]?\d{2,4}(?![\p{L}\d])",
    r"(?i)(?<![\p{L}\d])(mil|ams-qq|qq)-?[a-z]{1,4}-?\d{2,6}[a-z]?(?![\p{L}\d])",
    // Upper-case only, so ordinary words ("is", "an", "ms", "en") are not read as standards
    r"(?<![\p{L}\d])(IS|EN|MS|AN)\s?-?\s?\d{2,6}[A-Z]?(?:[-/]\d+)?(?![\p{L}\d])",
];

fn norm(s: &str) -> String {
    s.to_uppercase().chars().filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit()).collect()
}

/// Standards the app's calculations and poka-yoke rules are written to (taken from the engine source).
const ENGINE_REFERENCES: &[&str] = &["ISO 898-1", "SAE J429", "ISO 898-2", "ISO 4042", "AMS 2759", "ISO 3506-2", "ISO 3506-1", "ISO 965-1", "ISO 4032", "ISO 4014", "ASTM A563", "SAE J995", "ISO 4762", "ASME B18.2.1", "ASME B1.1", "ISO 7089", "ISO 10684", "DIN 603", "ASTM F1940", "ASTM A193", "ISO 965", "ISO 5855", "ISO 4033", "ISO 3506", "ISO 10642", "ASTM F1941", "ASTM A574", "ASTM A194", "ASME B18.3", "AMS 5731", "ISO 7045", "ISO 1207", "DIN 6921", "ASTM A370", "AMS 5708", "AMS 5662", "AMS 4928", "ISO 965-5", "ISO 7380-1", "ISO 7380", "ISO 4035", "ISO 14583", "ISO 10683", "EN 2882", "EN 10263", "ASTM F436", "ASTM B601", "ASME B18.6.3", "ASME B18.2.2", "AS8879", "SAE J417", "MIL-PRF-8625", "MIL-DTL-18240", "MIL-A-8625", "ISO 9717", "ISO 7379", "ISO 7093", "ISO 7050", "ISO 7047", "ISO 7046", "ISO 7042", "ISO 7040", "ISO 4026", "ISO 4017", "ISO 261", "ISO 2341", "ISO 15330", "ISO 1481", "ISO 14579", "ISO 10664", "EN 10263-4", "EN 10263-2", "DIN 76", "DIN 6900", "DIN 6797", "DIN 6796", "DIN 6334", "DIN 50942", "DIN 471", "ASME B1.15", "ISO 18265", "ASTM F519", "AMS-QQ-P-416"];

/// Every designation the app holds, normalised: standards, types, materials (with their specs and sources), coatings, classes.
fn app_corpus(materials: &[MaterialInfo]) -> String {
    let mut s = String::new();
    let mut add = |x: &str| {
        s.push_str(&norm(x));
        s.push('|');
    };
    ENGINE_REFERENCES.iter().for_each(|r| add(r));
    for p in ProductStandard::VALUES {
        add(p.code());
        add(p.label());
    }
    FastenerType::VALUES.iter().for_each(|t| add(t.label()));
    for m in materials {
        add(&m.key);
        add(&m.name);
        add(&m.heat_treatment_spec.standard_reference);
        add(&m.raw_material_sourcing_uts_mpa);
        m.data_sources.iter().for_each(|d| add(d));
    }
    for c in CoatingType::VALUES {
        add(c.label());
        add(c.spec_standard());
    }
    PropertyClass::VALUES.iter().for_each(|p| add(p.label()));
    s
}

/// Designations in the question that the app holds no data for.
pub fn unknown_codes(question: &str, materials: &[MaterialInfo]) -> Vec<String> {
    let corpus = app_corpus(materials);
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for p in CODE_PATTERNS {
        for m in question::re(p).find_iter(question).flatten() {
            let v = m.as_str().trim().to_string();
            let k = norm(&v);
            if seen.insert(k.clone()) && !corpus.contains(&k) {
                out.push(v);
            }
        }
    }
    out
}

/// What the app does hold of the same family (NAS → its NAS standards; SAE 1045 → steels starting 10…).
fn closest_in_app(code: &str, materials: &[MaterialInfo]) -> Vec<String> {
    let c = norm(code);
    let family: String = c.chars().take_while(|ch| ch.is_alphabetic()).collect();
    let digits: String = c.chars().skip_while(|ch| ch.is_alphabetic()).take_while(|ch| ch.is_ascii_digit()).collect();
    let mut out: Vec<String> = Vec::new();
    for p in ProductStandard::VALUES {
        if family.chars().count() >= 2 && norm(p.code()).starts_with(&family) {
            out.push(p.code().into());
        }
    }
    let d2: String = digits.chars().take(2).collect();
    for m in materials {
        if digits.chars().count() >= 2 && norm(&m.key).contains(&d2) && (["SAE", "AISI", "UNS", "SS", "SUS"].contains(&family.as_str()) || family.is_empty()) {
            out.push(m.key.clone());
        }
    }
    for m in materials {
        if family.chars().count() >= 4 && norm(&m.name).contains(&family) {
            out.push(m.key.clone());
        }
    }
    let mut seen = BTreeSet::new();
    out.retain(|x| seen.insert(x.clone()));
    out.truncate(6);
    out
}

/// Punch / die materials. They appear in the app only as a tooling recommendation, never with a heat-treatment cycle.
const TOOL_STEEL: &str = r"(?i)(?<![\p{L}\d])(asp\s?-?\d{2}|cpm\s?-?(?:rex\s?)?[a-z]?\d{1,3}[a-z]?|sk[hd]\s?-?\d{1,2}|h13|d2|gt\s?-?\d{2}|hss|tool steel|die steel|punch steel|tungsten carbide|carbide)(?![\p{L}\d])";

pub fn tool_steels(question: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in question::re(TOOL_STEEL).find_iter(question).flatten() {
        let v = m.as_str().trim().to_uppercase();
        if !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

fn tool_steel_answer(names: &[String], l: &str) -> KnowledgeAnswer {
    let n = names.join(", ");
    let text = L(l, [
        "“{n}” is a tool material for punches and dies. The app's heat-treatment cycles are for fastener materials only; it holds no hardening, salt-bath or tempering data for {n}, so it will not give one. Take the cycle from the steel maker's datasheet (for ASP grades: Erasteel) and save it as an approved fact (📚) with that source.",
        "“{n}” punch, die కోసం వాడే tool material. యాప్ heat-treatment cycles fastener materials కోసం మాత్రమే; {n} కి hardening, salt-bath లేదా tempering data యాప్ లో లేదు, కాబట్టి ఇవ్వదు. Steel తయారీదారు datasheet నుండి తీసుకోండి (ASP grades కి Erasteel), ఆ source తో ఆమోదించిన ఫ్యాక్ట్ (📚) గా సేవ్ చేయండి.",
        "“{n}” पंच और डाई का टूल मटेरियल है। ऐप के हीट-ट्रीटमेंट चक्र केवल फास्टनर मटेरियल के लिए हैं; {n} का कोई डेटा ऐप में नहीं है, इसलिए नहीं देगा। स्टील निर्माता की डेटाशीट (ASP के लिए Erasteel) से लें और स्वीकृत तथ्य (📚) के रूप में सेव करें।",
        "“{n}” es un material de herramienta para punzones y matrices. Los ciclos de la app son solo para materiales de tornillería; no tiene datos de temple para {n}. Tome el ciclo de la ficha del fabricante (ASP: Erasteel) y guárdelo como dato aprobado (📚).",
        "„{n}“ ist ein Werkzeugwerkstoff für Stempel und Matrizen. Die Wärmebehandlungen der App gelten nur für Schraubenwerkstoffe; für {n} hat sie keine Daten. Zyklus aus dem Datenblatt des Herstellers (ASP: Erasteel) übernehmen und als geprüfte Angabe (📚) speichern.",
        "« {n} » est un matériau d'outillage (poinçons, matrices). Les cycles de l'appli ne concernent que les matériaux de visserie ; aucune donnée pour {n}. Prenez le cycle de la fiche du fabricant (ASP : Erasteel) et enregistrez-le comme fait approuvé (📚).",
        "«{n}» — инструментальный материал для пуансонов и матриц. Режимы приложения только для крепёжных материалов; данных по {n} нет. Возьмите режим из паспорта производителя (ASP: Erasteel) и сохраните как подтверждённый факт (📚).",
        "“{n}”是冲头和模具用的工具材料。应用的热处理工艺只适用于紧固件材料，没有 {n} 的数据。请采用钢厂数据表（ASP：Erasteel）并保存为已确认事实（📚）。",
        "「{n}」はパンチ・ダイ用の工具材料です。アプリの熱処理はねじ材料のみで、{n} のデータはありません。メーカーのデータシート（ASP：Erasteel）から取り、承認済み情報（📚）として保存してください。",
    ])
    .replace("{n}", &n);
    KnowledgeAnswer { text, sources: vec![], found: false }
}

fn unknown_answer(codes: &[String], l: &str, materials: &[MaterialInfo]) -> KnowledgeAnswer {
    let list = codes.join(", ");
    let mut closest: Vec<String> = Vec::new();
    for c in codes {
        for x in closest_in_app(c, materials) {
            if !closest.contains(&x) {
                closest.push(x);
            }
        }
    }
    closest.truncate(6);
    let near = if closest.is_empty() {
        String::new()
    } else {
        format!(
            " {}: {}.",
            L(l, ["Closest in the app", "యాప్‌లో దగ్గరగా ఉన్నవి", "ऐप में सबसे नज़दीक", "Lo más cercano en la app", "Am nächsten in der App", "Le plus proche dans l'appli", "Ближайшее в приложении", "应用中最接近的", "アプリ内で最も近いもの"]),
            closest.join(", ")
        )
    };
    let text = L(l, [
        "“{list}” is not in the app's data, so I cannot confirm any value for it.{near} To add it: a material with “+ Add Alloy” on the Sizing screen; any other value as an approved fact (📚) with its source document. If you allow online AI it can look it up — check the answer, then save it as an approved fact.",
        "“{list}” యాప్ డేటాలో లేదు, కాబట్టి దాని విలువలను నేను నిర్ధారించలేను.{near} జోడించాలంటే: మెటీరియల్ అయితే Sizing లో “+ Add Alloy”; ఇతర విలువలు మూల డాక్యుమెంట్‌తో ఆమోదించిన ఫ్యాక్ట్‌గా (📚). ఆన్‌లైన్ AI అనుమతిస్తే అది వెతకగలదు — జవాబు సరిచూసి ఆమోదించిన ఫ్యాక్ట్‌గా సేవ్ చేయండి.",
        "“{list}” ऐप के डेटा में नहीं है, इसलिए मैं इसका कोई मान पक्का नहीं कर सकता।{near} जोड़ने के लिए: मटेरियल हो तो Sizing में “+ Add Alloy”; बाकी मान स्रोत दस्तावेज़ के साथ स्वीकृत तथ्य (📚) के रूप में। ऑनलाइन AI की अनुमति हो तो वह खोज सकता है — जवाब जांचकर स्वीकृत तथ्य के रूप में सेव करें।",
        "“{list}” no está en los datos de la app, así que no puedo confirmar ningún valor.{near} Para añadirlo: un material con “+ Add Alloy” en Sizing; otros valores como dato aprobado (📚) con su documento fuente. Si permite la IA en línea, puede buscarlo: compruebe la respuesta y guárdela como dato aprobado.",
        "„{list}“ ist nicht in den App-Daten, daher kann ich keinen Wert dafür bestätigen.{near} Hinzufügen: Werkstoff mit „+ Add Alloy“ im Sizing; andere Werte als geprüfte Angabe (📚) mit Quelldokument. Mit erlaubter Online-KI kann sie es nachschlagen — Antwort prüfen und als geprüfte Angabe speichern.",
        "« {list} » n'est pas dans les données de l'appli, je ne peux donc confirmer aucune valeur.{near} Pour l'ajouter : un matériau avec « + Add Alloy » dans Sizing ; toute autre valeur comme fait approuvé (📚) avec son document source. Si vous autorisez l'IA en ligne, elle peut le chercher — vérifiez la réponse puis enregistrez-la comme fait approuvé.",
        "«{list}» нет в данных приложения, поэтому я не могу подтвердить ни одного значения.{near} Чтобы добавить: материал — через «+ Add Alloy» в Sizing; прочие значения — как подтверждённый факт (📚) с исходным документом. Если разрешить онлайн-ИИ, он может найти это — проверьте ответ и сохраните как подтверждённый факт.",
        "“{list}”不在应用数据中，因此我无法确认它的任何数值。{near} 添加方法：材料用 Sizing 中的“+ Add Alloy”；其他数值作为已确认事实（📚）并注明来源文件。若允许在线 AI，可由其查询——核对答案后保存为已确认事实。",
        "「{list}」はアプリのデータにないため、値を確認できません。{near} 追加方法：材料は Sizing の「+ Add Alloy」、その他の値は出典文書付きで承認済み情報（📚）として。オンライン AI を許可すれば検索できます。回答を確認してから承認済み情報として保存してください。",
    ])
    .replace("{list}", &list)
    .replace("{near}", &near);
    KnowledgeAnswer { text, sources: vec![], found: false }
}

/// yyyy-MM-dd of a time in milliseconds (UTC).
pub fn date_of(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    // Howard Hinnant's civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

fn type_short(r: &FastenerCalculationResult) -> String {
    before(r.fastener_type.label(), " (").to_string()
}

fn class_short(r: &FastenerCalculationResult) -> String {
    r.tensile_range.as_ref().map(|t| t.label()).or_else(|| r.property_class.map(|p| before(p.label(), " (").to_string())).unwrap_or_default()
}

pub fn answer(question: &str, current: Option<&FastenerCalculationResult>, l: &str, facts: &[ApprovedFact], materials: &[MaterialInfo]) -> KnowledgeAnswer {
    if let Some(f) = best_match(question, facts) {
        let label = L(l, ["your approved fact", "మీరు ఆమోదించిన ఫ్యాక్ట్", "आपका स्वीकृत तथ्य", "su dato aprobado", "Ihre geprüfte Angabe", "votre fait approuvé", "ваш подтверждённый факт", "您确认的事实", "承認済みの情報"]);
        return KnowledgeAnswer { text: f.answer.clone(), sources: vec![format!("{label} ({}) — {}", date_of(f.added_at), f.source)], found: true };
    }
    // A tool / die steel (punch, die insert): the app has no hardening data for it, only part materials
    let ts = tool_steels(question);
    if !ts.is_empty() {
        return tool_steel_answer(&ts, l);
    }
    // A standard, material or product the app does not hold: say so, never answer it from the current part
    let unknown = unknown_codes(question, materials);
    if !unknown.is_empty() {
        return unknown_answer(&unknown, l, materials);
    }
    let topics = topics(question);
    let intent = question::parse(question, current.map(|c| c.unit_system).unwrap_or(UnitSystem::METRIC), materials);
    let dims_asked = intent.dia_mm.is_some() || intent.fastener_type.is_some() || intent.length_mm.is_some() || intent.unit.is_some();
    let entities = intent.material_key.is_some() || intent.property_class.is_some() || intent.coating.is_some() || intent.tensile_range.is_some();
    let overrides = dims_asked || entities || intent.header_choice.is_some() || intent.thread_lock_patch.is_some() || intent.batch_qty.is_some();

    let only_help = topics.len() == 1 && topics.contains(&KTopic::Help);
    if only_help && !overrides {
        return KnowledgeAnswer { text: help(l), sources: vec![], found: true };
    }
    // "Can I …?": the app's own rules decide, for the current part with the asked change
    if let Some(cur) = current {
        if topics.contains(&KTopic::Can) && overrides {
            return what_if(&recalc(cur, &intent, materials), l);
        }
    }
    // A part named with no question: its cut-off and weight, as the app gives after a change
    let non_help: Vec<KTopic> = topics.iter().copied().filter(|t| *t != KTopic::Help).collect();
    let mut part_topics: Vec<KTopic> = topics.iter().copied().filter(|t| PART_TOPICS.contains(t)).collect();
    if part_topics.is_empty() && dims_asked && non_help.is_empty() {
        part_topics = vec![KTopic::CutOff, KTopic::Weight];
    }
    let card_only = !dims_asked && entities && non_help.iter().all(|t| CARD_TOPICS.contains(t));
    if let Some(cur) = current {
        if !part_topics.is_empty() && !card_only {
            let owned;
            let r = if overrides {
                owned = recalc(cur, &intent, materials);
                &owned
            } else {
                cur
            };
            let mut lines = Vec::new();
            if overrides {
                lines.push(format!(
                    "{} {} × {} mm {}, {}, {}, {} ({}):",
                    L(l, ["For", "దీని కోసం", "इसके लिए", "Para", "Für", "Pour", "Для", "针对", "対象"]),
                    r.thread_label,
                    n(r.length_mm, 1),
                    type_short(r),
                    r.material.key,
                    class_short(r),
                    before(r.coating.label(), " ("),
                    L(l, [
                        "other inputs from your current setup",
                        "మిగతా వివరాలు ప్రస్తుత సెటప్ నుండి",
                        "बाकी इनपुट मौजूदा सेटअप से",
                        "resto de datos de la configuración actual",
                        "übrige Eingaben aus der aktuellen Einstellung",
                        "autres données de la configuration actuelle",
                        "остальные данные из текущей настройки",
                        "其他输入取自当前设置",
                        "その他の入力は現在の設定から",
                    ])
                ));
            }
            let mut sources = vec!["AeroFast calculation".to_string()];
            part_topics.sort();
            for t in part_topics {
                lines.push(part_line(t, r, l, &mut sources));
            }
            let text = lines.into_iter().filter(|x| !x.trim().is_empty()).collect::<Vec<_>>().join("\n");
            return KnowledgeAnswer { text, sources, found: true };
        }
    }

    // Cards from the app's tables
    let mut cards = Vec::new();
    let mut sources: Vec<String> = Vec::new();
    if let Some(m) = intent.material_key.as_ref().and_then(|k| materials.iter().find(|m| &m.key == k)) {
        cards.push(material_card(m, l, &topics, &mut sources));
    }
    if let Some(pc) = intent.property_class {
        cards.push(class_card(pc, l, &mut sources));
    }
    if let (Some(tr), None) = (intent.tensile_range.as_ref(), intent.property_class) {
        cards.push(format!(
            "{}: {} ≈ {}–{} HRC",
            tr.label(),
            L(l, ["Hardness", "హార్డ్‌నెస్", "कठोरता", "Dureza", "Härte", "Dureté", "Твёрдость", "硬度", "硬さ"]),
            n(hardness_conversion::hrc_for(tr.min_mpa), 0),
            n(hardness_conversion::hrc_for(tr.max_mpa), 0)
        ));
        add_source(&mut sources, "ISO 898-1 class pairs / ISO 18265 conversion in the app (approximate)");
    }
    if let Some(c) = intent.coating {
        cards.push(coating_card(c, l, &mut sources));
    }
    if intent.dia_mm.is_some() && (topics.contains(&KTopic::Pitch) || (!entities && intent.fastener_type.is_none() && topics.is_empty())) {
        cards.push(size_card(&intent, l, &mut sources));
    }
    if topics.contains(&KTopic::Standard) {
        if let Some(t) = intent.fastener_type.or(current.map(|c| c.fastener_type)) {
            cards.push(standard_card(t, l, &mut sources));
        }
    }
    if !cards.is_empty() {
        return KnowledgeAnswer { text: cards.join("\n\n"), sources, found: true };
    }
    if topics.contains(&KTopic::Help) {
        return KnowledgeAnswer { text: help(l), sources: vec![], found: true };
    }
    KnowledgeAnswer { text: not_found(l), sources: vec![], found: false }
}

fn add_source(sources: &mut Vec<String>, s: &str) {
    if !sources.iter().any(|x| x == s) {
        sources.push(s.to_string());
    }
}

fn dash(s: &str) -> &str {
    if s.trim().is_empty() {
        "—"
    } else {
        s
    }
}

fn part_line(t: KTopic, r: &FastenerCalculationResult, l: &str, sources: &mut Vec<String>) -> String {
    let s = production_report::summary(r);
    match t {
        KTopic::CutOff => format!(
            "{}: {} mm · {} {} mm{}",
            L(l, ["Cut-off length", "కట్ ఆఫ్ పొడవు", "कट ऑफ लंबाई", "Longitud de corte", "Ablänge", "Longueur de coupe", "Длина отрезки", "下料长度", "切断長"]),
            n(r.cut_off_length_mm, 2),
            L(l, ["Wire Ø", "వైర్ Ø", "तार Ø", "Alambre Ø", "Draht Ø", "Fil Ø", "Проволока Ø", "线材 Ø", "線材 Ø"]),
            n(r.wire_dia_mm, 2),
            r.heading_plan.as_ref().map(|p| format!(" · {}", p.machine_description())).unwrap_or_default()
        ),
        KTopic::Weight => format!(
            "{}: {} g · {}: {} g (scrap {} %)",
            L(l, ["Finished weight", "ఫినిష్డ్ బరువు", "तैयार वजन", "Peso terminado", "Fertiggewicht", "Poids fini", "Готовый вес", "成品重量", "完成重量"]),
            n(s.finished_weight_g, 3),
            L(l, ["Slug weight", "స్లగ్ బరువు", "स्लग वजन", "Peso del tocho", "Abschnittgewicht", "Poids du lopin", "Вес заготовки", "坯料重量", "スラグ重量"]),
            n(s.slug_weight_g, 3),
            n(s.scrap_pct(), 1)
        ),
        KTopic::RawMaterial => format!(
            "{}: {} kg / {} pcs ({} pcs/t), wire Ø{} mm",
            L(l, ["Raw material for the batch", "బ్యాచ్‌కి ముడి పదార్థం", "बैच के लिए कच्चा माल", "Materia prima del lote", "Rohmaterial für das Los", "Matière pour le lot", "Сырьё на партию", "批量原材料", "ロットの原材料"]),
            n(s.batch_raw_material_kg, 1),
            s.batch_qty,
            s.pieces_per_tonne,
            n(r.wire_dia_mm, 2)
        ),
        KTopic::Blank => {
            if r.fastener_type.is_unthreaded() {
                String::new()
            } else {
                format!(
                    "{}: {} – {} mm (target {})",
                    L(l, ["Rolling blank", "రోలింగ్ బ్లాంక్", "रोलिंग ब्लैंक", "Diámetro previo al rodado", "Rollrohling", "Ébauche de roulage", "Заготовка под накатку", "滚丝坯径", "転造ブランク"]),
                    n(r.blank_lower_limit, 3),
                    n(r.blank_upper_limit, 3),
                    n(r.blank_target_dia, 3)
                )
            }
        }
        KTopic::Thread => {
            if r.fastener_type.is_unthreaded() {
                String::new()
            } else {
                format!(
                    "{}: {} {}–{} · {} {}–{} · {} {}–{} mm",
                    r.thread_label,
                    L(l, ["Major Ø", "మేజర్ Ø", "मेजर Ø", "Ø mayor", "Außen-Ø", "Ø majeur", "Наружный Ø", "大径", "外径"]),
                    n(r.major_dia_min, 3),
                    n(r.major_dia_max, 3),
                    L(l, ["Pitch Ø", "పిచ్ Ø", "पिच Ø", "Ø medio", "Flanken-Ø", "Ø sur flancs", "Средний Ø", "中径", "有効径"]),
                    n(r.pitch_dia_min, 3),
                    n(r.pitch_dia_max, 3),
                    L(l, ["Minor Ø", "మైనర్ Ø", "माइनर Ø", "Ø menor", "Kern-Ø", "Ø mineur", "Внутренний Ø", "小径", "谷径"]),
                    n(r.minor_dia_min, 3),
                    n(r.minor_dia_max, 3)
                )
            }
        }
        KTopic::Loads => format!(
            "{} {} mm² · {} {} kN · {} {}{} kN",
            L(l, ["Stress area As", "స్ట్రెస్ ఏరియా As", "स्ट्रेस एरिया As", "Sección resistente As", "Spannungsquerschnitt As", "Section résistante As", "Расчётное сечение As", "应力截面积 As", "有効断面積 As"]),
            n(r.stress_area_as_mm2, 1),
            L(l, ["Proof load", "ప్రూఫ్ లోడ్", "प्रूफ लोड", "Carga de prueba", "Prüfkraft", "Charge d'épreuve", "Пробная нагрузка", "保证载荷", "保証荷重"]),
            n(r.proof_load_kn, 1),
            L(l, ["Breaking load", "బ్రేకింగ్ లోడ్", "ब्रेकिंग लोड", "Carga de rotura", "Bruchkraft", "Charge de rupture", "Разрушающая нагрузка", "断裂载荷", "破断荷重"]),
            n(r.tensile_breaking_load_kn, 1),
            r.tensile_range.as_ref().map(|t| format!(" – {}", n(r.stress_area_as_mm2 * t.max_mpa / 1000.0, 1))).unwrap_or_default()
        ),
        KTopic::Hardness => format!(
            "{}: {}",
            L(l, ["Hardness", "హార్డ్‌నెస్", "कठोरता", "Dureza", "Härte", "Dureté", "Твёрдость", "硬度", "硬さ"]),
            r.heat_treatment_spec.target_hardness_hrc
        ),
        KTopic::HeatTreat => {
            let ht = &r.heat_treatment_spec;
            format!(
                "{}: {}, {}; {}; {} ({}); {} [{}]",
                L(l, ["Heat treatment", "హీట్ ట్రీట్‌మెంట్", "हीट ट्रीटमेंट", "Tratamiento térmico", "Wärmebehandlung", "Traitement thermique", "Термообработка", "热处理", "熱処理"]),
                ht.austenitizing_or_solution_temp_c,
                ht.soaking_time_minutes,
                ht.quench_medium,
                ht.tempering_or_aging_temp_c,
                ht.tempering_or_aging_time_hours,
                ht.target_hardness_hrc,
                ht.standard_reference
            )
        }
        KTopic::Anneal => match &r.soft_anneal_spec {
            None => String::new(),
            Some(a) => {
                let cycle = if a.route == AnnealRoute::SPHEROIDIZE {
                    soft_anneal::spheroidize(&r.material, soft_anneal::DEFAULT_CHARGE_TONNES, r.wire_dia_mm).map(|c| format!("; cycle {} (10 t charge)", c.total_text())).unwrap_or_default()
                } else {
                    String::new()
                };
                format!(
                    "{}: {}; {}; {}; {}{}{}",
                    L(l, ["Soft anneal", "సాఫ్ట్ అనీల్", "सॉफ्ट एनील", "Recocido", "Weichglühen", "Recuit", "Отжиг", "软化退火", "焼なまし"]),
                    a.route.label(),
                    dash(&a.temperature_c),
                    dash(&a.soak_time),
                    dash(&a.cooling_rate),
                    cycle,
                    r.wire_check.as_ref().map(|w| format!("\n{}", w.message)).unwrap_or_default()
                )
            }
        },
        KTopic::Coating => format!(
            "{}: {} — {}",
            L(l, ["Coating", "కోటింగ్", "कोटिंग", "Recubrimiento", "Beschichtung", "Revêtement", "Покрытие", "涂层", "表面処理"]),
            r.coating.label(),
            r.coating_spec_text
        ),
        KTopic::Bake => format!(
            "{}: {}",
            L(l, ["Hydrogen bake", "హైడ్రోజన్ బేక్", "हाइड्रोजन बेक", "Deshidrogenado", "Wasserstoff-Tempern", "Dégazage hydrogène", "Обезводороживание", "除氢烘烤", "水素脆化除去ベーキング"]),
            if r.has_hydrogen_embrittlement_risk {
                format!(
                    "{} — {}, {}",
                    L(l, ["required", "అవసరం", "आवश्यक", "necesario", "erforderlich", "nécessaire", "требуется", "需要", "必要"]),
                    r.heat_treatment_spec.baking_temp_c,
                    r.heat_treatment_spec.baking_soak_time
                )
            } else {
                L(l, ["not required", "అవసరం లేదు", "आवश्यक नहीं", "no necesario", "nicht erforderlich", "non nécessaire", "не требуется", "不需要", "不要"])
            }
        ),
        KTopic::Process => format!(
            "{}:\n{}",
            L(l, ["Process sequence", "ప్రాసెస్ క్రమం", "प्रक्रिया क्रम", "Secuencia de proceso", "Prozessfolge", "Séquence de fabrication", "Последовательность операций", "工艺顺序", "工程順序"]),
            production_report::process_sequence(r).iter().enumerate().map(|(i, st)| format!("{}. {st}", (i + 1) * 10)).collect::<Vec<_>>().join("\n")
        ),
        KTopic::Stations => r
            .heading_plan
            .as_ref()
            .map(|p| {
                format!(
                    "{} ({}):\n{}",
                    L(l, ["Die progression", "డై ప్రోగ్రెషన్", "डाई प्रोग्रेशन", "Secuencia de matrices", "Stufenfolge", "Gamme de frappe", "Переходы", "工位顺序", "工程"]),
                    p.machine_description(),
                    p.stations.iter().map(|s| format!("{}. {}: {}", s.index, s.title, s.operation)).collect::<Vec<_>>().join("\n")
                )
            })
            .unwrap_or_default(),
        KTopic::Machine => r
            .heading_plan
            .as_ref()
            .map(|p| format!("{}: {} — {}", L(l, ["Machine", "మెషిన్", "मशीन", "Máquina", "Maschine", "Machine", "Оборудование", "设备", "設備"]), p.machine_description(), p.route_reason))
            .unwrap_or_default(),
        KTopic::Status => {
            add_source(sources, "AeroFast poka-yoke rules");
            let c: Vec<_> = r.critical_issues().into_iter().cloned().collect();
            let m: Vec<_> = r.poka_yoke_issues.iter().filter(|i| i.severity == PokaYokeSeverity::MANDATORY).cloned().collect();
            let w = r.poka_yoke_issues.iter().filter(|i| i.severity == PokaYokeSeverity::WARNING).count();
            let (cn, mn) = (c.len().to_string(), m.len().to_string());
            let head = L(l, [
                "Standard check: {c} critical, {m} mandatory, {w} warnings.",
                "స్టాండర్డ్ చెక్: {c} క్రిటికల్, {m} తప్పనిసరి, {w} హెచ్చరికలు.",
                "स्टैंडर्ड जांच: {c} क्रिटिकल, {m} अनिवार्य, {w} चेतावनियाँ।",
                "Verificación: {c} críticos, {m} obligatorios, {w} avisos.",
                "Normprüfung: {c} kritisch, {m} Pflicht, {w} Warnungen.",
                "Contrôle : {c} critiques, {m} obligatoires, {w} avertissements.",
                "Проверка: {c} критических, {m} обязательных, {w} предупреждений.",
                "标准检查：{c} 项严重，{m} 项必须，{w} 项警告。",
                "規格チェック：重大 {c}、必須 {m}、警告 {w}。",
            ])
            .replace("{c}", &cn)
            .replace("{m}", &mn)
            .replace("{w}", &w.to_string());
            let details: String = c.iter().chain(m.iter()).map(|i| format!("\n• [{}] {}: {}", i.severity.name(), i.title, i.fix)).collect();
            format!("{head}{details}{}", if w > 0 { format!("\n({w} warning(s) on the Sizing card)") } else { String::new() })
        }
        KTopic::Cost => {
            add_source(sources, "AeroFast costing with your rates");
            format!(
                "{} {}{} · {} {}{} ({} pcs)",
                L(l, ["Unit price", "యూనిట్ ధర", "इकाई मूल्य", "Precio unitario", "Stückpreis", "Prix unitaire", "Цена за штуку", "单价", "単価"]),
                r.currency_symbol,
                n(r.final_unit_price, 2),
                L(l, ["Batch total", "బ్యాచ్ మొత్తం", "बैच कुल", "Total del lote", "Losgesamtpreis", "Total du lot", "Итого за партию", "批量总价", "ロット合計"]),
                r.currency_symbol,
                n(r.batch_total_price, 2),
                r.batch_qty
            )
        }
        _ => String::new(),
    }
}

fn what_if(r: &FastenerCalculationResult, l: &str) -> KnowledgeAnswer {
    let crit: Vec<_> = r.critical_issues().into_iter().cloned().collect();
    let mand: Vec<_> = r.poka_yoke_issues.iter().filter(|i| i.severity == PokaYokeSeverity::MANDATORY).cloned().collect();
    let head = format!("{} × {} {}, {}, {}, {}: ", r.thread_label, n(r.length_mm, 1), type_short(r), r.material.key, class_short(r), before(r.coating.label(), " ("));
    let verdict = if !crit.is_empty() {
        L(l, ["Not allowed (critical)", "అనుమతి లేదు (క్రిటికల్)", "अनुमति नहीं (क्रिटिकल)", "No permitido (crítico)", "Nicht zulässig (kritisch)", "Non autorisé (critique)", "Недопустимо (критично)", "不允许（严重）", "不可（重大）"])
    } else if !mand.is_empty() {
        L(l, [
            "Allowed by the app's rules, with these mandatory controls",
            "యాప్ నియమాల ప్రకారం అనుమతి ఉంది, ఈ తప్పనిసరి నియంత్రణలతో",
            "ऐप के नियमों के अनुसार अनुमति है, इन अनिवार्य नियंत्रणों के साथ",
            "Permitido según las reglas de la app, con estos controles obligatorios",
            "Nach den App-Regeln zulässig, mit diesen Pflichtmaßnahmen",
            "Autorisé selon les règles de l'appli, avec ces contrôles obligatoires",
            "Допустимо по правилам приложения, с обязательными мерами",
            "按应用规则允许，需执行以下强制控制",
            "アプリの規則上可能（以下の必須管理付き）",
        ])
    } else {
        L(l, ["Allowed by the app's rules", "యాప్ నియమాల ప్రకారం అనుమతి ఉంది", "ऐप के नियमों के अनुसार अनुमति है", "Permitido según las reglas de la app", "Nach den App-Regeln zulässig", "Autorisé selon les règles de l'appli", "Допустимо по правилам приложения", "按应用规则允许", "アプリの規則上可能"])
    };
    let details: String = crit.iter().chain(mand.iter()).map(|i| format!("\n• [{}] {}: {}", i.severity.name(), i.title, i.fix)).collect();
    KnowledgeAnswer { text: format!("{head}{verdict}.{details}"), sources: vec!["AeroFast poka-yoke rules".into()], found: true }
}

fn material_card(m: &MaterialInfo, l: &str, topics: &BTreeSet<KTopic>, sources: &mut Vec<String>) -> String {
    add_source(
        sources,
        &format!("AeroFast material catalogue{}", if m.data_sources.is_empty() { String::new() } else { format!(" ({})", m.data_sources.join(", ")) }),
    );
    let mut lines = vec![format!("{} — {}", m.key, m.name)];
    let all = !topics.iter().any(|t| matches!(t, KTopic::Density | KTopic::Strength | KTopic::HeatTreat | KTopic::Anneal | KTopic::Hardness));
    if all || topics.contains(&KTopic::Density) {
        lines.push(format!("{}: {} g/cm³", L(l, ["Density", "సాంద్రత", "घनत्व", "Densidad", "Dichte", "Densité", "Плотность", "密度", "密度"]), crate::fmt::d(m.density)));
    }
    if all || topics.contains(&KTopic::Strength) {
        lines.push(format!(
            "{}: {} MPa · {}: {} MPa · wire as supplied: {}",
            L(l, ["Tensile strength", "టెన్సైల్ స్ట్రెంగ్త్", "तन्य शक्ति", "Resistencia a la tracción", "Zugfestigkeit", "Résistance à la traction", "Предел прочности", "抗拉强度", "引張強さ"]),
            m.post_forging_target_uts_mpa as i64,
            L(l, ["Yield strength", "యీల్డ్ స్ట్రెంగ్త్", "यील्ड स्ट्रेंथ", "Límite elástico", "Streckgrenze", "Limite d'élasticité", "Предел текучести", "屈服强度", "降伏点"]),
            m.yield_strength_mpa as i64,
            m.raw_material_sourcing_uts_mpa
        ));
    }
    if all || topics.contains(&KTopic::HeatTreat) || topics.contains(&KTopic::Hardness) {
        lines.push(format!(
            "{}: {} [{}]",
            L(l, ["Heat treatment", "హీట్ ట్రీట్‌మెంట్", "हीट ट्रीटमेंट", "Tratamiento térmico", "Wärmebehandlung", "Traitement thermique", "Термообработка", "热处理", "熱処理"]),
            m.heat_treatment,
            m.heat_treatment_spec.standard_reference
        ));
    }
    if all || topics.contains(&KTopic::Anneal) {
        let a = soft_anneal::build(m);
        lines.push(format!("{}: {}; {}", L(l, ["Soft anneal", "సాఫ్ట్ అనీల్", "सॉफ्ट एनील", "Recocido", "Weichglühen", "Recuit", "Отжиг", "软化退火", "焼なまし"]), a.route.label(), dash(&a.temperature_c)));
    }
    if let Some(e) = &m.estimated_from {
        lines.push(format!("Note: machining, flow stress, price and tooling values are copied from {e}, not sourced for {}.", m.key));
    }
    lines.join("\n")
}

fn class_card(pc: PropertyClass, l: &str, sources: &mut Vec<String>) -> String {
    let mat = catalog::material(pc.default_mat_key()).or_else(|| catalog::material("10B21")).expect("10B21 in the catalogue");
    let cs = poka_yoke::class_strength(pc, 10.0, mat);
    add_source(sources, if cs.is_iso_steel_class { "ISO 898-1 class values in the app" } else { "class values in the app" });
    let hard = calculation::calculate_dynamic_heat_treatment(mat, 10.0, false, Some(pc)).target_hardness_hrc;
    let small = if pc == PropertyClass::CLASS_8_8 { " (d ≤ 16 mm; d > 16 mm: Rm 830, Rp0.2 660, Sp 600 MPa)" } else { "" };
    format!(
        "{}\n{} Rm ≥ {} MPa · {} ≥ {} MPa · {} Sp {} MPa{small}\n{}: {hard}",
        pc.label(),
        L(l, ["Tensile strength", "టెన్సైల్ స్ట్రెంగ్త్", "तन्य शक्ति", "Resistencia a la tracción", "Zugfestigkeit", "Résistance à la traction", "Предел прочности", "抗拉强度", "引張強さ"]),
        cs.rm_min_mpa as i64,
        L(l, ["Yield strength", "యీల్డ్ స్ట్రెంగ్త్", "यील्ड स्ट्रेंथ", "Límite elástico", "Streckgrenze", "Limite d'élasticité", "Предел текучести", "屈服强度", "降伏点"]),
        cs.yield_min_mpa as i64,
        L(l, ["Proof stress", "ప్రూఫ్ స్ట్రెస్", "प्रूफ स्ट्रेस", "Tensión de prueba", "Prüfspannung", "Contrainte d'épreuve", "Пробное напряжение", "保证应力", "保証荷重応力"]),
        cs.proof_stress_mpa as i64,
        L(l, ["Hardness", "హార్డ్‌నెస్", "कठोरता", "Dureza", "Härte", "Dureté", "Твёрдость", "硬度", "硬さ"])
    )
}

fn coating_card(c: CoatingType, l: &str, sources: &mut Vec<String>) -> String {
    add_source(sources, "AeroFast coating table");
    format!(
        "{}\n{}: {}\n{}: {}–{} µm · {} · {}: {}",
        c.label(),
        L(l, ["Standard", "స్టాండర్డ్", "मानक", "Norma", "Norm", "Norme", "Стандарт", "标准", "規格"]),
        c.spec_standard(),
        L(l, ["Thickness", "మందం", "मोटाई", "Espesor", "Schichtdicke", "Épaisseur", "Толщина", "厚度", "膜厚"]),
        n(c.thickness_min_um(), 0),
        n(c.thickness_max_um(), 0),
        if c.is_electroplating() { "electroplated" } else { "not electroplated" },
        L(l, ["Hydrogen bake", "హైడ్రోజన్ బేక్", "हाइड्रोजन बेक", "Deshidrogenado", "Wasserstoff-Tempern", "Dégazage hydrogène", "Обезводороживание", "除氢烘烤", "水素脆化除去ベーキング"]),
        if c.requires_hydrogen_baking() {
            L(l, [
                "required on high-strength steel",
                "హై-స్ట్రెంగ్త్ స్టీల్‌కు అవసరం",
                "हाई-स्ट्रेंथ स्टील पर आवश्यक",
                "necesario en acero de alta resistencia",
                "bei hochfestem Stahl erforderlich",
                "nécessaire sur acier à haute résistance",
                "требуется для высокопрочной стали",
                "高强度钢需要",
                "高強度鋼で必要",
            ])
        } else {
            L(l, ["not required", "అవసరం లేదు", "आवश्यक नहीं", "no necesario", "nicht erforderlich", "non nécessaire", "не требуется", "不需要", "不要"])
        }
    )
}

fn size_card(i: &ParsedQuestion, l: &str, sources: &mut Vec<String>) -> String {
    let unit = i.unit.unwrap_or(UnitSystem::METRIC);
    let idx = catalog::size_index_for(unit, i.dia_mm.unwrap_or(10.0));
    if unit == UnitSystem::METRIC {
        add_source(sources, "ISO 261 size table in the app");
        let s = &METRIC_SIZES[idx];
        let p = s.pitches[0];
        let as_mm2 = std::f64::consts::PI / 4.0 * (s.d - 0.938194 * p).powi(2);
        format!(
            "{}: {} {} mm (coarse first) · As {} mm² @ {} mm",
            s.label,
            L(l, ["Standard pitches", "స్టాండర్డ్ పిచ్‌లు", "मानक पिच", "Pasos normalizados", "Normsteigungen", "Pas normalisés", "Стандартные шаги", "标准螺距", "標準ピッチ"]),
            s.pitches.iter().map(|x| crate::fmt::d(*x)).collect::<Vec<_>>().join(" / "),
            n(as_mm2, 1),
            crate::fmt::d(p)
        )
    } else {
        add_source(sources, "ASME B1.1 size table in the app");
        let s = &INCH_SIZES[idx];
        format!(
            "{}: {} {} (UNC first, then UNF)",
            s.label,
            L(l, ["Threads per inch", "అంగుళానికి థ్రెడ్లు", "प्रति इंच थ्रेड", "Hilos por pulgada", "Gänge pro Zoll", "Filets par pouce", "Ниток на дюйм", "每英寸牙数", "山数/インチ"]),
            s.tpis.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" / ")
        )
    }
}

fn standard_card(t: FastenerType, l: &str, sources: &mut Vec<String>) -> String {
    add_source(sources, "AeroFast type–standard map");
    let m = poka_yoke::default_standard(t, UnitSystem::METRIC);
    let i = poka_yoke::default_standard(t, UnitSystem::INCH);
    format!(
        "{}\n{}: metric {} ({}); inch {} ({})",
        t.label(),
        L(l, ["Standard", "స్టాండర్డ్", "मानक", "Norma", "Norm", "Norme", "Стандарт", "标准", "規格"]),
        m.code(),
        m.label(),
        i.code(),
        i.label()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use aerofast_engine::ProductStandard;

    const LANGS: [&str; 9] = ["en", "te", "hi", "es", "de", "fr", "ru", "zh", "ja"];

    fn base() -> FastenerCalculationResult {
        let idx = catalog::size_index_for(UnitSystem::METRIC, 10.0);
        let mut c = CalcInput::new(FastenerType::HEX_BOLT, UnitSystem::METRIC, ProductStandard::ISO_4014, idx, 1.5, 60.0, "6g", catalog::material("4135").unwrap().clone(), CoatingType::ZN_NI, 13000);
        c.property_class = Some(PropertyClass::CLASS_10_9);
        calculation::calculate(&c)
    }
    fn mats() -> &'static [MaterialInfo] {
        catalog::materials()
    }
    fn ask(q: &str, l: &str) -> KnowledgeAnswer {
        answer(q, Some(&base()), l, &[], mats())
    }

    #[test]
    fn current_part_from_the_calculation() {
        let b = base();
        let a = ask("cut off ఎంత", "te");
        assert!(a.found);
        assert!(a.text.contains("కట్ ఆఫ్ పొడవు") && a.text.contains(&n(b.cut_off_length_mm, 2)), "{}", a.text);
        assert!(a.sources.contains(&"AeroFast calculation".to_string()));
        let w = ask("బరువు ఎంత", "te");
        assert!(w.text.contains(&n(b.net_weight_grams, 3)), "{}", w.text);
    }

    #[test]
    fn another_size_is_calculated_not_guessed() {
        let b = base();
        let a = ask("M12 x 80 hex bolt weight", "en");
        let expected = recalc(&b, &question::parse("M12 x 80 hex bolt", UnitSystem::METRIC, mats()), mats());
        assert_eq!((expected.nominal_dia_mm, expected.length_mm), (12.0, 80.0));
        assert!(a.text.starts_with("For M12×1.75 - 6g × 80.0 mm"), "{}", a.text);
        assert!(a.text.contains(&n(expected.net_weight_grams, 3)), "{}", a.text);
    }

    #[test]
    fn cards_come_from_the_app_tables() {
        let m = catalog::material("4140").unwrap();
        let d = ask("4140 density", "en");
        assert!(d.text.contains(&format!("{} g/cm³", crate::fmt::d(m.density))), "{}", d.text);
        assert!(d.sources[0].starts_with("AeroFast material catalogue"));
        let c = ask("10.9 proof stress", "en");
        assert!(c.text.contains("Rm ≥ 1040 MPa") && c.text.contains("Sp 830 MPa"), "{}", c.text);
        assert!(c.sources.contains(&"ISO 898-1 class values in the app".to_string()));
        let z = ask("zinc nickel thickness", "en");
        assert!(z.text.contains(&format!("{}–{} µm", n(CoatingType::ZN_NI.thickness_min_um(), 0), n(CoatingType::ZN_NI.thickness_max_um(), 0))), "{}", z.text);
        let p = ask("M12 pitch", "en");
        let s12 = &METRIC_SIZES[catalog::size_index_for(UnitSystem::METRIC, 12.0)];
        assert!(p.text.contains(&s12.pitches.iter().map(|x| crate::fmt::d(*x)).collect::<Vec<_>>().join(" / ")), "{}", p.text);
        let s = ask("which standard for socket head cap screw", "en");
        assert!(s.text.contains(poka_yoke::default_standard(FastenerType::SHCS, UnitSystem::METRIC).code()), "{}", s.text);
    }

    #[test]
    fn can_i_answers_with_the_app_rules() {
        let a = ask("can I use zinc blue on 12.9", "en");
        assert!(a.text.contains("Not allowed (critical)"), "{}", a.text);
        assert!(a.text.contains("Electroplating ≥ 1200 MPa fasteners"), "{}", a.text);
        assert_eq!(a.sources, vec!["AeroFast poka-yoke rules".to_string()]);
        assert!(!ask("can I use geomet", "en").text.contains("Not allowed"));
    }

    #[test]
    fn status_and_process_are_the_apps_own() {
        let s = ask("status", "en");
        assert!(s.text.contains("Standard check:"));
        assert!(s.sources.contains(&"AeroFast poka-yoke rules".to_string()));
        let p = ask("process sequence", "en");
        assert!(p.text.contains("10. Wire") && p.text.contains("Plate"), "{}", p.text);
    }

    #[test]
    fn unknown_is_declined_in_every_language() {
        let a = ask("what is the meaning of life", "en");
        assert!(!a.found);
        assert_eq!(a.text, not_found("en"));
        assert!(!ask("నీ పేరు ఏమిటి", "te").found);
        for l in LANGS {
            assert!(!not_found(l).trim().is_empty());
            assert!(help(l).contains("📚"));
            assert!(!source_label(l).trim().is_empty());
        }
    }

    #[test]
    fn approved_facts_answer_first_with_their_source() {
        let fact = ApprovedFact { id: 1, question: "M10 bolt tightening torque".into(), answer: "45 Nm (customer spec)".into(), source: "Customer spec CS-12 rev B".into(), added_at: 0 };
        let facts = vec![fact.clone()];
        assert_eq!(best_match("what is the M10 bolt tightening torque?", &facts), Some(&fact));
        assert_eq!(best_match("M12 nut price", &facts), None);
        let a = answer("M10 bolt tightening torque", Some(&base()), "en", &facts, mats());
        assert_eq!(a.text, "45 Nm (customer spec)");
        assert_eq!(a.sources.len(), 1);
        assert!(a.sources[0].ends_with("Customer spec CS-12 rev B"));
        assert!(a.sources[0].contains("(1970-01-01)"));
        assert!(a.with_sources("te").contains("మూలం:"));
    }

    #[test]
    fn naming_a_part_gives_its_cut_off_and_weight() {
        let a = ask("M8 x 30 hex bolt", "en");
        let r = recalc(&base(), &question::parse("M8 x 30 hex bolt", UnitSystem::METRIC, mats()), mats());
        assert!(a.text.contains(&n(r.cut_off_length_mm, 2)) && a.text.contains(&n(r.net_weight_grams, 3)), "{}", a.text);
    }

    #[test]
    fn new_standards_materials_and_products_are_declined_honestly() {
        let a = ask("NAS5317 hardness", "en");
        assert!(!a.found);
        assert!(a.text.contains("NAS5317") && a.text.contains("not in the app's data"), "{}", a.text);
        assert!(!a.text.contains(&base().heat_treatment_spec.target_hardness_hrc));
        assert!(a.text.contains("Closest in the app"));
        assert!(!ask("AMS 6304 density", "te").found);
        assert!(ask("SAE 1045 tensile strength", "en").text.contains("SAE 1045"));
        assert!(unknown_codes("ISO 898-1 class 10.9 hardness", mats()).is_empty());
        assert!(unknown_codes("M12 pitch ISO 261", mats()).is_empty());
        assert!(unknown_codes("4340 to AMS 6415", mats()).is_empty());
        assert!(unknown_codes("what is 10.9 hardness for an 80 mm bolt", mats()).is_empty());
        for l in LANGS {
            assert!(!ask("NAS5317 weight", l).found);
        }
    }

    #[test]
    fn tool_steel_is_not_answered_with_the_part_cycle() {
        let a = ask("I need ASP 30 heat treatment cycle for salt bath", "en");
        assert!(!a.found);
        assert!(a.text.contains("ASP 30") && a.text.contains("tool material"), "{}", a.text);
        assert!(!a.text.contains("500°C"));
        assert!(tool_steels("M10 x 60 hex bolt heat treatment").is_empty());
        assert!(ask("heat treatment", "en").found);
    }
}
