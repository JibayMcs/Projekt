//! The "game" panel: a panel built from the presets and cues of the project, ready to play.
//!
//! Pure: the layout is computed from the presets (in project order) and from the number of cues,
//! without the graph and without drawing. The panel is one `Command::AddPanel`, so creating it is
//! one undo step.
//!
//! Layout, on [`COLUMNS`] columns: one pad per preset, four per row, in the order of the project;
//! then, when there are cues, a row with Back (on the left) and GO (on the rest of the row). A
//! project with neither presets nor cues gets a single text explaining how to add widgets.

use projekt_graph::{Panel, PresetId, Widget, WidgetKind, WidgetTarget};

/// Columns of the game panel.
pub const COLUMNS: u32 = 8;
/// Pads per row.
const PADS_PER_ROW: usize = 4;
/// Size of a pad, in cells: large enough to be hit from a distance.
const PAD_SPAN: [u32; 2] = [2, 2];
/// Size of the row of Back and GO, in cells.
const BACK_SPAN: [u32; 2] = [2, 2];
const GO_SPAN: [u32; 2] = [COLUMNS - 2, 2];
/// Size of the text shown when the project has neither presets nor cues, in cells.
const HINT_SPAN: [u32; 2] = [COLUMNS, 3];
/// The game panel named `name`. `presets`: the pads, as (identifier, name), in project order.
/// `cues`: number of cues of the project (Back and GO are added when there is at least one).
/// `hint`: the text shown when there is neither a preset nor a cue.
pub fn build(name: &str, hint: &str, presets: &[(PresetId, &str)], cues: usize) -> Panel {
    let mut panel = Panel::new(name, COLUMNS);
    for (i, (preset, label)) in presets.iter().enumerate() {
        let cell = [(i % PADS_PER_ROW) as u32 * PAD_SPAN[0], (i / PADS_PER_ROW) as u32 * PAD_SPAN[1]];
        // No colour of its own: the pad takes the colour of its preset, as every pad does
        // (`panels::play::preset_color`), so a preset looks the same here and in a hand-made pad.
        let mut pad = sized(WidgetKind::PresetPad, cell, PAD_SPAN);
        pad.label = (*label).to_string();
        pad.target = Some(WidgetTarget::Preset { preset: *preset });
        panel.widgets.push(pad);
    }
    let pad_rows = presets.len().div_ceil(PADS_PER_ROW) as u32;
    if cues > 0 {
        let row = pad_rows * PAD_SPAN[1];
        panel.widgets.push(sized(WidgetKind::CueBack, [0, row], BACK_SPAN));
        panel.widgets.push(sized(WidgetKind::CueGo, [BACK_SPAN[0], row], GO_SPAN));
    } else if presets.is_empty() {
        let mut text = sized(WidgetKind::Label, [0, 0], HINT_SPAN);
        text.label = hint.to_string();
        // A help text, not a title: the discreet colour of secondary text.
        let soft = crate::theme::TEXT_SOFT;
        text.color = Some([soft.r(), soft.g(), soft.b(), soft.a()]);
        panel.widgets.push(text);
    }
    panel
}

fn sized(kind: WidgetKind, cell: [u32; 2], span: [u32; 2]) -> Widget {
    let mut w = Widget::new(kind, cell);
    w.span = span;
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{Command, Graph, History};

    fn ids(n: u64) -> Vec<(PresetId, String)> {
        (1..=n).map(|i| (PresetId(i), format!("P{i}"))).collect()
    }

    fn view(list: &[(PresetId, String)]) -> Vec<(PresetId, &str)> {
        list.iter().map(|(id, name)| (*id, name.as_str())).collect()
    }

    fn cells(panel: &Panel) -> Vec<(WidgetKind, [u32; 2])> {
        panel.widgets.iter().map(|w| (w.kind, w.cell)).collect()
    }

    #[test]
    fn one_pad_per_preset_in_project_order() {
        let list = ids(3);
        let panel = build("Jeu", "hint", &view(&list), 0);
        assert_eq!(panel.name, "Jeu");
        assert_eq!(panel.columns, COLUMNS);
        let pads: Vec<_> = panel.widgets.iter().map(|w| (w.target.clone(), w.label.clone())).collect();
        assert_eq!(
            pads,
            vec![
                (Some(WidgetTarget::Preset { preset: PresetId(1) }), "P1".to_string()),
                (Some(WidgetTarget::Preset { preset: PresetId(2) }), "P2".to_string()),
                (Some(WidgetTarget::Preset { preset: PresetId(3) }), "P3".to_string()),
            ]
        );
        assert_eq!(cells(&panel), vec![(WidgetKind::PresetPad, [0, 0]), (WidgetKind::PresetPad, [2, 0]), (WidgetKind::PresetPad, [4, 0])]);
        assert!(panel.widgets.iter().all(|w| w.span == PAD_SPAN));
    }

    #[test]
    fn pads_wrap_to_a_new_row_after_four() {
        let list = ids(5);
        let panel = build("Jeu", "", &view(&list), 0);
        assert_eq!(panel.widgets[3].cell, [6, 0]);
        assert_eq!(panel.widgets[4].cell, [0, 2]);
    }

    #[test]
    fn back_and_go_come_on_the_row_under_the_pads() {
        let list = ids(5);
        let panel = build("Jeu", "", &view(&list), 2);
        let tail = &panel.widgets[5..];
        assert_eq!(tail.iter().map(|w| (w.kind, w.cell, w.span)).collect::<Vec<_>>(), vec![(WidgetKind::CueBack, [0, 4], BACK_SPAN), (WidgetKind::CueGo, [2, 4], GO_SPAN)]);
        assert!(tail.iter().all(|w| w.target.is_none() && w.label.is_empty()), "the labels are the default ones");
    }

    #[test]
    fn cues_without_presets_give_back_and_go_on_the_first_row() {
        let panel = build("Jeu", "hint", &[], 1);
        assert_eq!(cells(&panel), vec![(WidgetKind::CueBack, [0, 0]), (WidgetKind::CueGo, [2, 0])]);
    }

    #[test]
    fn an_empty_project_gets_one_text_and_no_control() {
        let panel = build("Jeu", "Add widgets", &[], 0);
        assert_eq!(panel.widgets.len(), 1);
        let text = &panel.widgets[0];
        assert_eq!((text.kind, text.cell, text.span, text.label.as_str()), (WidgetKind::Label, [0, 0], HINT_SPAN, "Add widgets"));
        assert!(text.target.is_none() && text.midi.is_none());
    }

    #[test]
    fn the_pads_take_the_colour_of_their_preset_not_a_palette_of_their_own() {
        let all = ids(7);
        let panel = build("Jeu", "", &view(&all), 0);
        assert!(panel.widgets.iter().all(|w| w.color.is_none()), "the colour comes from the preset (play::accent_of)");
    }

    #[test]
    fn the_panel_is_valid_and_is_one_undo_step() {
        let list = ids(9);
        let panel = build("Jeu", "hint", &view(&list), 3);
        let mut h = History::new(Graph::new());
        h.apply(Command::AddPanel { panel }).unwrap();
        assert_eq!(h.graph().panels().len(), 1);
        assert_eq!(h.graph().panels()[0].widgets.len(), 9 + 2);
        h.undo().unwrap();
        assert!(h.graph().panels().is_empty());
    }

    #[test]
    fn a_project_without_presets_or_cues_still_makes_a_valid_panel() {
        let panel = build("Jeu", "hint", &[], 0);
        let mut h = History::new(Graph::new());
        h.apply(Command::AddPanel { panel }).unwrap();
        assert_eq!(h.graph().panels()[0].widgets.len(), 1);
    }
}
