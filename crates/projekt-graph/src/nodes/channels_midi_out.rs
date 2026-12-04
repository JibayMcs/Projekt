//! MIDI output: channels sent as control changes, notes and wheels to a MIDI port.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

/// Number of mapping rows (parameters `m<n>_*`).
pub(super) const ROWS: i32 = 16;

/// A parameter of a mapping row: its label carries the row number, so it is given here rather
/// than looked up per identifier.
fn row_param(id: String, default: ParamValue, label: String) -> ParamDef {
    let mut p = ParamDef::new(&id, default);
    p.label = label;
    p
}

fn with_choices(mut p: ParamDef, labels: Vec<String>) -> ParamDef {
    p = p.choices(labels.len());
    p.choices = labels;
    p
}

fn definition() -> NodeKindDef {
    let def = NodeKindDef::new("channels.midi_out", "channels")
        // Optional: unlinking it must still evaluate the node, which then releases its notes.
        .with_optional_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("port_mode", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("port_name", ParamValue::Text("Projekt".into())))
        .with_param(ParamDef::new("solo", ParamValue::Int(0)).range(0.0, ROWS as f32))
        .with_param(ParamDef::new("max_rate", ParamValue::Float(60.0)).range(1.0, 1000.0).unit("Hz"))
        .with_param(ParamDef::new("deadband", ParamValue::Float(0.0)).range(0.0, 0.5))
        .with_param(ParamDef::new("note_length", ParamValue::Float(100.0)).range(1.0, 10000.0).unit("ms"));
    mapping_rows(def)
}

/// Adds the [`ROWS`] mapping rows (`m<n>_*`), shared with `ableton.control`.
pub(super) fn mapping_rows(mut def: NodeKindDef) -> NodeKindDef {
    let types = vec![
        projekt_i18n::t!("node.channels.midi_out.type.cc7"),
        projekt_i18n::t!("node.channels.midi_out.type.cc14"),
        projekt_i18n::t!("node.channels.midi_out.type.note_trigger"),
        projekt_i18n::t!("node.channels.midi_out.type.note_gate"),
        projekt_i18n::t!("node.channels.midi_out.type.pitch_bend"),
        projekt_i18n::t!("node.channels.midi_out.type.pressure"),
        projekt_i18n::t!("node.channels.midi_out.type.program"),
    ];
    let curves = vec![
        projekt_i18n::t!("node.channels.midi_out.curve.linear"),
        projekt_i18n::t!("node.channels.midi_out.curve.exponential"),
        projekt_i18n::t!("node.channels.midi_out.curve.logarithmic"),
    ];
    for n in 1..=ROWS {
        let text = |value: &str| ParamValue::Text(value.into());
        let rows = [
            row_param(format!("m{n}_enabled"), ParamValue::Bool(true), projekt_i18n::t!("node.channels.midi_out.row.enabled", n = n)),
            row_param(format!("m{n}_channel"), text(""), projekt_i18n::t!("node.channels.midi_out.row.channel", n = n)),
            with_choices(row_param(format!("m{n}_type"), ParamValue::Int(0), projekt_i18n::t!("node.channels.midi_out.row.type", n = n)), types.clone()),
            // Defaults 20 to 35: controllers without a standard meaning.
            row_param(format!("m{n}_number"), ParamValue::Int(19 + n), projekt_i18n::t!("node.channels.midi_out.row.number", n = n)).range(0.0, 127.0),
            row_param(format!("m{n}_midi_channel"), ParamValue::Int(1), projekt_i18n::t!("node.channels.midi_out.row.midi_channel", n = n)).range(1.0, 16.0),
            row_param(format!("m{n}_min"), ParamValue::Float(0.0), projekt_i18n::t!("node.channels.midi_out.row.min", n = n)),
            row_param(format!("m{n}_max"), ParamValue::Float(1.0), projekt_i18n::t!("node.channels.midi_out.row.max", n = n)),
            with_choices(row_param(format!("m{n}_curve"), ParamValue::Int(0), projekt_i18n::t!("node.channels.midi_out.row.curve", n = n)), curves.clone()),
            row_param(format!("m{n}_velocity"), ParamValue::Int(100), projekt_i18n::t!("node.channels.midi_out.row.velocity", n = n)).range(1.0, 127.0),
            row_param(format!("m{n}_velocity_channel"), text(""), projekt_i18n::t!("node.channels.midi_out.row.velocity_channel", n = n)),
        ];
        for p in rows {
            def = def.with_param(p);
        }
    }
    def
}

define_node!(definition);
