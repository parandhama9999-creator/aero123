//! The app's translations (tab titles and the strings the screens look up). Generated from the original table.

pub const LANGUAGES: &[(&str, &str, &str)] = &[
    ("en", "English", "🇬🇧"),
    ("hi", "हिन्दी", "🇮🇳"),
    ("te", "తెలుగు", "🇮🇳"),
    ("es", "Español", "🇪🇸"),
    ("de", "Deutsch", "🇩🇪"),
    ("fr", "Français", "🇫🇷"),
    ("ru", "Русский", "🇷🇺"),
    ("zh", "中文", "🇨🇳"),
    ("ja", "日本語", "🇯🇵"),
];

/// Tab titles per language, in LANGUAGES order.
pub const TABS: [[&str; 8]; 9] = [
    ["1. Sizing", "2. Tooling", "3. HT & Forging", "4. AI Scanner", "5. AI Co-Pilot", "6. 8D NPD Engine", "7. Images & Video", "8. Quality"],
    ["1. आकार निर्धारण", "2. टूलिंग", "3. ऊष्मा व फोर्जिंग", "4. एआई स्कैनर", "5. एआई सह-पायलट", "6. 8डी एनपीडी इंजन", "7. चित्र और वीडियो", "8. गुणवत्ता"],
    ["1. పరిమాణం", "2. టూలింగ్", "3. వేడి & ఫోర్జింగ్", "4. AI స్కానర్", "5. AI కో-పైలట్", "6. 8D ఇంజిన్", "7. చిత్రాలు & వీడియో", "8. నాణ్యత"],
    ["1. Dimensionado", "2. Utillaje", "3. TT y Forja", "4. Escáner IA", "5. Co-Piloto IA", "6. Motor NPD 8D", "7. Imágenes y vídeo", "8. Calidad"],
    ["1. Bemaßung", "2. Werkzeuge", "3. WB & Schmieden", "4. KI-Scanner", "5. KI-Co-Pilot", "6. 8D NPD-System", "7. Bilder & Video", "8. Qualität"],
    ["1. Dimensionnement", "2. Outillage", "3. TT & Forgeage", "4. Scanner IA", "5. Co-Pilote IA", "6. Moteur 8D NPD", "7. Images & vidéo", "8. Qualité"],
    ["1. Размеры", "2. Оснастка", "3. ТО и Ковка", "4. ИИ Сканер", "5. ИИ Ко-Пилот", "6. 8D NPD Модуль", "7. Изображения и видео", "8. Качество"],
    ["1. 尺寸规格", "2. 模具", "3. 热处理与锻造", "4. AI扫描仪", "5. AI副驾驶", "6. 8D研发引擎", "7. 图片与视频", "8. 质量"],
    ["1. サイジング", "2. 金型", "3. 熱処理・鍛造", "4. AIスキャナー", "5. AI副操縦士", "6. 8D NPD エンジン", "7. 画像と動画", "8. 品質"],
];

/// Looked-up strings: key, then one value per language.
pub const STRINGS: &[(&str, [&str; 9])] = &[
    ("app_subtitle", ["Thread Master • ISO 898-1", "थ्रेड मास्टर • ISO 898-1", "థ్రెడ్ మాస్టర్ • ISO 898-1", "Maestro de Roscas • ISO 898-1", "Gewindemeister • ISO 898-1", "Maître du Filetage • ISO 898-1", "Мастер Резьбы • ISO 898-1", "螺纹大师 • ISO 898-1", "スレッドマスター • ISO 898-1"]),
    ("theme", ["Theme", "थीम", "థీమ్", "Tema", "Design", "Thème", "Тема", "主题", "テーマ"]),
    ("font", ["Font", "फ़ॉन्ट", "ఫాంట్", "Fuente", "Schrift", "Police", "Шрифт", "字体", "フォント"]),
    ("sync", ["Sync", "सिंक", "సింక్", "Sinc", "Sync", "Sync", "Синхр", "同步", "同期"]),
    ("key", ["Key", "कुंजी", "కీ", "Clave", "Key", "Clé", "Ключ", "密钥", "キー"]),
    ("new_chat", ["+ New Chat", "+ नई बातचीत", "+ కొత్త చాట్", "+ Nuevo Chat", "+ Neuer Chat", "+ Nouvelle Discussion", "+ Новый Чат", "+ 新对话", "+ 新規チャット"]),
    ("ask_copilot_placeholder", ["Ask Co-Pilot or attach drawing...", "सह-पायलट से पूछें या चित्र संलग्न करें...", "కో-పైలట్‌ను అడగండి లేదా చిత్రం జతచేయండి...", "Pregunte a Co-Piloto o adjunte plano...", "Co-Pilot fragen oder Zeichnung anhängen...", "Demandez au Co-Pilote ou joignez un plan...", "Спросите Ко-Пилота или прикрепите чертеж...", "向AI副驾驶提问或附加图纸...", "AI副操縦士に質問または図面を添付..."]),
    ("pdf_or_image", ["PDF / Image File", "पीडीएफ / छवि फ़ाइल", "PDF / చిత్ర ఫైల్", "Archivo PDF / Imagen", "PDF- / Bilddatei", "Fichier PDF / Image", "PDF / Файл Изображения", "PDF / 图像文件", "PDF / 画像ファイル"]),
    ("camera_scan", ["📷 Camera Scan", "📷 कैमरा स्कैन", "📷 కెమెరా స్కాన్", "📷 Escaneo de Cámara", "📷 Kamera-Scan", "📷 Scan Caméra", "📷 Скан Камерой", "📷 相机扫描", "📷 カメラ スキャン"]),
    ("analyze_blueprint", ["Analyze Blueprint & Recommend Process Flow", "ब्लूप्रिंट विश्लेषण व प्रक्रिया प्रवाह", "బ్లూప్రింట్ విశ్లేషణ & ప్రాసెస్ ఫ్లో", "Analizar Plano y Flujo de Proceso", "Bauplan analysieren & Prozessablauf", "Analyser le Plan & Flux de Processus", "Анализ Чертежа и Техпроцесса", "分析工程图纸与推荐工艺流", "図面解析とプロセスフロー推薦"]),
    ("settings_title", ["SETTINGS & CONFIGURATION", "सेटिंग्स और विन्यास", "సెట్టింగులు & కాన్ఫిగరేషన్", "CONFIGURACIÓN Y AJUSTES", "EINSTELLUNGEN & KONFIGURATION", "PARAMÈTRES & CONFIGURATION", "НАСТРОЙКИ И ПАРАМЕТРЫ", "设置与系统配置", "設定と構成"]),
    ("global_language", ["GLOBAL LANGUAGE / LOCALIZATION (i18n)", "वैश्विक भाषा / स्थानीयकरण (i18n)", "గ్లోబల్ భాష / స్థానికీకరణ (i18n)", "IDIOMA GLOBAL / LOCALIZACIÓN (i18n)", "GLOBALE SPRACHE / LOKALISIERUNG (i18n)", "LANGUE GLOBALE / LOCALISATION (i18n)", "ГЛОБАЛЬНЫЙ ЯЗЫК / ЛОКАЛИЗАЦИЯ (i18n)", "全局语言 / 本地化 (i18n)", "グローバル言語 / ローカリゼーション (i18n)"]),
];

pub const COPILOT_GREETING: [&str; 9] = [
    "Welcome to AeroFast AI Co-Pilot! I specialize in aerospace fastener metallurgy, Poka-Yoke hydrogen embrittlement baking protocols, ASP30/GT55 cold heading dies, and pre-roll blank calculation. Ask a question, speak via microphone, or attach a photo.",
    "एयरोफास्ट एआई सह-पायलट में आपका स्वागत है! मैं एयरोस्पेस फास्टनर धातु विज्ञान, पोका-योक हाइड्रोजन एम्ब्रिटलमेंट बेकिंग प्रोटोकॉल, कोल्ड हेडिंग डाइज़ और टर्निंग ब्लैंक गणना में विशेषज्ञ हूँ। कोई भी प्रश्न पूछें या फोटो संलग्न करें।",
    "ఏరోఫాస్ట్ AI కో-పైలట్‌కు స్వాగతం! నేను ఏరోస్పేస్ ఫాస్టెనర్ మెటలర్జీ, పోకా-యోక్ హైడ్రోజన్ బేకింగ్ ప్రోటోకాల్స్, కోల్డ్ హెడ్డింగ్ డైస్ మరియు టర్నింగ్ బ్లాంక్ లెక్కింపులో నైపుణ్యం కలిగి ఉన్నాను. ఏదైనా ప్రశ్న అడగండి లేదా ఫోటోను జతచేయండి.",
    "¡Bienvenido a AeroFast AI Co-Pilot! Me especializo en metalurgia de sujetadores aeroespaciales, protocolos de deshidrogenado Poka-Yoke, matrices de forja en frío y cálculo de diámetros de pre-laminado. Haga una pregunta o adjunte un plano.",
    "Willkommen beim AeroFast KI-Co-Pilot! Ich bin spezialisiert auf Luft- und Raumfahrt-Verbindungselemente, Poka-Yoke-Wasserstoffversprödungs-Backprotokolle, Kaltumformwerkzeuge und Vorwalzdurchmesser-Berechnung. Stellen Sie eine Frage oder hängen Sie eine Zeichnung an.",
    "Bienvenue sur AeroFast IA Co-Pilote ! Je suis spécialisé dans la métallurgie des fixations aérospatiales, les protocoles anti-fragilisation par l'hydrogène Poka-Yoke, l'outillage de frappe à froid et le calcul des ébauches de roulage. Posez une question ou joignez un plan.",
    "Добро пожаловать в AeroFast ИИ Ко-Пилот! Я специализируюсь на металлургии крепежа аэрокосмического класса, протоколах дегидрогенизации Poka-Yoke, штампах холодной высадки и расчете диаметров заготовок под накатку резьбы. Задайте вопрос или прикрепите чертеж.",
    "欢迎使用 AeroFast 航空航天紧固件 AI 副驾驶！我专注于高强度航空紧固件冶金、防错防呆除氢烘烤工艺、冷镦模具以及精密滚丝前毛坯外径计算。请随时提问或上传工程图纸。",
    "AeroFast AI副操縦士へようこそ！航空宇宙ファスナー冶金、ポカヨケ水素脆化ベーキングプロトコル、冷間圧造ダイス、転造前ブランク径の精密計算をサポートします。質問を入力するか、図面写真を添付してください。",
];

/// Index of a language code in LANGUAGES (English when unknown).
pub fn lang_index(code: &str) -> usize {
    LANGUAGES.iter().position(|l| l.0 == code).unwrap_or(0)
}

/// The string for `key` in language `lang`; the key itself when it has no translation.
pub fn t<'a>(key: &'a str, lang: usize) -> &'a str {
    STRINGS.iter().find(|(k, _)| *k == key).map(|(_, v)| v[lang.min(v.len() - 1)]).unwrap_or(key)
}

#[cfg(test)]
mod tests {
    #[test]
    fn lookups() {
        assert_eq!(super::t("theme", 0), "Theme");
        assert_eq!(super::TABS[super::lang_index("te")][0], "1. పరిమాణం");
    }
}
