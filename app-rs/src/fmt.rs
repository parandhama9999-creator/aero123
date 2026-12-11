//! Number formatting as the app has always shown it (the JVM's Double.toString, "%.2f", "%,.0f" in Locale.US).

pub use aerofast_engine::jfmt::{d, f, fg};

/// "%,d": thousands separated by commas.
pub fn gi(v: i64) -> String {
    let s = v.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if v < 0 {
        format!("-{out}")
    } else {
        out
    }
}

/// Whole numbers without decimals, others to 2 places with trailing zeros dropped ("1.5", "10").
pub fn trim_zeros(v: f64) -> String {
    if v == (v as i64) as f64 {
        (v as i64).to_string()
    } else {
        f(v, 2).trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// "60 mm", or for inch parts the fraction the standard uses: "1-1/4\" (31.8 mm)".
pub fn length_label(inch: bool, mm: f64) -> String {
    let mm_text = if mm % 1.0 == 0.0 { format!("{}", mm as i64) } else { f(mm, 1) };
    if !inch {
        return format!("{mm_text} mm");
    }
    let sixteenths = aerofast_engine::jfmt::round_to_long(mm / 25.4 * 16.0);
    let whole = sixteenths / 16;
    let mut num = sixteenths % 16;
    let mut den = 16;
    while num > 0 && num % 2 == 0 {
        num /= 2;
        den /= 2;
    }
    let inch = if num == 0 {
        format!("{whole}")
    } else if whole == 0 {
        format!("{num}/{den}")
    } else {
        format!("{whole}-{num}/{den}")
    };
    format!("{inch}\" ({mm_text} mm)")
}

/// Kotlin's toDoubleOrNull on user input.
/// A typed number. A single decimal comma ("5,8", from keyboards set to a comma locale) reads as a point.
pub fn num(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.matches(',').count() == 1 && !t.contains('.') {
        return aerofast_engine::jfmt::to_double_or_null(&t.replace(',', "."));
    }
    aerofast_engine::jfmt::to_double_or_null(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        assert_eq!(gi(1234567), "1,234,567");
        assert_eq!(gi(999), "999");
        assert_eq!(trim_zeros(1.50), "1.5");
        assert_eq!(num(" 5,8 "), Some(5.8));
        assert_eq!(num("5.8"), Some(5.8));
        assert_eq!(num("1,2,3"), None);
        assert_eq!(length_label(true, 31.75), "1-1/4\" (31.8 mm)");
        assert_eq!(length_label(false, 60.0), "60 mm");
        assert_eq!(d(1.5), "1.5");
    }
}
