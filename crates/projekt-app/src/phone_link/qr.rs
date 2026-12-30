//! QR codes drawn by Projekt: the address of the page and the Wi-Fi to join.

use projekt_i18n::t;
use qrcode::{Color, EcLevel};

/// Light border required around the symbol by the standard, in modules.
const QUIET_BORDER: usize = 4;

/// A QR code, without its border.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrCode {
    size: usize,
    dark: Vec<bool>,
}

impl QrCode {
    pub fn new(text: &str) -> Result<Self, String> {
        let code = qrcode::QrCode::with_error_correction_level(text, EcLevel::M).map_err(|_| t!("phone_link.error.qr"))?;
        Ok(Self { size: code.width(), dark: code.into_colors().into_iter().map(|c| c == Color::Dark).collect() })
    }

    /// Modules per side.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Whether a module is dark (false outside of the symbol).
    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        x < self.size && y < self.size && self.dark[y * self.size + x]
    }

    /// Black on white whatever the theme (many phones cannot read an inverted code), border
    /// included, `scale` pixels per module. Show it with nearest filtering.
    pub fn image(&self, scale: usize) -> egui::ColorImage {
        let scale = scale.max(1);
        let side = (self.size + 2 * QUIET_BORDER) * scale;
        let mut image = egui::ColorImage::filled([side, side], egui::Color32::WHITE);
        for y in 0..self.size * scale {
            for x in 0..self.size * scale {
                if self.is_dark(x / scale, y / scale) {
                    image[(x + QUIET_BORDER * scale, y + QUIET_BORDER * scale)] = egui::Color32::BLACK;
                }
            }
        }
        image
    }
}

/// Text that makes a phone offer to join a WPA network once scanned.
pub fn wifi_text(ssid: &str, password: &str) -> String {
    let escape = |text: &str| {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            if matches!(c, '\\' | ';' | ',' | ':' | '"') {
                out.push('\\');
            }
            out.push(c);
        }
        out
    };
    format!("WIFI:T:WPA;S:{};P:{};;", escape(ssid), escape(password))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_image_has_a_white_border_and_the_finder_patterns() {
        let code = QrCode::new("http://192.168.42.129:47820/AAAAAAAAAAAAAAAAAAAAAA").unwrap();
        let image = code.image(3);
        assert_eq!(image.size, [(code.size() + 8) * 3; 2]);
        for i in 0..image.size[0] {
            for border in [0, 11] {
                assert_eq!(image[(i, border)], egui::Color32::WHITE);
                assert_eq!(image[(border, i)], egui::Color32::WHITE);
            }
        }
        // Three corners start with a dark 7 x 7 ring, the fourth does not.
        let last = code.size() - 1;
        for (x, y) in [(0, 0), (last, 0), (0, last)] {
            assert!(code.is_dark(x, y));
        }
        assert_eq!(image[(12, 12)], egui::Color32::BLACK);
        assert!(!code.is_dark(1, 1) && code.is_dark(3, 3) && !code.is_dark(code.size(), 0));
    }

    #[test]
    fn a_text_too_long_is_an_error() {
        assert!(QrCode::new(&"x".repeat(4000)).is_err());
    }

    #[test]
    fn the_wifi_text_escapes_its_separators() {
        assert_eq!(wifi_text("Projekt-AB", "abc123"), "WIFI:T:WPA;S:Projekt-AB;P:abc123;;");
        assert_eq!(wifi_text("a;b", r#"c:d,e\"#), r"WIFI:T:WPA;S:a\;b;P:c\:d\,e\\;;");
    }
}
