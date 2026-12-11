//! Tab 2, Tooling: header tooling for the current part, checked against the user's machine.

use crate::draw::{polygon_path, Align, Canvas, Font, Rgba, TextRun};
use crate::fmt::{f, num};
use crate::{App, StationV, Theme, ToolItemV, Tooling, Warn, WireChip};
use aerofast_engine::calculation::FastenerCalculationResult;
use aerofast_engine::heading::{self, ProfileSegment};
use aerofast_engine::tooling::{self, MachineSetup, StationTooling, ToolItem};
use aerofast_engine::{raw_material, PokaYokeSeverity, SectionShape, ToolBasis};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::rc::Rc;

#[derive(Default)]
pub struct Local {
    chips: Vec<f64>,
    auto: f64,
    custom: String,
    custom_for: Option<Option<f64>>,
    machine_loaded: bool,
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}
fn sv(v: &[String]) -> ModelRc<SharedString> {
    model(v.iter().map(|s| SharedString::from(s.as_str())).collect())
}

pub fn rgba(c: slint::Color) -> Rgba {
    Rgba(c.red(), c.green(), c.blue(), c.alpha())
}

/// Head stock L/D on a wire, from the part's head volume: L/D = V / (π/4 · D²) / D.
pub fn ld_on(head_volume_mm3: f64, wire_mm: f64) -> f64 {
    head_volume_mm3 / (std::f64::consts::PI / 4.0 * wire_mm * wire_mm) / wire_mm
}

pub fn blows_for(ld: f64) -> &'static str {
    if ld <= heading::SINGLE_BLOW_LD {
        "1 blow"
    } else if ld <= heading::TWO_BLOW_LD {
        "2 blows"
    } else if ld <= heading::THREE_BLOW_LD {
        "3 blows"
    } else {
        "too thin"
    }
}

fn item(i: &ToolItem) -> ToolItemV {
    let tone = match i.basis {
        ToolBasis::CALCULATED => 3,
        ToolBasis::MACHINE | ToolBasis::ESTIMATE => 1,
        ToolBasis::TOOLMAKER => 6,
        _ => 2,
    };
    ToolItemV { name: i.name.clone().into(), value: i.value.clone().into(), tag: i.basis.tag().into(), tone }
}

fn mtext(v: Option<f64>) -> String {
    v.map(|x| f(x, 1).trim_end_matches(".0").to_string()).unwrap_or_default()
}

/// Colours of the tool section, from the theme (screen) or fixed (export).
#[derive(Clone, Copy)]
pub struct SectionColors {
    pub die: Rgba,
    pub punch: Rgba,
    pub part: Rgba,
    pub ko: Rgba,
    pub line: Rgba,
    pub bg: Rgba,
    pub label: Rgba,
}

pub fn theme_section_colors(t: &Theme) -> SectionColors {
    SectionColors {
        die: rgba(t.get_text_muted()).alpha(0.25),
        punch: rgba(t.get_accent()).alpha(0.22),
        part: rgba(t.get_accent2()).alpha(0.75),
        ko: Rgba::argb(0xFF059669).alpha(0.5),
        line: rgba(t.get_text_main()),
        bg: rgba(t.get_bg_card()),
        label: rgba(t.get_text_muted()),
    }
}

/// Half-width profile of segments stacked upward from y = 0: (axial mm, half-width mm) points.
pub fn profile(segs: &[ProfileSegment], clearance: bool) -> Vec<(f64, f64)> {
    let mut pts = Vec::new();
    let mut y = 0.0;
    let hw = |d: f64| (if clearance { d + heading::stage_clearance(d) } else { d }) / 2.0;
    for s in segs {
        match s.shape {
            SectionShape::DOME => {
                let r0 = s.d_bottom_mm / 2.0;
                let h = s.height_mm;
                let rs = (r0 * r0 + h * h) / (2.0 * h);
                for k in 0..=8 {
                    let yy = h * k as f64 / 8.0;
                    let x = (rs * rs - (rs - h + yy) * (rs - h + yy)).max(0.0).sqrt();
                    pts.push((y + yy, x));
                }
            }
            SectionShape::ROUND => {
                pts.push((y, hw(s.d_bottom_mm)));
                pts.push((y + s.height_mm, hw(s.d_top_mm)));
            }
            _ => {
                pts.push((y, hw(s.max_width_mm())));
                pts.push((y + s.height_mm, hw(s.max_width_mm())));
            }
        }
        y += s.height_mm;
    }
    pts
}

/// Schematic section of one station's tools: punch with cavity, part, die bore and knock-out pin, to scale with the part.
pub fn draw_section(st: &StationTooling, k: &SectionColors, w: u32, h: u32, label_px: f32) -> Canvas {
    let mut cv = Canvas::new(w, h);
    let (wf, hf) = (w as f32, h as f32);
    let in_die_h: f64 = st.in_die.iter().map(|s| s.height_mm).sum();
    let above_h: f64 = st.above_die.iter().map(|s| s.height_mm).sum();
    let ko_h = (in_die_h * 0.35).max(3.0);
    let total_h = in_die_h + above_h + ko_h + 6.0;
    let max_w = st.station.segments.iter().map(|s| s.max_width_mm()).fold(f64::NAN, f64::max);
    let max_w = if max_w.is_nan() { 10.0 } else { max_w };
    let tool_w = max_w * 2.6;
    let scale = (hf / total_h as f32).min(wf / tool_w as f32) * 0.95;
    let cx = wf / 2.0;
    let die_face_y = hf - ((ko_h + in_die_h + 2.0) as f32 * scale);
    let x = |mm: f64, side: f32| cx + side * (mm as f32 * scale);
    let yup = |mm: f64| die_face_y - mm as f32 * scale;
    let ydown = |mm: f64| die_face_y + mm as f32 * scale;
    let half = tool_w / 2.0;
    let die_bottom = ydown(in_die_h + ko_h + 1.0);
    cv.rect(x(half, -1.0), die_face_y, tool_w as f32 * scale, die_bottom - die_face_y, k.die);
    let punch_top = yup(above_h + 4.0).max(0.0);
    cv.rect(x(half, -1.0), punch_top, tool_w as f32 * scale, die_face_y - punch_top - 2.0, k.punch);

    let shape = |pts: &[(f64, f64)], down: bool, flip: bool| {
        let yof = |y: f64| {
            let yy = if flip { in_die_h - y } else { y };
            if down { ydown(yy) } else { yup(yy) }
        };
        let mut poly: Vec<(f32, f32)> = pts.iter().map(|(y, w)| (x(*w, 1.0), yof(*y))).collect();
        poly.extend(pts.iter().rev().map(|(y, w)| (x(*w, -1.0), yof(*y))));
        polygon_path(&poly)
    };
    if !st.in_die.is_empty() {
        let bore = profile(&st.in_die, true);
        if let Some(p) = shape(&bore, true, true) {
            cv.fill_path(&p, k.bg);
            cv.stroke_path(&p, k.line, 1.2);
        }
        if let Some(p) = shape(&profile(&st.in_die, false), true, true) {
            cv.fill_path(&p, k.part);
        }
        let ko_half = (st.in_die[0].max_width_mm() / 2.0) * 0.92;
        cv.rect(x(ko_half, -1.0), ydown(in_die_h), (ko_half * 2.0) as f32 * scale, ko_h as f32 * scale, k.ko);
    }
    if !st.above_die.is_empty() {
        let cav = profile(&st.above_die, false);
        if let Some(p) = shape(&cav, false, false) {
            cv.fill_path(&p, k.bg);
            cv.fill_path(&p, k.part);
            cv.stroke_path(&p, k.line, 1.2);
        }
    }
    for rc in st.station.recesses.iter().filter(|r| r.from_top) {
        let w = rc.size_mm / 2.0;
        cv.rect(x(w, -1.0), yup(above_h), (w * 2.0) as f32 * scale, rc.depth_mm as f32 * scale, k.ko);
    }
    cv.line(x(half, -1.0), die_face_y, x(half, 1.0), die_face_y, k.line, 1.5);
    cv.dashed_line(cx, punch_top, cx, die_bottom, k.line.alpha(0.4), 1.0, 8.0, 6.0);
    let xr = x(half, 1.0) - 4.0;
    for (t, y) in [("PUNCH", punch_top + label_px * 0.65), ("DIE", die_face_y + label_px * 0.65), ("KO PIN", ydown(in_die_h + ko_h * 0.5))] {
        cv.text_run(&TextRun::shape(t, Font::Sans, label_px), xr, y, Align::Right, k.label);
    }
    cv
}

pub fn refresh(app: &App, r: &FastenerCalculationResult) {
    let t = app.ui.global::<Tooling>();
    let st = app.state.borrow();
    let machine = st.machine.clone();
    let mut lo = app.tooling.borrow_mut();
    if !lo.machine_loaded {
        lo.machine_loaded = true;
        t.set_m_die_od(mtext(machine.die_case_od_mm).into());
        t.set_m_die_len(mtext(machine.die_case_length_mm).into());
        t.set_m_punch_od(mtext(machine.punch_case_od_mm).into());
        t.set_m_punch_len(mtext(machine.punch_case_length_mm).into());
        t.set_m_ko(mtext(machine.ko_stroke_mm).into());
        t.set_m_insert(mtext(machine.insert_od_mm).into());
        t.set_m_open(mtext(machine.open_extrusion_limit_pct).into());
        t.set_m_angle(mtext(machine.die_angle_deg).into());
        t.set_m_land(mtext(machine.land_length_mm).into());
    }
    t.set_machine_note(
        format!(
            "Blank = published values: open limit {} % (guideline 30 – 35 %, trapped 70 – 75 %), 2α 24° – 70°, land 1.5 – 4.5 mm.",
            heading::MAX_DIE_EXTRUSION_PCT as i64
        )
        .into(),
    );
    let Some(sheet) = tooling::build(r, &machine) else {
        t.set_has_sheet(false);
        return;
    };
    t.set_has_sheet(true);
    t.set_part(format!("{} × {} mm {} • {}", r.thread_label, f(r.length_mm, 1), r.fastener_type.label(), sheet.machine).into());

    // Wire choice
    let auto = if r.auto_wire_dia_mm > 0.0 { r.auto_wire_dia_mm } else { r.wire_dia_mm };
    let chosen = r.wire_dia_override_mm;
    t.set_wire_title(
        match chosen {
            None => format!("Ø{} mm — Auto (picked by the app)", f(r.wire_dia_mm, 2)),
            Some(c) => format!("Ø{} mm — your choice (Auto would be Ø{})", f(c, 2), f(auto, 2)),
        }
        .into(),
    );
    let plan = r.heading_plan.as_ref();
    t.set_wire_ld(
        format!(
            "Head stock L/D {} → {}{}",
            f(r.upset_ld_ratio, 2),
            blows_for(r.upset_ld_ratio),
            plan.map(|p| format!(" • {} • cut-off {} mm", p.machine_description(), f(p.slug_length_mm, 2))).unwrap_or_default()
        )
        .into(),
    );
    let hv = r.head_volume_mm3();
    t.set_show_chips(hv > 0.0);
    lo.auto = auto;
    let mut cands: Vec<f64> = [-1.0, -0.5, 0.0, 0.5, 1.0].iter().map(|d| ((auto + d) / 0.05).round() * 0.05).collect();
    cands.extend(raw_material::suggested_diameters(r.blank_target_dia, auto));
    let mut cands: Vec<f64> = cands.into_iter().filter(|w| w.is_finite() && *w > 1.0).map(|w| (w * 100.0).round() / 100.0).collect();
    cands.sort_by(|a, b| a.total_cmp(b));
    cands.dedup();
    let current = chosen.unwrap_or(r.wire_dia_mm);
    let chips = cands
        .iter()
        .map(|w| {
            let ld = ld_on(hv, *w);
            WireChip {
                label: format!("Ø{} · L/D {} · {}{}", f(*w, 2), f(ld, 1), blows_for(ld), if (w - auto).abs() < 0.005 { " (Auto)" } else { "" }).into(),
                selected: (w - current).abs() < 0.005,
                too_thin: ld > heading::THREE_BLOW_LD,
            }
        })
        .collect();
    lo.chips = cands;
    t.set_chips(model(chips));
    if lo.custom_for != Some(chosen) {
        lo.custom_for = Some(chosen);
        lo.custom = chosen.map(|c| f(c, 2)).unwrap_or_default();
        t.set_custom_wire(lo.custom.clone().into());
    }
    t.set_chosen(chosen.is_some());
    let warns = r
        .poka_yoke_issues
        .iter()
        .filter(|i| i.title.starts_with("Wire ") || i.title == "Large extrusion from this wire" || i.title == "1-die 2-blow cannot make this part")
        .map(|i| Warn { text: format!("{}: {}", i.title, i.detail).into(), critical: i.severity == PokaYokeSeverity::CRITICAL })
        .collect();
    t.set_wire_warnings(model(warns));

    t.set_problems(sv(&sheet.problems()));
    t.set_cut_off(model(sheet.cut_off.iter().map(item).collect()));
    let colors = theme_section_colors(&app.ui.global::<Theme>());
    let sf = app.ui.window().scale_factor();
    let win_w = app.ui.window().size().width as f32 / sf;
    let (iw, ih) = (((win_w - 50.0).max(200.0) * sf) as u32, (230.0 * sf) as u32);
    let stations = sheet
        .stations
        .iter()
        .map(|s| StationV {
            title: format!("{}. {}", s.station.index, s.station.title.to_uppercase()).into(),
            op: s.station.operation.clone().into(),
            image: draw_section(s, &colors, iw, ih, 22.0).to_slint_image(),
            items: model(s.items.iter().map(item).collect()),
            problems: sv(&s.problems),
        })
        .collect();
    t.set_stations(model(stations));
    t.set_materials(model(sheet.materials.iter().map(item).collect()));
    t.set_not_decided(sv(&sheet.not_decided));
}

fn set_wire(app: &App, w: Option<f64>) {
    app.state.borrow_mut().wire_dia_mm = w.unwrap_or(0.0);
    app.changed();
}

pub fn wire(app: &Rc<App>) {
    let t = app.ui.global::<Tooling>();
    let me = Rc::downgrade(app);
    t.on_chip(move |i| {
        if let Some(app) = me.upgrade() {
            let (w, auto) = {
                let lo = app.tooling.borrow();
                (lo.chips.get(i as usize).copied(), lo.auto)
            };
            if let Some(w) = w {
                set_wire(&app, if (w - auto).abs() < 0.005 { None } else { Some(w) });
            }
        }
    });
    let me = Rc::downgrade(app);
    t.on_use_custom(move || {
        if let Some(app) = me.upgrade() {
            if let Some(v) = num(&app.ui.global::<Tooling>().get_custom_wire()).filter(|v| *v > 1.0) {
                set_wire(&app, Some(v));
            }
        }
    });
    let me = Rc::downgrade(app);
    t.on_auto(move || {
        if let Some(app) = me.upgrade() {
            set_wire(&app, None);
        }
    });
    let me = Rc::downgrade(app);
    t.on_machine_edited(move || {
        if let Some(app) = me.upgrade() {
            let t = app.ui.global::<Tooling>();
            let g = |s: SharedString| num(&s).filter(|v| *v > 0.0);
            let m = MachineSetup {
                die_case_od_mm: g(t.get_m_die_od()),
                die_case_length_mm: g(t.get_m_die_len()),
                punch_case_od_mm: g(t.get_m_punch_od()),
                punch_case_length_mm: g(t.get_m_punch_len()),
                ko_stroke_mm: g(t.get_m_ko()),
                insert_od_mm: g(t.get_m_insert()),
                open_extrusion_limit_pct: g(t.get_m_open()).filter(|v| (5.0..=70.0).contains(v)),
                die_angle_deg: g(t.get_m_angle()).filter(|v| (5.0..=180.0).contains(v)),
                land_length_mm: g(t.get_m_land()).filter(|v| (0.1..=30.0).contains(v)),
            };
            app.state.borrow_mut().machine = m;
            app.changed();
        }
    });
    let me = Rc::downgrade(app);
    t.on_share(move || {
        if let Some(app) = me.upgrade() {
            if let Some(r) = app.result() {
                let machine = app.state.borrow().machine.clone();
                if let Some(sheet) = tooling::build(&r, &machine) {
                    crate::platform::share_text("Header tooling sheet", &tooling::text(&r, &sheet, &machine));
                }
            }
        }
    });
}
