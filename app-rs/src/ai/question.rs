//! Reads a typed question in any of the app's languages, offline (port of QuestionParser.kt). The engineering words
//! are matched in English, Telugu, Hindi, Spanish, German, French, Russian, Chinese and Japanese. Anything it cannot
//! read is left None.

use aerofast_engine::catalog::{MaterialInfo, INCH_SIZES};
use aerofast_engine::tensile::TensileRange;
use aerofast_engine::{CoatingType, FastenerType, HeaderChoice, PropertyClass, UnitSystem};
use fancy_regex::Regex;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QuestionTopic {
    CutOff,
    Weight,
    Blank,
    Hardness,
    Machine,
    Status,
}

/// What a typed question names (part, material, class …) and asks about. None = not said.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedQuestion {
    pub fastener_type: Option<FastenerType>,
    pub unit: Option<UnitSystem>,
    pub dia_mm: Option<f64>,
    /// Pitch in mm for metric, TPI for inch.
    pub pitch: Option<f64>,
    pub length_mm: Option<f64>,
    pub thread_length_mm: Option<f64>,
    pub material_key: Option<String>,
    pub property_class: Option<PropertyClass>,
    pub tensile_range: Option<TensileRange>,
    pub coating: Option<CoatingType>,
    pub batch_qty: Option<i32>,
    pub header_choice: Option<HeaderChoice>,
    pub thread_lock_patch: Option<bool>,
    pub queries: BTreeSet<QuestionTopic>,
}

impl ParsedQuestion {
    pub fn changes_setup(&self) -> bool {
        self.fastener_type.is_some()
            || self.unit.is_some()
            || self.dia_mm.is_some()
            || self.pitch.is_some()
            || self.length_mm.is_some()
            || self.thread_length_mm.is_some()
            || self.material_key.is_some()
            || self.property_class.is_some()
            || self.tensile_range.is_some()
            || self.coating.is_some()
            || self.batch_qty.is_some()
            || self.header_choice.is_some()
            || self.thread_lock_patch.is_some()
    }
    pub fn is_empty(&self) -> bool {
        !self.changes_setup() && self.queries.is_empty()
    }
}

fn normalize_digits(s: &str) -> String {
    s.chars()
        .map(|ch| match ch {
            '౦'..='౯' => char::from(b'0' + (ch as u32 - '౦' as u32) as u8),
            '०'..='९' => char::from(b'0' + (ch as u32 - '०' as u32) as u8),
            '０'..='９' => char::from(b'0' + (ch as u32 - '０' as u32) as u8),
            '．' => '.',
            '×' | '✕' | '＊' => 'x',
            c => c,
        })
        .collect()
}

thread_local! {
    static CACHE: RefCell<HashMap<String, Regex>> = RefCell::new(HashMap::new());
}

/// Compiled regex, cached per pattern.
pub(crate) fn re(p: &str) -> Regex {
    CACHE.with(|c| c.borrow_mut().entry(p.to_string()).or_insert_with(|| Regex::new(p).expect("valid pattern")).clone())
}

pub(crate) fn find(p: &str, t: &str) -> Option<(usize, usize, Vec<Option<String>>)> {
    let caps = re(p).captures(t).ok()??;
    let m = caps.get(0)?;
    Some((m.start(), m.end(), (0..caps.len()).map(|i| caps.get(i).map(|g| g.as_str().to_string())).collect()))
}

pub(crate) fn is_match(p: &str, t: &str) -> bool {
    re(p).is_match(t).unwrap_or(false)
}

/// Latin words match whole words (plural allowed) so "nut" is not found in "minute"; other scripts match as written.
pub fn has(t: &str, w: &str) -> bool {
    if w.chars().any(|c| c.is_alphabetic() && c as u32 > 0x24F) || w.chars().any(|c| !c.is_alphanumeric() && c != ' ' && c != '-') {
        return t.contains(w);
    }
    is_match(&format!(r"(?<![\p{{L}}\d]){}(?:s|es)?(?![\p{{L}}\d])", fancy_regex::escape(w)), t)
}

const PIECE_WORDS: &str = "pieces|piece|pcs|nos|numbers|units|పీసెస్|పీసులు|పీస్|ముక్కలు|నంబర్లు|పీసు|पीस|नग|piezas|unidades|stück|stk|pièces|штук|шт|件|个|個|本";
const QTY_WORDS: &str = "quantity|qty|batch|order|బ్యాచ్|క్వాంటిటీ|ఆర్డర్|क्वांटिटी|मात्रा|बैच|cantidad|lote|menge|los|quantité|lot|количество|партия|数量|批量|ロット";

const COATINGS: &[(&[&str], CoatingType)] = &[
    (&["zinc nickel", "zinc-nickel", "zn ni", "zn-ni", "znni", "జింక్ నికెల్", "జింక్ నికిల్", "जिंक निकल", "zinc níquel", "zink nickel", "zink-nickel", "zinc nickel", "цинк никель", "锌镍", "亜鉛ニッケル"], CoatingType::ZN_NI),
    (&["geomet", "జియోమెట్", "जियोमेट", "ジオメット", "达克罗"], CoatingType::GEOMET),
    (&["dacromet", "డాక్రోమెట్"], CoatingType::DACROMET),
    (&["black oxide", "blackening", "బ్లాక్ ఆక్సైడ్", "ब्लैक ऑक्साइड", "óxido negro", "brüniert", "oxyde noir", "воронение", "发黑", "黒染め"], CoatingType::BLACK_OXIDE),
    (&["manganese phosphate"], CoatingType::PHOSPHATE_MN),
    (&["phosphate", "ఫాస్ఫేట్", "फॉस्फेट", "fosfato", "phosphat", "фосфат", "磷化", "リン酸"], CoatingType::PHOSPHATE),
    (&["hot dip", "galvaniz", "galvanis", "హాట్ డిప్", "गैल्वनाइज", "feuerverzink", "горячее цинк", "热镀锌", "溶融亜鉛"], CoatingType::HOT_DIP_GALV),
    (&["yellow zinc", "zinc yellow", "ఎల్లో జింక్", "पीला जिंक"], CoatingType::ZINC_YELLOW),
    (&["passivat", "పాసివేషన్", "पैसिवेशन", "pasivado", "passivier", "пассивац", "钝化", "不動態"], CoatingType::PASSIVATION),
    (&["ivd", "ion vapour", "ion vapor"], CoatingType::AERO_IVD),
    (&["xylan", "ptfe"], CoatingType::PTFE_XYLAN),
    (&["zinc", "జింక్", "जिंक", "zinc", "zink", "цинк", "镀锌", "亜鉛"], CoatingType::ZINC_BLUE),
];
const CADMIUM: &[&str] = &["cadmium", "కాడ్మియం", "క్యాడ్మియం", "कैडमियम", "cadmio", "kadmium", "кадми", "镉", "カドミ"];

const HEADER: &[(&[&str], HeaderChoice)] = &[
    (&["1 die 2 blow", "one die two blow", "1 die two blow", "one die 2 blow", "1-die 2-blow", "2 blow", "two blow", "వన్ డై", "టూ బ్లో", "1 డై 2 బ్లో", "वन डाई", "टू ब्लो", "1 डाई 2 ब्लो", "dos golpes", "zwei schlag", "doppeldruck", "deux coups", "двухудар", "双击", "2ブロー"], HeaderChoice::TWO_BLOW),
    (&["multi station", "multistation", "multi-station", "multi die", "progressive", "మల్టీ స్టేషన్", "మల్టీ డై", "ప్రోగ్రెసివ్", "मल्टी स्टेशन", "प्रोग्रेसिव", "multiestación", "mehrstufen", "multipostes", "многопозиц", "多工位", "多段"], HeaderChoice::MULTI_STATION),
    (&["auto machine", "machine auto", "automatic machine", "ఆటో మెషిన్", "मशीन ऑटो", "ऑटो मशीन"], HeaderChoice::AUTO),
];

/// Most specific first: "flange nut" before "nut", "pan torx" before "pan".
const TYPES: &[(&[&str], FastenerType)] = &[
    (&["torx pan", "pan torx", "pan head torx", "hexalobular pan", "pan hexalobular", "టార్క్స్ పాన్", "పాన్ హెడ్ టార్క్స్", "टॉर्क्स पैन"], FastenerType::PAN_HEXALOBULAR),
    (&["pan head slot", "slotted pan"], FastenerType::PAN_SLOT),
    (&["pan head", "pan screw", "పాన్ హెడ్", "पैन हेड", "cabeza alomada", "linsenkopf", "tête cylindrique bombée", "полукруглой голов", "盘头", "なべ"], FastenerType::PAN_CROSS),
    (&["flange nut", "ఫ్లాంజ్ నట్", "फ्लैंज नट"], FastenerType::FLANGE_NUT),
    (&["nyloc", "nylock", "nylon nut", "నైలాక్", "नायलॉक"], FastenerType::NYLOC_NUT),
    (&["flange bolt", "flange screw", "hex flange", "ఫ్లాంజ్ బోల్ట్", "ఫ్లాంజ్", "फ्लैंज बोल्ट", "perno con brida", "flanschschraube", "vis à embase", "болт с фланцем", "法兰螺栓", "フランジボルト"], FastenerType::FLANGE_BOLT),
    (&["12 point", "twelve point", "12-point", "ట్వెల్వ్ పాయింట్"], FastenerType::TWELVE_POINT),
    (&["nas bolt", "aircraft bolt", "close tolerance", "ఎయిర్‌క్రాఫ్ట్ బోల్ట్"], FastenerType::NAS_CLOSE_TOL_BOLT),
    (&["socket head", "allen", "shcs", "cap screw", "సాకెట్ హెడ్", "అలెన్", "एलन", "सॉकेट हेड", "allen", "innensechskant", "vis chc", "с внутренним шестигран", "内六角", "六角穴付"], FastenerType::SHCS),
    (&["button head", "బటన్ హెడ్"], FastenerType::SOCKET_BUTTON),
    (&["countersunk", "csk", "కౌంటర్‌సంక్", "కౌంటర్ సంక్", "काउंटरसंक", "avellanad", "senkkopf", "tête fraisée", "потайн", "沉头", "皿"], FastenerType::SOCKET_CSK),
    (&["set screw", "grub screw", "సెట్ స్క్రూ", "ग्रब"], FastenerType::SOCKET_SET),
    (&["full thread", "tap bolt", "ఫుల్ థ్రెడ్", "फुल थ्रेड"], FastenerType::HEX_BOLT_FULL),
    (&["stud", "స్టడ్", "स्टड", "espárrago", "stiftschraube", "goujon", "шпильк", "双头螺柱", "スタッド"], FastenerType::STUD),
    (&["washer", "వాషర్", "वॉशर", "arandela", "scheibe", "rondelle", "шайб", "垫圈", "ワッシャ"], FastenerType::FLAT_WASHER),
    (&["rivet", "రివెట్", "रिवेट", "remache", "niete", "rivet", "заклёп", "заклеп", "铆钉", "リベット"], FastenerType::SOLID_RIVET),
    (&["nut", "నట్", "नट", "tuerca", "mutter", "écrou", "гайк", "螺母", "ナット"], FastenerType::HEX_NUT),
    (&["hex bolt", "bolt", "హెక్స్ బోల్ట్", "బోల్ట్", "हेक्स बोल्ट", "बोल्ट", "perno", "tornillo hexagonal", "sechskantschraube", "schraube", "boulon", "vis hexagonale", "болт", "螺栓", "ボルト"], FastenerType::HEX_BOLT),
];

const QUERY_WORDS: &[(QuestionTopic, &[&str])] = &[
    (QuestionTopic::CutOff, &["cut off", "cut-off", "cutoff", "cut length", "slug length", "కట్ ఆఫ్", "కటాఫ్", "కట్ఆఫ్", "కట్ లెంగ్త్", "कट ऑफ", "कटऑफ", "कट लेंथ", "corte", "ablänge", "abschnitt", "schnittlänge", "longueur de coupe", "débit", "отрезк", "длина заготовки", "切断", "下料", "カットオフ"]),
    (QuestionTopic::Weight, &["weight", "how heavy", "raw material", "wire", "kg", "kilo", "బరువు", "వెయిట్", "వైర్", "కిలో", "మెటీరియల్ ఎంత", "वजन", "वज़न", "तार", "किलो", "peso", "alambre", "gewicht", "draht", "poids", "fil", "вес", "проволок", "重量", "线材", "重さ", "線材"]),
    (QuestionTopic::Blank, &["blank", "rolling", "pitch dia", "బ్లాంక్", "రోలింగ్", "ब्लैंक", "रोलिंग", "rodado", "rollier", "roulage", "накатк", "滚丝", "転造"]),
    (QuestionTopic::Hardness, &["hardness", "heat treat", "temper", "hrc", "హార్డ్‌నెస్", "హార్డ్నెస్", "హీట్ ట్రీట్", "టెంపర్", "कठोरता", "हार्डनेस", "हीट ट्रीट", "dureza", "tratamiento térmico", "härte", "wärmebehandlung", "dureté", "traitement thermique", "твердост", "термообработ", "硬度", "热处理", "熱処理"]),
    (QuestionTopic::Machine, &["which machine", "machine", "header", "former", "die progression", "మెషిన్", "హెడర్", "మెషీన్", "मशीन", "हेडर", "máquina", "maschine", "presse", "machine", "станок", "автомат", "机器", "冷镦机", "マシン", "圧造機"]),
    (QuestionTopic::Status, &["status", "poka", "check", "problem", "issue", "ok?", "release", "స్టేటస్", "సమస్య", "చెక్", "ప్రాబ్లమ్", "स्टेटस", "समस्या", "जांच", "चेक", "estado", "problema", "prüf", "problem", "état", "problème", "проверк", "проблем", "状态", "问题", "状態", "問題"]),
];

/// Blanks out the match so later patterns do not read it again (same byte length, positions stay valid).
fn cut(t: &mut String, start: usize, end: usize) {
    t.replace_range(start..end, &" ".repeat(end - start));
}

fn num(s: &Option<String>) -> Option<f64> {
    s.as_deref().and_then(|v| v.parse::<f64>().ok())
}

pub fn parse(raw: &str, current_unit: UnitSystem, materials: &[MaterialInfo]) -> ParsedQuestion {
    let mut t = format!(" {} ", normalize_digits(raw).to_lowercase());
    t = re(r"(\d),(\d{3})").replace_all(&t, "${1}${2}").into_owned();
    t = re(r"(\d)\s+(\d{3})(?!\d)").replace_all(&t, "${1}${2}").into_owned();
    // "10 point 9" → "10.9"
    t = re(r"(\d{1,2})\s*(?:point|పాయింట్|पॉइंट|punto|punkt|точка|点)\s*(\d)").replace_all(&t, "${1}.${2}").into_owned();

    let mut tensile = None;
    if let Some((s, e, g)) = find(r"\d+(?:\.\d+)?\s*(?:-|–|to|టు|से|a|bis|à|до|至|から)?\s*\d*(?:\.\d+)?\s*(?:mpa|ksi|n/mm)", &t) {
        if let Some(tr) = TensileRange::parse(g[0].as_deref().unwrap_or("")) {
            tensile = Some(tr);
            cut(&mut t, s, e);
        }
    }
    let mut pc = None;
    if let Some((s, e, g)) = find(r"(?<![\d.])(4\.6|4\.8|5\.6|5\.8|6\.8|8\.8|9\.8|10\.9|12\.9)(?![\d])", &t) {
        pc = match g[1].as_deref() {
            Some("4.6") => Some(PropertyClass::CLASS_4_6),
            Some("4.8") => Some(PropertyClass::CLASS_4_8),
            Some("5.6") => Some(PropertyClass::CLASS_5_6),
            Some("5.8") => Some(PropertyClass::CLASS_5_8),
            Some("6.8") => Some(PropertyClass::CLASS_6_8),
            Some("8.8") => Some(PropertyClass::CLASS_8_8),
            Some("9.8") => Some(PropertyClass::CLASS_9_8),
            Some("10.9") => Some(PropertyClass::CLASS_10_9),
            Some("12.9") => Some(PropertyClass::CLASS_12_9),
            _ => None,
        };
        cut(&mut t, s, e);
    }
    if let Some((s, e, g)) = find(r"grade\s*(2|5|8)\b", &t) {
        pc = Some(match g[1].as_deref() {
            Some("8") => PropertyClass::SAE_GRADE_8,
            Some("5") => PropertyClass::SAE_GRADE_5,
            _ => PropertyClass::SAE_GRADE_2,
        });
        cut(&mut t, s, e);
    }

    let mut batch = None;
    let bm = find(&format!(r"(\d{{2,7}})\s*(?:{PIECE_WORDS})"), &t).or_else(|| find(&format!(r"(?:{QTY_WORDS})\s*(?:of|is|=|:)?\s*(\d{{2,7}})"), &t));
    if let Some((s, e, g)) = bm {
        batch = g[1].as_deref().and_then(|v| v.parse::<i32>().ok());
        cut(&mut t, s, e);
    }

    let mut thread_len = None;
    if let Some((s, e, g)) = find(r"(?:thread length|thread|థ్రెడ్ లెంగ్త్|థ్రెడ్|थ्रेड लेंथ|थ्रेड|longitud de rosca|gewindelänge|longueur filetée|длина резьбы|螺纹长度|ねじ長さ)\s*(?:is|=|:|b)?\s*(\d+(?:\.\d+)?)", &t) {
        thread_len = num(&g[1]);
        cut(&mut t, s, e);
    }

    // Size: metric M-size, or an inch number / fraction size
    let mut unit = None;
    let mut dia = None;
    let mut pitch = None;
    let mut length = None;
    let mut size_end: Option<usize> = None;
    if let Some((s, e, g)) = find(r"(?<!\p{L})(?:m|ఎం|ఎమ్|एम|м)\s?(\d{1,2}(?:\.\d+)?)(?![\d.])(?:\s*(?:x|by|బై|बाय|into)\s*(\d(?:\.\d+)?)(?=\s*(?:x|by|బై|बाय|into)\s*\d))?", &t) {
        unit = Some(UnitSystem::METRIC);
        dia = num(&g[1]);
        if let Some(p) = num(&g[2]) {
            pitch = Some(p);
        }
        size_end = Some(e);
        cut(&mut t, s, e);
    }
    if dia.is_none() {
        if let Some((s, e, g)) = find(r"(?:#|number|no\.|నంబర్|नंबर)\s?(\d{1,2})(?:\s*-\s*(\d{2}))?(?![\d/])", &t) {
            let n: i32 = g[1].as_deref().and_then(|v| v.parse().ok()).unwrap_or(-1);
            if let Some(sz) = INCH_SIZES.iter().find(|z| z.label.starts_with(&format!("#{n} "))) {
                unit = Some(UnitSystem::INCH);
                dia = Some(sz.d_inch * 25.4);
                if let Some(p) = num(&g[2]) {
                    pitch = Some(p);
                }
                size_end = Some(e);
                cut(&mut t, s, e);
            }
        }
    }
    if dia.is_none() {
        if let Some((s, e, g)) = find(r#"(?<![\d/.])(\d{1,2})\s*/\s*(2|4|8|16)(?![\d/])(?:\s*(?:inch|in\b|"|ఇంచ్|इंच))?(?:\s*-\s*(\d{2}))?"#, &t) {
            let v = num(&g[1]).unwrap_or(0.0) / num(&g[2]).unwrap_or(1.0);
            if v <= 1.5 {
                unit = Some(UnitSystem::INCH);
                dia = Some(v * 25.4);
                if let Some(p) = num(&g[3]) {
                    pitch = Some(p);
                }
                size_end = Some(e);
                cut(&mut t, s, e);
            }
        }
    }
    let length_unit = unit.unwrap_or(current_unit);
    let to_len = |v: f64, explicit_mm: bool| if length_unit == UnitSystem::INCH && !explicit_mm && v <= 12.0 { v * 25.4 } else { v };
    let lm = find(r"(?:^|\s)(?:x|by|into|బై|बाय|इंटू|इनटू|por|mal|fois|на|乘|かける)\s*(\d+(?:\.\d+)?)(\s*(?:mm|ఎంఎం|मिमी))?", &t)
        .or_else(|| find(r"(?:length|long|లెంగ్త్|పొడవు|लंबाई|लेंथ|longitud|largo|länge|longueur|длина|长度|長さ)\s*(?:is|=|:|l)?\s*(\d+(?:\.\d+)?)(\s*(?:mm|ఎంఎం|मिमी))?", &t))
        .or_else(|| find(r"(\d+(?:\.\d+)?)(\s*(?:mm|millimet|మిల్లీమీటర్|ఎంఎం|मिलीमीटर|मिमी|milímetro|millimeter|millimètre|миллиметр|毫米|ミリ))(?:\s*(?:long|length|పొడవు|लंबा))?", &t));
    if let Some((s, e, g)) = lm {
        let explicit = g.get(2).and_then(|x| x.as_deref()).is_some_and(|x| !x.trim().is_empty());
        length = num(&g[1]).map(|v| to_len(v, explicit));
        cut(&mut t, s, e);
    }

    // "M8 25": a plain number right after the size is the length (material keys and batches are 4+ digits or carry a word)
    if let (Some(_), None, Some(se)) = (dia, length, size_end) {
        let rest = t[se..].to_string();
        if let Ok(Some(caps)) = re(r"^\s*(\d{1,3}(?:\.\d+)?)(?![\d.])").captures(&rest) {
            let g = caps.get(1).expect("group");
            let v: f64 = g.as_str().parse().unwrap_or(0.0);
            if (2.0..=500.0).contains(&v) {
                length = Some(to_len(v, false));
                cut(&mut t, se + g.start(), se + g.end());
            }
        }
    }

    // Material: a catalogue key said as one token or two (10 b21, ss 304, inconel 718)
    let upper = t.to_uppercase();
    let tokens: Vec<&str> = upper.split(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit())).filter(|s| !s.is_empty()).collect();
    let mut keys: Vec<&str> = materials.iter().map(|m| m.key.as_str()).collect();
    keys.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()));
    let norm = |k: &str| k.to_uppercase().chars().filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit()).collect::<String>();
    let mut material: Option<String> = keys
        .iter()
        .find(|k| {
            let nk = norm(k);
            nk.chars().count() >= 4 && (tokens.iter().any(|t| *t == nk) || tokens.windows(2).any(|w| format!("{}{}", w[0], w[1]) == nk))
        })
        .map(|k| k.to_string());
    if material.is_none() && is_match(r"titanium|టైటానియం|टाइटेनियम|titanio|titan|титан|钛|チタン", &t) && materials.iter().any(|m| m.key == "TI_GR5") {
        material = Some("TI_GR5".into());
    }

    let coating = if CADMIUM.iter().any(|w| has(&t, w)) {
        Some(if is_match(r"class\s*2|క్లాస్\s*2|क्लास\s*2", &t) {
            CoatingType::AERO_CAD_CL2
        } else if is_match(r"class\s*3|క్లాస్\s*3|क्लास\s*3", &t) {
            CoatingType::AERO_CAD_CL3
        } else {
            CoatingType::AERO_CAD
        })
    } else {
        COATINGS.iter().find(|(words, _)| words.iter().any(|w| has(&t, w))).map(|(_, c)| *c)
    };

    let header = HEADER.iter().find(|(words, _)| words.iter().any(|w| has(&t, w))).map(|(_, h)| *h);
    let patch = if is_match(r"(?:no|without|remove|వద్దు|बिना|sin|ohne|sans|без|不要|なし)\s*\S*\s*(?:patch|ప్యాచ్|पैच|parche|patch|патч)|(?:patch|ప్యాచ్|पैच)\s*(?:వద్దు|नहीं|off)", &t) {
        Some(false)
    } else if is_match(r"patch|ప్యాచ్|पैच|parche|патч|尼龙|ナイロン", &t) {
        Some(true)
    } else {
        None
    };
    let fastener_type = TYPES.iter().find(|(words, _)| words.iter().any(|w| has(&t, w))).map(|(_, ty)| *ty);

    let mut queries: BTreeSet<QuestionTopic> = QUERY_WORDS.iter().filter(|(_, words)| words.iter().any(|w| has(&t, w))).map(|(q, _)| *q).collect();
    if header.is_some() {
        queries.remove(&QuestionTopic::Machine);
    }

    ParsedQuestion {
        fastener_type,
        unit,
        dia_mm: dia,
        pitch,
        length_mm: length,
        thread_length_mm: thread_len,
        material_key: material,
        property_class: pc,
        tensile_range: tensile,
        coating,
        batch_qty: batch,
        header_choice: header,
        thread_lock_patch: patch,
        queries,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aerofast_engine::catalog;

    fn p(s: &str) -> ParsedQuestion {
        parse(s, UnitSystem::METRIC, catalog::materials())
    }

    fn assert_m10x60_bolt(i: &ParsedQuestion) {
        assert_eq!(i.fastener_type, Some(FastenerType::HEX_BOLT));
        assert_eq!(i.unit, Some(UnitSystem::METRIC));
        assert_eq!(i.dia_mm, Some(10.0));
        assert_eq!(i.length_mm, Some(60.0));
        assert_eq!(i.material_key.as_deref(), Some("4135"));
        assert_eq!(i.property_class, Some(PropertyClass::CLASS_10_9));
        assert_eq!(i.coating, Some(CoatingType::ZN_NI));
        assert_eq!(i.batch_qty, Some(13000));
    }

    #[test]
    fn english_and_telugu() {
        assert_m10x60_bolt(&p("M10 by 60 hex bolt, 4135, 10.9, zinc nickel, 13,000 pieces"));
        assert_m10x60_bolt(&p("M10 బై 60 హెక్స్ బోల్ట్ 4135 10.9 జింక్ నికెల్ 13000 పీసులు"));
    }

    #[test]
    fn hindi_with_question() {
        let i = p("M12 बाय 80 बोल्ट 10B21 8.8 5000 पीस कट ऑफ कितना");
        assert_eq!(i.fastener_type, Some(FastenerType::HEX_BOLT));
        assert_eq!(i.dia_mm, Some(12.0));
        assert_eq!(i.length_mm, Some(80.0));
        assert_eq!(i.material_key.as_deref(), Some("10B21"));
        assert_eq!(i.property_class, Some(PropertyClass::CLASS_8_8));
        assert_eq!(i.batch_qty, Some(5000));
        assert!(i.queries.contains(&QuestionTopic::CutOff));
    }

    #[test]
    fn spanish_german_chinese_japanese() {
        let es = p("M10 por 60 perno 13000 piezas peso");
        assert_eq!(es.fastener_type, Some(FastenerType::HEX_BOLT));
        assert_eq!(es.length_mm, Some(60.0));
        assert_eq!(es.batch_qty, Some(13000));
        assert!(es.queries.contains(&QuestionTopic::Weight));
        let de = p("M8 mal 40 Sechskantschraube 2000 Stück Gewicht");
        assert_eq!(de.fastener_type, Some(FastenerType::HEX_BOLT));
        assert_eq!((de.dia_mm, de.length_mm), (Some(8.0), Some(40.0)));
        assert!(de.queries.contains(&QuestionTopic::Weight));
        let zh = p("M10乘60螺栓 13000件 重量");
        assert_eq!(zh.fastener_type, Some(FastenerType::HEX_BOLT));
        assert_eq!((zh.length_mm, zh.batch_qty), (Some(60.0), Some(13000)));
        assert!(zh.queries.contains(&QuestionTopic::Weight));
        let ja = p("M6 かける 20 ボルト 切断長");
        assert_eq!((ja.dia_mm, ja.length_mm), (Some(6.0), Some(20.0)));
        assert!(ja.queries.contains(&QuestionTopic::CutOff));
    }

    #[test]
    fn inch_aerospace_screw() {
        let i = p("#8-32 pan head torx 4340 1000-1240 MPa cadmium class 2 with patch 13000 pieces");
        assert_eq!(i.fastener_type, Some(FastenerType::PAN_HEXALOBULAR));
        assert_eq!(i.unit, Some(UnitSystem::INCH));
        assert!((i.dia_mm.unwrap() - 0.164 * 25.4).abs() < 1e-6);
        assert_eq!(i.pitch, Some(32.0));
        assert_eq!(i.material_key.as_deref(), Some("4340"));
        let tr = i.tensile_range.unwrap();
        assert_eq!((tr.min_mpa, tr.max_mpa), (1000.0, 1240.0));
        assert_eq!(i.coating, Some(CoatingType::AERO_CAD_CL2));
        assert_eq!(i.thread_lock_patch, Some(true));
        assert_eq!(i.batch_qty, Some(13000));
    }

    #[test]
    fn machine_choice_and_questions() {
        assert_eq!(p("use 1 die 2 blow").header_choice, Some(HeaderChoice::TWO_BLOW));
        assert_eq!(p("వన్ డై టూ బ్లో పెట్టు").header_choice, Some(HeaderChoice::TWO_BLOW));
        assert_eq!(p("multi station machine").header_choice, Some(HeaderChoice::MULTI_STATION));
        assert!(p("బరువు ఎంత").queries.contains(&QuestionTopic::Weight));
        assert!(p("cut off ఎంత").queries.contains(&QuestionTopic::CutOff));
        assert_eq!(p("no patch").thread_lock_patch, Some(false));
    }

    #[test]
    fn general_question_is_left_for_the_copilot() {
        assert!(p("what is hydrogen embrittlement").is_empty());
        assert_eq!(p("wait a minute").fastener_type, None);
        assert!(!p("le profil du filetage").queries.contains(&QuestionTopic::Weight));
    }

    #[test]
    fn bare_number_after_size_is_the_length() {
        let i = p("M8 25");
        assert_eq!((i.dia_mm, i.length_mm), (Some(8.0), Some(25.0)));
        let t = p("ఎం 8 25 బోల్ట్");
        assert_eq!((t.dia_mm, t.length_mm), (Some(8.0), Some(25.0)));
        let k = p("M10 4135 13000 pieces");
        assert_eq!(k.length_mm, None);
        assert_eq!(k.material_key.as_deref(), Some("4135"));
        assert_eq!(k.batch_qty, Some(13000));
    }
}
