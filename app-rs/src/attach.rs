//! Photos and PDF drawings attached to the Co-Pilot or the Scanner (port of DocumentAttachmentHelper.kt):
//! decoded in Rust, PDF pages rendered by the phone, sent to the AI as JPEG.

use base64::Engine;
use image::{imageops::FilterType, RgbaImage};
use std::path::Path;

pub struct Picture {
    pub image: RgbaImage,
    pub name: String,
    pub is_pdf: bool,
    pub page: usize,
    pub pages: usize,
}

pub fn is_pdf(name: &str, mime: &str) -> bool {
    mime.to_lowercase().contains("pdf") || name.to_lowercase().ends_with(".pdf")
}

/// Halves the size until both sides are at most max (as the original's inSampleSize).
fn sample_down(img: RgbaImage, max: u32) -> RgbaImage {
    let (mut w, mut h) = img.dimensions();
    let mut s = 1;
    while w / s > max || h / s > max {
        s *= 2;
    }
    if s == 1 {
        return img;
    }
    w = (w / s).max(1);
    h = (h / s).max(1);
    image::imageops::resize(&img, w, h, FilterType::Triangle)
}

/// Decodes a photo, or renders the page of a PDF (saved to `pdf_path` first so the phone's renderer can open it).
pub fn load(bytes: &[u8], name: &str, mime: &str, pdf_path: &Path, page: usize) -> Result<Picture, String> {
    if is_pdf(name, mime) {
        if let Some(dir) = pdf_path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(pdf_path, bytes).map_err(|e| e.to_string())?;
        load_pdf_page(pdf_path, name, page)
    } else {
        let img = image::load_from_memory(bytes).map_err(|e| format!("Could not open document: {e}"))?.to_rgba8();
        Ok(Picture { image: sample_down(img, 1800), name: name.to_string(), is_pdf: false, page: 0, pages: 1 })
    }
}

/// Another page of a PDF already saved by `load`.
pub fn load_pdf_page(pdf_path: &Path, name: &str, page: usize) -> Result<Picture, String> {
    let pages = crate::platform::pdf_page_count(pdf_path);
    if pages == 0 {
        return Err("PDF contains no readable pages (PDF pages are read by the phone; not in this build).".into());
    }
    let page = page.min(pages - 1);
    let png = crate::platform::pdf_page_png(pdf_path, page).ok_or("Could not render the PDF page.")?;
    let img = image::load_from_memory(&png).map_err(|e| e.to_string())?.to_rgba8();
    Ok(Picture { image: img, name: name.to_string(), is_pdf: true, page, pages })
}

/// JPEG (quality 85, at most 1600 px) in Base64, as sent to the AI.
pub fn jpeg_b64(img: &RgbaImage) -> String {
    let (w, h) = img.dimensions();
    let scaled;
    let src = if w > 1600 || h > 1600 {
        let r = (1600.0 / w as f32).min(1600.0 / h as f32);
        scaled = image::imageops::resize(img, ((w as f32 * r) as u32).max(1), ((h as f32 * r) as u32).max(1), FilterType::Triangle);
        &scaled
    } else {
        img
    };
    let rgb = image::DynamicImage::ImageRgba8(src.clone()).to_rgb8();
    let mut out = Vec::new();
    let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&rgb);
    base64::engine::general_purpose::STANDARD.encode(out)
}

pub fn to_slint(img: &RgbaImage) -> slint::Image {
    let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height());
    slint::Image::from_rgba8(buf)
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for b in data {
        c ^= *b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

/// Key for the scan cache: size plus a CRC of a 16 × 16 pixel sample.
pub fn fingerprint(img: &RgbaImage) -> String {
    let (w, h) = img.dimensions();
    let (sx, sy) = ((w / 16).max(1), (h / 16).max(1));
    let mut sample = Vec::new();
    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            sample.extend_from_slice(&img.get_pixel(x, y).0);
            x += sx;
        }
        y += sy;
    }
    format!("w{w}_h{h}_crc{}", crc32(&sample))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_decode_shrink_and_encode() {
        let big = RgbaImage::from_pixel(4000, 3000, image::Rgba([200, 30, 30, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(big).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let p = load(&png, "photo.png", "image/png", Path::new("/nonexistent/x.pdf"), 0).unwrap();
        assert_eq!(p.image.dimensions(), (1000, 750));
        let b64 = jpeg_b64(&p.image);
        let jpg = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
        assert_eq!(&jpg[..2], &[0xFF, 0xD8]);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert!(fingerprint(&p.image).starts_with("w1000_h750_crc"));
        assert!(is_pdf("a.PDF", "") && !is_pdf("a.png", "image/png"));
    }
}
