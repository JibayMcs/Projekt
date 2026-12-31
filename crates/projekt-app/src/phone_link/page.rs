//! The page shown on the phone, embedded in the program, in the language of the phone.

use projekt_i18n::LANGUAGES;

const TEMPLATE: &str = include_str!("page.html");
/// Texts of the template: `%name%` and its key.
const TEXTS: [(&str, &str); 11] = [
    ("title", "phone_link.page.title"),
    ("intro", "phone_link.page.intro"),
    ("step_place", "phone_link.page.step_place"),
    ("step_still", "phone_link.page.step_still"),
    ("step_record", "phone_link.page.step_record"),
    ("step_send", "phone_link.page.step_send"),
    ("record", "phone_link.page.record"),
    ("choose", "phone_link.page.choose"),
    ("sending", "phone_link.page.sending"),
    ("retry", "phone_link.page.retry"),
    ("no_script", "phone_link.page.no_script"),
];

/// Language of one phone: it may not be the one of the interface of Projekt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language(usize);

impl Language {
    /// First language of an `Accept-Language` header we have (browsers sort them by
    /// preference), otherwise the one of Projekt.
    pub fn accepted(header: Option<&str>) -> Self {
        let position = |code: &str| LANGUAGES.iter().position(|l| l.code.eq_ignore_ascii_case(code));
        let wanted = header.unwrap_or_default().split(',').find_map(|tag| position(tag.split([';', '-']).next()?.trim()));
        Self(wanted.or_else(|| position(projekt_i18n::language())).unwrap_or(0))
    }

    /// Text of a key, with its placeholders replaced.
    pub fn text(self, key: &str, args: &[(&str, String)]) -> String {
        let found = projekt_i18n::catalog_of(self.0).get(key).or_else(|| projekt_i18n::catalog_of(0).get(key));
        projekt_i18n::substitute(found.map_or(key, String::as_str), args)
    }
}

/// Size in gigabytes, as shown to the user.
pub fn gigabytes(bytes: u64) -> String {
    let tenths = bytes / 100_000_000;
    if tenths.is_multiple_of(10) { (tenths / 10).to_string() } else { format!("{:.1}", tenths as f64 / 10.0) }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The page, for a server that accepts `limit` bytes.
pub fn html(language: Language, limit: u64) -> String {
    let mut page = TEMPLATE.replace("%lang%", LANGUAGES[language.0].code);
    for (name, key) in TEXTS {
        page = page.replace(&format!("%{name}%"), &escape(&language.text(key, &[])));
    }
    let texts = serde_json::json!({
        "network": language.text("phone_link.page.network", &[]),
        "empty": language.text("phone_link.reply.empty", &[]),
        "too_large": language.text("phone_link.error.too_large", &[("limit", gigabytes(limit))]),
    });
    // `<` could end the script element.
    page.replace("%limit%", &limit.to_string()).replace("%texts%", &texts.to_string().replace('<', "\\u003c"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_of_the_phone_is_used() {
        let code = |header| LANGUAGES[Language::accepted(Some(header)).0].code;
        assert_eq!(code("en-US,en;q=0.9,fr;q=0.8"), "en");
        assert_eq!(code("de-DE, fr-CA;q=0.7, en;q=0.5"), "fr");
        assert_eq!(code("de"), projekt_i18n::language());
        assert_eq!(Language::accepted(None), Language::accepted(Some("")));
    }

    #[test]
    fn the_page_is_complete_and_needs_nothing_else() {
        for (language, title) in [("fr", "Filmer le calibrage"), ("en", "Film the calibration")] {
            let page = html(Language::accepted(Some(language)), 4_000_000_000);
            assert!(page.contains(&format!("<html lang=\"{language}\">")) && page.contains(title));
            assert!(page.contains(r#"accept="video/*" capture="environment""#));
            assert!(page.contains("limit = 4000000000"));
            for name in TEXTS.iter().map(|t| t.0).chain(["lang", "limit", "texts"]) {
                assert!(!page.contains(&format!("%{name}%")), "{name}");
            }
            for outside in ["http://", "https://", "src=", "url(", "@import", "getUserMedia"] {
                assert!(!page.contains(outside), "{outside}");
            }
        }
    }

    #[test]
    fn sizes_are_short() {
        assert_eq!(gigabytes(4_000_000_000), "4");
        assert_eq!(gigabytes(1_500_000_000), "1.5");
    }
}
