//! Colour maths from appearance.js and app.js: WCAG contrast, the custom-accent shades, cover tints.

pub type Rgb = [f64; 3];

pub fn parse_hex(hex: &str) -> Option<Rgb> {
    let h = hex.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let ch = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(f64::from);
    Some([ch(0)?, ch(2)?, ch(4)?])
}

pub fn luminance(c: Rgb) -> f64 {
    let lin = |v: f64| {
        let v = v / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Moves a colour toward `toward` in 5 % steps until it reaches `target` contrast with `against`.
fn reach(c: Rgb, against: Rgb, target: f64, toward: Rgb) -> Rgb {
    let mut out = c;
    for i in 1..=20 {
        if contrast(out, against) >= target {
            break;
        }
        out = mix(c, toward, i as f64 / 20.0);
    }
    out
}

pub struct Accent {
    pub dark: Rgb,
    pub light: Rgb,
    pub on_dark: Rgb,
    pub on_light: Rgb,
    pub adjusted: bool,
}

const BLACK: Rgb = [0.0; 3];
const WHITE: Rgb = [255.0; 3];

/// A custom accent gets a shade readable as text on dark surfaces and one on light surfaces (4.5:1),
/// plus black or white text for buttons filled with it.
pub fn derive_accent(c: Rgb) -> Accent {
    let dark = reach(c, [18.0; 3], 4.5, WHITE);
    let light = reach(c, WHITE, 4.5, BLACK);
    let on = |bg: Rgb| if contrast(bg, BLACK) >= contrast(bg, WHITE) { BLACK } else { WHITE };
    Accent { dark, light, on_dark: on(dark), on_light: on(light), adjusted: dark != c || light != c }
}

/// The seven named accents: (dark-surface tone, light-surface tone).
pub fn named_accent(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "green" => ("#1ed760", "#0e7a37"),
        "blue" => ("#5aa9ff", "#1a5fc4"),
        "purple" => ("#b590ff", "#6b3fd1"),
        "pink" => ("#ff7ab8", "#bf2470"),
        "orange" => ("#ffa04d", "#a84d00"),
        "red" => ("#ff6b6f", "#c0252c"),
        "teal" => ("#2dd4bf", "#0b7568"),
        _ => return None,
    })
}

/// A cover's average colour, darkened until white header text keeps 4.5:1 on it.
pub fn header_tint(avg: [u8; 3]) -> Rgb {
    let mut c = avg.map(f64::from);
    while luminance(c) > 0.17 {
        c = c.map(|v| v * 0.92);
    }
    c
}

/// Dark tints for covers that can't be sampled, picked by a hash of the title.
pub fn fallback_tint(text: &str) -> Rgb {
    const TINTS: [&str; 8] = ["#5b3b2a", "#2f4f6b", "#4b2f5e", "#2e5a46", "#6b3040", "#55501f", "#2d4f5a", "#3f3f6b"];
    let hash = text.chars().fold(0u32, |h, ch| h.wrapping_mul(31).wrapping_add(ch as u32));
    parse_hex(TINTS[hash as usize % TINTS.len()]).expect("valid tint")
}

pub fn to_slint(c: Rgb) -> slint::Color {
    slint::Color::from_rgb_u8(c[0].round() as u8, c[1].round() as u8, c[2].round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_reference_values() {
        assert!((contrast(WHITE, BLACK) - 21.0).abs() < 1e-9);
        let c = contrast(parse_hex("#777777").unwrap(), WHITE);
        assert!(c < 4.5 && c > 4.47, "{c}");
    }

    #[test]
    fn custom_accent_reaches_text_contrast() {
        let a = derive_accent(parse_hex("#ffff00").unwrap());
        assert!(contrast(a.light, WHITE) >= 4.5);
        assert!(contrast(a.dark, [18.0; 3]) >= 4.5);
        assert!(a.adjusted);
        assert_eq!(a.on_dark, BLACK);
    }

    #[test]
    fn header_tint_keeps_white_text_readable() {
        let t = header_tint([250, 240, 200]);
        assert!(contrast(t, WHITE) >= 4.5);
    }
}
