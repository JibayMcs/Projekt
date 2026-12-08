//! Reuse of the uniform buffers and bind groups of the passes recorded on every frame.
//!
//! A [`SlotList`] holds one slot per pass, in recording order. A slot keeps its uniform
//! buffers (rewritten only when their bytes change) and the bind groups made for the
//! resources it was given (rebuilt when a view or a buffer is not the same one).
//!
//! A uniform buffer is rewritten with `queue.write_buffer`, which takes effect before all the
//! commands of the next submission: a list must be restarted only once the passes recorded
//! with it are submitted. The engine does it once per evaluation (see [`PassCache`]).

use std::borrow::Cow;
use std::collections::HashMap;

use projekt_graph::NodeId;
use wgpu::util::DeviceExt;

use crate::bindings::Binding;

/// Bind groups kept per slot: two, for the passes that alternate between two history textures.
const VARIANTS: usize = 2;

struct Uniform {
    buffer: wgpu::Buffer,
    bytes: Vec<u8>,
}

#[derive(PartialEq)]
enum Resource<'a> {
    View(&'a wgpu::TextureView),
    Sampler(&'a wgpu::Sampler),
    Buffer(&'a wgpu::Buffer),
}

/// Owned form of a [`Resource`], kept to recognize it at the next frame.
enum Kept {
    View(wgpu::TextureView),
    Sampler(wgpu::Sampler),
    Buffer(wgpu::Buffer),
}

impl Kept {
    fn of(resource: &Resource<'_>) -> Self {
        match *resource {
            Resource::View(v) => Kept::View(v.clone()),
            Resource::Sampler(s) => Kept::Sampler(s.clone()),
            Resource::Buffer(b) => Kept::Buffer(b.clone()),
        }
    }

    fn resource(&self) -> Resource<'_> {
        match self {
            Kept::View(v) => Resource::View(v),
            Kept::Sampler(s) => Resource::Sampler(s),
            Kept::Buffer(b) => Resource::Buffer(b),
        }
    }
}

struct Variant {
    layout: wgpu::BindGroupLayout,
    resources: Vec<Kept>,
    group: wgpu::BindGroup,
    /// Value of [`Slot::uses`] when this variant was last bound.
    used: u64,
}

#[derive(Default)]
struct Slot {
    uniforms: Vec<Uniform>,
    variants: Vec<Variant>,
    uses: u64,
}

/// Slots of the passes of one owner, in recording order.
#[derive(Default)]
pub(crate) struct SlotList {
    slots: Vec<Slot>,
    next: usize,
}

impl SlotList {
    /// Starts over at the first pass. Only once the passes recorded since the previous restart
    /// are submitted. The slots the previous round did not reach are freed (none if it recorded
    /// nothing at all).
    pub(crate) fn restart(&mut self) {
        if self.next > 0 {
            self.slots.truncate(self.next);
        }
        self.next = 0;
    }

    /// Bind group of the next pass: `bindings` at positions 0, 1, 2... of `layout`.
    pub(crate) fn bind(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        bindings: &[Binding<'_>],
    ) -> wgpu::BindGroup {
        if self.next == self.slots.len() {
            self.slots.push(Slot::default());
        }
        let slot = &mut self.slots[self.next];
        self.next += 1;
        slot.uses += 1;
        let uses = slot.uses;

        let mut count = 0;
        for binding in bindings {
            if let Binding::Uniform(bytes) = binding {
                write_uniform(&mut slot.uniforms, count, device, queue, bytes);
                count += 1;
            }
        }
        slot.uniforms.truncate(count);

        let mut uniforms = slot.uniforms.iter();
        let resources: Vec<Resource<'_>> = bindings
            .iter()
            .map(|b| match b {
                Binding::Uniform(_) => Resource::Buffer(&uniforms.next().expect("uniform buffer").buffer),
                Binding::UniformBuffer(b) | Binding::Storage(b) => Resource::Buffer(b),
                Binding::Texture(v) | Binding::StorageTexture(v) => Resource::View(v),
                Binding::Sampler(s) => Resource::Sampler(s),
            })
            .collect();

        let found = slot.variants.iter().position(|v| {
            v.layout == *layout && v.resources.len() == resources.len() && v.resources.iter().zip(&resources).all(|(k, r)| k.resource() == *r)
        });
        let group = match found {
            Some(i) => {
                slot.variants[i].used = uses;
                slot.variants[i].group.clone()
            }
            None => {
                let entries: Vec<wgpu::BindGroupEntry> = resources
                    .iter()
                    .enumerate()
                    .map(|(i, r)| wgpu::BindGroupEntry {
                        binding: i as u32,
                        resource: match r {
                            Resource::View(v) => wgpu::BindingResource::TextureView(v),
                            Resource::Sampler(s) => wgpu::BindingResource::Sampler(s),
                            Resource::Buffer(b) => b.as_entire_binding(),
                        },
                    })
                    .collect();
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("projekt.pass_binding"), layout, entries: &entries });
                if slot.variants.len() == VARIANTS {
                    let oldest = (0..VARIANTS).min_by_key(|&i| slot.variants[i].used).expect("a variant");
                    slot.variants.swap_remove(oldest);
                }
                slot.variants.push(Variant {
                    layout: layout.clone(),
                    resources: resources.iter().map(Kept::of).collect(),
                    group: group.clone(),
                    used: uses,
                });
                group
            }
        };
        // A variant left aside twice in a row would only keep its textures alive.
        slot.variants.retain(|v| uses - v.used <= 1);
        group
    }
}

/// Puts `bytes` into the uniform buffer `index` of a slot, creating it if its size differs.
fn write_uniform(uniforms: &mut Vec<Uniform>, index: usize, device: &wgpu::Device, queue: &wgpu::Queue, bytes: &[u8]) {
    // Buffer writes are whole words.
    let mut bytes = Cow::Borrowed(bytes);
    if !bytes.len().is_multiple_of(4) {
        let len = bytes.len().next_multiple_of(4);
        bytes.to_mut().resize(len, 0);
    }
    if let Some(u) = uniforms.get_mut(index)
        && u.bytes.len() == bytes.len()
    {
        if u.bytes != *bytes {
            queue.write_buffer(&u.buffer, 0, &bytes);
            u.bytes.copy_from_slice(&bytes);
        }
        return;
    }
    let uniform = Uniform {
        buffer: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("projekt.pass_uniforms"),
            contents: &bytes,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        }),
        bytes: bytes.into_owned(),
    };
    match uniforms.get_mut(index) {
        Some(u) => *u = uniform,
        None => uniforms.push(uniform),
    }
}

/// The pass slots of every node of an engine.
#[derive(Default)]
pub(crate) struct PassCache {
    nodes: HashMap<NodeId, SlotList>,
}

impl PassCache {
    /// Start of an evaluation (the previous one is submitted): every list starts over, those of
    /// the nodes that no longer exist are freed.
    pub(crate) fn begin_frame(&mut self, alive: impl Fn(NodeId) -> bool) {
        self.nodes.retain(|id, list| {
            list.restart();
            alive(*id)
        });
    }

    pub(crate) fn node(&mut self, id: NodeId) -> &mut SlotList {
        self.nodes.entry(id).or_default()
    }

    /// Frees everything: the cached bind groups no longer keep any texture alive.
    pub(crate) fn clear(&mut self) {
        self.nodes.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::{BindingKind, bind_group_layout};
    use crate::tests::engine;

    /// The same pass gets the same bind group from one frame to the next, even with other
    /// uniform values; two alternating textures each keep theirs.
    #[test]
    fn bind_groups_are_reused_across_frames() {
        let Some(e) = engine() else { return };
        let (device, queue) = (e.device(), e.queue());
        let layout = bind_group_layout(device, "test", &[BindingKind::Uniform, BindingKind::Texture], wgpu::ShaderStages::COMPUTE);
        let textures: Vec<_> =
            (0..3).map(|_| crate::create_texture(device, 4, 4, projekt_graph::TextureFormat::Rgba8, "test")).collect();
        let mut list = SlotList::default();
        let mut frame = |t: usize, value: f32| {
            list.restart();
            let u = [value; 4];
            list.bind(device, queue, &layout, &[Binding::Uniform(bytemuck::bytes_of(&u)), Binding::Texture(&textures[t].view)])
        };
        let a = frame(0, 1.0);
        assert!(a == frame(0, 2.0), "other uniform values: same bind group");
        let b = frame(1, 2.0);
        assert!(a != b, "another texture: another bind group");
        assert!(a == frame(0, 2.0) && b == frame(1, 2.0), "ping-pong: both are kept");
        frame(2, 2.0);
        assert_eq!(list.slots.len(), 1);
        assert!(list.slots[0].variants.len() <= VARIANTS);
    }
}
