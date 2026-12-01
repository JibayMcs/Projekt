//! Trigger: detects a rising crossing of a threshold and produces a pulse
//! or an attack / hold / release envelope.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.trigger", "Déclencheur", "Canaux").with_channel("trigger")
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("channel", "Canal suivi", ParamValue::Text("valeur".into())))
        .with_param(ParamDef::new("threshold", "Seuil", ParamValue::Float(0.5)))
        .with_param(ParamDef::new("mode", "Mode", ParamValue::Int(0)).choices(&["Impulsion", "Enveloppe"]))
        .with_param(ParamDef::new("duration", "Durée de l'impulsion", ParamValue::Float(0.25)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("attack", "Attaque", ParamValue::Float(0.05)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("hold", "Maintien", ParamValue::Float(0.5)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("release", "Relâche", ParamValue::Float(0.5)).range(0.0, 60.0).unit("s"))
}

define_node!(definition);
