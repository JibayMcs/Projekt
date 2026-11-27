//! Textures wgpu des nœuds enregistrées auprès du renderer egui-wgpu (miniatures, visionneuse,
//! fenêtre de sortie). La texture d'un nœud est stable tant qu'il n'est pas recréé : on ne la
//! ré-enregistre que si le moteur en a changé.

use std::collections::HashMap;

use eframe::egui_wgpu::RenderState;
use egui::TextureId;
use projekt_engine::Engine;
use projekt_graph::{Graph, NodeId};

#[derive(Default)]
pub struct Apercus {
    cache: HashMap<NodeId, (wgpu::Texture, TextureId)>,
}

impl Apercus {
    pub fn id(&self, n: NodeId) -> Option<TextureId> {
        self.cache.get(&n).map(|(_, id)| *id)
    }

    pub fn mettre_a_jour(&mut self, moteur: &Engine, graphe: &Graph, rs: &RenderState) {
        let mut renderer = rs.renderer.write();
        let a_retirer: Vec<NodeId> = self
            .cache
            .keys()
            .filter(|n| graphe.node(**n).is_none() || moteur.texture(**n).is_none())
            .copied()
            .collect();
        for n in a_retirer {
            if let Some((_, id)) = self.cache.remove(&n) {
                renderer.free_texture(&id);
            }
        }
        for node in graphe.nodes() {
            let (Some(tex), Some(vue)) = (moteur.texture(node.id), moteur.texture_view(node.id)) else { continue };
            match self.cache.get_mut(&node.id) {
                Some((t, id)) => {
                    if *t != *tex {
                        renderer.update_egui_texture_from_wgpu_texture(&rs.device, vue, wgpu::FilterMode::Linear, *id);
                        *t = tex.clone();
                    }
                }
                None => {
                    let id = renderer.register_native_texture(&rs.device, vue, wgpu::FilterMode::Linear);
                    self.cache.insert(node.id, (tex.clone(), id));
                }
            }
        }
    }

    pub fn vider(&mut self, rs: &RenderState) {
        let mut renderer = rs.renderer.write();
        for (_, (_, id)) in self.cache.drain() {
            renderer.free_texture(&id);
        }
    }
}
