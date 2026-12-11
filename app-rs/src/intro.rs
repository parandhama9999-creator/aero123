//! Opening sequence: a wire slug is cut, its head is upset by the punch, the round head is trimmed to a hex (the
//! cheese flies off), the thread is rolled, and the finished bolt is dimensioned before the name appears. The author
//! credit lights up as a neon sign. Tap anywhere to skip.

use crate::draw::{ease, seg, Align, Canvas, Fill, Font, Rgba, TextRun};

const NIGHT: Rgba = Rgba::argb(0xFF070B14);
const NIGHT_EDGE: Rgba = Rgba::argb(0xFF0E1A2E);
const GRID: Rgba = Rgba::argb(0xFF3FA9FF);
const STEEL_DARK: Rgba = Rgba::argb(0xFF5A6677);
const STEEL_MID: Rgba = Rgba::argb(0xFF9AA8BA);
const STEEL_LIGHT: Rgba = Rgba::argb(0xFFEAF0F7);
const MOLTEN: Rgba = Rgba::argb(0xFFFF7A1A);
const SPARK: Rgba = Rgba::argb(0xFFFFD27A);
const NEON_CORE: Rgba = Rgba::argb(0xFFF2FEFF);
const NEON_GLOW: Rgba = Rgba::argb(0xFF00E5FF);
const NEON_PINK: Rgba = Rgba::argb(0xFFFF2BD6);

pub const AUTHOR: &str = "Parandama Pathipati";
/// The forging animation, then a pause long enough to read the name and see the credit glow, then the fade.
pub const FORGE_MS: f32 = 3400.0;
pub const HOLD_MS: f32 = 1500.0;
pub const FADE_MS: f32 = 380.0;
pub const TOTAL_MS: f32 = FORGE_MS + HOLD_MS + FADE_MS;
/// The neon sign lights over its own 1.3 s, starting when the forge animation reaches 88 %.
const NEON_START: f32 = 0.88;
const NEON_MS: f32 = 1300.0;

/// M10 × 1.5 × 60 hex bolt in drawing units of u (u = 1/10 of the short screen side, d = 0.8u = 10 mm):
/// head height k = 0.64d, width across corners e = 1.85d, thread length b = 2d + 6 = 26 mm, 15 % trim allowance.
struct Layout {
    u: f32,
    d: f32,
    cy_start: f32,
    cy_end: f32,
    title_top: f32,
    shank_len: f32,
    k_head: f32,
    head_h: f32,
    head_stock: f32,
    thread_len: f32,
    pitch: f32,
    dim_gap: f32,
}

impl Layout {
    fn of(w: f32, h: f32, text_block: f32) -> Layout {
        let u = w.min(h) / 10.0;
        let head_half = 0.74 * u;
        let below_axis = head_half + 0.7 * u + 0.8 * u;
        // Bolt, dimension and text block centred together on the screen
        let cy_end = h / 2.0 - (below_axis + text_block - head_half) / 2.0;
        let d = 0.8 * u;
        let mm = d / 10.0;
        let head_h = 18.5 * mm;
        let k_head = 6.4 * mm;
        Layout {
            u,
            d,
            cy_start: cy_end + h * 0.07,
            cy_end,
            title_top: cy_end + below_axis,
            shank_len: 60.0 * mm,
            k_head,
            head_h,
            // Hex volume 0.65·e²·k over the wire section 0.785·d²
            head_stock: k_head * 0.65 * head_h * head_h / (0.785 * d * d) * 1.15,
            thread_len: 26.0 * mm,
            pitch: 1.5 * mm,
            dim_gap: 0.7 * u,
        }
    }
}

/// A neon tube switching on: two short drop-outs while it strikes, then steady. x runs 0 → 1 as the letter lights.
fn neon_flicker(x: f32) -> f32 {
    match x {
        x if x <= 0.0 => 0.0,
        x if x < 0.18 => 1.0,
        x if x < 0.32 => 0.15,
        x if x < 0.50 => 1.0,
        x if x < 0.60 => 0.3,
        _ => 1.0,
    }
}

/// The intro at `elapsed_ms`, drawn at w × h pixels with `density` pixels per dp.
pub fn frame(w: u32, h: u32, density: f32, elapsed_ms: f32) -> Canvas {
    let mut c = Canvas::new(w, h);
    let (wf, hf) = (w as f32, h as f32);
    let t = (elapsed_ms / FORGE_MS).clamp(0.0, 1.0);
    let dp = density;
    let g = Layout::of(wf, hf, 150.0 * dp);

    c.rect(0.0, 0.0, wf, hf, Fill::Radial { center: (wf / 2.0, hf / 2.0), radius: wf.max(hf) / 2.0, colors: vec![NIGHT_EDGE, NIGHT] });
    draw_forge(&mut c, t, &g);

    // Title block
    let logo_in = ease(seg(t, 0.80, 0.97));
    let credit_in = ease(seg(t, 0.88, 1.0));
    let sp = dp;
    let mut y = g.title_top;
    if logo_in > 0.0 {
        let title = TextRun::shape("AEROFAST PRO", Font::MonoBold, 30.0 * sp);
        let spacing = (2.0 + 10.0 * (1.0 - logo_in)) * sp;
        let n = title.len().max(1);
        let total = title.width + spacing * (n as f32 - 1.0);
        y += title.ascent;
        for i in 0..title.len() {
            let x = wf / 2.0 - total / 2.0 + spacing * i as f32;
            c.text_glyph(&title, i, x, y, Align::Left, STEEL_LIGHT.alpha(logo_in));
        }
        y += title.descent + 6.0 * dp;
        let tag = TextRun::shape("From wire to bolt — every number checked.", Font::Mono, 13.0 * sp);
        let scale = ((wf - 48.0 * dp) / tag.width).min(1.0);
        let tag = if scale < 1.0 { TextRun::shape("From wire to bolt — every number checked.", Font::Mono, 13.0 * sp * scale) } else { tag };
        y += tag.ascent;
        c.text_run(&tag, wf / 2.0, y, Align::Center, STEEL_MID.alpha(logo_in));
        y += tag.descent + 10.0 * dp;
        let std = TextRun::shape("ISO · ASME · SAE · AMS · NAS", Font::MonoBold, 11.0 * sp);
        y += std.ascent;
        c.text_run(&std, wf / 2.0, y, Align::Center, MOLTEN.alpha(logo_in));
        y += std.descent + 18.0 * dp;
        c.rect(wf / 2.0 - 24.0 * dp, y, 48.0 * dp, 1.0 * dp, STEEL_DARK.alpha(logo_in * credit_in));
        y += 1.0 * dp + 12.0 * dp;
        if t >= NEON_START {
            let neon_ms = elapsed_ms - NEON_START * FORGE_MS;
            neon_credit(&mut c, &format!("by {AUTHOR}"), wf / 2.0, y, dp, neon_ms, logo_in);
        }
    }
    let skip = TextRun::shape("tap to skip", Font::Mono, 10.0 * sp);
    c.text_run(&skip, wf / 2.0, hf - 36.0 * dp - skip.descent, Align::Center, STEEL_DARK.alpha(1.0 - logo_in));

    // Fade out at the end
    let fade_start = FORGE_MS + HOLD_MS;
    if elapsed_ms > fade_start {
        let a = 1.0 - seg(elapsed_ms, fade_start, TOTAL_MS);
        let data = c.pixmap.data_mut();
        for px in data.chunks_exact_mut(4) {
            for v in px.iter_mut() {
                *v = (*v as f32 * a) as u8;
            }
        }
    }
    c
}

/// The author credit as a neon sign: bold script letters strike one after another from left to right, each flickering
/// on like a tube, glowing from cyan to magenta along the name, then pulsing gently. Three layers: a wide halo, a
/// tight glow and the bright core.
fn neon_credit(c: &mut Canvas, text: &str, cx: f32, top: f32, dp: f32, ms: f32, opacity: f32) {
    let appear = (ms / NEON_MS).clamp(0.0, 1.0);
    // Pulse 0.7 → 1 → 0.7 every 1.8 s, eased
    let phase = (ms / 900.0).max(0.0);
    let k = phase.fract();
    let k = if (phase as i64) % 2 == 0 { k } else { 1.0 - k };
    let pulse = 0.7 + 0.3 * (k * k * (3.0 - 2.0 * k));
    let run = TextRun::shape(text, Font::Script, 24.0 * dp);
    let n = run.len().max(1);
    let lit: Vec<f32> = (0..run.len())
        .map(|i| {
            let s = 0.6 * i as f32 / n as f32;
            neon_flicker(seg(appear, s, s + 0.4))
        })
        .collect();
    let tint: Vec<Rgba> = (0..run.len()).map(|i| NEON_GLOW.lerp(NEON_PINK, if n > 1 { i as f32 / (n - 1) as f32 } else { 0.0 })).collect();

    let pad = (16.0 * dp) as u32;
    let lw = run.width.ceil() as u32 + 2 * pad;
    let lh = (run.ascent + run.descent).ceil() as u32 + 2 * pad;
    let base = pad as f32 + run.ascent;
    let layer = |blur: f32, alpha: &dyn Fn(usize) -> f32, color: &dyn Fn(usize) -> Rgba| {
        let mut l = Canvas::new(lw, lh);
        for i in 0..run.len() {
            c_glyph(&mut l, &run, i, pad as f32, base, color(i).alpha(alpha(i)));
        }
        l.blur((blur / 2.0).round() as u32);
        l
    };
    let x = (cx - lw as f32 / 2.0).round() as i32;
    let y = top.round() as i32 - pad as i32;
    // Wide halo and tight glow: the letter shapes blurred, in the letter's tint
    let halo = layer(14.0 * dp, &|i| lit[i] * pulse, &|i| tint[i]);
    c.draw_canvas(&halo, x, y, opacity);
    let glow = layer(5.0 * dp, &|i| lit[i] * pulse, &|i| tint[i]);
    c.draw_canvas(&glow, x, y, opacity * 0.85);
    let tint_core = layer(0.0, &|i| 0.85 * lit[i] * pulse, &|i| tint[i]);
    c.draw_canvas(&tint_core, x, y, opacity);
    // Bright tube core with a thin white bloom
    let bloom = layer(1.5 * dp, &|i| 0.9 * lit[i] * pulse, &|_| Rgba::WHITE);
    c.draw_canvas(&bloom, x, y, opacity);
    let core = layer(0.0, &|i| lit[i], &|_| NEON_CORE);
    c.draw_canvas(&core, x, y, opacity);
}

fn c_glyph(l: &mut Canvas, run: &TextRun, i: usize, x: f32, y: f32, color: Rgba) {
    if color.3 > 0 {
        l.text_glyph(run, i, x, y, Align::Left, color);
    }
}

fn draw_forge(c: &mut Canvas, t: f32, g: &Layout) {
    let (w, h) = (c.width(), c.height());
    let (u, d) = (g.u, g.d);

    // Blueprint grid drifts slowly
    let step = u * 0.75;
    let drift = (t * step) % step;
    let mut gx = -drift;
    while gx < w {
        c.line(gx, 0.0, gx, h, GRID.alpha(0.06), 1.0);
        gx += step;
    }
    let mut gy = -drift;
    while gy < h {
        c.line(0.0, gy, w, gy, GRID.alpha(0.06), 1.0);
        gy += step;
    }

    // Bolt (side view, head on the left) rises slightly at the end to sit above the name
    let cy = g.cy_start + (g.cy_end - g.cy_start) * ease(seg(t, 0.78, 0.95));
    let total_finished = g.k_head + g.shank_len;
    let head_left_final = (w - total_finished) / 2.0;

    let slide = ease(seg(t, 0.0, 0.16));
    let upset = ease(seg(t, 0.18, 0.36));
    let trim = ease(seg(t, 0.38, 0.52));
    let roll = seg(t, 0.55, 0.76);

    let preform_h = g.head_h * 1.12;
    let head_len = g.head_stock + (g.k_head - g.head_stock) * upset;
    let head_height = d + (preform_h - d) * upset + (g.head_h - preform_h) * trim;
    let shank_right = head_left_final + total_finished;
    let head_right = shank_right - g.shank_len;
    let head_left = head_right - head_len;
    let off_x = (1.0 - slide) * -(shank_right + u);

    let steel = Fill::vertical(cy - head_height / 2.0, cy + head_height / 2.0, &[STEEL_DARK, STEEL_LIGHT, STEEL_MID, STEEL_DARK]);
    let shank_fill = Fill::vertical(cy - d / 2.0, cy + d / 2.0, &[STEEL_DARK, STEEL_LIGHT, STEEL_MID, STEEL_DARK]);

    // Punch strikes from the left during the upset
    if (0.14..=0.42).contains(&t) {
        let strike = if t < 0.30 { ease(seg(t, 0.14, 0.30)) } else { 1.0 - seg(t, 0.32, 0.42) };
        let punch_right = head_left - (1.0 - strike) * 1.2 * u + off_x;
        c.round_rect(
            punch_right - 1.6 * u,
            cy - 1.4 * u,
            1.6 * u,
            2.8 * u,
            6.0,
            Fill::horizontal(punch_right - 1.6 * u, punch_right, &[STEEL_DARK.alpha(0.3), STEEL_MID]),
        );
    }

    // Shank, drawn from under the head so the uncut slug reads as one piece; the end is chamfered once rolled
    let chamfer = if roll > 0.0 { 0.1 * d } else { 0.0 };
    let shank = crate::draw::polygon_path(&[
        (head_left + off_x + 2.0, cy - d / 2.0),
        (shank_right + off_x - chamfer, cy - d / 2.0),
        (shank_right + off_x, cy - d / 2.0 + chamfer),
        (shank_right + off_x, cy + d / 2.0 - chamfer),
        (shank_right + off_x - chamfer, cy + d / 2.0),
        (head_left + off_x + 2.0, cy + d / 2.0),
    ]);
    if let Some(s) = &shank {
        c.fill_path(s, shank_fill);
    }

    // Head: round preform, then trimmed hex (side view across corners shows three faces)
    let roundness = (1.0 - trim) * head_height * 0.3;
    c.round_rect(head_left + off_x, cy - head_height / 2.0, head_len, head_height, roundness + 3.0, steel);
    if trim > 0.0 {
        let facet = STEEL_DARK.alpha(0.8 * trim);
        c.line(head_left + off_x, cy - head_height / 4.0, head_right + off_x, cy - head_height / 4.0, facet, 2.0);
        c.line(head_left + off_x, cy + head_height / 4.0, head_right + off_x, cy + head_height / 4.0, facet, 2.0);
        // Trim cheese flying off
        if trim < 1.0 {
            let cx = (head_left + head_right) / 2.0 + off_x;
            for i in 0..16 {
                let ang = i as f32 * (std::f32::consts::TAU / 16.0) + 0.2;
                let r = head_height / 2.0 + trim * 2.4 * u;
                c.circle(cx + ang.cos() * r, cy + ang.sin() * r, 3.0 + 3.0 * (i % 3) as f32, STEEL_MID.alpha(1.0 - trim));
            }
        }
    }

    // Impact flash and sparks when the punch lands
    let flash = 1.0 - seg(t, 0.30, 0.40);
    if (0.29..=0.40).contains(&t) {
        let (fx, fy) = (head_left + off_x, cy);
        let r = 2.2 * u * (1.2 - flash);
        c.circle(fx, fy, 2.2 * u, Fill::Radial { center: (fx, fy), radius: r, colors: vec![SPARK.alpha(0.9 * flash), Rgba::TRANSPARENT] });
        for i in 0..12 {
            let ang = std::f32::consts::PI * (0.55 + i as f32 / 11.0 * 0.9);
            let r = (1.0 - flash) * 2.8 * u;
            c.line(fx, fy, fx + ang.cos() * r, fy + ang.sin() * r, MOLTEN.alpha(flash), 3.0);
        }
    }

    // Thread rolling: dies sweep along the thread length (b = 26 mm) and leave crests at the 1.5 mm pitch
    if roll > 0.0 {
        let thread_start = shank_right - g.thread_len;
        let rolled_to = thread_start + g.thread_len * roll;
        if let Some(s) = &shank {
            c.clip_path(s);
            c.clip_rect(thread_start, cy - d, rolled_to - thread_start, 2.0 * d);
            let mut x = thread_start;
            while x < shank_right {
                c.line(x, cy - d / 2.0, x + g.pitch * 0.6, cy + d / 2.0, STEEL_DARK, 1.8);
                x += g.pitch;
            }
            c.line(thread_start, cy - d / 2.0 + 1.5, shank_right, cy - d / 2.0 + 1.5, STEEL_LIGHT.alpha(0.5), 1.5);
            c.clear_clip();
        }
        if roll < 1.0 {
            let die_w = 0.9 * u;
            let die_h = 0.55 * u;
            c.round_rect(rolled_to - die_w / 2.0, cy - d / 2.0 - die_h, die_w, die_h, 4.0, STEEL_MID);
            c.round_rect(rolled_to - die_w / 2.0, cy + d / 2.0, die_w, die_h, 4.0, STEEL_MID);
            c.circle(rolled_to, cy, d * 0.9, MOLTEN.alpha(0.35));
        }
    }

    // Length dimension under the finished bolt (under-head length, arrows at both ends), label sized to fit
    let dim = ease(seg(t, 0.74, 0.88));
    if dim > 0.0 {
        let y = cy + g.head_h / 2.0 + g.dim_gap;
        let x1 = head_right;
        let x2 = head_right + g.shank_len * dim;
        let col = GRID.alpha(0.85);
        let a = 0.22 * u;
        c.line(x1, cy + d / 2.0 + 6.0, x1, y + 10.0, col, 1.5);
        c.line(x1, y, x2, y, col, 2.0);
        c.polygon(&[(x1, y), (x1 + a, y - a / 2.0), (x1 + a, y + a / 2.0)], col);
        c.polygon(&[(x2, y), (x2 - a, y - a / 2.0), (x2 - a, y + a / 2.0)], col);
        if dim >= 1.0 {
            c.line(x2, cy + d / 2.0 + 6.0, x2, y + 10.0, col, 1.5);
        }
        let label = "M10 × 1.5 × 60   6g   10.9";
        let mut size = 0.36 * u;
        let run = TextRun::shape(label, Font::Mono, size);
        let fit = (g.shank_len - 4.0 * a) / run.width;
        if fit < 1.0 {
            size *= fit;
        }
        let run = TextRun::shape(label, Font::Mono, size);
        c.text_run(&run, head_right + g.shank_len / 2.0, y - 0.18 * u, Align::Center, Rgba(0x3F, 0xA9, 0xFF, (255.0 * dim) as u8));
    }

    // Soft glow behind the finished bolt
    let glow = seg(t, 0.76, 1.0);
    if glow > 0.0 {
        let (gx, gy) = (head_left_final + total_finished / 2.0, cy);
        let r = total_finished * 0.7;
        c.circle(gx, gy, r, Fill::Radial { center: (gx, gy), radius: r, colors: vec![MOLTEN.alpha(0.10 * glow), Rgba::TRANSPARENT] });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_phase_draws() {
        for ms in [0.0, 700.0, 1200.0, 1600.0, 2200.0, 3000.0, 3400.0, 4300.0, 5100.0] {
            let c = frame(360, 640, 1.0, ms);
            assert_eq!(c.width(), 360.0);
        }
    }
}
