//! Language of the interface: applied once at startup, before anything builds a translated
//! text (the node registry computes its labels when it is built). A change made in the menu
//! therefore takes effect at the next start. See `docs/dev/i18n.md`.

use projekt_i18n::{Preference, t};

use crate::project::Configuration;

/// Command line option that forces the language of this launch.
const OPTION: &str = "--lang";

/// Selects the language of this launch and returns the arguments without `--lang <code>`.
/// Call it first in `main`.
pub fn apply_at_startup(args: Vec<String>) -> Result<Vec<String>, String> {
    let preference = Preference::load(Configuration::standard().folder());
    let apply = |forced: Option<&str>| {
        let system = projekt_i18n::system_locale();
        projekt_i18n::set_language(projekt_i18n::resolve(forced, preference, |n| std::env::var(n).ok(), system.as_deref()));
    };
    // A first time without the option, so that its error message is already translated.
    apply(None);
    let (forced, rest) = take_option(args)?;
    if forced.is_some() {
        apply(forced);
    }
    Ok(rest)
}

/// Extracts `--lang <code>`, wherever it is placed on the line (the last one wins).
fn take_option(args: Vec<String>) -> Result<(Option<&'static str>, Vec<String>), String> {
    let mut forced = None;
    let mut rest = Vec::with_capacity(args.len());
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        if arg == OPTION {
            let language = it.next().as_deref().and_then(projekt_i18n::find_language);
            forced = Some(language.ok_or_else(|| t!("cli.error.lang"))?.code);
        } else {
            rest.push(arg);
        }
    }
    Ok((forced, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn the_option_is_removed_wherever_it_is() {
        assert_eq!(take_option(args(&["--info"])), Ok((None, args(&["--info"]))));
        assert_eq!(take_option(args(&["--lang", "en", "--catalog-json", "c.json"])), Ok((Some("en"), args(&["--catalog-json", "c.json"]))));
        assert_eq!(take_option(args(&["x.projekt", "--lang", "fr"])), Ok((Some("fr"), args(&["x.projekt"]))));
    }

    #[test]
    fn a_missing_or_unknown_language_is_an_error() {
        assert!(take_option(args(&["--lang"])).is_err());
        assert!(take_option(args(&["--lang", "xx"])).is_err());
    }
}
