//! Table: the rows of a CSV or TSV text (typed in, or read from a file) published as channels,
//! one per numeric column, for the row chosen by `row` or by a channel of the input. The text
//! cells are read by the expressions with `cell("name", row, "column")`.

use crate::{KIND_TABLE, NodeKindDef, ParamDef, ParamValue, PortType, define_node};

const DEFAULT_TEXT: &str = "title,value\nIntro,0\nChorus,1\n";

fn definition() -> NodeKindDef {
    NodeKindDef::new(KIND_TABLE, "channels")
        .with_channel("row")
        .with_channel("rows")
        .with_optional_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("text", ParamValue::Text(DEFAULT_TEXT.into())).multiline())
        .with_param(ParamDef::new("file", ParamValue::Text(String::new())).file(&["csv", "tsv", "txt"]))
        .with_param(ParamDef::new("separator", ParamValue::Int(0)).choices(5))
        .with_param(ParamDef::new("header", ParamValue::Bool(true)))
        .with_param(ParamDef::new("row", ParamValue::Float(0.0)))
        .with_param(ParamDef::new("channel", ParamValue::Text(String::new())))
        .with_param(ParamDef::new("loop", ParamValue::Bool(false)))
        .with_param(ParamDef::new("interpolate", ParamValue::Bool(false)))
}

define_node!(definition);
