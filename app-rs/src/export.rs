//! Images and the A4 PDF drawn off screen from the app's own geometry (port of DrawingExporter.kt).
//! The same renderers as the screens, so every dimension comes from the calculation. Nothing here is AI.

use crate::draw::{Align, Canvas, Font, Rgba, TextRun};
use crate::fmt::f;
use crate::screens::{progression, tooling::{draw_section, SectionColors}};
use aerofast_engine::calculation::FastenerCalculationResult;
use aerofast_engine::gen_enums::HeaderRoute;
use aerofast_engine::heading::HeadingPlan;
use aerofast_engine::production_report;
use aerofast_engine::tooling::{self, MachineSetup, StationTooling};
use std::io::Write;
use std::path::{Path, PathBuf};

const WHITE: Rgba = Rgba::argb(0xFFE2E8F0);
const MUTED: Rgba = Rgba::argb(0xFF94A3B8);
const FOOT: Rgba = Rgba::argb(0xFF64748B);

/// Splits text into lines no wider than max_w for this font and size (words never split).
pub fn wrap(text: &str, font: Font, size: f32, max_w: f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        if para.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut line = String::new();
        for word in para.split(' ') {
            let trial = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if line.is_empty() || TextRun::shape(&trial, font, size).width <= max_w {
                line = trial;
            } else {
                out.push(std::mem::replace(&mut line, word.to_string()));
            }
        }
        out.push(line);
    }
    out
}

/// Draws wrapped lines from y0 downward; returns the last baseline.
fn text_lines(cv: &mut Canvas, lines: &[(&str, Font, f32, Rgba)], x: f32, y0: f32, max_w: f32, gap: f32) -> f32 {
    let mut y = y0;
    for (t, font, size, color) in lines {
        for l in wrap(t, *font, *size, max_w) {
            y += size * gap;
            cv.text(&l, x, y, *size, *font, Align::Left, *color);
        }
    }
    y
}

fn part_line(r: &FastenerCalculationResult) -> String {
    format!("{} × {} mm  {}  •  {}", r.thread_label, f(r.length_mm, 1), r.fastener_type.label(), r.material.key)
}

/// Draws into an inset area (left, top, right, bottom margins) through a sub-canvas.
fn inset(cv: &mut Canvas, l: f32, t: f32, r: f32, b: f32, draw: impl FnOnce(&mut Canvas)) {
    let w = (cv.width() - l - r).max(1.0) as u32;
    let h = (cv.height() - t - b).max(1.0) as u32;
    let mut sub = Canvas::new(w, h);
    draw(&mut sub);
    cv.draw_canvas(&sub, l as i32, t as i32, 1.0);
}

/// Station progression with the part, machine, wire and cut-off in the title block.
pub fn progression_image(r: &FastenerCalculationResult, w: u32, h: u32) -> Option<Canvas> {
    let plan = r.heading_plan.as_ref()?;
    let mut cv = Canvas::new(w, h);
    cv.clear(progression::colors::BACKGROUND);
    let l3 = format!(
        "{}  •  wire Ø{} mm  •  cut-off {} mm  •  head stock L/D {}",
        plan.machine_description(),
        f(plan.slug_dia_mm, 2),
        f(plan.slug_length_mm, 2),
        f(r.upset_ld_ratio, 2)
    );
    let pl = part_line(r);
    text_lines(
        &mut cv,
        &[("AEROFAST PRO — COLD HEADING PROGRESSION", Font::SansBold, 44.0, WHITE), (&pl, Font::Sans, 34.0, WHITE), (&l3, Font::Sans, 30.0, MUTED)],
        40.0,
        10.0,
        w as f32 - 80.0,
        1.25,
    );
    inset(&mut cv, 40.0, 230.0, 40.0, 70.0, |c| progression::draw(c, plan, 30.0, true));
    cv.text("Drawn from the app's calculation • dimensions in mm", 40.0, h as f32 - 24.0, 24.0, Font::Sans, Align::Left, FOOT);
    Some(cv)
}

/// The finished part on its own.
pub fn part_image(r: &FastenerCalculationResult, w: u32, h: u32) -> Option<Canvas> {
    let plan = r.heading_plan.as_ref()?;
    let last = plan.stations.last()?.clone();
    let single = HeadingPlan {
        slug_dia_mm: last.max_width_mm(),
        slug_length_mm: last.height_mm(),
        slug_volume_mm3: last.volume_mm3(),
        stations: vec![last],
        off_header_ops: vec![],
        upset_blows: 1,
        notes: vec![],
        route: HeaderRoute::MULTI_STATION,
        route_reason: String::new(),
        feasibility_issue: None,
    };
    let mut cv = Canvas::new(w, h);
    cv.clear(progression::colors::BACKGROUND);
    let pl = part_line(r);
    let l3 = format!(
        "Net {} g  •  slug {} g  •  rolling blank Ø{} mm",
        f(r.net_weight_grams, 3),
        f(r.gross_weight_grams, 3),
        f(r.blank_target_dia, 3)
    );
    text_lines(
        &mut cv,
        &[("FINISHED PART", Font::SansBold, 40.0, WHITE), (&pl, Font::Sans, 30.0, WHITE), (&l3, Font::Sans, 26.0, MUTED)],
        40.0,
        10.0,
        w as f32 - 80.0,
        1.25,
    );
    inset(&mut cv, 60.0, 200.0, 60.0, 70.0, |c| progression::draw(c, &single, 28.0, false));
    cv.text("Drawn from the app's calculation • dimensions in mm", 40.0, h as f32 - 24.0, 22.0, Font::Sans, Align::Left, FOOT);
    Some(cv)
}

const PRINT: SectionColors = SectionColors {
    die: Rgba::argb(0xFFD7DCE3),
    punch: Rgba::argb(0xFFCFE3F3),
    part: Rgba::argb(0xFFE8A04C),
    ko: Rgba::argb(0xFF7CC4A0),
    line: Rgba::argb(0xFF1F2937),
    bg: Rgba::argb(0xFFFFFFFF),
    label: Rgba::argb(0xFF475569),
};

/// One station's tool section with its figures and their sources, for printing.
pub fn tool_section_image(r: &FastenerCalculationResult, st: &StationTooling, w: u32, h: u32) -> Canvas {
    let ink = Rgba::argb(0xFF111827);
    let mut cv = Canvas::new(w, h);
    cv.clear(Rgba::argb(0xFFFFFFFF));
    let title = format!("STATION {}: {}", st.station.index, st.station.title.to_uppercase());
    let pl = part_line(r);
    text_lines(&mut cv, &[(&title, Font::SansBold, 38.0, ink), (&pl, Font::Sans, 26.0, Rgba::argb(0xFF374151))], 40.0, 6.0, w as f32 - 80.0, 1.25);
    let (wf, hf) = (w as f32, h as f32);
    let sw = (wf - 30.0 - wf * 0.58).max(1.0) as u32;
    let sh = (hf - 130.0 - 40.0).max(1.0) as u32;
    let sec = draw_section(st, &PRINT, sw, sh, 26.0);
    cv.draw_canvas(&sec, 30, 130, 1.0);
    let items: Vec<String> = st.items.iter().map(|i| format!("{}: {} [{}]", i.name, i.value, i.basis.tag())).collect();
    let probs: Vec<String> = st.problems.iter().map(|p| format!("⛔ {p}")).collect();
    let mut lines: Vec<(&str, Font, f32, Rgba)> = vec![(&st.station.operation, Font::Sans, 22.0, Rgba::argb(0xFF4B5563))];
    lines.extend(items.iter().map(|s| (s.as_str(), Font::Sans, 22.0, ink)));
    lines.extend(probs.iter().map(|s| (s.as_str(), Font::SansBold, 22.0, Rgba::argb(0xFFB91C1C))));
    text_lines(&mut cv, &lines, wf * 0.44, 120.0, wf * 0.54, 1.3);
    cv
}

/// File-name stem from the part ("M10_1_5_6g_L50").
pub fn safe_name(r: &FastenerCalculationResult) -> String {
    let mut s = String::new();
    let mut last_us = false;
    for ch in r.thread_label.chars() {
        if ch.is_ascii_alphanumeric() {
            s.push(ch);
            last_us = false;
        } else if !last_us {
            s.push('_');
            last_us = true;
        }
    }
    format!("{}_L{}", s.trim_matches('_'), f(r.length_mm, 0))
}

fn write(path: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    std::fs::write(path, bytes).map_err(|e| e.to_string())?;
    Ok(path.to_path_buf())
}

/// PNG files: progression, finished part and one tool section per station.
pub fn png_files(dir: &Path, r: &FastenerCalculationResult, machine: &MachineSetup) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let n = safe_name(r);
    let mut out = Vec::new();
    if let Some(c) = progression_image(r, 2400, 1500) {
        out.push(write(&dir.join(format!("AeroFast_{n}_progression.png")), &c.encode_png())?);
    }
    if let Some(c) = part_image(r, 1600, 1200) {
        out.push(write(&dir.join(format!("AeroFast_{n}_part.png")), &c.encode_png())?);
    }
    if let Some(sheet) = tooling::build(r, machine) {
        for st in &sheet.stations {
            let c = tool_section_image(r, st, 1800, 1150);
            out.push(write(&dir.join(format!("AeroFast_{n}_station{}_tooling.png", st.station.index)), &c.encode_png())?);
        }
    }
    Ok(out)
}

/// A4 PDF: progression and part, every station's tool section, the tooling sheet and the production report.
pub fn pdf_file(dir: &Path, r: &FastenerCalculationResult, machine: &MachineSetup, timestamp: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    const PW: f32 = 595.0;
    const PH: f32 = 842.0;
    const M: f32 = 28.0;
    let mut pdf = Pdf::default();
    // Page 1: progression + part
    {
        let mut pg = Page::default();
        let mut y = M;
        if let Some(c) = progression_image(r, 2400, 1500) {
            y = pg.image(&mut pdf, &c, M, y, PW - 2.0 * M, 360.0) + 14.0;
        }
        if let Some(c) = part_image(r, 1600, 1200) {
            pg.image(&mut pdf, &c, M, y, PW - 2.0 * M, PH - y - M);
        }
        pdf.pages.push(pg);
    }
    // Tool sections, two per page
    let sheet = tooling::build(r, machine);
    if let Some(s) = &sheet {
        for pair in s.stations.chunks(2) {
            let mut pg = Page::default();
            let mut y = M;
            for st in pair {
                y = pg.image(&mut pdf, &tool_section_image(r, st, 1800, 1150), M, y, PW - 2.0 * M, (PH - 3.0 * M) / 2.0) + M;
            }
            pdf.pages.push(pg);
        }
    }
    // Text pages (Courier 7.2 pt: 0.6 em per character)
    let size = 7.2;
    let per_line = ((PW - 2.0 * M) / (size * 0.6)) as usize;
    let per_page = ((PH - 2.0 * M) / (size * 1.25)) as usize;
    let mut texts = Vec::new();
    if let Some(s) = &sheet {
        texts.push(tooling::text(r, s, machine));
    }
    texts.push(production_report::build(r, None, timestamp));
    for t in texts {
        let lines = wrap_chars(&t, per_line);
        for chunk in lines.chunks(per_page.max(1)) {
            let mut pg = Page::default();
            let mut y = M;
            for l in chunk {
                y += size * 1.25;
                pg.text(l, M, PH - y, size);
            }
            pdf.pages.push(pg);
        }
    }
    let path = dir.join(format!("AeroFast_{}_drawings.pdf", safe_name(r)));
    write(&path, &pdf.finish(PW, PH))
}

/// Word wrap by character count, for the fixed-width text pages.
fn wrap_chars(text: &str, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let cur = line.chars().count();
            let wl = word.chars().count();
            if cur > 0 && cur + 1 + wl > max {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        out.push(line);
    }
    out
}

// --- Minimal PDF writer: RGB images (Flate) and Courier text ---

#[derive(Default)]
struct Pdf {
    /// Image XObjects: (width, height, zlib RGB data)
    images: Vec<(u32, u32, Vec<u8>)>,
    pages: Vec<Page>,
}

#[derive(Default)]
struct Page {
    ops: String,
    images: Vec<usize>,
}

impl Page {
    /// Places the canvas at (x, top) in page coordinates from the top, fitting max_w × max_h; returns its bottom.
    fn image(&mut self, pdf: &mut Pdf, c: &Canvas, x: f32, top: f32, max_w: f32, max_h: f32) -> f32 {
        let (iw, ih) = (c.width(), c.height());
        let h = max_h.min(max_w * ih / iw);
        let w = h * iw / ih;
        let rgba = c.to_rgba();
        let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
        for px in rgba.chunks_exact(4) {
            // Composite on white (the exported images are opaque anyway)
            let a = px[3] as u32;
            for ch in &px[..3] {
                rgb.push(((*ch as u32 * a + 255 * (255 - a)) / 255) as u8);
            }
        }
        let data = miniz_oxide::deflate::compress_to_vec_zlib(&rgb, 6);
        pdf.images.push((iw as u32, ih as u32, data));
        let id = pdf.images.len() - 1;
        self.images.push(id);
        self.ops += &format!("q {w:.2} 0 0 {h:.2} {x:.2} {:.2} cm /Im{id} Do Q\n", 842.0 - top - h);
        top + h
    }

    fn text(&mut self, s: &str, x: f32, y: f32, size: f32) {
        let mut esc = String::new();
        for b in win_ansi(s) {
            match b {
                b'(' | b')' | b'\\' => {
                    esc.push('\\');
                    esc.push(b as char);
                }
                32..=126 => esc.push(b as char),
                _ => esc += &format!("\\{b:03o}"),
            }
        }
        self.ops += &format!("BT /F1 {size} Tf {x:.2} {y:.2} Td ({esc}) Tj ET\n");
    }
}

/// Text to WinAnsi bytes; characters the standard fonts lack get a plain substitute.
fn win_ansi(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for ch in s.chars() {
        let sub: &[u8] = match ch {
            '•' => &[0x95],
            '–' => &[0x96],
            '—' => &[0x97],
            '‘' | '’' => &[b'\''],
            '“' | '”' => &[b'"'],
            '…' => &[0x85],
            '≥' => b">=",
            '≤' => b"<=",
            '→' => b"->",
            '←' => b"<-",
            '≈' => b"~",
            '⛔' => b"!!",
            '★' => b"*",
            '✓' | '✔' => b"OK",
            '⚠' => b"!",
            'Ω' => b"Ohm",
            'μ' => &[0xB5],
            'α' => b"alpha",
            'β' => b"beta",
            'γ' => b"gamma",
            'δ' => b"delta",
            'Δ' => b"Delta",
            'ε' => b"eps",
            'σ' => b"sigma",
            'τ' => b"tau",
            'π' => b"pi",
            'φ' => b"phi",
            '∞' => b"inf",
            '−' => b"-",
            '√' => b"sqrt",
            '⌀' => &[0xD8],
            '·' => &[0xB7],
            c if (c as u32) < 0x100 => {
                out.push(c as u32 as u8);
                continue;
            }
            _ => b"?",
        };
        out.extend_from_slice(sub);
    }
    out
}

impl Pdf {
    fn finish(self, pw: f32, ph: f32) -> Vec<u8> {
        // Objects: 1 catalog, 2 pages, 3 font, then images, then (page, content) pairs
        let mut objs: Vec<Vec<u8>> = Vec::new();
        let n_img = self.images.len();
        let first_page = 4 + n_img;
        let kids: Vec<String> = (0..self.pages.len()).map(|i| format!("{} 0 R", first_page + 2 * i)).collect();
        objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
        objs.push(format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), self.pages.len()).into_bytes());
        objs.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec());
        for (w, h, data) in &self.images {
            let mut o = format!(
                "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
                data.len()
            )
            .into_bytes();
            o.extend_from_slice(data);
            o.extend_from_slice(b"\nendstream");
            objs.push(o);
        }
        for (i, pg) in self.pages.iter().enumerate() {
            let xo: String = pg.images.iter().map(|id| format!("/Im{id} {} 0 R ", 4 + id)).collect();
            objs.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw} {ph}] /Resources << /Font << /F1 3 0 R >> /XObject << {xo}>> >> /Contents {} 0 R >>",
                    first_page + 2 * i + 1
                )
                .into_bytes(),
            );
            let mut o = format!("<< /Length {} >>\nstream\n", pg.ops.len()).into_bytes();
            o.extend_from_slice(pg.ops.as_bytes());
            o.extend_from_slice(b"\nendstream");
            objs.push(o);
        }
        let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            let _ = write!(out, "{} 0 obj\n", i + 1);
            out.extend_from_slice(o);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        let _ = write!(out, "xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
        for off in offsets {
            let _ = write!(out, "{off:010} 00000 n \n");
        }
        let _ = write!(out, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_and_pdf_are_written() {
        let r = crate::state::AppState::default().calculate();
        let dir = std::env::temp_dir().join(format!("aerofast-export-{}", std::process::id()));
        let pngs = png_files(&dir, &r, &MachineSetup::default()).unwrap();
        assert!(pngs.len() >= 3, "{pngs:?}");
        assert!(std::fs::read(&pngs[0]).unwrap().starts_with(b"\x89PNG"));
        let pdf = pdf_file(&dir, &r, &MachineSetup::default(), "2026-01-01 00:00").unwrap();
        let b = std::fs::read(&pdf).unwrap();
        assert!(b.starts_with(b"%PDF-1.4") && b.ends_with(b"%%EOF\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn text_helpers() {
        assert_eq!(wrap_chars("aa bb cc", 5), vec!["aa bb", "cc"]);
        assert_eq!(win_ansi("Ø ≥ •"), vec![0xD8, b' ', b'>', b'=', b' ', 0x95]);
    }
}
