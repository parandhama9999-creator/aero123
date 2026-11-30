//! Settings dialog (port of SettingsDialog.kt): AI provider and keys, offline only, app language.

use crate::ai::{self, AiConfig, AiProvider};
use crate::l10n::{self, LANGUAGES};
use crate::{App, ModelRow, Settings};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::rc::Rc;

fn honest_status(app: &App) -> String {
    let st = app.state.borrow();
    if st.ai.offline_only {
        "📚 Offline only is ON: nothing is sent to the internet. Answers come from the app's calculations, tables and your approved facts.".into()
    } else if st.ai.is_configured() {
        format!(
            "✅ AI active: {} (asked only when the offline knowledge has no answer, or for explanations)",
            st.ai.describe()
        )
    } else {
        "No AI provider set up. The offline knowledge answers from the app's calculations, tables and your approved facts; drawing reading by AI and free-form questions need a key.".into()
    }
}

fn provider_of(s: &Settings) -> AiProvider {
    AiProvider::ALL[(s.get_provider().max(0) as usize).min(3)]
}

/// Shows a provider's saved values in the form.
fn show_provider(app: &App, p: AiProvider) {
    let s = app.ui.global::<Settings>();
    let c = app.state.borrow().ai.load_for(p);
    s.set_provider(AiProvider::ALL.iter().position(|x| *x == p).unwrap_or(0) as i32);
    s.set_note(p.note().into());
    s.set_is_gemini(p == AiProvider::Gemini);
    s.set_base_url(c.base_url.into());
    s.set_model(c.model.into());
    s.set_key(c.api_key.into());
    s.set_models(ModelRc::new(VecModel::from(Vec::<ModelRow>::new())));
    s.set_key_label(
        if p == AiProvider::Gemini {
            "Gemini API key".to_string()
        } else {
            format!("{} API key{}", p.label(), if p == AiProvider::Custom { " (if the gateway needs one)" } else { "" })
        }
        .into(),
    );
}

fn form_config(s: &Settings) -> AiConfig {
    let p = provider_of(s);
    AiConfig {
        provider: p,
        base_url: if p == AiProvider::Gemini { p.default_base_url().into() } else { s.get_base_url().to_string() },
        model: s.get_model().to_string(),
        api_key: s.get_key().to_string(),
    }
}

pub fn open(app: &App) {
    let s = app.ui.global::<Settings>();
    let (active, offline, lang) = {
        let st = app.state.borrow();
        (st.ai.active(), st.ai.offline_only, st.language.clone())
    };
    s.set_providers(ModelRc::new(VecModel::from(AiProvider::ALL.iter().map(|p| SharedString::from(p.label())).collect::<Vec<_>>())));
    s.set_offline_only(offline);
    show_provider(app, active);
    s.set_status(honest_status(app).into());
    let li = l10n::lang_index(&lang);
    s.set_language_title(l10n::t("global_language", li).into());
    s.set_languages(ModelRc::new(VecModel::from(LANGUAGES.iter().map(|(_, name, flag)| SharedString::from(format!("{flag} {name}"))).collect::<Vec<_>>())));
    s.set_language(li as i32);
    s.set_open(true);
}

pub fn wire(app: &Rc<App>) {
    let s = app.ui.global::<Settings>();
    macro_rules! on {
        ($setter:ident, |$app:ident $(, $arg:ident : $t:ty)*| $body:block) => {{
            let me = Rc::downgrade(app);
            s.$setter(move |$($arg: $t),*| {
                if let Some($app) = me.upgrade() $body
            });
        }};
    }
    on!(on_provider_chosen, |app, i: i32| {
        show_provider(&app, AiProvider::ALL[(i.max(0) as usize).min(3)]);
    });
    on!(on_offline_toggled, |app, on: bool| {
        app.state.borrow_mut().ai.offline_only = on;
        app.save();
        app.ui.global::<Settings>().set_status(honest_status(&app).into());
        app.refresh();
    });
    on!(on_load_models, |app| {
        let s = app.ui.global::<Settings>();
        let cfg = form_config(&s);
        s.set_loading(true);
        ai::http::bg(
            move || ai::list_models(&cfg).map(|m| (m, cfg.provider)),
            |app, res| {
                let s = app.ui.global::<Settings>();
                s.set_loading(false);
                match res {
                    Ok((models, p)) => {
                        let free = models.iter().filter(|m| m.free).count();
                        s.set_status(
                            format!("{} models from {}{}", models.len(), p.label(), if free > 0 { format!(" ({free} free, listed first)") } else { String::new() }).into(),
                        );
                        let rows: Vec<ModelRow> = models.into_iter().take(200).map(|m| ModelRow { id: m.id.into(), free: m.free }).collect();
                        s.set_models(ModelRc::new(VecModel::from(rows)));
                    }
                    Err(e) => s.set_status(format!("Could not load the model list: {e}").into()),
                }
            },
        );
    });
    on!(on_save, |app| {
        let s = app.ui.global::<Settings>();
        let cfg = form_config(&s);
        let problem = if cfg.provider == AiProvider::Gemini { None } else { ai::base_url_problem(&cfg.base_url) };
        match problem {
            Some(p) => s.set_status(p.into()),
            None => {
                let res = app.state.borrow_mut().ai.save(&cfg);
                app.save();
                app.toast(if res.is_ok() { "AI settings saved" } else { "Key kept for this session only" });
                s.set_status(match res {
                    Ok(()) => honest_status(&app),
                    Err(e) => format!("{e}\n{}", honest_status(&app)),
                }.into());
                app.refresh();
            }
        }
    });
    on!(on_remove_key, |app| {
        let s = app.ui.global::<Settings>();
        let mut cfg = form_config(&s);
        cfg.api_key.clear();
        s.set_key("".into());
        let _ = app.state.borrow_mut().ai.save(&cfg);
        app.save();
        s.set_status(format!("{} key removed. {}", cfg.provider.label(), honest_status(&app)).into());
        app.refresh();
    });
    on!(on_language_chosen, |app, i: i32| {
        let Some((code, name, flag)) = LANGUAGES.get(i.max(0) as usize) else { return };
        app.state.borrow_mut().language = code.to_string();
        app.changed_settings();
        let s = app.ui.global::<Settings>();
        s.set_language(i);
        s.set_language_title(l10n::t("global_language", i as usize).into());
        app.toast(&format!("{flag} Language: {name}"));
    });
}
