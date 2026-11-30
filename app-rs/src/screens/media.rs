//! Tab 7, Images & Video: exact drawings to share, the heading animation, and the AI illustration card.

use crate::draw::{polygon_path, Align, Canvas, Font, TextRun};
use crate::export;
use crate::fmt::f;
use crate::screens::tooling::profile;
use crate::{App, Media};
use aerofast_engine::calculation::FastenerCalculationResult;
use aerofast_engine::heading::HeadingPlan;
use aerofast_engine::heading_animation::{self as anim, AnimFrame};
use aerofast_engine::tooling;
use slint::{ComponentHandle, Timer, TimerMode};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Local {
    /// Part the preview and the prompts were made for
    shown_for: String,
    t: f64,
    last_tick: Option<Instant>,
    timer: Timer,
}

mod colors {
    use crate::draw::Rgba;
    pub const BACKGROUND: Rgba = Rgba::argb(0xFF0F172A);
    pub const DIE: Rgba = Rgba::argb(0xFF334155);
    pub const DIE_EDGE: Rgba = Rgba::argb(0xFF64748B);
    pub const PUNCH: Rgba = Rgba::argb(0xFF1E3A5F);
    pub const METAL: Rgba = Rgba::argb(0xFFE8A04C);
    pub const OUTLINE: Rgba = Rgba::argb(0xFFF8FAFC);
    pub const KO: Rgba = Rgba::argb(0xFF4ADE80);
    pub const TEXT: Rgba = Rgba::argb(0xFFE2E8F0);
    pub const MUTED: Rgba = Rgba::argb(0xFF94A3B8);
}
use colors::*;

fn fmax(it: impl Iterator<Item = f64>) -> f64 {
    it.fold(f64::NEG_INFINITY, f64::max)
}

/// Label above the animation: "M10×1.5 - 6g × 60.0 mm Hex Bolt • 4135".
pub fn anim_label(r: &FastenerCalculationResult) -> String {
    let ft = r.fastener_type.label();
    let short = ft.split(" (").next().unwrap_or(ft);
    format!("{} × {} mm {} • {}", r.thread_label, f(r.length_mm, 1), short, r.material.key)
}

/// One animation frame: die (with the bore of this blow), knock-out pin, the part and the punch, with captions.
pub fn draw_frame(cv: &mut Canvas, plan: &HeadingPlan, fr: &AnimFrame, text_px: f32, part_label: &str) {
    let (w, h) = (cv.width(), cv.height());
    cv.clear(BACKGROUND);
    let to = &plan.stations[fr.to_idx];
    let top = text_px * 5.2;
    let bottom_band = text_px * 3.0;
    let max_h = fmax(plan.stations.iter().map(|s| s.height_mm()));
    let lift = max_h * 0.45;
    let ko_mm = max_h * 0.12;
    let max_w = fmax(plan.stations.iter().map(|s| s.max_width_mm()));
    let area_h = h - top - bottom_band;
    let scale = (area_h / (max_h + lift + ko_mm + max_h * 0.15) as f32).min(w / (max_w * 3.0) as f32);
    let cx = w / 2.0;
    let base_y = top + area_h - (ko_mm as f32 * scale);
    let yy = |mm: f64| base_y - mm as f32 * scale;
    let xx = |mm: f64, side: f32| cx + side * mm as f32 * scale;
    let tool_half = max_w * 1.35;
    let outline_path = |pts: &[(f64, f64)]| {
        let mut poly: Vec<(f32, f32)> = pts.iter().map(|(y, wd)| (xx(*wd, 1.0), yy(*y))).collect();
        poly.extend(pts.iter().rev().map(|(y, wd)| (xx(*wd, -1.0), yy(*y))));
        polygon_path(&poly)
    };

    // Die block with the bore of this blow
    let in_die = to.in_die_mm;
    if in_die > 0.0 {
        cv.rect(xx(tool_half, -1.0), yy(in_die), (tool_half * 2.0) as f32 * scale, in_die as f32 * scale, DIE);
        let bore = profile(&tooling::split(&to.segments, in_die).0, true);
        if let Some(p) = outline_path(&bore) {
            cv.fill_path(&p, BACKGROUND);
        }
        cv.line(xx(tool_half, -1.0), yy(in_die), xx(tool_half, 1.0), yy(in_die), DIE_EDGE, 2.0);
        // Knock-out pin under the part
        let ko_half = bore.first().map(|p| p.1).unwrap_or(2.0) * 0.9;
        cv.rect(xx(ko_half, -1.0), base_y, (ko_half * 2.0) as f32 * scale, ko_mm as f32 * scale, KO.alpha(0.7));
    }

    // The part
    let pts = anim::outline(plan, fr, 64);
    if let Some(p) = outline_path(&pts) {
        cv.fill_path(&p, METAL);
        cv.stroke_path(&p, OUTLINE, 2.0);
    }
    let part_top = pts.last().map(|p| p.0).unwrap_or(0.0);
    // Socket / recess appears as the blow that forms it closes
    let from = &plan.stations[fr.from_idx];
    for rc in to.recesses.iter().filter(|r| r.from_top) {
        let a = if from.recesses.iter().any(|r| r.from_top) { 1.0 } else { fr.morph as f32 };
        let rw = rc.size_mm / 2.0;
        cv.rect(xx(rw, -1.0), yy(part_top), (rw * 2.0) as f32 * scale, rc.depth_mm as f32 * scale, BACKGROUND.alpha(a));
    }

    // Punch coming down on the part
    let punch_y = yy(part_top + fr.punch_gap_mm);
    cv.rect(xx(tool_half, -1.0), top, (tool_half * 2.0) as f32 * scale, (punch_y - top).max(0.0), PUNCH);
    cv.line(xx(tool_half, -1.0), punch_y, xx(tool_half, 1.0), punch_y, DIE_EDGE, 2.0);

    // Captions
    let title = if fr.blow_count == 0 { to.title.clone() } else { format!("Blow {} of {}: {}", fr.blow_number, fr.blow_count, to.title) };
    let x0 = text_px * 0.8;
    cv.text(part_label, x0, text_px * 1.4, text_px * 0.85, Font::Sans, Align::Left, MUTED);
    cv.text(&title, x0, text_px * 2.8, text_px * 1.1, Font::SansBold, Align::Left, TEXT);
    for (i, l) in export::wrap(&to.operation, Font::Sans, text_px * 0.8, w - text_px * 1.6).iter().take(2).enumerate() {
        cv.text(l, x0, text_px * (3.9 + i as f32), text_px * 0.8, Font::Sans, Align::Left, MUTED);
    }
    let cap_w = w - text_px * 1.6;
    let fitted = |cv: &mut Canvas, t: &str, y: f32| {
        let mut size = text_px * 0.7;
        while TextRun::shape(t, Font::Sans, size).width > cap_w && size > 8.0 {
            size -= 0.5;
        }
        cv.text(t, x0, y, size, Font::Sans, Align::Left, MUTED);
    };
    let l1 = "Key shapes = the app's stations • flow between them interpolated, not simulated";
    let l2 = format!("Wire Ø{} • cut-off {} mm • {}", f(plan.slug_dia_mm, 2), f(plan.slug_length_mm, 2), plan.machine_description());
    fitted(cv, l1, h - text_px * 1.6);
    fitted(cv, &l2, h - text_px * 0.6);
}

fn plan_of(r: &FastenerCalculationResult) -> Option<&HeadingPlan> {
    r.heading_plan.as_ref().filter(|p| p.stations.len() >= 2)
}

pub fn image_prompt(r: &FastenerCalculationResult) -> String {
    let ft = r.fastener_type.label();
    let short = ft.split(" (").next().unwrap_or(ft).split(" - ").next().unwrap_or(ft);
    format!(
        "Studio product photograph of a single {short}, {} thread, {} mm long, {} steel, {} finish, lying on a neutral grey background, soft light, sharp focus, realistic industrial fastener",
        r.thread_label,
        f(r.length_mm, 0),
        r.material.name,
        r.coating.label()
    )
}

pub fn video_prompt(r: &FastenerCalculationResult) -> String {
    let ft = r.fastener_type.label();
    let short = ft.split(" (").next().unwrap_or(ft).split(" - ").next().unwrap_or(ft);
    format!(
        "Short realistic industrial video: a multi-station cold heading machine forms steel wire into a {short} ({}), close-up of the dies and the finished part dropping out, factory lighting",
        r.thread_label
    )
}

/// Draws the current animation frame at the player's size.
fn render_frame(app: &App, r: &FastenerCalculationResult) {
    let m = app.ui.global::<Media>();
    let Some(plan) = plan_of(r) else { return };
    let wl = m.get_anim_w();
    if wl < 2.0 {
        return;
    }
    let sf = app.ui.window().scale_factor();
    let (w, h) = ((wl * sf) as u32, (420.0 * sf) as u32);
    let t = app.media.borrow().t;
    let mut cv = Canvas::new(w, h);
    draw_frame(&mut cv, plan, &anim::frame_at(plan, t), 11.0 * sf, &anim_label(r));
    m.set_frame(cv.to_slint_image());
}

pub fn refresh(app: &App, r: &FastenerCalculationResult) {
    let m = app.ui.global::<Media>();
    let key = format!("{}|{}|{}|{}|{}", r.thread_label, r.length_mm, r.fastener_type.label(), r.material.key, r.coating.label());
    let new_part = app.media.borrow().shown_for != key;
    if new_part {
        app.media.borrow_mut().shown_for = key;
        m.set_part(format!("{} × {} mm {}, {}", r.thread_label, f(r.length_mm, 1), r.fastener_type.label(), r.material.key).into());
        match export::progression_image(r, 1200, 750) {
            Some(c) => {
                m.set_preview(c.to_slint_image());
                m.set_has_preview(true);
            }
            None => m.set_has_preview(false),
        }
        m.set_image_prompt(image_prompt(r).into());
        m.set_video_prompt(video_prompt(r).into());
        app.media.borrow_mut().t = 0.0;
    }
    m.set_has_plan(plan_of(r).is_some());
    // AI needs the Gemini key from Settings; until one is saved the card says so
    m.set_ai_state(1);
    render_frame(app, r);
}

/// Runs the animation clock while the tab is open and playing.
fn tick(app: &App) {
    let shown = app.ui.global::<crate::Shell>().get_tab() == 6;
    let playing = app.ui.global::<Media>().get_playing();
    let now = Instant::now();
    let Some(r) = app.result() else { return };
    let Some(plan) = plan_of(&r) else { return };
    {
        let mut lo = app.media.borrow_mut();
        let dt = lo.last_tick.map(|l| now.duration_since(l).as_secs_f64()).unwrap_or(0.0);
        lo.last_tick = Some(now);
        if !(shown && playing) {
            return;
        }
        lo.t = (lo.t + dt.min(0.25)) % anim::duration_sec(plan);
    }
    render_frame(app, &r);
}

fn share_files(app: &App, files: Result<Vec<std::path::PathBuf>, String>, mime: &str, subject: &str) {
    let m = app.ui.global::<Media>();
    match files {
        Ok(f) => {
            m.set_error("".into());
            crate::platform::share_files(&f, mime, subject);
        }
        Err(e) => m.set_error(e.into()),
    }
}

pub fn wire(app: &Rc<App>) {
    let m = app.ui.global::<Media>();
    let me = Rc::downgrade(app);
    app.media.borrow().timer.start(TimerMode::Repeated, Duration::from_millis(33), move || {
        if let Some(app) = me.upgrade() {
            tick(&app);
        }
    });
    let me = Rc::downgrade(app);
    m.on_share_png(move || {
        let Some(app) = me.upgrade() else { return };
        let Some(r) = app.result() else { return };
        let machine = app.state.borrow().machine.clone();
        let files = export::png_files(&app.cache_dir(), &r, &machine);
        share_files(&app, files, "image/png", &format!("AeroFast drawings {}", r.thread_label));
    });
    let me = Rc::downgrade(app);
    m.on_share_pdf(move || {
        let Some(app) = me.upgrade() else { return };
        let Some(r) = app.result() else { return };
        let machine = app.state.borrow().machine.clone();
        let file = export::pdf_file(&app.cache_dir(), &r, &machine, "").map(|p| vec![p]);
        share_files(&app, file, "application/pdf", &format!("AeroFast drawing pack {}", r.thread_label));
    });
    let me = Rc::downgrade(app);
    m.on_play_toggled(move || {
        if let Some(app) = me.upgrade() {
            app.media.borrow_mut().last_tick = None;
        }
    });
    let me = Rc::downgrade(app);
    m.on_save_mp4(move || {
        let Some(app) = me.upgrade() else { return };
        let Some(r) = app.result() else { return };
        let Some(plan) = plan_of(&r) else { return };
        let m = app.ui.global::<Media>();
        let name: String = r.thread_label.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        let dir = app.cache_dir();
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join(format!("AeroFast_{name}_heading.mp4"));
        m.set_anim_error("".into());
        m.set_progress(0.0);
        let thread = r.thread_label.clone();
        let ui = app.ui.as_weak();
        let ui2 = app.ui.as_weak();
        crate::platform::encode_heading_mp4(
            plan.clone(),
            anim_label(&r),
            out,
            move |p| {
                if let Some(ui) = ui.upgrade() {
                    ui.global::<Media>().set_progress(p);
                }
            },
            move |res| {
                let Some(ui) = ui2.upgrade() else { return };
                let m = ui.global::<Media>();
                m.set_progress(-1.0);
                match res {
                    Ok(p) => crate::platform::share_files(&[p], "video/mp4", &format!("AeroFast heading animation {thread}")),
                    Err(e) => m.set_anim_error(format!("Could not write the MP4 on this phone: {e}").into()),
                }
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_draw_for_the_default_part() {
        let r = crate::state::AppState::default().calculate();
        let plan = plan_of(&r).expect("default bolt has a heading plan");
        let mut cv = Canvas::new(400, 420);
        for t in [0.0, 2.0, 5.0, anim::duration_sec(plan)] {
            draw_frame(&mut cv, plan, &anim::frame_at(plan, t), 11.0, &anim_label(&r));
        }
        assert!(image_prompt(&r).starts_with("Studio product photograph of a single Hex Bolt, M10"));
    }
}
