//! Affichage des nœuds dans egui-snarl. Toute action de l'utilisateur est traduite en
//! `Command` appliquée par l'`History` : le viewer ne touche jamais au graphe directement
//! (ni au `Snarl`, qui est resynchronisé depuis le graphe à l'image suivante).

use egui::{Color32, Stroke, emath::TSTransform, load::SizedTexture, vec2};
use egui_snarl::ui::{PinInfo, SnarlViewer};
use egui_snarl::{InPin, NodeId as SNode, OutPin, Snarl};
use projekt_engine::Engine;
use projekt_graph::{Command, History, NodeId, PortType, registry};

use crate::apercus::Apercus;
use crate::sync::{self, appliquer};

pub const MINIATURE: egui::Vec2 = egui::vec2(168.0, 94.5);

pub fn couleur_port(t: PortType) -> Color32 {
    match t {
        PortType::Texture => Color32::from_rgb(235, 150, 50),
        PortType::Canaux => Color32::from_rgb(90, 200, 120),
        PortType::Geometrie => Color32::from_rgb(90, 150, 240),
        PortType::Valeur => Color32::from_rgb(190, 190, 200),
    }
}

/// Menu d'ajout avec recherche par libellé. Renvoie le type de nœud choisi.
pub fn menu_ajout(ui: &mut egui::Ui, recherche: &mut String, focus: bool) -> Option<String> {
    let r = ui.add(egui::TextEdit::singleline(recherche).hint_text("Rechercher un nœud…").desired_width(220.0));
    if focus {
        r.request_focus();
    }
    let filtre = recherche.trim().to_lowercase();
    let correspond = |libelle: &str, categorie: &str, id: &str| {
        filtre.is_empty()
            || libelle.to_lowercase().contains(&filtre)
            || categorie.to_lowercase().contains(&filtre)
            || id.to_lowercase().contains(&filtre)
    };
    let mut choix = None;
    let mut premier: Option<String> = None;
    egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
        let mut categorie_courante = "";
        for def in registry().list().filter(|d| correspond(&d.libelle, &d.categorie, &d.id)) {
            if def.categorie != categorie_courante {
                categorie_courante = &def.categorie;
                ui.weak(&def.categorie);
            }
            premier.get_or_insert_with(|| def.id.clone());
            if ui.button(&def.libelle).clicked() {
                choix = Some(def.id.clone());
            }
        }
    });
    if choix.is_none() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        choix = premier;
    }
    choix
}

/// Données et sorties de l'affichage d'une image de l'éditeur.
pub struct Vue<'a> {
    pub history: &'a mut History,
    pub moteur: &'a Engine,
    pub apercus: &'a Apercus,
    pub geste: u64,
    pub message: &'a mut Option<String>,
    pub recherche: &'a mut String,
    pub transform: &'a mut TSTransform,
}

impl Vue<'_> {
    fn essayer(&mut self, cmd: Command) {
        if let Err(e) = appliquer(self.history, cmd, None) {
            *self.message = Some(e);
        }
    }

    fn kind_de(&self, n: NodeId) -> Option<&'static projekt_graph::NodeKindDef> {
        let kind = &self.history.graph().node(n)?.kind;
        registry().get(kind)
    }
}

impl SnarlViewer<NodeId> for Vue<'_> {
    fn title(&mut self, node: &NodeId) -> String {
        self.history.graph().node(*node).map(|n| n.nom.clone()).unwrap_or_else(|| "?".into())
    }

    fn node_frame(
        &mut self,
        default: egui::Frame,
        node: SNode,
        _inputs: &[InPin],
        _outputs: &[OutPin],
        snarl: &Snarl<NodeId>,
    ) -> egui::Frame {
        if self.moteur.erreur(snarl[node]).is_some() {
            default.stroke(Stroke::new(2.0, Color32::from_rgb(230, 60, 60))).fill(Color32::from_rgb(60, 24, 24))
        } else {
            default
        }
    }

    fn header_frame(
        &mut self,
        default: egui::Frame,
        node: SNode,
        _inputs: &[InPin],
        _outputs: &[OutPin],
        snarl: &Snarl<NodeId>,
    ) -> egui::Frame {
        if self.moteur.erreur(snarl[node]).is_some() { default.fill(Color32::from_rgb(140, 36, 36)) } else { default }
    }

    fn inputs(&mut self, node: &NodeId) -> usize {
        self.kind_de(*node).map_or(0, |k| k.entrees.len())
    }

    fn outputs(&mut self, node: &NodeId) -> usize {
        self.kind_de(*node).map_or(0, |k| k.sorties.len())
    }

    fn show_input(&mut self, pin: &InPin, ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) -> impl egui_snarl::ui::SnarlPin + 'static {
        let def = self.kind_de(snarl[pin.id.node]).and_then(|k| k.entrees.get(pin.id.input));
        match def {
            Some(p) => {
                ui.label(&p.nom);
                PinInfo::circle().with_fill(couleur_port(p.type_)).with_wire_color(couleur_port(p.type_))
            }
            None => PinInfo::circle(),
        }
    }

    fn show_output(&mut self, pin: &OutPin, ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) -> impl egui_snarl::ui::SnarlPin + 'static {
        let def = self.kind_de(snarl[pin.id.node]).and_then(|k| k.sorties.get(pin.id.output));
        match def {
            Some(p) => {
                ui.label(&p.nom);
                PinInfo::circle().with_fill(couleur_port(p.type_)).with_wire_color(couleur_port(p.type_))
            }
            None => PinInfo::circle(),
        }
    }

    fn has_body(&mut self, node: &NodeId) -> bool {
        self.kind_de(*node).is_some_and(|k| {
            k.sorties.iter().any(|p| p.type_ == PortType::Texture) || k.id == "sortie.ecran" || k.id == "valeur.lfo"
        }) || self.moteur.erreur(*node).is_some()
            || self.history.graph().node(*node).is_some_and(|n| !n.liaisons.is_empty())
    }

    fn show_body(&mut self, node: SNode, _inputs: &[InPin], _outputs: &[OutPin], ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        let id = snarl[node];
        if let Some(v) = self.moteur.valeur(id) {
            ui.monospace(format!("{v:+.3}"));
        }
        let veut_image = self
            .kind_de(id)
            .is_some_and(|k| k.sorties.iter().any(|p| p.type_ == PortType::Texture) || k.id == "sortie.ecran");
        if veut_image {
            match self.apercus.id(id) {
                Some(t) => {
                    ui.add(egui::Image::new(SizedTexture::new(t, MINIATURE)));
                }
                None => {
                    let (r, _) = ui.allocate_exact_size(MINIATURE, egui::Sense::hover());
                    ui.painter().rect_filled(r, 2.0, Color32::from_gray(20));
                }
            }
        }
        // Pastille de liaison : « param ← Source.canal » et valeur courante animée.
        if let Some(n) = self.history.graph().node(id) {
            for (param, l) in &n.liaisons {
                let valeur = self.moteur.valeur_liee(id, param).map(crate::liaison::texte_valeur).unwrap_or_default();
                let texte = format!("⛓ {}  {valeur}", crate::liaison::resume(self.history.graph(), param, l));
                ui.label(egui::RichText::new(texte).small().color(Color32::from_rgb(90, 200, 120)));
            }
        }
        if let Some(e) = self.moteur.avertissement(id) {
            ui.label(egui::RichText::new(e).small().color(Color32::from_rgb(240, 190, 80)));
        }
        if let Some(e) = self.moteur.erreur(id) {
            let court: String = e.lines().take(4).collect::<Vec<_>>().join("\n");
            ui.add_sized(
                vec2(MINIATURE.x, 0.0),
                egui::Label::new(egui::RichText::new(court).color(Color32::from_rgb(255, 130, 130)).small()).wrap(),
            );
        }
    }

    fn has_graph_menu(&mut self, _pos: egui::Pos2, _snarl: &mut Snarl<NodeId>) -> bool {
        true
    }

    fn show_graph_menu(&mut self, pos: egui::Pos2, ui: &mut egui::Ui, _snarl: &mut Snarl<NodeId>) {
        ui.label("Ajouter un nœud");
        if let Some(kind) = menu_ajout(ui, self.recherche, true) {
            self.essayer(Command::AddNode { kind, position: [pos.x, pos.y], nom: None });
            self.recherche.clear();
            ui.close();
        }
    }

    fn has_node_menu(&mut self, _node: &NodeId) -> bool {
        true
    }

    fn show_node_menu(&mut self, node: SNode, _i: &[InPin], _o: &[OutPin], ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        let id = snarl[node];
        if ui.button("Supprimer").clicked() {
            self.essayer(Command::RemoveNode { node: id });
            ui.close();
        }
        if ui.button("Délier toutes les entrées").clicked() {
            let liens: Vec<_> = self.history.graph().links().filter(|l| l.to.node == id).cloned().collect();
            self.essayer(Command::Batch(liens.iter().map(sync::commande_delier).collect()));
            ui.close();
        }
    }

    fn connect(&mut self, from: &OutPin, to: &InPin, snarl: &mut Snarl<NodeId>) {
        let (a, b) = (snarl[from.id.node], snarl[to.id.node]);
        let g = self.history.graph();
        let (Some(po), Some(pi)) = (sync::nom_sortie(g, a, from.id.output), sync::nom_entree(g, b, to.id.input)) else {
            return;
        };
        let cmd = sync::commande_relier(g, (a, &po), (b, &pi));
        self.essayer(cmd);
    }

    fn disconnect(&mut self, from: &OutPin, to: &InPin, snarl: &mut Snarl<NodeId>) {
        let (a, b) = (snarl[from.id.node], snarl[to.id.node]);
        let g = self.history.graph();
        let (Some(po), Some(pi)) = (sync::nom_sortie(g, a, from.id.output), sync::nom_entree(g, b, to.id.input)) else {
            return;
        };
        self.essayer(Command::Disconnect { from: (a, po), to: (b, pi) });
    }

    fn drop_inputs(&mut self, pin: &InPin, snarl: &mut Snarl<NodeId>) {
        let n = snarl[pin.id.node];
        if let Some(port) = sync::nom_entree(self.history.graph(), n, pin.id.input) {
            let cmd = sync::commande_vider_entree(self.history.graph(), n, &port);
            self.essayer(cmd);
        }
    }

    fn drop_outputs(&mut self, pin: &OutPin, snarl: &mut Snarl<NodeId>) {
        let n = snarl[pin.id.node];
        if let Some(port) = sync::nom_sortie(self.history.graph(), n, pin.id.output) {
            let cmd = sync::commande_vider_sortie(self.history.graph(), n, &port);
            self.essayer(cmd);
        }
    }

    fn current_transform(&mut self, to_global: &mut TSTransform, _snarl: &mut Snarl<NodeId>) {
        *self.transform = *to_global;
    }
}
