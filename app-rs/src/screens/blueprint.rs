//! The part drawing on the Sizing tab: a 2D CAD blueprint per fastener family and a 3D orbit model.
//! Coordinates are in device pixels, as the original canvas drew them.

use crate::draw::{polygon_path, Align, Canvas, Font, Rgba, TextRun};
use crate::fmt::d;
use aerofast_engine::calculation::FastenerCalculationResult;
use aerofast_engine::FastenerType;
use tiny_skia::{PathBuilder, Transform};

const fn c(v: u32) -> Rgba {
    Rgba::argb(v)
}

struct Pal {
    fg: Rgba,
    cyan: Rgba,
    amber: Rgba,
    bright: bool,
}

impl Pal {
    fn head_fill(&self) -> Rgba {
        if self.bright { c(0xFFCBD5E1) } else { c(0xFF1E293B) }
    }
    fn shank_fill(&self) -> Rgba {
        if self.bright { c(0xFFF1F5F9) } else { c(0xFF0F172A) }
    }
    fn nut_fill(&self) -> Rgba {
        if self.bright { c(0xFFE2E8F0) } else { c(0xFF1E293B) }
    }
    fn blank_fill(&self) -> Rgba {
        if self.bright { c(0xFFFEF3C7) } else { c(0xFF451A03) }
    }
}

/// View state of the 2D blueprint (zoom, pan, angle, paper).
#[derive(Clone, Copy, Debug)]
pub struct View2d {
    pub scale: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub rotation: f32,
    pub bright: bool,
}

pub fn draw_2d(r: &FastenerCalculationResult, w: u32, h: u32, v: &View2d) -> Canvas {
    let mut cv = Canvas::new(w, h);
    let (wf, hf) = (w as f32, h as f32);
    let bright = v.bright;
    let paper = if bright { c(0xFFFFFFFF) } else { c(0xFF0B0F19) };
    let grid = if bright { c(0xFFE2E8F0) } else { c(0xFF1E293B) };
    let p = Pal {
        fg: if bright { c(0xFF0F172A) } else { c(0xFFF8FAFC) },
        cyan: if bright { c(0xFF0284C7) } else { c(0xFF22D3EE) },
        amber: if bright { c(0xFFD97706) } else { c(0xFFF59E0B) },
        bright,
    };
    let green = if bright { c(0xFF059669) } else { c(0xFF10B981) };
    cv.clear(paper);
    let mut x = 0.0;
    while x < wf {
        cv.line(x, 0.0, x, hf, grid, 1.0);
        x += 28.0;
    }
    let mut y = 0.0;
    while y < hf {
        cv.line(0.0, y, wf, y, grid, 1.0);
        y += 28.0;
    }
    cv.set_transform(Transform::from_translate(wf / 2.0 + v.pan_x, hf / 2.0 + v.pan_y).pre_scale(v.scale, v.scale).pre_rotate(v.rotation));

    cv.dashed_line(-280.0, 0.0, 280.0, 0.0, c(0xFF94A3B8), 1.5, 14.0, 8.0);
    use FastenerType as F;
    match r.fastener_type {
        F::SHCS | F::HEXALOBULAR_SCREW => shcs(&mut cv, &p),
        F::SOCKET_CSK => countersunk(&mut cv, &p),
        F::SOLID_RIVET | F::BLIND_RIVET => rivet(&mut cv, &p, r.fastener_type == F::BLIND_RIVET),
        F::SOCKET_BUTTON => button_head(&mut cv, &p),
        F::SOCKET_SET => set_screw(&mut cv, &p),
        F::FLANGE_BOLT | F::TTY_HEAD_BOLT => flange_bolt(&mut cv, &p),
        F::TWELVE_POINT => twelve_point(&mut cv, &p),
        F::CARRIAGE_BOLT => carriage(&mut cv, &p),
        F::T_BOLT => t_bolt(&mut cv, &p),
        F::EYE_BOLT => eye_bolt(&mut cv, &p),
        F::STUD | F::WHEEL_STUD => stud(&mut cv, &p),
        F::U_BOLT => u_bolt(&mut cv, &p),
        F::HEX_NUT | F::HEAVY_HEX_NUT | F::WELD_NUT | F::WHEEL_NUT | F::HI_LOK_COLLAR | F::NUTPLATE => hex_nut(&mut cv, &p),
        F::FLANGE_NUT => flange_nut(&mut cv, &p),
        F::NYLOC_NUT | F::METAL_LOCK_NUT | F::AERO_LOCK_NUT => nyloc_nut(&mut cv, &p),
        F::CASTLE_NUT => castle_nut(&mut cv, &p),
        F::ACORN_NUT => acorn_nut(&mut cv, &p),
        F::FLAT_WASHER => flat_washer(&mut cv, &p),
        F::SPRING_WASHER => spring_washer(&mut cv, &p),
        _ => hex_bolt(&mut cv, &p),
    }

    // Dimension callouts
    let title = format!("{} × {}mm | Sweet-Spot: Ø{}mm", r.thread_label, r.length_mm as i64, d(r.pitch_dia_sweet));
    cv.text_run(&TextRun::shape(&title, Font::MonoBold, 26.0), -180.0, -85.0, Align::Left, p.fg);
    let target = if r.is_internal_nut {
        format!("TAP DRILL: Ø{}mm", d(r.blank_target_dia))
    } else if r.fastener_type.is_washer() {
        format!("INNER BORE: Ø{}mm", d(r.nominal_dia_mm + 0.5))
    } else {
        format!("TARGET BLANK: Ø{}mm", d(r.blank_target_dia))
    };
    cv.text_run(&TextRun::shape(&target, Font::MonoBold, 26.0), 10.0, -50.0, Align::Left, p.amber);
    let tol = format!("GO Max: {} | NO-GO Min: {}", d(r.blank_upper_limit), d(r.blank_lower_limit));
    cv.text_run(&TextRun::shape(&tol, Font::MonoBold, 22.0), 10.0, 65.0, Align::Left, green);
    cv
}

fn fill_stroke_rect(cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32, fill: Rgba, stroke: Rgba, sw: f32) {
    cv.rect(x, y, w, h, fill);
    cv.stroke_rect(x, y, w, h, stroke, sw);
}

fn path_fill_stroke(cv: &mut Canvas, path: Option<tiny_skia::Path>, fill: Option<Rgba>, stroke: Rgba, sw: f32) {
    if let Some(pt) = path {
        if let Some(f) = fill {
            cv.fill_path(&pt, f);
        }
        cv.stroke_path(&pt, stroke, sw);
    }
}

fn thread_teeth(cv: &mut Canvas, start_x: f32, thread_px: f32, body_h: f32, p: &Pal) {
    fill_stroke_rect(cv, start_x, -body_h / 2.0, thread_px, body_h, p.blank_fill(), p.amber, 2.2);
    let mut tx = start_x + 4.0;
    while tx < start_x + thread_px - 4.0 {
        cv.line(tx, -body_h / 2.0, tx + 6.0, body_h / 2.0, p.amber.alpha(0.8), 1.6);
        tx += 10.0;
    }
    cv.polygon(&[(start_x + thread_px, -body_h / 2.0), (start_x + thread_px + 8.0, 0.0), (start_x + thread_px, body_h / 2.0)], p.amber);
}

fn hex_bolt(cv: &mut Canvas, p: &Pal) {
    let (sx, hw, hh, shank, thread, sh, bh) = (-180.0, 50.0, 80.0, 100.0, 160.0, 50.0, 40.0);
    fill_stroke_rect(cv, sx, -hh / 2.0, hw, hh, p.head_fill(), p.fg, 2.2);
    cv.line(sx, -hh / 4.0, sx + hw, -hh / 4.0, p.fg, 1.2);
    cv.line(sx, hh / 4.0, sx + hw, hh / 4.0, p.fg, 1.2);
    cv.line(sx + hw, -hh / 2.0 - 4.0, sx + hw, hh / 2.0 + 4.0, p.amber, 2.0);
    let shx = sx + hw;
    fill_stroke_rect(cv, shx, -sh / 2.0, shank, sh, p.shank_fill(), p.cyan, 2.0);
    thread_teeth(cv, shx + shank, thread, bh, p);
}

fn shcs(cv: &mut Canvas, p: &Pal) {
    let (sx, hw, hh, shank, thread, sh, bh) = (-180.0, 60.0, 85.0, 90.0, 160.0, 48.0, 38.0);
    fill_stroke_rect(cv, sx, -hh / 2.0, hw, hh, p.head_fill(), p.fg, 2.5);
    let (xw, xh) = (32.0, 42.0);
    path_fill_stroke(
        cv,
        polygon_path(&[(sx + 10.0, -xh / 2.0), (sx + 10.0 + xw, -xh / 2.0), (sx + 10.0 + xw + 8.0, 0.0), (sx + 10.0 + xw, xh / 2.0), (sx + 10.0, xh / 2.0)]),
        None,
        p.cyan,
        2.0,
    );
    let shx = sx + hw;
    fill_stroke_rect(cv, shx, -sh / 2.0, shank, sh, p.shank_fill(), p.cyan, 2.0);
    thread_teeth(cv, shx + shank, thread, bh, p);
}

fn countersunk(cv: &mut Canvas, p: &Pal) {
    let (sx, hw, top, body, thread) = (-180.0, 55.0, 90.0, 40.0, 230.0);
    path_fill_stroke(cv, polygon_path(&[(sx, -top / 2.0), (sx + hw, -body / 2.0), (sx + hw, body / 2.0), (sx, top / 2.0)]), Some(p.head_fill()), p.fg, 2.2);
    cv.line(sx + 8.0, -20.0, sx + 28.0, -20.0, p.cyan, 2.0);
    cv.line(sx + 8.0, 20.0, sx + 28.0, 20.0, p.cyan, 2.0);
    cv.line(sx + 28.0, -20.0, sx + 28.0, 20.0, p.cyan, 2.0);
    thread_teeth(cv, sx + hw, thread, body, p);
}

fn dome(sx: f32, hw: f32, hh: f32, sh: f32) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(sx + hw, -sh / 2.0);
    pb.line_to(sx + hw, -hh / 2.0);
    pb.cubic_to(sx, -hh / 2.0, sx, hh / 2.0, sx + hw, hh / 2.0);
    pb.line_to(sx + hw, sh / 2.0);
    pb.close();
    pb.finish()
}

fn button_head(cv: &mut Canvas, p: &Pal) {
    let (sx, hw, hh, shank, thread, sh) = (-180.0, 50.0, 80.0, 90.0, 160.0, 46.0);
    path_fill_stroke(cv, dome(sx, hw, hh, sh), Some(p.head_fill()), p.fg, 2.2);
    cv.stroke_rect(sx + 12.0, -16.0, 24.0, 32.0, p.cyan, 1.8);
    let shx = sx + hw;
    fill_stroke_rect(cv, shx, -sh / 2.0, shank, sh, p.shank_fill(), p.cyan, 2.0);
    thread_teeth(cv, shx + shank, thread, sh - 6.0, p);
}

fn rivet(cv: &mut Canvas, p: &Pal, blind: bool) {
    let (sx, hw, hh, shank, sh) = (-180.0, 40.0, 88.0, 250.0, 44.0);
    path_fill_stroke(cv, dome(sx, hw, hh, sh), Some(p.head_fill()), p.fg, 2.2);
    let shx = sx + hw;
    fill_stroke_rect(cv, shx, -sh / 2.0, shank, sh, p.shank_fill(), p.cyan, 2.0);
    if blind {
        cv.line(sx + 6.0, 0.0, shx + shank + 40.0, 0.0, p.amber, 6.0);
    }
}

fn set_screw(cv: &mut Canvas, p: &Pal) {
    let (sx, thread, body) = (-140.0, 260.0, 42.0);
    cv.stroke_rect(sx, -16.0, 35.0, 32.0, p.cyan, 2.0);
    thread_teeth(cv, sx, thread, body, p);
    cv.polygon(&[(sx + thread, -body / 2.0), (sx + thread + 12.0, -body / 4.0), (sx + thread + 12.0, body / 4.0), (sx + thread, body / 2.0)], p.amber);
}

fn flange_bolt(cv: &mut Canvas, p: &Pal) {
    let (sx, hw, hh, fw, fh, shank, thread, sh) = (-190.0, 42.0, 70.0, 16.0, 100.0, 80.0, 160.0, 48.0);
    fill_stroke_rect(cv, sx, -hh / 2.0, hw, hh, p.head_fill(), p.fg, 2.2);
    let fx = sx + hw;
    path_fill_stroke(cv, polygon_path(&[(fx, -hh / 2.0), (fx + fw, -fh / 2.0), (fx + fw, fh / 2.0), (fx, hh / 2.0)]), Some(p.amber), p.fg, 2.0);
    let shx = fx + fw;
    fill_stroke_rect(cv, shx, -sh / 2.0, shank, sh, p.shank_fill(), p.cyan, 2.0);
    thread_teeth(cv, shx + shank, thread, sh - 6.0, p);
}

fn twelve_point(cv: &mut Canvas, p: &Pal) {
    let (sx, hw, hh, fw, fh, shank, thread, sh) = (-180.0, 50.0, 75.0, 14.0, 95.0, 80.0, 160.0, 48.0);
    fill_stroke_rect(cv, sx, -hh / 2.0, hw, hh, p.head_fill(), p.fg, 2.2);
    for i in 1..=4 {
        let yy = -hh / 2.0 + i as f32 * (hh / 5.0);
        cv.line(sx, yy, sx + hw, yy, p.cyan, 1.2);
    }
    cv.rect(sx + hw, -fh / 2.0, fw, fh, p.amber);
    let shx = sx + hw + fw;
    cv.stroke_rect(shx, -sh / 2.0, shank, sh, p.cyan, 2.0);
    thread_teeth(cv, shx + shank, thread, sh - 6.0, p);
}

fn carriage(cv: &mut Canvas, p: &Pal) {
    let (sx, hw, hh, qw, qh, shank, thread, sh) = (-180.0, 35.0, 90.0, 25.0, 50.0, 70.0, 160.0, 48.0);
    let mut pb = PathBuilder::new();
    pb.move_to(sx + hw, -hh / 2.0);
    pb.cubic_to(sx - 15.0, -hh / 2.0, sx - 15.0, hh / 2.0, sx + hw, hh / 2.0);
    pb.close();
    path_fill_stroke(cv, pb.finish(), Some(p.head_fill()), p.fg, 2.2);
    let qx = sx + hw;
    fill_stroke_rect(cv, qx, -qh / 2.0, qw, qh, p.amber, p.fg, 2.0);
    let shx = qx + qw;
    cv.stroke_rect(shx, -sh / 2.0, shank, sh, p.cyan, 2.0);
    thread_teeth(cv, shx + shank, thread, sh - 6.0, p);
}

fn t_bolt(cv: &mut Canvas, p: &Pal) {
    let (sx, hw, hh, shank, thread, sh) = (-180.0, 30.0, 110.0, 80.0, 170.0, 48.0);
    fill_stroke_rect(cv, sx, -hh / 2.0, hw, hh, p.head_fill(), p.fg, 2.2);
    let shx = sx + hw;
    cv.stroke_rect(shx, -sh / 2.0, shank, sh, p.cyan, 2.0);
    thread_teeth(cv, shx + shank, thread, sh - 6.0, p);
}

fn eye_bolt(cv: &mut Canvas, p: &Pal) {
    let (sx, er, hr, sw, shh, thread, th) = (-160.0, 45.0, 22.0, 18.0, 55.0, 200.0, 44.0);
    cv.circle(sx + er, 0.0, er, p.head_fill());
    cv.stroke_circle(sx + er, 0.0, er, p.fg, 2.5);
    cv.circle(sx + er, 0.0, hr, if p.bright { c(0xFFFFFFFF) } else { c(0xFF0B0F19) });
    cv.stroke_circle(sx + er, 0.0, hr, p.cyan, 2.0);
    let shx = sx + er * 2.0;
    cv.rect(shx, -shh / 2.0, sw, shh, p.amber);
    thread_teeth(cv, shx + sw, thread, th, p);
}

fn stud(cv: &mut Canvas, p: &Pal) {
    let (sx, tap, mid, nut, body) = (-160.0, 80.0, 80.0, 140.0, 44.0);
    thread_teeth(cv, sx, tap, body, p);
    let shx = sx + tap;
    fill_stroke_rect(cv, shx, -body / 2.0, mid, body, p.shank_fill(), p.cyan, 2.0);
    thread_teeth(cv, shx + mid, nut, body, p);
}

fn u_bolt(cv: &mut Canvas, p: &Pal) {
    let (ur, leg, thread, rod) = (45.0, 160.0, 80.0, 16.0);
    let mut pb = PathBuilder::new();
    pb.move_to(-ur, 40.0);
    pb.line_to(-ur, -40.0);
    pb.cubic_to(-ur, -40.0 - ur, ur, -40.0 - ur, ur, -40.0);
    pb.line_to(ur, 40.0);
    if let Some(pt) = pb.finish() {
        cv.stroke_path(&pt, p.cyan, rod);
    }
    cv.rect(-ur - rod / 2.0, leg - thread, rod, thread, p.amber);
    cv.rect(ur - rod / 2.0, leg - thread, rod, thread, p.amber);
}

fn hex_nut(cv: &mut Canvas, p: &Pal) {
    let (nw, nh, bore) = (100.0, 85.0, 46.0);
    let nx = -nw / 2.0;
    fill_stroke_rect(cv, nx, -nh / 2.0, nw, nh, p.nut_fill(), p.cyan, 2.2);
    cv.line(nx, -nh / 3.0, nx + nw, -nh / 3.0, p.cyan, 1.2);
    cv.line(nx, nh / 3.0, nx + nw, nh / 3.0, p.cyan, 1.2);
    fill_stroke_rect(cv, nx, -bore / 2.0, nw, bore, p.blank_fill(), p.amber, 2.0);
    let mut tx = nx + 8.0;
    while tx < nx + nw - 8.0 {
        cv.line(tx, -bore / 2.0, tx + 6.0, bore / 2.0, p.amber, 1.5);
        tx += 12.0;
    }
}

fn flange_nut(cv: &mut Canvas, p: &Pal) {
    let (nw, nh, fw, fh, bore) = (90.0, 75.0, 120.0, 14.0, 44.0);
    let nx = -nw / 2.0;
    fill_stroke_rect(cv, nx, -nh / 2.0, nw, nh, p.nut_fill(), p.cyan, 2.2);
    cv.rect(-fw / 2.0, nh / 2.0 - fh, fw, fh, p.amber);
    cv.stroke_rect(-fw / 2.0 + 10.0, -bore / 2.0, fw - 20.0, bore, p.amber, 1.8);
}

fn nyloc_nut(cv: &mut Canvas, p: &Pal) {
    let (nw, nh, cw, ch, bore) = (100.0, 75.0, 70.0, 22.0, 46.0);
    let nx = -nw / 2.0;
    fill_stroke_rect(cv, nx, -nh / 2.0, nw, nh, p.nut_fill(), p.cyan, 2.2);
    fill_stroke_rect(cv, -cw / 2.0, -nh / 2.0 - ch, cw, ch, c(0xFF0284C7), p.fg, 1.8);
    cv.stroke_rect(nx, -bore / 2.0, nw, bore, p.amber, 1.8);
}

fn castle_nut(cv: &mut Canvas, p: &Pal) {
    let (nw, nh, ch, bore) = (100.0, 70.0, 25.0, 44.0);
    let nx = -nw / 2.0;
    fill_stroke_rect(cv, nx, -nh / 2.0, nw, nh, p.nut_fill(), p.cyan, 2.2);
    for i in 0..3 {
        cv.rect(nx + 10.0 + i as f32 * 30.0, -nh / 2.0 - ch, 18.0, ch, p.amber);
    }
    cv.stroke_rect(nx, -bore / 2.0, nw, bore, p.amber, 1.8);
}

fn acorn_nut(cv: &mut Canvas, p: &Pal) {
    let (nw, nh, dr, bore) = (95.0, 65.0, 45.0, 42.0);
    let nx = -nw / 2.0;
    fill_stroke_rect(cv, nx, -nh / 2.0, nw, nh, p.nut_fill(), p.cyan, 2.2);
    let mut pb = PathBuilder::new();
    pb.move_to(-dr, -nh / 2.0);
    pb.cubic_to(-dr, -nh / 2.0 - dr, dr, -nh / 2.0 - dr, dr, -nh / 2.0);
    pb.close();
    path_fill_stroke(cv, pb.finish(), Some(p.amber), p.fg, 2.0);
    cv.stroke_rect(nx, -bore / 2.0, nw, bore, p.amber, 1.8);
}

fn flat_washer(cv: &mut Canvas, p: &Pal) {
    let (outer, inner, t) = (120.0, 50.0, 28.0);
    let wx = -t / 2.0;
    fill_stroke_rect(cv, wx, -outer / 2.0, t, (outer - inner) / 2.0, p.head_fill(), p.cyan, 2.2);
    fill_stroke_rect(cv, wx, inner / 2.0, t, (outer - inner) / 2.0, p.head_fill(), p.cyan, 2.2);
    cv.line(-60.0, 0.0, 60.0, 0.0, p.amber, 1.5);
}

fn spring_washer(cv: &mut Canvas, p: &Pal) {
    let (outer, inner, t) = (110.0, 48.0, 32.0);
    let wx = -t / 2.0;
    cv.rect(wx - 6.0, -outer / 2.0, t, (outer - inner) / 2.0, p.amber);
    cv.rect(wx + 6.0, inner / 2.0, t, (outer - inner) / 2.0, p.cyan);
}

/// The 3D model: hex head prism, cylinder shank and the thread helix, with perspective and simple lighting.
pub fn draw_3d(r: &FastenerCalculationResult, w: u32, h: u32, rot_x: f32, rot_y: f32, scale_factor: f32) -> Canvas {
    let mut cv = Canvas::new(w, h);
    cv.clear(c(0xFF0F172A));
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let (rx, ry) = ((rot_x as f64).to_radians(), (rot_y as f64).to_radians());
    let project = |x: f32, y: f32, z: f32| -> (f32, f32) {
        let (x, y, z) = (x as f64, y as f64, z as f64);
        let x1 = x * ry.cos() + z * ry.sin();
        let z1 = -x * ry.sin() + z * ry.cos();
        let y2 = y * rx.cos() - z1 * rx.sin();
        let z2 = y * rx.sin() + z1 * rx.cos();
        let s = (400.0 / (400.0 + z2 + 350.0)) as f32 * scale_factor;
        (cx + (x1 as f32) * s, cy + (y2 as f32) * s)
    };
    let d = (r.nominal_dia_mm * 4.5) as f32;
    let l = ((r.length_mm * 1.8) as f32).clamp(80.0, 220.0);
    let head_w = d * 1.6;
    let head_h = d * 0.7;
    let head_cz = -l / 2.0 - head_h / 2.0;
    let hex_r = head_w / 2.0;
    let rgb = |r: f32, g: f32, b: f32| Rgba((r.clamp(0.0, 1.0) * 255.0) as u8, (g.clamp(0.0, 1.0) * 255.0) as u8, (b.clamp(0.0, 1.0) * 255.0) as u8, 255);
    for s in 0..6 {
        let a1 = (s as f64 * 60.0).to_radians();
        let a2 = ((s + 1) as f64 * 60.0).to_radians();
        let (x1, y1) = ((hex_r as f64 * a1.cos()) as f32, (hex_r as f64 * a1.sin()) as f32);
        let (x2, y2) = ((hex_r as f64 * a2.cos()) as f32, (hex_r as f64 * a2.sin()) as f32);
        let (zf, zb) = (head_cz + head_h / 2.0, head_cz - head_h / 2.0);
        let pts = [project(x1, y1, zb), project(x2, y2, zb), project(x2, y2, zf), project(x1, y1, zf)];
        let ny = (a1.sin() + a2.sin()) / 2.0;
        let li = (0.3 + 0.7 * ny.max(0.0)) as f32;
        if let Some(pt) = polygon_path(&pts) {
            cv.fill_path(&pt, rgb(0.2 + 0.6 * li, 0.5 + 0.4 * li, 0.8 + 0.2 * li));
            cv.stroke_path(&pt, c(0xFF38BDF8), 1.5);
        }
    }
    let shank_r = d / 2.0;
    let steps = 16;
    for k in 0..steps {
        let a1 = (k as f64 * (360.0 / steps as f64)).to_radians();
        let a2 = ((k + 1) as f64 * (360.0 / steps as f64)).to_radians();
        let (x1, y1) = ((shank_r as f64 * a1.cos()) as f32, (shank_r as f64 * a1.sin()) as f32);
        let (x2, y2) = ((shank_r as f64 * a2.cos()) as f32, (shank_r as f64 * a2.sin()) as f32);
        let pts = [project(x1, y1, -l / 2.0), project(x2, y2, -l / 2.0), project(x2, y2, l / 2.0), project(x1, y1, l / 2.0)];
        let ny = (a1.sin() + a2.sin()) / 2.0;
        let li = (0.2 + 0.8 * ny.max(0.0)) as f32;
        if let Some(pt) = polygon_path(&pts) {
            cv.fill_path(&pt, rgb(0.15 + 0.4 * li, 0.35 + 0.5 * li, 0.65 + 0.3 * li));
            cv.stroke_path(&pt, c(0xFF0EA5E9).alpha(0.5), 1.0);
        }
    }
    let pitch_px = ((r.pitch_mm * 6.0) as f32).clamp(12.0, 35.0);
    let thread_px = ((r.thread_length_mm * 1.8) as f32).clamp(40.0, l);
    let mut tz = l / 2.0 - thread_px;
    while tz < l / 2.0 {
        let mut pb = PathBuilder::new();
        for step in 0..=16 {
            let a = (step as f64 * 22.5).to_radians();
            let (px, py) = project(((shank_r + 2.0) as f64 * a.cos()) as f32, ((shank_r + 2.0) as f64 * a.sin()) as f32, tz + (step as f32 / 16.0) * pitch_px);
            if step == 0 {
                pb.move_to(px, py);
            } else {
                pb.line_to(px, py);
            }
        }
        if let Some(pt) = pb.finish() {
            cv.stroke_path(&pt, c(0xFFF59E0B), 2.5);
        }
        tz += pitch_px;
    }
    cv
}
