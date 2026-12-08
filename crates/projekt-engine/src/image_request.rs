//! Copy of a texture to the CPU that never makes the caller wait for the GPU.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use projekt_graph::TextureFormat;

use crate::{EngineError, NodeTexture, f16_to_f32};

/// A texture copy submitted to the GPU, to be collected once it has run.
///
/// Linear values are clamped to [0, 1] then quantized to 8 bits (no sRGB conversion).
pub struct ImageRequest {
    device: wgpu::Device,
    buffer: wgpu::Buffer,
    mapped: Receiver<Result<(), wgpu::BufferAsyncError>>,
    width: u32,
    height: u32,
    format: TextureFormat,
}

impl ImageRequest {
    /// Encodes and submits the copy of `t`, then asks for the mapping of the buffer.
    pub(crate) fn submit(device: &wgpu::Device, queue: &wgpu::Queue, t: &NodeTexture) -> Self {
        let (width, height) = (t.width, t.height);
        let aligned_row = aligned_row(width, t.format);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("projekt.readback"),
            size: u64::from(aligned_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(aligned_row), rows_per_image: Some(height) },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        queue.submit(Some(enc.finish()));
        let (tx, mapped) = channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        Self { device: device.clone(), buffer, mapped, width, height, format: t.format }
    }

    /// The image if the GPU has finished, `None` otherwise. Never waits. To call until it
    /// returns `Some`, not after.
    pub fn try_take(&mut self) -> Option<Result<image::RgbaImage, EngineError>> {
        let _ = self.device.poll(wgpu::PollType::Poll);
        match self.mapped.try_recv() {
            Ok(Ok(())) => Some(self.convert()),
            Ok(Err(e)) => Some(Err(EngineError::Read(e.to_string()))),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(EngineError::Read("the mapping was abandoned".into()))),
        }
    }

    fn convert(&self) -> Result<image::RgbaImage, EngineError> {
        let (width, format) = (self.width, self.format);
        let pixel_bytes = pixel_bytes(format);
        let row_bytes = width * pixel_bytes;
        let aligned_row = aligned_row(width, format);
        let data = self.buffer.slice(..).get_mapped_range().map_err(|e| EngineError::Read(e.to_string()))?;
        let mut img = image::RgbaImage::new(width, self.height);
        for y in 0..self.height {
            let row = &data[(y * aligned_row) as usize..][..row_bytes as usize];
            for x in 0..width {
                let px = &row[(x * pixel_bytes) as usize..][..pixel_bytes as usize];
                let rgba = match format {
                    TextureFormat::Rgba8 => [px[0], px[1], px[2], px[3]],
                    TextureFormat::Rgba16Float => {
                        let c = |i: usize| {
                            let f = f16_to_f32(u16::from_le_bytes([px[i * 2], px[i * 2 + 1]]));
                            (f.clamp(0.0, 1.0) * 255.0).round() as u8
                        };
                        [c(0), c(1), c(2), c(3)]
                    }
                };
                img.put_pixel(x, y, image::Rgba(rgba));
            }
        }
        drop(data);
        self.buffer.unmap();
        Ok(img)
    }
}

fn pixel_bytes(format: TextureFormat) -> u32 {
    match format {
        TextureFormat::Rgba16Float => 8,
        TextureFormat::Rgba8 => 4,
    }
}

fn aligned_row(width: u32, format: TextureFormat) -> u32 {
    (width * pixel_bytes(format)).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History};

    /// The asynchronous request gives the same image as the blocking read.
    #[test]
    fn a_requested_image_arrives_without_waiting() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.gradient");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let mut request = e.request_rgba8(n).unwrap();
        let image = loop {
            if let Some(image) = request.try_take() {
                break image.unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        assert_eq!(image, e.read_rgba8(n).unwrap());
    }
}
