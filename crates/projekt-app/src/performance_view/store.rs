//! What the performance view remembers between launches.
//!
//! It lives in the preferences (the configuration folder, `performance_view.txt`), not in the
//! project: the project file keeps only the graph, and the view is a way of playing it, like the
//! frame rate limit. The ids are checked against the open project when they are used, so a
//! project without the remembered output or panel falls back to the first one.

/// Remembered state, as a text of `key=value` lines.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Stored {
    /// The view replaces the editor.
    pub active: bool,
    /// Id of the output node shown in the preview.
    pub output: Option<u64>,
    /// Id of the control panel shown.
    pub panel: Option<u64>,
    /// Seconds of the fade to black.
    pub fade: Option<f32>,
    /// The preview column is shown.
    pub preview_open: Option<bool>,
    /// Share of the width taken by the preview column.
    pub preview_width: Option<f32>,
}

impl Stored {
    pub fn to_text(&self) -> String {
        let mut text = format!("active={}\n", self.active);
        if let Some(o) = self.output {
            text.push_str(&format!("output={o}\n"));
        }
        if let Some(p) = self.panel {
            text.push_str(&format!("panel={p}\n"));
        }
        if let Some(f) = self.fade {
            text.push_str(&format!("fade={f}\n"));
        }
        if let Some(o) = self.preview_open {
            text.push_str(&format!("preview_open={o}\n"));
        }
        if let Some(w) = self.preview_width {
            text.push_str(&format!("preview_width={w}\n"));
        }
        text
    }

    /// Reads a text; unknown or invalid lines are ignored.
    pub fn from_text(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            match key.trim() {
                "active" => s.active = value == "true",
                "output" => s.output = value.parse().ok(),
                "panel" => s.panel = value.parse().ok(),
                "fade" => s.fade = value.parse::<f32>().ok().filter(|f| f.is_finite()),
                "preview_open" => s.preview_open = value.parse().ok(),
                "preview_width" => s.preview_width = value.parse::<f32>().ok().filter(|f| f.is_finite()),
                _ => {}
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_survives_a_round_trip() {
        let s = Stored { active: true, output: Some(7), panel: Some(2), fade: Some(1.5), preview_open: Some(false), preview_width: Some(0.4) };
        assert_eq!(Stored::from_text(&s.to_text()), s);
        let empty = Stored::default();
        assert_eq!(Stored::from_text(&empty.to_text()), empty);
    }

    #[test]
    fn garbage_is_ignored() {
        let s = Stored::from_text("active=maybe\noutput=abc\nfade=nan\nnonsense\nother=1\npanel=3");
        assert_eq!(s, Stored { active: false, output: None, panel: Some(3), fade: None, preview_open: None, preview_width: None });
        assert_eq!(Stored::from_text(""), Stored::default());
    }
}
