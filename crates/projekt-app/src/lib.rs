//! Projekt v3 application: egui node editor, wgpu previews and output window.
//!
//! The windowless logic (editor to commands synchronization, project, code) is
//! testable on its own; [`app`] holds the eframe interface.

pub mod help;
pub mod bench;
pub mod calibration;
pub mod icon;
pub mod previews;
pub mod app;
pub mod library;
pub mod frame_rate;
pub mod recent;
pub mod catalog;
pub mod convert;
pub mod cli;
pub mod code;
pub mod code_editor;
pub mod code_window;
pub mod comments;
pub mod curves;
pub mod expression_field;
pub mod cues_panel;
pub mod keyframes_editor;
pub mod subtitles_editor;
pub mod channels_input;
pub mod drop;
pub mod audio_diagnostics;
pub mod camera_input;
pub mod share_input;
pub mod depth;
pub mod depth_files;
pub mod depth_window;
pub mod export;
pub mod export_window;
pub mod file_dialogs;
pub mod framing;
pub mod mapping;
pub mod projectors;
pub mod screens;
pub mod simulation;
pub mod gui_test;
pub mod gpu;
pub mod binding;
pub mod master;
pub mod midi_learn;
pub mod mcp;
mod instance_lock;
pub mod journal;
pub mod language;
pub mod update;
pub mod layout;
pub mod preview_modes;
pub mod panels;
pub mod performance;
pub mod phone_link;
pub mod performance_view;
pub mod clipboard;
pub mod project;
pub mod search;
pub mod surfaces_panel;
pub mod sync;
pub mod theme;
pub mod toasts;
pub mod view;

/// Projekt version, read from the workspace.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_version_is_set() {
        assert!(!super::version().is_empty());
    }
}
