//! The cold-heading die progression drawing: every station in true scale (long shanks broken), left half in section,
//! the part standing in the die on the knock-out pin. Used on HT & Forging, the scanner, the animation and exports.

use crate::draw::{Align, Canvas, Fill, Font, Rgba, TextRun};
use aerofast_engine::heading::{HeadingPlan, HeadingStation, ProfileSegment};
use aerofast_engine::{HeaderRoute, SectionShape};
use tiny_skia::{Path, PathBuilder};

pub mod colors {
    use crate::draw::Rgba;
    pub const BACKGROUND: Rgba = Rgba::argb(0xFF0F172A);
    pub const METAL: Rgba = Rgba::argb(0xFF8FA3BF);
    pub const WIRE: Rgba = Rgba::argb(0xFFA8B3C2);
    pub const CUT_FACE: Rgba = Rgba::argb(0xFFC3D0E0);
    pub const HATCH: Rgba = Rgba::argb(0xFF516079);
    pub const OUTLINE: Rgba = Rgba::argb(0xFFE2E8F0);
    pub const FACE_LINE: Rgba = Rgba::argb(0xFF3E4C63);
    pub const DIE: Rgba = Rgba::argb(0xFF1E293B);
    pub const DIE_HATCH: Rgba = Rgba::argb(0xFF2E3B52);
    pub const DIE_EDGE: Rgba = Rgba::argb(0xFF64748B);
    pub const INSERT: Rgba = Rgba::argb(0xFF2B3A52);
    pub const INSERT_HATCH: Rgba = Rgba::argb(0xFF41526E);
    pub const PIN: Rgba = Rgba::argb(0xFF55657F);
    pub const SHADE: [Rgba; 4] = [Rgba::argb(0xFFB7C5D8), Rgba::argb(0xFFE1E9F3), Rgba::argb(0xFF93A6C1), Rgba::argb(0xFF55657F)];
    pub const HEX_FRONT: Rgba = Rgba::argb(0xFFC5D1E1);
    pub const HEX_SIDE: Rgba = Rgba::argb(0xFF7C8EA9);
    pub const CENTER_LINE: Rgba = Rgba::argb(0xFFF59E0B);
    pub const LABEL: Rgba = Rgba::argb(0xFFCBD5E1);
    pub const PEAK: Rgba = Rgba::argb(0xFFF59E0B);
}
use colors::*;

fn fmt(v: f64, dp: usize) -> String {
    crate::fmt::fg(v, dp)
}

pub fn station_code(st: &HeadingStation, route: HeaderRoute) -> String {
    if st.is_cut_off() {
        "CUT".into()
    } else if route == HeaderRoute::TWO_BLOW {
        format!("B{} ", st.index)
    } else {
        format!("D{} ", st.index)
    }
}

pub fn station_feature_label(st: &HeadingStation) -> String {
    let Some(top) = st.segments.last() else { return String::new() };
    match top.shape {
        SectionShape::HEX | SectionShape::TWELVE_POINT => format!("s {}", fmt(top.d_bottom_mm, 2)),
        SectionShape::SQUARE => format!("□ {}", fmt(top.d_bottom_mm, 2)),
        SectionShape::ROUND if (top.d_top_mm - top.d_bottom_mm).abs() > 0.005 => format!("Ø {} → {}", fmt(top.d_bottom_mm, 2), fmt(top.d_top_mm, 2)),
        _ => format!("Ø {}", fmt(top.max_width_mm(), 2)),
    }
}

fn longest_straight(st: &HeadingStation) -> Option<(usize, f64)> {
    st.segments
        .iter()
        .enumerate()
        .filter(|(_, s)| s.shape == SectionShape::ROUND && s.d_bottom_mm == s.d_top_mm)
        .fold(None, |best: Option<(usize, f64)>, (i, s)| match best {
            Some((_, h)) if h >= s.height_mm => best,
            _ => Some((i, s.height_mm)),
        })
}

/// Draws the plan's stations across the canvas width; text_px is the label size in pixels.
pub fn draw(cv: &mut Canvas, plan: &HeadingPlan, text_px: f32, station_labels: bool) {
    let (w, h) = (cv.width(), cv.height());
    let stations = &plan.stations;
    if stations.is_empty() {
        return;
    }
    let step = w / stations.len() as f32;
    let top_band = text_px * 2.1;
    let ko_band = if stations.iter().any(|s| s.in_die_mm > 0.0) { text_px * 1.4 } else { 0.0 };
    let base_y = h - text_px * 2.2 - ko_band;
    let avail_h = base_y - top_band;
    let max_w = stations.iter().map(|s| s.max_width_mm()).fold(0.0, f64::max);
    let scale_w = (if station_labels { step.min(w / 4.0) } else { w * 0.42 }) * 0.8 / max_w as f32;
    let max_h = stations.iter().map(|s| s.height_mm()).fold(0.0, f64::max);
    let min_longest = stations.iter().map(|s| longest_straight(s).map(|x| x.1).unwrap_or(0.0)).fold(f64::INFINITY, f64::min);
    let break_mm = if plan.upset_blows > 0 && max_h * scale_w as f64 > avail_h as f64 {
        (max_h - avail_h as f64 / scale_w as f64).min(0.8 * min_longest).max(0.0)
    } else {
        0.0
    };
    let scale = (scale_w as f64).min(avail_h as f64 / (max_h - break_mm)) as f32;
    for (i, st) in stations.iter().enumerate() {
        let cx = step * i as f32 + step / 2.0;
        let break_idx = if break_mm > 0.0 { longest_straight(st).map(|x| x.0) } else { None };
        draw_station(cv, st, cx, base_y, scale, step.min(w / 4.0), break_idx, break_mm, i == stations.len() - 1, ko_band);
        let top_y = base_y - (st.height_mm() - if break_idx.is_some() { break_mm } else { 0.0 }) as f32 * scale;
        let dim = TextRun::shape(&station_feature_label(st), Font::Sans, text_px * 0.9);
        cv.text_run(&dim, cx, top_y - text_px * 0.6, Align::Center, LABEL.alpha(0.8));
        if station_labels {
            let lab = TextRun::shape(station_code(st, plan.route).trim(), Font::SansBold, text_px);
            cv.text_run(&lab, cx, base_y + ko_band + text_px * 1.6, Align::Center, if st.is_peak_blow { PEAK } else { LABEL });
        }
    }
}

fn path_of(pts: &[(f32, f32)], close: bool) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let (f, rest) = pts.split_first()?;
    pb.move_to(f.0, f.1);
    for p in rest {
        pb.line_to(p.0, p.1);
    }
    if close {
        pb.close();
    }
    pb.finish()
}

#[allow(clippy::too_many_arguments)]
fn draw_station(cv: &mut Canvas, st: &HeadingStation, cx: f32, base_y: f32, scale: f32, column: f32, break_idx: Option<usize>, break_mm: f64, is_final: bool, ko_band: f32) {
    let segs = &st.segments;
    // A station without sections (an unreadable scan) has nothing to draw
    if segs.is_empty() {
        return;
    }
    let drawn_h: Vec<f32> = segs.iter().enumerate().map(|(j, s)| ((s.height_mm - if Some(j) == break_idx { break_mm } else { 0.0 }) * scale as f64) as f32).collect();
    let mut bottoms = vec![0f32; segs.len()];
    let mut y = base_y;
    for j in 0..segs.len() {
        bottoms[j] = y;
        y -= drawn_h[j];
    }
    let top_y = y;
    let y_at = |mm: f64| -> f32 {
        let mut acc = 0.0;
        for (j, s) in segs.iter().enumerate() {
            if mm <= acc + s.height_mm {
                return bottoms[j] - ((mm - acc) / s.height_mm) as f32 * drawn_h[j];
            }
            acc += s.height_mm;
        }
        top_y
    };
    let half_width = |s: &ProfileSegment, top: bool| -> f32 {
        let d = match s.shape {
            SectionShape::ROUND => {
                if top {
                    s.d_top_mm
                } else {
                    s.d_bottom_mm
                }
            }
            SectionShape::DOME => {
                if top {
                    0.0
                } else {
                    s.d_bottom_mm
                }
            }
            _ => s.max_width_mm(),
        };
        d as f32 * scale / 2.0
    };
    let hatch = |cv: &mut Canvas, left: f32, top: f32, right: f32, bottom: f32, color: Rgba, gap: f32, rising: bool| {
        let saved = cv.save_clip();
        cv.clip_rect(left, top, right - left, bottom - top);
        let hh = bottom - top;
        let mut x = left - hh;
        while x < right {
            if rising {
                cv.line(x, bottom, x + hh, top, color, 1.0);
            } else {
                cv.line(x, top, x + hh, bottom, color, 1.0);
            }
            x += gap;
        }
        cv.restore_clip(saved);
    };

    // Tooling: die case, hard insert around the bore, and the knock-out pin the part stands on
    if st.in_die_mm > 0.0 {
        let die_top = y_at(st.in_die_mm);
        let die_bottom = base_y + ko_band;
        let left = cx - column * 0.47;
        let right = cx + column * 0.47;
        let bore_r = half_width(&segs[0], false);
        let insert_r = (column * 0.47).min(bore_r + column * 0.13);
        cv.rect(left, die_top, right - left, die_bottom - die_top, DIE);
        hatch(cv, left, die_top, right, die_bottom, DIE_HATCH, 6.0, true);
        cv.rect(cx - insert_r, die_top, 2.0 * insert_r, die_bottom - die_top, INSERT);
        hatch(cv, cx - insert_r, die_top, cx + insert_r, die_bottom, INSERT_HATCH, 5.0, false);
        for x in [cx - insert_r, cx + insert_r] {
            cv.line(x, die_top, x, die_bottom, DIE_EDGE.alpha(0.7), 1.0);
        }
        cv.line(left, die_top, right, die_top, DIE_EDGE, 1.5);
        if ko_band > 0.0 {
            let pin_r = bore_r * 0.72;
            cv.rect(cx - bore_r, base_y, 2.0 * bore_r, ko_band, BACKGROUND);
            cv.rect(
                cx - pin_r,
                base_y + 1.0,
                2.0 * pin_r,
                ko_band - 1.0,
                Fill::Linear { from: (cx - pin_r, 0.0), to: (cx + pin_r, 0.0), colors: vec![PIN, DIE_EDGE.lerp(PIN, 0.0), DIE] },
            );
            for x in [cx - bore_r, cx + bore_r] {
                cv.line(x, base_y, x, die_bottom, DIE_EDGE.alpha(0.7), 1.0);
            }
            for x in [cx - pin_r, cx + pin_r] {
                cv.line(x, base_y + 1.0, x, die_bottom, OUTLINE.alpha(0.6), 0.8);
            }
        }
    }

    let chamfered = |s: SectionShape| s == SectionShape::HEX || s == SectionShape::TWELVE_POINT;
    let chamfer_bottom = chamfered(segs[0].shape);
    let outline: Option<Path> = if st.is_cut_off() {
        // Sheared slug: both end faces lean with the shear blade
        let r = half_width(&segs[0], false);
        let lean = r * 0.16;
        path_of(&[(cx - r, base_y + lean / 2.0), (cx + r, base_y - lean / 2.0), (cx + r, top_y - lean / 2.0), (cx - r, top_y + lean / 2.0)], true)
    } else {
        // Right-hand profile, bottom → top, as (radius, y, corner radius); corners are rounded like forged edges
        let mut raw: Vec<(f32, f32, f32)> = vec![(0.0, base_y, 0.0)];
        let top_seg = segs.last().unwrap();
        let top_r = half_width(top_seg, true);
        let is_upset_head = segs.len() > 1 && top_r > 1.25 * half_width(&segs[segs.len() - 2], true);
        let top_corner = if top_seg.d_bottom_mm != top_seg.d_top_mm {
            top_r * 0.15
        } else if is_final {
            top_r * 0.08
        } else if is_upset_head || segs.len() == 1 {
            (drawn_h[drawn_h.len() - 1] * 0.28).min(top_r * 0.22)
        } else {
            top_r * 0.10
        };
        for (j, sg) in segs.iter().enumerate() {
            let y0 = bottoms[j];
            let y1 = y0 - drawn_h[j];
            let rb = half_width(sg, false);
            let rt = half_width(sg, true);
            let hex = matches!(sg.shape, SectionShape::HEX | SectionShape::TWELVE_POINT | SectionShape::SQUARE);
            if sg.shape == SectionShape::DOME {
                let rp = if j == 0 { 0.0 } else { half_width(&segs[j - 1], true) };
                let hh = drawn_h[j];
                if hh > 0.5 && rb > 0.5 {
                    let rs = (rb * rb + hh * hh) / (2.0 * hh);
                    let phi0 = rb.atan2(rs - hh);
                    if j > 0 && rb > rp + 0.5 {
                        raw.push((rb, y0, (rb - rp).min(hh) * 0.25));
                    } else if j == 0 {
                        raw.push((rb, y0, 0.0));
                    }
                    for i in 1..=14 {
                        let phi = phi0 * (1.0 - i as f32 / 14.0);
                        raw.push((rs * phi.sin(), (y1 + rs) - rs * phi.cos(), 0.0));
                    }
                }
                continue;
            }
            if j == 0 {
                if chamfered(sg.shape) && chamfer_bottom {
                    let c = rb * 0.12;
                    raw.push((rb - c, y0, 0.0));
                    raw.push((rb, y0 - c * 0.6, 0.0));
                } else {
                    raw.push((rb, y0, if segs.len() == 1 && !is_final { top_corner } else { rb * 0.10 }));
                }
            } else {
                let rp = half_width(&segs[j - 1], true);
                if rb > rp + 0.5 {
                    raw.push((rb, y0, if hex { 0.0 } else { (rb - rp).min(drawn_h[j]) * if is_final { 0.10 } else { 0.22 } }));
                } else if rb < rp - 0.5 {
                    raw.push((rb, y0, (1.5f32).max(rb * 0.10)));
                }
            }
            match segs.get(j + 1) {
                None => {
                    if chamfered(sg.shape) {
                        let c = rt * 0.12;
                        raw.push((rt, y1 + c * 0.6, 0.0));
                        raw.push((rt - c, y1, 0.0));
                    } else {
                        raw.push((rt, y1, if hex { 0.0 } else { top_corner }));
                    }
                }
                Some(next) => {
                    let rn = half_width(next, false);
                    if (rn - rt).abs() <= 0.5 {
                        if (rb - rt).abs() > 0.5 || next.d_bottom_mm != next.d_top_mm {
                            raw.push((rt, y1, 0.0));
                        }
                    } else if rn > rt {
                        let extrusion = !hex && next.shape == SectionShape::ROUND && sg.d_bottom_mm == sg.d_top_mm && rn / rt <= 1.25;
                        if extrusion {
                            raw.push((rt, y1 + ((rn - rt) * 3.73).min(drawn_h[j] * 0.6), 0.0));
                        } else {
                            raw.push((rt, y1, (1.5f32).max(rt * 0.16)));
                        }
                    } else {
                        raw.push((rt, y1, if hex { 0.0 } else { (rt - rn).min(drawn_h[j]) * 0.18 }));
                    }
                }
            }
        }
        raw.push((0.0, top_y, 0.0));
        let mut right: Vec<(f32, f32)> = Vec::new();
        for (i, &(r, yy, corner)) in raw.iter().enumerate() {
            let p = (cx + r, yy);
            if corner <= 0.3 || i == 0 || i == raw.len() - 1 {
                right.push(p);
                continue;
            }
            let a = (cx + raw[i - 1].0, raw[i - 1].1);
            let b = (cx + raw[i + 1].0, raw[i + 1].1);
            let la = ((a.0 - p.0).powi(2) + (a.1 - p.1).powi(2)).sqrt();
            let lb = ((b.0 - p.0).powi(2) + (b.1 - p.1).powi(2)).sqrt();
            let rr = corner.min(0.45 * la.min(lb));
            if rr <= 0.3 || la == 0.0 || lb == 0.0 {
                right.push(p);
                continue;
            }
            let pa = (p.0 + (a.0 - p.0) / la * rr, p.1 + (a.1 - p.1) / la * rr);
            let pb = (p.0 + (b.0 - p.0) / lb * rr, p.1 + (b.1 - p.1) / lb * rr);
            for k in 0..=6 {
                let t = k as f32 / 6.0;
                let u = 1.0 - t;
                right.push((u * u * pa.0 + 2.0 * u * t * p.0 + t * t * pb.0, u * u * pa.1 + 2.0 * u * t * p.1 + t * t * pb.1));
            }
        }
        let mut all = right.clone();
        all.extend(right.iter().rev().map(|&(x, y)| (2.0 * cx - x, y)));
        path_of(&all, true)
    };
    let Some(outline) = outline else { return };
    cv.fill_path(&outline, if st.is_cut_off() { WIRE } else { METAL });

    let max_r = st.max_width_mm() as f32 * scale / 2.0;
    let pad = max_r * 0.2 + 4.0;
    let outer = cv.save_clip();
    cv.clip_path(&outline);
    let inside = cv.save_clip();
    // Unsectioned right half: turned-surface shading on round sections, flat facets on a hex
    cv.clip_rect(cx, top_y - pad, max_r + 2.0, base_y - top_y + 2.0 * pad);
    for (j, sg) in segs.iter().enumerate() {
        let y0 = bottoms[j] + if j == 0 { pad } else { 0.0 };
        let y1 = bottoms[j] - drawn_h[j] - if j == segs.len() - 1 { pad } else { 0.0 };
        let r = half_width(sg, false).max(half_width(sg, true));
        match sg.shape {
            SectionShape::HEX => {
                cv.rect(cx, y1, r / 2.0, y0 - y1, HEX_FRONT);
                cv.rect(cx + r / 2.0, y1, max_r, y0 - y1, HEX_SIDE);
            }
            SectionShape::TWELVE_POINT => {
                cv.rect(cx, y1, r * 0.26, y0 - y1, HEX_FRONT);
                cv.rect(cx + r * 0.26, y1, r * 0.45, y0 - y1, SHADE[2]);
                cv.rect(cx + r * 0.71, y1, max_r, y0 - y1, HEX_SIDE);
            }
            SectionShape::SQUARE => cv.rect(cx, y1, max_r + 2.0, y0 - y1, HEX_FRONT),
            _ => {
                // Stops at 0, 0.3, 0.72, 1 approximated with evenly spaced stops over the radius
                let fill = Fill::Linear { from: (cx, 0.0), to: (cx + r.max(0.1), 0.0), colors: vec![SHADE[0], SHADE[1], SHADE[1].lerp(SHADE[2], 0.6), SHADE[2], SHADE[3]] };
                cv.rect(cx, y1, max_r + 2.0, y0 - y1, fill);
            }
        }
    }
    cv.restore_clip(inside.clone());
    // Left half in section: cut face with 45° hatching
    cv.clip_rect(cx - max_r - 2.0, top_y - pad, max_r + 2.0, base_y - top_y + 2.0 * pad);
    cv.rect(cx - max_r - 2.0, top_y - pad, max_r + 2.0, base_y - top_y + 2.0 * pad, CUT_FACE);
    let mut x = cx - max_r - (base_y - top_y) - 2.0 * pad;
    while x < cx {
        cv.line(x, base_y + pad, x + (base_y - top_y) + 2.0 * pad, top_y - pad, HATCH, 0.8);
        x += 5.0;
    }
    cv.restore_clip(outer.clone());

    // Blind cavity: mouth chamfer, walls, and the shallow cone the punch nose leaves on the floor
    let cavity = |cv: &mut Canvas, width_mm: f64, y_mouth: f32, y_floor: f32, hex: bool| {
        let r = width_mm as f32 * scale / 2.0;
        let depth = (y_floor - y_mouth).abs();
        let dir = if y_floor > y_mouth { 1.0 } else { -1.0 };
        let ch = (r * 0.12).min(depth * 0.15);
        let cone = (r * 0.22).min(depth * 0.25);
        let side = |sign: f32| vec![(cx + sign * (r + ch), y_mouth), (cx + sign * r, y_mouth + dir * ch), (cx + sign * r, y_floor), (cx, y_floor + dir * cone)];
        let mut left = side(-1.0);
        left.push((cx, y_mouth));
        if let Some(p) = path_of(&left, true) {
            cv.fill_path(&p, BACKGROUND);
        }
        if let Some(p) = path_of(&side(-1.0), false) {
            cv.stroke_path(&p, OUTLINE, 1.0);
        }
        if hex {
            cv.line(cx - r / 2.0, y_mouth + dir * ch, cx - r / 2.0, y_floor + dir * cone / 2.0, OUTLINE.alpha(0.35), 0.8);
        }
        if let Some(p) = path_of(&side(1.0), false) {
            cv.stroke_path_pattern(&p, OUTLINE.alpha(0.5), 1.0, &[4.0, 3.0]);
        }
    };
    if let Some(hole) = st.through_hole_mm {
        let r = hole as f32 * scale / 2.0;
        cv.rect(cx - r, top_y, r, base_y - top_y, BACKGROUND);
        cv.line(cx - r, top_y, cx - r, base_y, OUTLINE, 1.0);
        if let Some(p) = path_of(&[(cx + r, top_y), (cx + r, base_y)], false) {
            cv.stroke_path_pattern(&p, OUTLINE.alpha(0.5), 1.0, &[4.0, 3.0]);
        }
    }
    for rc in &st.recesses {
        let hex = rc.shape == SectionShape::HEX;
        let width = if hex { rc.size_mm * 2.0 / 3f64.sqrt() } else { rc.size_mm };
        if rc.from_top {
            cavity(cv, width, top_y, y_at(st.height_mm() - rc.depth_mm), hex);
        } else {
            cavity(cv, width, base_y, y_at(rc.depth_mm), hex);
        }
    }

    // Hex faces seen across corners (unsectioned right half): edges at ±e/4 and chamfer arcs
    let saved = cv.save_clip();
    cv.clip_rect(cx, top_y - 4.0, max_r + 8.0, base_y - top_y + 8.0);
    for (j, s) in segs.iter().enumerate() {
        if s.shape != SectionShape::HEX && s.shape != SectionShape::TWELVE_POINT {
            continue;
        }
        let y0 = bottoms[j];
        let y1 = y0 - drawn_h[j];
        let r = half_width(s, true);
        let dip = (drawn_h[j] * 0.12).min(r * 0.15);
        if s.shape == SectionShape::TWELVE_POINT {
            for fr in [0.26, 0.71, 0.97] {
                cv.line(cx + r * fr, y1 + dip * 0.6, cx + r * fr, y0, FACE_LINE, 1.0);
            }
            continue;
        }
        for dx in [-r / 2.0, r / 2.0] {
            cv.line(cx + dx, y1 + dip, cx + dx, y0 - if j == 0 && chamfer_bottom { dip } else { 0.0 }, FACE_LINE, 1.0);
        }
        let faces = [(-r, -r / 2.0), (-r / 2.0, r / 2.0), (r / 2.0, r)];
        let arcs = |cv: &mut Canvas, y_edge: f32, dir: f32| {
            for (a, b) in faces {
                let d = if a == -r / 2.0 { dip } else { dip * 0.6 };
                let mut pb = PathBuilder::new();
                pb.move_to(cx + a, y_edge + dir * if a == -r { d } else { 0.0 });
                pb.quad_to(cx + (a + b) / 2.0, y_edge + dir * 2.0 * d, cx + b, y_edge + dir * if b == r { d } else { 0.0 });
                if let Some(p) = pb.finish() {
                    cv.stroke_path(&p, FACE_LINE, 1.0);
                }
            }
        };
        if j == segs.len() - 1 {
            arcs(cv, y1, 1.0);
        }
        if j == 0 && chamfer_bottom {
            arcs(cv, y0, -1.0);
        }
    }
    cv.restore_clip(saved);
    cv.stroke_path(&outline, OUTLINE, 1.2);
    if let Some(p) = path_of(&[(cx, top_y - 4.0), (cx, base_y + 4.0)], false) {
        cv.stroke_path_pattern(&p, CENTER_LINE.alpha(0.7), 0.8, &[8.0, 3.0, 2.0, 3.0]);
    }

    // Break symbol across the shortened segment
    if let Some(bi) = break_idx {
        let y_mid = bottoms[bi] - drawn_h[bi] / 2.0;
        let half = if st.in_die_mm > 0.0 && y_mid > y_at(st.in_die_mm) { column * 0.47 } else { half_width(&segs[bi], false) + 2.0 };
        cv.rect(cx - half, y_mid - 2.5, 2.0 * half, 5.0, BACKGROUND);
        for yy in [y_mid - 2.5, y_mid + 2.5] {
            let mut pts = vec![(cx - half, yy)];
            let mut x = cx - half;
            let mut up = true;
            while x < cx + half {
                x = (x + 4.0).min(cx + half);
                pts.push((x, yy + if up { -1.5 } else { 1.5 }));
                up = !up;
            }
            if let Some(p) = path_of(&pts, false) {
                cv.stroke_path(&p, OUTLINE.alpha(0.7), 0.8);
            }
        }
    }
}

/// A finished part drawn on its own with the same renderer (long shanks broken).
pub fn draw_part(cv: &mut Canvas, outline: &HeadingStation, text_px: f32) {
    let plan = HeadingPlan {
        slug_dia_mm: outline.max_width_mm(),
        slug_length_mm: outline.height_mm(),
        slug_volume_mm3: outline.volume_mm3(),
        stations: vec![outline.clone()],
        off_header_ops: Vec::new(),
        upset_blows: 1,
        notes: Vec::new(),
        route: HeaderRoute::MULTI_STATION,
        route_reason: String::new(),
        feasibility_issue: None,
    };
    draw(cv, &plan, text_px, false);
}
