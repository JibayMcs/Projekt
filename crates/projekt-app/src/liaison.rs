//! Liaison d'un paramètre numérique à un canal, dans le panneau de paramètres : bouton
//! « Lier », choix du nœud Canaux et du canal, échelle, décalage, plage, délier. Tout passe
//! par `BindParam` / `UnbindParam` appliqués à l'historique.

use egui::{Color32, RichText};
use projekt_engine::Engine;
use projekt_graph::{Command, Graph, History, Binding, NodeId, ParamDef, ParamKind, ParamValue, PortType, registry};

use crate::sync::appliquer;

/// Vrai si le paramètre peut être lié à un canal (numérique).
pub fn est_liable(p: &ParamDef) -> bool {
    p.choices.is_empty() && matches!(p.type_, ParamKind::Float | ParamKind::Int | ParamKind::Vec2 | ParamKind::Vec3 | ParamKind::Color)
}

/// Nœuds du graphe qui produisent des canaux (sources possibles d'une liaison), au niveau
/// du nœud `cible` (une liaison ne traverse pas la frontière d'un composant).
pub fn sources(g: &Graph, cible: NodeId) -> Vec<(NodeId, String)> {
    let niveau = g.parent_of(cible);
    g.children(niveau)
        .filter(|n| registry().get(&n.kind).is_some_and(|k| k.outputs.iter().any(|s| s.type_ == PortType::Channels)))
        .map(|n| (n.id, n.name.clone()))
        .collect()
}

/// Texte de la valeur courante d'un paramètre lié.
pub fn texte_valeur(v: &ParamValue) -> String {
    match v {
        ParamValue::Float(x) => crate::theme::format_valeur(*x),
        ParamValue::Int(x) => format!("{x}"),
        ParamValue::Vec2(x) => crate::theme::format_valeur(x[0]),
        ParamValue::Vec3(x) => crate::theme::format_valeur(x[0]),
        ParamValue::Color(x) => crate::theme::format_valeur(x[0]),
        _ => String::new(),
    }
}

/// Résumé d'une liaison pour la pastille du graphe : « param <- Source.canal ».
pub fn resume(g: &Graph, param: &str, l: &Binding) -> String {
    let source = g.node(l.source).map_or("?", |n| n.name.as_str());
    format!("{param} <- {source}.{}", l.channel)
}

/// Source d'une liaison : « Source.canal ».
pub fn source_canal(g: &Graph, l: &Binding) -> String {
    format!("{}.{}", g.node(l.source).map_or("?", |n| n.name.as_str()), l.channel)
}

/// Ligne de liaison sous le contrôle d'un paramètre. Renvoie un message d'erreur éventuel.
pub fn ligne(ui: &mut egui::Ui, h: &mut History, moteur: &Engine, n: NodeId, p: &ParamDef, geste: u64) -> Option<String> {
    let mut erreur = None;
    let existante = h.graph().node(n).and_then(|x| x.bindings.get(&p.id)).cloned();
    let Some(mut l) = existante else {
        ui.horizontal(|ui| {
            ui.menu_button("Lier à un canal", |ui| {
                let sources = sources(h.graph(), n);
                if sources.is_empty() {
                    ui.weak("Aucun nœud Canaux dans le graphe.");
                }
                for (src, nom) in sources {
                    ui.menu_button(&nom, |ui| {
                        let canaux: Vec<String> = moteur.canaux(src).iter().map(|(c, _)| c.clone()).collect();
                        if canaux.is_empty() {
                            ui.weak("Aucun canal évalué.");
                        }
                        for c in canaux {
                            if ui.button(&c).clicked() {
                                let cmd = Command::BindParam { node: n, param: p.id.clone(), binding: Binding::new(src, &c) };
                                if let Err(e) = appliquer(h, cmd, None) {
                                    erreur = Some(e);
                                }
                                ui.close();
                            }
                        }
                    });
                }
            });
        });
        return erreur;
    };

    let g = h.graph();
    let source_absent = g.node(l.source).is_none();
    let mut a_changer = false;
    let mut delier = false;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            crate::theme::icone_modulation(ui, crate::theme::MODULATION);
            ui.label(RichText::new("Modulé").strong().color(crate::theme::MODULATION));
            match moteur.valeur_liee(n, &p.id) {
                Some(v) => ui.monospace(texte_valeur(v)),
                None => ui.weak("valeur de base"),
            };
            if ui.small_button("Délier").clicked() {
                delier = true;
            }
        });
        // Nœud source et canal.
        let sources = sources(g, n);
        let nom_source = |id: NodeId| g.node(id).map_or_else(|| "?".to_string(), |x| x.name.clone());
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt(("liaison-source", n.0, &p.id))
                .selected_text(nom_source(l.source))
                .show_ui(ui, |ui| {
                    for (id, nom) in &sources {
                        if ui.selectable_label(*id == l.source, nom).clicked() && *id != l.source {
                            l.source = *id;
                            a_changer = true;
                        }
                    }
                });
            let canaux: Vec<String> = moteur.canaux(l.source).iter().map(|(c, _)| c.clone()).collect();
            egui::ComboBox::from_id_salt(("liaison-canal", n.0, &p.id)).selected_text(l.channel.clone()).show_ui(ui, |ui| {
                for c in &canaux {
                    if ui.selectable_label(*c == l.channel, c).clicked() && *c != l.channel {
                        l.channel = c.clone();
                        a_changer = true;
                    }
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label("Échelle");
            a_changer |= ui.add(egui::DragValue::new(&mut l.scale).speed(0.01)).changed();
            ui.label("Décalage");
            a_changer |= ui.add(egui::DragValue::new(&mut l.offset).speed(0.01)).changed();
        });
        ui.horizontal(|ui| {
            let mut bornee = l.range.is_some();
            if ui.checkbox(&mut bornee, "Borner").changed() {
                l.range = bornee.then(|| [p.min.unwrap_or(0.0), p.max.unwrap_or(1.0)]);
                a_changer = true;
            }
            if let Some(pl) = &mut l.range {
                a_changer |= ui.add(egui::DragValue::new(&mut pl[0]).speed(0.01)).changed();
                ui.label("à");
                a_changer |= ui.add(egui::DragValue::new(&mut pl[1]).speed(0.01)).changed();
            }
        });
        if source_absent {
            ui.colored_label(Color32::from_rgb(255, 130, 130), "Nœud source introuvable.");
        }
        if let Some(a) = moteur.avertissement(n) {
            ui.colored_label(Color32::from_rgb(240, 190, 80), a);
        }
    });
    let cmd = if delier {
        Some(Command::UnbindParam { node: n, param: p.id.clone() })
    } else if a_changer {
        Some(Command::BindParam { node: n, param: p.id.clone(), binding: l })
    } else {
        None
    };
    if let Some(cmd) = cmd {
        // Un geste continu (DragValue) forme une seule entrée d'historique.
        let cle = format!("liaison:{}:{}:{geste}", n.0, p.id);
        let cle = (!delier).then_some(cle.as_str());
        if let Err(e) = appliquer(h, cmd, cle) {
            erreur = Some(e);
        }
    }
    erreur
}
