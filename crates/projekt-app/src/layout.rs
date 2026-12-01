//! Interface layout remembered between two sessions: panel widths, displayed
//! left panel. `layout.txt` text file of the configuration (`key=value`, one per line).

/// Panel shown on the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Left {
    #[default]
    Library,
    Tree,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub left: f32,
    pub right: f32,
    pub left_open: bool,
    pub tab_left: Left,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            left: 250.0,
            right: 340.0,
            left_open: true,
            tab_left: Left::Library,
        }
    }
}

/// Width bounds: a damaged file must not make the interface unusable.
pub const WIDTH_MIN: f32 = 160.0;
pub const WIDTH_MAX: f32 = 700.0;

impl Layout {
    pub fn from_text(text: &str) -> Self {
        let mut m = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            let width = || {
                value
                    .parse::<f32>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .map(|v| v.clamp(WIDTH_MIN, WIDTH_MAX))
            };
            match key {
                "left" => m.left = width().unwrap_or(m.left),
                "right" => m.right = width().unwrap_or(m.right),
                "left_open" => m.left_open = value != "0",
                "left_tab" => {
                    m.tab_left = if value == "tree" {
                        Left::Tree
                    } else {
                        Left::Library
                    };
                }
                _ => {}
            }
        }
        m
    }

    pub fn to_text(&self) -> String {
        format!(
            "left={:.0}\nright={:.0}\nleft_open={}\nleft_tab={}\n",
            self.left,
            self.right,
            u8::from(self.left_open),
            if self.tab_left == Left::Tree {
                "tree"
            } else {
                "library"
            }
        )
    }

    // Two layouts differing by only a pixel are the same (avoids writing the
    // file every frame while dragging a separator).
    pub fn equivalent(&self, other: &Self) -> bool {
        (self.left - other.left).abs() < 1.0
            && (self.right - other.right).abs() < 1.0
            && self.left_open == other.left_open
            && self.tab_left == other.tab_left
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_round_trips() {
        let m = Layout {
            left: 301.0,
            right: 412.0,
            left_open: false,
            tab_left: Left::Tree,
        };
        assert_eq!(Layout::from_text(&m.to_text()), m);
    }

    #[test]
    fn a_damaged_file_gives_reasonable_values() {
        let m = Layout::from_text(
            "left=-4\nright=abc\nnonsense\nleft_open=1\nleft_tab=zzz",
        );
        assert_eq!(m.left, WIDTH_MIN);
        assert_eq!(m.right, Layout::default().right);
        assert!(m.left_open);
        assert_eq!(m.tab_left, Left::Library);
        assert_eq!(Layout::from_text(""), Layout::default());
    }

    #[test]
    fn a_one_pixel_difference_is_not_a_change() {
        let a = Layout::default();
        let b = Layout {
            left: a.left + 0.4,
            ..a
        };
        assert!(a.equivalent(&b));
        assert!(!a.equivalent(&Layout {
            right: a.right + 3.0,
            ..a
        }));
    }
}
