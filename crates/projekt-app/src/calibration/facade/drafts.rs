//! The shapes drawn or proposed on a photo, before they are surfaces of the graph.

use std::collections::BTreeSet;

use projekt_graph::NodeId;
use projekt_graph::quad_detect::{FoundQuad, likeness};
use projekt_graph::surfaces::Surface;
use projekt_i18n::t;

use super::convert::{Converted, Figure, Point};

/// Above this likeness, a proposal is the same thing as a shape already known.
const SAME: f64 = 0.5;

/// Kind of surface asked for a quad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Form {
    /// A grid where the wall is not flat.
    #[default]
    Auto,
    Quad,
    Grid,
}

/// The surface of the graph a shape became, or comes from.
#[derive(Debug, Clone, PartialEq)]
pub struct Linked {
    pub node: NodeId,
    pub id: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub key: u64,
    pub name: String,
    pub figure: Figure,
    /// False for a proposal nobody accepted yet.
    pub kept: bool,
    pub form: Form,
    pub linked: Option<Linked>,
    /// Changed since it was written in the graph.
    pub changed: bool,
    /// Linked, but its surface is not in the graph now (undo, removal). Checked again each time the
    /// graph changes: it clears as soon as the surface is back.
    pub missing: bool,
    /// Number of the last change of the figure, and result of the conversion with its own number.
    pub revision: u64,
    pub converted: Option<(u64, Converted)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Proposed,
    /// Kept, not in the graph.
    Ready,
    /// In the graph as it is here.
    Written,
    /// In the graph, and changed here since.
    Corrected,
}

impl Draft {
    /// Result of the conversion, if it is up to date.
    pub fn converted(&self) -> Option<&Converted> {
        self.converted.as_ref().filter(|(r, _)| *r == self.revision).map(|(_, c)| c)
    }

    pub fn is_grid(&self) -> bool {
        match self.form {
            Form::Auto => self.converted().is_some_and(Converted::wants_grid),
            Form::Quad => false,
            Form::Grid => self.converted().is_some_and(|c| c.grid.is_some()),
        }
    }

    /// `node` and `surfaces`: the destination, as it is in the graph now.
    pub fn status(&self, node: Option<NodeId>, surfaces: &[Surface]) -> Status {
        match self.target(node, surfaces) {
            _ if !self.kept => Status::Proposed,
            None => Status::Ready,
            Some(_) if self.changed => Status::Corrected,
            Some(_) => Status::Written,
        }
    }

    /// Its surface in the destination, if it is still there.
    pub fn target(&self, node: Option<NodeId>, surfaces: &[Surface]) -> Option<u32> {
        let linked = self.linked.as_ref().filter(|l| Some(l.node) == node)?;
        surfaces.iter().any(|s| s.id == linked.id).then_some(linked.id)
    }

    pub fn touch(&mut self) {
        self.revision += 1;
        self.changed = true;
    }
}

/// All the shapes of a photo.
#[derive(Debug, Clone, Default)]
pub struct Drafts {
    pub list: Vec<Draft>,
    pub selected: BTreeSet<u64>,
    /// Refused or removed shapes: they can be taken back, and are not proposed again.
    pub refused: Vec<Draft>,
    /// The photo was searched once.
    pub searched: bool,
    next: u64,
}

impl Drafts {
    fn add(&mut self, name: String, figure: Figure, kept: bool) -> u64 {
        self.next += 1;
        self.list.push(Draft {
            key: self.next,
            name,
            figure,
            kept,
            form: Form::Auto,
            linked: None,
            changed: true,
            missing: false,
            revision: 0,
            converted: None,
        });
        self.next
    }

    pub fn get(&self, key: u64) -> Option<&Draft> {
        self.list.iter().find(|d| d.key == key)
    }

    pub fn get_mut(&mut self, key: u64) -> Option<&mut Draft> {
        self.list.iter_mut().find(|d| d.key == key)
    }

    /// The only selected shape.
    pub fn single(&self) -> Option<u64> {
        self.selected.first().copied().filter(|_| self.selected.len() == 1)
    }

    pub fn proposals(&self) -> BTreeSet<u64> {
        self.list.iter().filter(|d| !d.kept).map(|d| d.key).collect()
    }

    /// Takes the place of the proposals nobody accepted. What looks like a shape already kept or
    /// refused is left out.
    pub fn propose(&mut self, found: &[FoundQuad]) {
        self.searched = true;
        self.list.retain(|d| d.kept);
        for f in found {
            let known = |d: &Draft| d.figure.corners().is_some_and(|c| likeness(&projekt_graph::quad_detect::ordered(c), &f.corners) > SAME);
            if !self.list.iter().filter(|d| d.kept).chain(&self.refused).any(known) {
                self.add(String::new(), Figure::quad(f.corners), false);
            }
        }
        self.clean_selection();
    }

    /// First "Window N" that neither the shapes nor the surfaces of the destination have.
    pub fn free_name(&self, surfaces: &[Surface]) -> String {
        let taken = |name: &String| self.list.iter().any(|d| d.name == *name) || surfaces.iter().any(|s| s.name == *name);
        (1..).map(|n| t!("facade.default_name", n = n)).find(|name| !taken(name)).unwrap_or_default()
    }

    /// Adds a shape drawn by the user, and selects it.
    pub fn draw(&mut self, corners: [Point; 4], surfaces: &[Surface]) -> u64 {
        let key = self.add(self.free_name(surfaces), Figure::quad(projekt_graph::quad_detect::ordered(corners)), true);
        self.selected = [key].into();
        key
    }

    pub fn keep(&mut self, keys: &BTreeSet<u64>, surfaces: &[Surface]) {
        for key in keys {
            let name = self.free_name(surfaces);
            if let Some(d) = self.get_mut(*key).filter(|d| !d.kept) {
                d.kept = true;
                if d.name.trim().is_empty() {
                    d.name = name;
                }
            }
        }
    }

    /// Refuses proposals, or removes kept shapes from the photo. The graph is left alone.
    pub fn reject(&mut self, keys: &BTreeSet<u64>) {
        let (out, list) = std::mem::take(&mut self.list).into_iter().partition(|d| keys.contains(&d.key));
        self.list = list;
        self.refused.extend::<Vec<_>>(out);
        self.clean_selection();
    }

    pub fn take_back(&mut self) {
        let back = std::mem::take(&mut self.refused);
        self.selected = back.iter().map(|d| d.key).collect();
        self.list.extend(back);
    }

    /// Puts surfaces of the graph on the photo, in place of the shapes that were linked to them.
    pub fn bring(&mut self, node: NodeId, surfaces: impl IntoIterator<Item = (u32, String, Figure)>) {
        self.selected.clear();
        for (id, name, figure) in surfaces {
            let linked = Linked { node, id };
            self.list.retain(|d| d.linked.as_ref() != Some(&linked));
            let key = self.add(name, figure, true);
            if let Some(d) = self.get_mut(key) {
                d.linked = Some(linked);
            }
        }
    }

    fn clean_selection(&mut self) {
        let keys: BTreeSet<u64> = self.list.iter().map(|d| d.key).collect();
        self.selected.retain(|k| keys.contains(k));
    }
}
