//! Version indicator of the status bar: its text, its tooltip, and whether a click is possible.
//! A click runs the same action as Help > "Check for updates" (see `App::search_update`): it
//! searches for a new version, or reopens the banner when a newer version is already known.
//! Pure logic, no interface: the application only draws what [`indicator`] returns.

use projekt_i18n::t;

/// What the status bar shows for the version of the application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Indicator {
    /// Text of the indicator: the current version, or the current version and the newer one.
    pub text: String,
    /// Tooltip shown on hover.
    pub tooltip: String,
    /// A newer version is known: the text takes the accent color.
    pub accent: bool,
    /// A check or an installation is running: a spinner is shown.
    pub busy: bool,
    /// A click is accepted (never while a check or an installation runs).
    pub clickable: bool,
}

/// `current`: version of the running application. `available`: newer version known and not
/// ignored. `busy`: a check or an installation is in progress.
pub fn indicator(current: &str, available: Option<&str>, busy: bool) -> Indicator {
    let text = match available {
        Some(latest) => t!("status.version.available", version = current, latest = latest),
        None => t!("status.version.label", version = current),
    };
    let tooltip = match (busy, available.is_some()) {
        (true, _) => t!("status.version.tooltip_busy"),
        (false, true) => t!("status.version.tooltip_available"),
        (false, false) => t!("status.version.tooltip"),
    };
    Indicator { text, tooltip, accent: available.is_some(), busy, clickable: !busy }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURRENT: &str = "0.4.0";
    const LATEST: &str = "0.4.1";

    #[test]
    fn idle_shows_the_version_and_accepts_a_click() {
        let i = indicator(CURRENT, None, false);
        assert_eq!(i.text, t!("status.version.label", version = CURRENT));
        assert_eq!(i.tooltip, t!("status.version.tooltip"));
        assert!(i.clickable && !i.busy && !i.accent);
    }

    #[test]
    fn busy_shows_a_spinner_and_blocks_the_click() {
        for available in [None, Some(LATEST)] {
            let i = indicator(CURRENT, available, true);
            assert_eq!(i.tooltip, t!("status.version.tooltip_busy"));
            assert!(i.busy && !i.clickable);
        }
    }

    #[test]
    fn known_update_names_both_versions_in_accent() {
        let i = indicator(CURRENT, Some(LATEST), false);
        assert_eq!(i.text, t!("status.version.available", version = CURRENT, latest = LATEST));
        assert_eq!(i.tooltip, t!("status.version.tooltip_available"));
        assert!(i.accent && i.clickable && !i.busy);
    }

    #[test]
    fn texts_come_from_the_catalog() {
        assert!(projekt_i18n::missing().is_empty(), "missing keys: {:?}", projekt_i18n::missing());
    }
}
