//! Colours from 0-255 numbers or hex codes. The engine's colours are Vec4s of 0-1 numbers
//! (red, green, blue, alpha); these make them the way paint programs show them.
use glam::Vec4;

/// `rgb(255, 128, 0)`: an opaque colour from 0-255 numbers.
pub fn rgb(r: u8, g: u8, b: u8) -> Vec4 {
    rgba(r, g, b, 255)
}

/// `rgba(255, 128, 0, 128)`: a colour from 0-255 numbers, alpha included.
pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Vec4 {
    Vec4::new(r as f32, g as f32, b as f32, a as f32) / 255.0
}

/// `hex("#ff8000")`, `hex("ff8000cc")` or `hex("#f80")`; None if it isn't a colour code.
pub fn hex(code: &str) -> Option<Vec4> {
    let code = code.trim().trim_start_matches('#');
    let digits: Vec<u8> = code.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    let pairs = |d: &[u8]| -> Vec<u8> { d.chunks(2).map(|p| p[0] * 16 + p[1]).collect() };
    let bytes = match digits.len() {
        3 | 4 => digits.iter().map(|d| d * 17).collect(),
        6 | 8 => pairs(&digits),
        _ => return None,
    };
    Some(rgba(bytes[0], bytes[1], bytes[2], bytes.get(3).copied().unwrap_or(255)))
}

/// The other way: a colour as 0-255 numbers (red, green, blue, alpha).
pub fn to_rgba8(color: Vec4) -> [u8; 4] {
    (color.clamp(Vec4::ZERO, Vec4::ONE) * 255.0).round().to_array().map(|v| v as u8)
}

/// A colour as "#rrggbb" (or "#rrggbbaa" when it isn't opaque).
pub fn to_hex(color: Vec4) -> String {
    let [r, g, b, a] = to_rgba8(color);
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        assert_eq!(to_rgba8(rgb(255, 128, 0)), [255, 128, 0, 255]);
        assert_eq!(hex("#ff8000"), Some(rgb(255, 128, 0)));
        assert_eq!(hex("f80"), Some(rgb(255, 136, 0)));
        assert_eq!(to_hex(rgba(1, 2, 3, 4)), "#01020304");
        assert_eq!(hex("nope"), None);
    }
}
