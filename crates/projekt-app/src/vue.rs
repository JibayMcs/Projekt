//! Affichage des nœuds dans egui-snarl. Toute action de l'utilisateur est traduite en
//! `Command` appliquée par l'`History` : le viewer ne touche jamais au graphe directement
//! (ni au `Snarl`, qui est resynchronisé depuis le graphe à l'image suivante).

use egui::{Color32, Rect, Stroke, emath::TSTransform, load::SizedTexture, vec2};
use egui_snarl::ui::{PinInfo, SnarlViewer};
use egui_snarl::{InPin, NodeId as SNode, OutPin, Snarl};
use projekt_engine::Engine;
use projekt_graph::{Command, Commentaire, GenreCommentaire, History, NodeId, PortRef, PortType, composant, registry};

use crate::apercus::Apercus;
use crate::courbes::{self, HistoriqueCanaux};
use crate::recherche::rechercher;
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

/// État d'une recherche de nœud : texte saisi et ligne choisie au clavier.
#[derive(Default)]
pub struct Recherche {
    pub texte: String,
    pub index: usize,
}

/// Menu d'ajout avec recherche approximative (libellé, identifiant, catégorie) et navigation
/// au clavier (flèches, Entrée). Renvoie le type de nœud choisi. Les entrées et sorties de
/// composant ne sont proposées que dans un composant (`dans_composant`).
pub fn menu_ajout(ui: &mut egui::Ui, recherche: &mut Recherche, focus: bool, dans_composant: bool) -> Option<String> {
    let r = ui.add(egui::TextEdit::singleline(&mut recherche.texte).hint_text("Rechercher un nœud…").desired_width(240.0));
    if focus {
        r.request_focus();
    }
    if r.changed() {
        recherche.index = 0;
    }
    let trouves = rechercher(&recherche.texte, registry().list().filter(|k| dans_composant || !composant::est_kind_port(&k.id)));
    let (bas, haut, entree) = ui.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
            i.key_pressed(egui::Key::Enter),
        )
    });
    let n = trouves.len();
    if n > 0 {
        if bas {
            recherche.index = (recherche.index + 1) % n;
        }
        if haut {
            recherche.index = (recherche.index + n - 1) % n;
        }
    }
    recherche.index = recherche.index.min(n.saturating_sub(1));
    let clavier = bas || haut;
    let par_categorie = recherche.texte.trim().is_empty();
    let mut choix = None;
    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
        let mut categorie_courante = "";
        for (i, def) in trouves.iter().enumerate() {
            if par_categorie && def.categorie != categorie_courante {
                categorie_courante = &def.categorie;
                ui.weak(&def.categorie);
            }
            let choisi = i == recherche.index;
            let rep = ui.horizontal(|ui| {
                let rep = ui.selectable_label(choisi, &def.libelle);
                if !par_categorie {
                    ui.weak(&def.categorie);
                }
                rep
            });
            if choisi && clavier {
                rep.inner.scroll_to_me(None);
            }
            if rep.inner.clicked() {
                choix = Some(def.id.clone());
            }
        }
        if trouves.is_empty() {
            ui.weak("Aucun nœud ne correspond.");
        }
    });
    if choix.is_none() && entree {
        choix = trouves.get(recherche.index).map(|d| d.id.clone());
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
    pub recherche: &'a mut Recherche,
    pub transform: &'a mut TSTransform,
    /// Vue à imposer à cette image (cadrer la sélection, tout cadrer).
    pub cible: &'a mut Option<TSTransform>,
    pub courbes: &'a HistoriqueCanaux,
    /// Temps du moteur, pour faire défiler les courbes.
    pub temps: f32,
    /// Nœuds sélectionnés en dehors de l'éditeur (Ctrl+A, collage), à mettre en évidence.
    pub surlignes: &'a [NodeId],
    /// Composant affiché (`None` : racine) : les nœuds ajoutés y sont créés.
    pub niveau: Option<NodeId>,
    /// Composant dans lequel entrer (double-clic sur son titre, menu du nœud).
    pub entrer: &'a mut Option<NodeId>,
    /// Aide d'essai (`PROJEKT_ESSAI=1`) : en-têtes affichés cette image, à relever. `None` hors essai.
    pub titres: Option<&'a mut Vec<(NodeId, String, Rect)>>,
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

    /// Nœud calculé montré par un composant : la source de sa première sortie Texture.
    fn apercu_composant(&self, c: NodeId) -> Option<NodeId> {
        let g = self.history.graph();
        let p = g.sorties_de(c).into_iter().find(|p| p.type_ == PortType::Texture)?;
        let s = g.port_du_composant(c, &p.nom, false)?;
        g.source_effective(&PortRef { node: s, port: composant::PORT_SORTIE_INTERNE.into() })
    }
}

impl SnarlViewer<NodeId> for Vue<'_> {
    fn title(&mut self, node: &NodeId) -> String {
        self.history.graph().node(*node).map(|n| n.nom.clone()).unwrap_or_else(|| "?".into())
    }

    fn show_header(&mut self, node: SNode, _inputs: &[InPin], _outputs: &[OutPin], ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        let id = snarl[node];
        let est_composant = self.history.graph().est_composant(id);
        let titre = self.title(&id);
        let nom_essai = self.titres.is_some().then(|| titre.clone());
        let texte = if est_composant { egui::RichText::new(format!("▣ {titre}")).strong() } else { egui::RichText::new(titre) };
        let r = ui.add(egui::Label::new(texte).sense(egui::Sense::click()));
        if let (Some(titres), Some(nom)) = (self.titres.as_mut(), nom_essai) {
            // Le rectangle de la réponse est dans le repère du calque du nœud (zoom et cadrage de
            // l'éditeur) : on le ramène au repère de l'écran, comme les positions de la souris.
            let ecran = ui.ctx().layer_transform_to_global(r.layer_id).map_or(r.rect, |t| t * r.rect);
            titres.push((id, nom, ecran));
        }
        if est_composant {
            let r = r.on_hover_text("Double-clic : entrer dans le composant");
            if r.double_clicked() {
                *self.entrer = Some(id);
            }
        }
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
        } else if self.surlignes.contains(&snarl[node]) {
            default.stroke(Stroke::new(2.0, Color32::from_rgb(110, 170, 250)))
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
        self.history.graph().entrees_de(*node).len()
    }

    fn outputs(&mut self, node: &NodeId) -> usize {
        self.history.graph().sorties_de(*node).len()
    }

    fn show_input(&mut self, pin: &InPin, ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) -> impl egui_snarl::ui::SnarlPin + 'static {
        let def = self.history.graph().entrees_de(snarl[pin.id.node]).into_iter().nth(pin.id.input);
        match def {
            Some(p) => {
                ui.label(&p.nom);
                PinInfo::circle().with_fill(couleur_port(p.type_)).with_wire_color(couleur_port(p.type_))
            }
            None => PinInfo::circle(),
        }
    }

    fn show_output(&mut self, pin: &OutPin, ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) -> impl egui_snarl::ui::SnarlPin + 'static {
        let def = self.history.graph().sorties_de(snarl[pin.id.node]).into_iter().nth(pin.id.output);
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
            k.sorties.iter().any(|p| p.type_ == PortType::Texture) || k.id == "sortie.ecran" || k.sorties.iter().any(|p| p.type_ == PortType::Canaux)
        }) || self.history.graph().est_composant(*node)
            || self.moteur.erreur(*node).is_some()
            || self.history.graph().node(*node).is_some_and(|n| !n.liaisons.is_empty())
    }

    fn show_body(&mut self, node: SNode, _inputs: &[InPin], _outputs: &[OutPin], ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        let id = snarl[node];
        if self.history.graph().est_composant(id) {
            let g = self.history.graph();
            let interne = g.enfants(Some(id)).filter(|n| !composant::est_kind_port(&n.kind)).count();
            let exposes = g.parametres_exposes(id).len();
            ui.weak(format!("{interne} nœud(s), {exposes} paramètre(s) exposé(s)"));
            if let Some(t) = self.apercu_composant(id).and_then(|s| self.apercus.id(s)) {
                ui.add(egui::Image::new(SizedTexture::new(t, MINIATURE)));
            }
            return;
        }
        let courbes = self.courbes.series(id);
        if courbes.is_empty() {
            if let Some(v) = self.moteur.valeur(id) {
                ui.monospace(format!("{v:+.3}"));
            }
        } else {
            courbes::dessiner(ui, vec2(MINIATURE.x, 46.0), courbes, self.temps);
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
        if let Some(i) = self.moteur.info(id) {
            ui.add_sized(vec2(MINIATURE.x, 0.0), egui::Label::new(egui::RichText::new(i).weak().small()).wrap());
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
        if let Some(kind) = menu_ajout(ui, self.recherche, true, self.niveau.is_some()) {
            match self.history.graph().commande_ajouter(&kind, [pos.x, pos.y], self.niveau) {
                Ok(cmd) => self.essayer(cmd),
                Err(e) => *self.message = Some(e.to_string()),
            }
            self.recherche.texte.clear();
            ui.close();
        }
        ui.separator();
        for (texte, genre, taille) in [("Ajouter une note", GenreCommentaire::Note, [220.0, 120.0]), ("Ajouter un cadre", GenreCommentaire::Cadre, [420.0, 280.0])] {
            if ui.button(texte).clicked() {
                let mut commentaire = Commentaire::nouveau(genre, [pos.x, pos.y], taille);
                commentaire.parent = self.niveau;
                self.essayer(Command::AddComment { commentaire });
                ui.close();
            }
        }
    }

    fn has_node_menu(&mut self, _node: &NodeId) -> bool {
        true
    }

    fn show_node_menu(&mut self, node: SNode, _i: &[InPin], _o: &[OutPin], ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        let id = snarl[node];
        if self.history.graph().est_composant(id) {
            if ui.button("Entrer dans le composant").clicked() {
                *self.entrer = Some(id);
                ui.close();
            }
            if ui.button("Dégrouper  (Ctrl+Maj+G)").clicked() {
                self.essayer(Command::Ungroup { composant: id });
                ui.close();
            }
            ui.separator();
        }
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
        if let Some(t) = self.cible.take() {
            *to_global = t;
        }
        *self.transform = *to_global;
    }
}
