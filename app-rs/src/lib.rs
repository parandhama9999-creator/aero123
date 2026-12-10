//! AeroFast Pro: the whole Android app in Rust. Slint draws the screens; the calculation engine is `aerofast-engine`.

pub mod ai;
pub mod attach;
pub mod draw;
pub mod export;
pub mod fmt;
pub mod intro;
pub mod l10n;
pub mod materials;
pub mod migrate;
pub mod platform;
pub mod reports;
pub mod screens;
pub mod state;

slint::include_modules!();

use aerofast_engine::calculation::FastenerCalculationResult;
use aerofast_engine::{bolt_forging, catalog, FastenerType};
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use state::{AppState, Store, FONT_OPTIONS, THEME_MODES};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The running app: the window, what the user has chosen, and where it is saved.
pub struct App {
    pub ui: AppWindow,
    pub store: Store,
    pub state: RefCell<AppState>,
    /// The last calculation of the Sizing selection
    result: RefCell<Option<Rc<FastenerCalculationResult>>>,
    pub sizing: RefCell<screens::sizing::Local>,
    pub tooling: RefCell<screens::tooling::Local>,
    pub forging: RefCell<screens::forging::Local>,
    pub quality: RefCell<screens::quality::Local>,
    pub eightd: RefCell<screens::eightd::Local>,
    pub media: RefCell<screens::media::Local>,
    pub copilot: RefCell<screens::copilot::Local>,
    pub scanner: RefCell<screens::scanner::Local>,
    toast_timer: Timer,
    intro_timer: Timer,
    /// Tabs whose content is out of date (bit per tab); a tab is redrawn when it is shown
    stale: std::cell::Cell<u8>,
}

pub type AppRc = Rc<App>;

thread_local! {
    static CURRENT: RefCell<std::rc::Weak<App>> = RefCell::new(std::rc::Weak::new());
}

/// Runs f with the running app (UI thread only); does nothing once the app is gone.
pub fn with_app(f: impl FnOnce(&App)) {
    if let Some(app) = CURRENT.with(|c| c.borrow().upgrade()) {
        f(&app);
    }
}

fn sv(v: Vec<SharedString>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(v))
}

impl App {
    pub fn new(data_dir: std::path::PathBuf) -> Result<AppRc, slint::PlatformError> {
        let ui = AppWindow::new()?;
        let store = Store::new(data_dir);
        let state = store.load();
        let app = Rc::new(App {
            ui,
            store,
            state: RefCell::new(state),
            result: RefCell::new(None),
            sizing: RefCell::new(Default::default()),
            tooling: RefCell::new(Default::default()),
            forging: RefCell::new(Default::default()),
            quality: RefCell::new(Default::default()),
            eightd: RefCell::new(Default::default()),
            media: RefCell::new(Default::default()),
            copilot: RefCell::new(Default::default()),
            scanner: RefCell::new(Default::default()),
            toast_timer: Timer::default(),
            intro_timer: Timer::default(),
            stale: std::cell::Cell::new(0xFF),
        });
        CURRENT.with(|c| *c.borrow_mut() = Rc::downgrade(&app));
        app.wire();
        screens::sizing::wire(&app);
        screens::catalog::wire(&app);
        screens::tooling::wire(&app);
        screens::forging::wire(&app);
        screens::quality::wire(&app);
        screens::eightd::wire(&app);
        screens::media::wire(&app);
        screens::settings::wire(&app);
        screens::copilot::wire(&app);
        screens::scanner::wire(&app);
        app.apply_settings();
        app.recalc();
        Ok(app)
    }

    /// Folder for files made to share (drawings, videos).
    pub fn cache_dir(&self) -> std::path::PathBuf {
        self.store.dir().join("cache").join("drawings")
    }

    pub fn save(&self) {
        self.store.save(&self.state.borrow());
    }

    /// Short message at the bottom of the screen.
    pub fn toast(&self, text: &str) {
        let t = self.ui.global::<Toast>();
        t.set_text(text.into());
        t.set_visible(true);
        let weak = self.ui.as_weak();
        self.toast_timer.start(TimerMode::SingleShot, Duration::from_millis(2200), move || {
            if let Some(ui) = weak.upgrade() {
                ui.global::<Toast>().set_visible(false);
            }
        });
    }

    /// Saves and re-applies theme, font and language.
    pub fn changed_settings(&self) {
        self.save();
        self.apply_settings();
        self.refresh();
    }

    fn apply_settings(&self) {
        let st = self.state.borrow();
        let theme = self.ui.global::<Theme>();
        let mode = THEME_MODES.iter().position(|m| m.0 == st.theme_mode).unwrap_or(0);
        theme.set_mode(match mode {
            1 => ThemeMode::BlueprintCad,
            2 => ThemeMode::MachinistGold,
            3 => ThemeMode::CyberEmerald,
            4 => ThemeMode::AeroTitanium,
            _ => ThemeMode::IndustrialLight,
        });
        let font = FONT_OPTIONS.iter().position(|f| f.0 == st.font_option).unwrap_or(0);
        theme.set_font(font as i32);
        let shell = self.ui.global::<Shell>();
        shell.set_usd(st.currency_is_usd);
        shell.set_tier(st.current_tier.clone().into());
        shell.set_theme_label(THEME_MODES[mode].2.into());
        shell.set_font_label(FONT_OPTIONS[font].2.into());
        let lang = l10n::lang_index(&st.language);
        let l = self.ui.global::<L10n>();
        l.set_tabs(sv(l10n::TABS[lang].iter().map(|s| (*s).into()).collect()));
        l.set_subtitle(l10n::t("app_subtitle", lang).into());
        l.set_theme(l10n::t("theme", lang).into());
        l.set_font(l10n::t("font", lang).into());
        l.set_sync(l10n::t("sync", lang).into());
        l.set_key(l10n::t("key", lang).into());
        self.ui.set_disclaimer_visible(!st.disclaimer_ok);
    }

    fn wire(self: &Rc<Self>) {
        let ui = &self.ui;

        // Picker sheet: filter as the user types, then hand the pick to whoever opened it
        let weak = ui.as_weak();
        ui.global::<Picker>().on_search(move |q| {
            let Some(ui) = weak.upgrade() else { return };
            let p = ui.global::<Picker>();
            let q = q.to_lowercase();
            let shown: Vec<PickItem> = p
                .get_items()
                .iter()
                .enumerate()
                .filter(|(_, s)| q.is_empty() || s.to_lowercase().contains(&q))
                .map(|(i, s)| PickItem { index: i as i32, text: s })
                .collect();
            p.set_shown(ModelRc::new(VecModel::from(shown)));
        });
        let me = Rc::downgrade(self);
        ui.global::<Picker>().on_choose(move |key, index| {
            if let Some(app) = me.upgrade() {
                app.on_pick(&key, index as usize);
            }
        });

        let shell = ui.global::<Shell>();
        let me = Rc::downgrade(self);
        shell.on_tab_selected(move |i| {
            if let Some(app) = me.upgrade() {
                app.show_tab(i);
            }
        });
        let me = Rc::downgrade(self);
        shell.on_set_usd(move |usd| {
            if let Some(app) = me.upgrade() {
                app.state.borrow_mut().currency_is_usd = usd;
                app.ui.global::<Shell>().set_usd(usd);
                app.changed();
            }
        });
        let weak = ui.as_weak();
        shell.on_open_theme_menu(move || {
            if let Some(ui) = weak.upgrade() {
                let items: Vec<SharedString> = THEME_MODES.iter().map(|m| format!("{} {}", m.2, m.1).into()).collect();
                let cur = ui.global::<Theme>().get_mode() as usize;
                let sel = items.get(cur).cloned().unwrap_or_default();
                ui.global::<Picker>().invoke_show("theme".into(), "Theme".into(), sel, sv(items));
            }
        });
        let weak = ui.as_weak();
        shell.on_open_font_menu(move || {
            if let Some(ui) = weak.upgrade() {
                let items: Vec<SharedString> = FONT_OPTIONS.iter().map(|f| format!("{} {}", f.2, f.1).into()).collect();
                let cur = ui.global::<Theme>().get_font() as usize;
                let sel = items.get(cur).cloned().unwrap_or_default();
                ui.global::<Picker>().invoke_show("font".into(), "Font".into(), sel, sv(items));
            }
        });
        let me = Rc::downgrade(self);
        shell.on_toggle_orientation(move || {
            if let Some(app) = me.upgrade() {
                let shell = app.ui.global::<Shell>();
                let land = !shell.get_landscape();
                shell.set_landscape(land);
                platform::set_landscape(land);
                app.toast(if land { "Landscape Mode Layout Active 🔄" } else { "Portrait Mode Layout Active 📱" });
            }
        });
        let me = Rc::downgrade(self);
        shell.on_refresh(move || {
            if let Some(app) = me.upgrade() {
                let st = app.store.load();
                *app.state.borrow_mut() = st;
                app.apply_settings();
                app.changed_without_save();
                app.toast("🔄 AeroFast catalog & state refreshed!");
            }
        });
        let me = Rc::downgrade(self);
        shell.on_open_pricing(move || {
            if let Some(app) = me.upgrade() {
                let p = app.ui.global::<Pricing>();
                p.set_tier(app.state.borrow().current_tier.clone().into());
                p.set_open(true);
            }
        });
        let me = Rc::downgrade(self);
        shell.on_open_settings(move || {
            if let Some(app) = me.upgrade() {
                screens::settings::open(&app);
            }
        });

        let me = Rc::downgrade(self);
        ui.global::<Pricing>().on_choose(move |t| {
            if let Some(app) = me.upgrade() {
                app.state.borrow_mut().current_tier = t.to_string();
                app.ui.global::<Shell>().set_tier(t);
                app.ui.global::<Pricing>().set_open(false);
                app.save();
            }
        });
        let me = Rc::downgrade(self);
        ui.on_disclaimer_ok(move || {
            if let Some(app) = me.upgrade() {
                app.state.borrow_mut().disclaimer_ok = true;
                app.ui.set_disclaimer_visible(false);
                app.save();
            }
        });
        let me = Rc::downgrade(self);
        ui.on_zoom_hint(move || {
            if let Some(app) = me.upgrade() {
                app.toast("Pinch with 2 fingers to zoom on any page");
            }
        });
        let me = Rc::downgrade(self);
        ui.on_skip_intro(move || {
            if let Some(app) = me.upgrade() {
                app.end_intro();
            }
        });
    }

    fn on_pick(&self, key: &str, index: usize) {
        if screens::sizing::on_pick(self, key, index) || screens::scanner::on_pick(self, key, index) {
            return;
        }
        match key {
            "theme" => {
                self.state.borrow_mut().theme_mode = THEME_MODES.get(index).map(|m| m.0).unwrap_or("INDUSTRIAL_LIGHT").into();
                self.apply_settings();
                self.save();
            }
            "font" => {
                self.state.borrow_mut().font_option = FONT_OPTIONS.get(index).map(|f| f.0).unwrap_or("ROBOTO_MONO").into();
                self.apply_settings();
                self.save();
            }
            _ => {}
        }
    }

    /// Something the calculation depends on changed: save and refresh every screen.
    pub fn changed(&self) {
        self.save();
        self.changed_without_save();
    }

    fn changed_without_save(&self) {
        self.recalc();
    }

    /// The current calculation.
    pub fn result(&self) -> Option<Rc<FastenerCalculationResult>> {
        self.result.borrow().clone()
    }

    /// Recalculates the Sizing selection and refreshes every screen.
    pub fn recalc(&self) {
        {
            let mut st = self.state.borrow_mut();
            // A flange bolt's flange fields start from the drawing or DIN 6921 whenever the size changes
            if st.fastener_type() == FastenerType::FLANGE_BOLT {
                let d = st.applied_spec.as_ref().map(|a| a.nominal_dia_mm).unwrap_or_else(|| catalog::diameter_mm(st.unit(), st.size_index));
                if (st.manual_flange.dia_mm - d).abs() > 1e-9 {
                    let din = bolt_forging::din6921(d);
                    let scan = st.applied_spec.clone();
                    let opt = |v: Option<f64>| v.map(aerofast_engine::jfmt::d).unwrap_or_default();
                    st.manual_flange = state::ManualFlange {
                        dia_mm: d,
                        dc: opt(scan.as_ref().and_then(|x| x.flange_dia_mm).or(din.as_ref().and_then(|g| g.dc))),
                        k: opt(scan.as_ref().and_then(|x| x.head_height_mm).or(din.as_ref().and_then(|g| g.k))),
                        s: opt(scan.as_ref().and_then(|x| x.head_across_flats_mm).or(din.as_ref().and_then(|g| g.s))),
                        c: opt(scan.as_ref().and_then(|x| x.flange_thickness_mm)),
                    };
                }
            }
        }
        let r = Rc::new(self.state.borrow().calculate());
        *self.result.borrow_mut() = Some(r);
        self.refresh();
    }

    /// Puts the current result on every screen (no recalculation).
    pub fn refresh(&self) {
        // Every tab is now out of date; only the one on screen is redrawn now, the others when they are opened
        self.stale.set(0xFF);
        self.refresh_tab(self.ui.global::<Shell>().get_tab());
    }

    /// Redraws one tab if its content is out of date.
    fn refresh_tab(&self, tab: i32) {
        let bit = 1u8 << (tab.clamp(0, 7) as u8);
        if self.stale.get() & bit == 0 {
            return;
        }
        let Some(r) = self.result() else { return };
        self.stale.set(self.stale.get() & !bit);
        match tab {
            0 => screens::sizing::refresh(self, &r),
            1 => screens::tooling::refresh(self, &r),
            2 => screens::forging::refresh(self, &r),
            3 => screens::scanner::refresh(self, &r),
            4 => screens::copilot::refresh(self, &r),
            5 => screens::eightd::refresh(self, &r),
            6 => screens::media::refresh(self, &r),
            _ => screens::quality::refresh(self, &r),
        }
    }

    /// Switches to a tab, bringing its content up to date first.
    pub fn show_tab(&self, tab: i32) {
        self.refresh_tab(tab);
        self.ui.global::<Shell>().set_tab(tab);
        if tab == 6 {
            screens::media::resume(self);
        }
    }

    /// Plays the intro, drawn frame by frame at the window's own resolution.
    pub fn start_intro(self: &Rc<Self>, animations_on: bool) {
        if !animations_on {
            self.end_intro();
            return;
        }
        let start = Instant::now();
        let me = Rc::downgrade(self);
        self.intro_timer.start(TimerMode::Repeated, Duration::from_millis(33), move || {
            let Some(app) = me.upgrade() else { return };
            let ms = start.elapsed().as_secs_f32() * 1000.0;
            if ms >= intro::TOTAL_MS {
                app.end_intro();
                return;
            }
            let win = app.ui.window();
            let size = win.size();
            if size.width == 0 || size.height == 0 {
                return;
            }
            let frame = intro::frame(size.width, size.height, win.scale_factor(), ms);
            app.ui.set_intro_frame(frame.to_slint_image());
        });
    }

    fn end_intro(&self) {
        self.intro_timer.stop();
        self.ui.set_intro_visible(false);
        self.ui.set_intro_frame(slint::Image::default());
    }
}


/// For the screenshot tool: open a tab in a theme, with optional extra steps ("picker:<key>").
pub fn screenshot_setup(app: &AppRc, tab: i32, theme: i32, extra: &[String]) {
    app.state.borrow_mut().disclaimer_ok = true;
    app.ui.set_disclaimer_visible(false);
    app.show_tab(tab);
    if (0..5).contains(&theme) {
        app.state.borrow_mut().theme_mode = THEME_MODES[theme as usize].0.into();
        app.apply_settings();
    }
    for e in extra {
        if e == "theme-menu" {
            app.ui.global::<Shell>().invoke_open_theme_menu();
        }
        if e == "font-menu" {
            app.ui.global::<Shell>().invoke_open_font_menu();
        }
        if let Some(n) = e.strip_prefix("font:") {
            app.state.borrow_mut().font_option = FONT_OPTIONS.get(n.parse::<usize>().unwrap_or(0)).map(|f| f.0).unwrap_or("ROBOTO_MONO").into();
            app.apply_settings();
        }
        if e == "catalog" {
            screens::catalog::open(app);
        }
        if let Some(t) = e.strip_prefix("catalog:") {
            screens::catalog::open(app);
            app.ui.global::<Catalog>().set_tab(t.parse().unwrap_or(0));
        }
        if e == "pricing" {
            app.ui.global::<Shell>().invoke_open_pricing();
        }
        if let Some(q) = e.strip_prefix("quality:") {
            app.ui.global::<Quality>().set_section(q.parse().unwrap_or(0));
            app.refresh();
        }
        if e == "8d" {
            app.ui.global::<EightD>().invoke_gen_active();
            app.ui.global::<EightD>().set_show_form(true);
        }
        if let Some(i) = e.strip_prefix("sample:") {
            app.ui.global::<Scanner>().invoke_sample(i.parse().unwrap_or(0));
        }
        if e == "settings" {
            screens::settings::open(app);
        }
        if e == "3d" {
            app.ui.global::<Sizing>().set_view_3d(true);
            app.refresh();
        }
        if e == "disclaimer" {
            app.ui.set_disclaimer_visible(true);
        }
    }
}

/// Builds the app on the given data folder, plays the intro and runs until the window closes.
pub fn run(data_dir: std::path::PathBuf) -> Result<(), slint::PlatformError> {
    let app = App::new(data_dir)?;
    app.start_intro(true);
    let ui = app.ui.clone_strong();
    ui.run()?;
    app.save();
    Ok(())
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(android_app: slint::android::AndroidApp) {
    let dir = android_app.internal_data_path().unwrap_or_else(|| std::path::PathBuf::from("/data/local/tmp/aerofast"));
    let activity = android_app.activity_as_ptr();
    slint::android::init(android_app).expect("Slint Android backend");
    platform::init(activity);
    run(dir).expect("AeroFast UI");
}
