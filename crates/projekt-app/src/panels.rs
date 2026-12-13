//! "Panels" window: build control panels (grids of faders, knobs, pads...) and play them.
//!
//! The data lives in the graph (`projekt_graph::panel`), every change goes through commands so it
//! is undoable. This module is the user interface:
//! - [`grid`]: pure placement of the widgets on the grid (collisions, move, resize);
//! - [`values`]: pure conversions between a parameter value and the position of a control, and the
//!   choice of the widget types offered for a parameter;
//! - [`midi`]: the MIDI triggers of the pads and of GO / back, and their learning;
//! - [`play`]: drawing and playing one widget;
//! - [`window`]: the window itself (tabs, edit mode, play mode, docking).

pub mod grid;
pub mod midi;
pub mod play;
pub mod values;
pub mod window;

pub use window::{Env, PanelsWindow};
