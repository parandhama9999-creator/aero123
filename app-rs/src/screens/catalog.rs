//! The materials catalogue dialog behind "+ Add Alloy" on the Sizing tab.

use crate::fmt::{d, num};
use crate::materials::{self, CustomMaterialInput, CANDIDATES};
use crate::{App, CatItem, Catalog, PresetItem};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::rc::Rc;

pub fn open(app: &App) {
    let c = app.ui.global::<Catalog>();
    c.set_query("".into());
    fill(app, "");
    form_changed(app);
    c.set_open(true);
}

fn fill(app: &App, query: &str) {
    let st = app.state.borrow();
    let all = st.materials();
    let c = app.ui.global::<Catalog>();
    c.set_count(all.len() as i32);
    c.set_subtitle(format!("{} registered alloys • Titanium, Superalloys, Steels", all.len()).into());
    let q = query.to_lowercase();
    let items: Vec<CatItem> = all
        .iter()
        .filter(|m| {
            q.is_empty()
                || m.name.to_lowercase().contains(&q)
                || m.key.to_lowercase().contains(&q)
                || d(m.uts).contains(query)
                || m.heat_treatment_spec.standard_reference.to_lowercase().contains(&q)
        })
        .map(|m| CatItem {
            key: m.key.clone().into(),
            name: m.name.clone().into(),
            aero: m.is_aero,
            line: format!("UTS: {} MPa • Density: {} g/cm³ • km: {} • Std: {}", m.uts as i64, d(m.density), d(m.km), m.heat_treatment_spec.standard_reference).into(),
            selected: m.key == st.material_key,
        })
        .collect();
    c.set_items(ModelRc::new(VecModel::from(items)));
    let presets: Vec<PresetItem> = CANDIDATES
        .iter()
        .map(|m| PresetItem {
            key: m.key.clone().into(),
            name: m.name.clone().into(),
            line: format!("UTS: {} MPa | Density: {} g/cm³ | km: {}", m.uts as i64, d(m.density), d(m.km)).into(),
            std: m.heat_treatment_spec.standard_reference.clone().into(),
            added: all.iter().any(|a| a.key == m.key),
        })
        .collect();
    c.set_presets(ModelRc::new(VecModel::from(presets)));
}

fn input(c: &Catalog) -> CustomMaterialInput {
    let n = |s: SharedString| num(&s.replace(',', ".")).unwrap_or(-1.0);
    CustomMaterialInput {
        key: c.get_c_key().trim().to_string(),
        name: c.get_c_name().to_string(),
        uts_mpa: n(c.get_c_uts()),
        yield_mpa: n(c.get_c_yield()),
        density: n(c.get_c_density()),
        km: n(c.get_c_km()),
        vc: n(c.get_c_vc()),
        is_aero: c.get_c_aero(),
        hardness: c.get_c_hardness().to_string(),
        standard: c.get_c_standard().to_string(),
    }
}

fn form_changed(app: &App) {
    let c = app.ui.global::<Catalog>();
    // The alloy code is typed in capitals with underscores
    let k = c.get_c_key().to_uppercase().replace(' ', "_");
    if k != c.get_c_key().as_str() {
        c.set_c_key(k.into());
    }
    let errs = materials::validate(&input(&c));
    c.set_c_errors(errs.iter().map(|e| format!("⛔ {e}")).collect::<Vec<_>>().join("\n").into());
}

fn select(app: &App, key: &str) {
    app.state.borrow_mut().material_key = key.to_string();
    app.state.borrow_mut().applied_spec = None;
    app.ui.global::<Catalog>().set_open(false);
    app.changed();
}

pub fn wire(app: &Rc<App>) {
    let c = app.ui.global::<Catalog>();
    let me = Rc::downgrade(app);
    c.on_search(move |q| {
        if let Some(app) = me.upgrade() {
            fill(&app, &q);
        }
    });
    let me = Rc::downgrade(app);
    c.on_select(move |k| {
        if let Some(app) = me.upgrade() {
            let name = app.state.borrow().materials().into_iter().find(|m| m.key == k.as_str()).map(|m| m.name).unwrap_or_default();
            select(&app, &k);
            app.toast(&format!("Selected {name}"));
        }
    });
    let me = Rc::downgrade(app);
    c.on_add_preset(move |k| {
        if let Some(app) = me.upgrade() {
            if let Some(m) = CANDIDATES.iter().find(|m| m.key == k.as_str()) {
                {
                    let mut st = app.state.borrow_mut();
                    if !st.preset_keys.contains(&m.key) {
                        st.preset_keys.push(m.key.clone());
                    }
                }
                select(&app, &m.key);
                app.toast(&format!("Added and selected {}!", m.name));
            }
        }
    });
    let me = Rc::downgrade(app);
    c.on_form_changed(move || {
        if let Some(app) = me.upgrade() {
            form_changed(&app);
        }
    });
    let me = Rc::downgrade(app);
    c.on_save_custom(move || {
        if let Some(app) = me.upgrade() {
            let inp = input(&app.ui.global::<Catalog>());
            if !materials::validate(&inp).is_empty() {
                return;
            }
            let name = materials::build(&inp).name;
            {
                let mut st = app.state.borrow_mut();
                st.custom_materials.retain(|m| m.key != inp.key);
                st.custom_materials.push(inp.clone());
            }
            select(&app, &inp.key);
            app.toast(&format!("Registered and saved {name}"));
        }
    });
}
