//! Persistent GPU state of a node: storage buffers and history textures, created on
//! demand, kept from one frame to the next and recreated when their size changes.
//!
//! An operator keeps a [`GpuState`] in its fields; each accessor returns the resource and
//! `true` if it has just been (re)created (its contents then need initializing).

use std::collections::HashMap;

use projekt_graph::TextureFormat;

use crate::operator::NodeTexture;

/// Two alternating textures: one is read (previous frame), the other written, then they are
/// swapped with [`swap`](Self::swap).
pub struct HistoryTexture {
    textures: [NodeTexture; 2],
    current: usize,
}

impl HistoryTexture {
    /// Texture to write during this frame.
    pub fn write(&self) -> &NodeTexture {
        &self.textures[self.current]
    }

    /// Texture written in the previous frame.
    pub fn previous(&self) -> &NodeTexture {
        &self.textures[1 - self.current]
    }

    /// To call at the end of the frame: the written texture becomes the previous one.
    pub fn swap(&mut self) {
        self.current = 1 - self.current;
    }
}

/// 32-bit depth, used by 3D renders.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Depth texture and its view.
pub struct DepthBuffer {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
}

impl DepthBuffer {
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        Self::with_samples(device, width, height, 1)
    }

    /// Multisampled depth (`samples`: 1 or 4), for MSAA rendering.
    pub fn with_samples(device: &wgpu::Device, width: u32, height: u32, samples: u32) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("projekt.depth"),
            size: wgpu::Extent3d { width: width, height: height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Self { texture, view, width, height }
    }
}

/// Named GPU resources of a node.
#[derive(Default)]
pub struct GpuState {
    buffers: HashMap<String, (wgpu::Buffer, u64)>,
    histories: HashMap<String, (HistoryTexture, [u32; 2], TextureFormat)>,
    depths: HashMap<String, DepthBuffer>,
}

impl GpuState {
    /// Storage buffer `name` of `size` bytes (readable and writable by a shader, copyable
    /// in both directions). Recreated (zeroed) if the size changes.
    pub fn storage_buffer(&mut self, device: &wgpu::Device, name: &str, size: u64) -> (&wgpu::Buffer, bool) {
        let size = size.max(4).next_multiple_of(4);
        let fresh = self.buffers.get(name).is_none_or(|(_, t)| *t != size);
        if fresh {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("projekt.storage_buffer"),
                size: size,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_SRC
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::VERTEX
                    | wgpu::BufferUsages::INDEX,
                mapped_at_creation: false,
            });
            self.buffers.insert(name.to_string(), (buffer, size));
        }
        (&self.buffers[name].0, fresh)
    }

    /// History texture `name` (alternating pair), recreated if the size or format changes.
    pub fn history_texture(
        &mut self,
        device: &wgpu::Device,
        name: &str,
        width: u32,
        height: u32,
        format: TextureFormat,
    ) -> (&mut HistoryTexture, bool) {
        let size = [width.max(1), height.max(1)];
        let fresh = self.histories.get(name).is_none_or(|(_, t, f)| *t != size || *f != format);
        if fresh {
            let create = || crate::create_texture(device, size[0], size[1], format, "projekt.history");
            let h = HistoryTexture { textures: [create(), create()], current: 0 };
            self.histories.insert(name.to_string(), (h, size, format));
        }
        (&mut self.histories.get_mut(name).expect("history").0, fresh)
    }

    /// Depth buffer `name`, recreated if the size changes.
    pub fn depth(&mut self, device: &wgpu::Device, name: &str, width: u32, height: u32) -> (&DepthBuffer, bool) {
        let (l, h) = (width.max(1), height.max(1));
        let fresh = self.depths.get(name).is_none_or(|p| (p.width, p.height) != (l, h));
        if fresh {
            self.depths.insert(name.to_string(), DepthBuffer::new(device, l, h));
        }
        (&self.depths[name], fresh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::engine;

    #[test]
    fn resources_are_recreated_when_the_size_changes() {
        let Some(e) = engine() else { return };
        let d = e.device();
        let mut s = GpuState::default();
        assert!(s.storage_buffer(d, "t", 64).1);
        assert!(!s.storage_buffer(d, "t", 64).1);
        assert!(s.storage_buffer(d, "t", 128).1);
        assert!(s.history_texture(d, "h", 16, 16, TextureFormat::Rgba8).1);
        assert!(!s.history_texture(d, "h", 16, 16, TextureFormat::Rgba8).1);
        assert!(s.history_texture(d, "h", 32, 16, TextureFormat::Rgba8).1);
        assert!(s.depth(d, "p", 8, 8).1);
        assert!(!s.depth(d, "p", 8, 8).1);
        assert!(s.depth(d, "p", 8, 9).1);
        let (h, _) = s.history_texture(d, "h", 32, 16, TextureFormat::Rgba8);
        let before = h.write().texture.clone();
        h.swap();
        assert_eq!(h.previous().texture, before);
    }
}
