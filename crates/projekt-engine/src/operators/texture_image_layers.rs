//! `texture.image_layers`: the merged image, a layer or a group of a Photoshop file
//! (docs/dev/td/psd.md).
//!
//! The file is read, parsed and composited on a background thread (see [`crate::psd`]), only
//! when the file, the layer or the framing option changes; the previous image of the same file
//! stays displayed meanwhile. Like `texture.image`, the values are uploaded without color
//! conversion, with straight alpha (16-bit documents in Rgba16Float).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use crate::files::{Fit, WGSL_FIT, resolve_path, stamp};
use crate::psd::{Key, LayerEntry, Loaded, Picture, Request, load};
use crate::{Context, OpResult, Operator, Params, Uniforms, header, operator};

/// Number of layers written in the information text (the details of the node give them all).
const LISTED: usize = 60;

const FRAGMENT: &str = r#"
// u.p = (scale x, scale y, 0, 0)
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let c = source_uv(in.uv, u.p.xy);
    if (!in_source(c)) {
        return vec4<f32>(0.0);
    }
    return textureSampleLevel(image, smp, c, 0.0);
}
"#;

struct Image {
    /// Owns the texture read through `view`.
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
}

#[derive(PartialEq)]
struct Draw {
    output: wgpu::Texture,
    scale: [u32; 2],
}

#[derive(Default)]
struct ImageLayers {
    /// What the last decoding was started for.
    started: Option<Key>,
    /// Decoding in progress (only one at a time).
    job: Option<Receiver<Result<Loaded, String>>>,
    image: Option<Image>,
    failure: Option<String>,
    info: Option<String>,
    drawn: Option<Draw>,
}

fn info_text(loaded: &Loaded) -> String {
    let mut text = projekt_i18n::t!("node.texture.image_layers.info.document", width = loaded.width, height = loaded.height, depth = loaded.depth);
    for entry in loaded.layers.iter().take(LISTED) {
        text.push('\n');
        text.push_str(&entry_text(entry));
    }
    if loaded.layers.len() > LISTED {
        text.push('\n');
        text.push_str(&projekt_i18n::t!("node.texture.image_layers.info.more", count = loaded.layers.len() - LISTED));
    }
    text
}

fn entry_text(entry: &LayerEntry) -> String {
    let path = if entry.group { format!("{}/", entry.path) } else { entry.path.clone() };
    if entry.visible { path } else { projekt_i18n::t!("node.texture.image_layers.info.hidden", name = path) }
}

impl ImageLayers {
    fn upload(&mut self, ctx: &Context<'_>, p: &Picture) {
        let (format, texel) = if p.wide { (wgpu::TextureFormat::Rgba16Float, 8) } else { (wgpu::TextureFormat::Rgba8Unorm, 4) };
        let size = wgpu::Extent3d { width: p.width, height: p.height, depth_or_array_layers: 1 };
        let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("projekt.image_layers"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(texel * p.width), rows_per_image: Some(p.height) };
        ctx.queue.write_texture(texture.as_image_copy(), &p.bytes, layout, size);
        let view = texture.create_view(&Default::default());
        self.image = Some(Image { _texture: texture, view, width: p.width, height: p.height });
        self.drawn = None;
    }

    /// Takes the result of the decoding thread, if it is there.
    fn collect(&mut self, ctx: &Context<'_>) {
        let Some(job) = &self.job else { return };
        let result = match job.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            // The thread ended without an answer: a bug in the reader, not a crash of the node.
            Err(TryRecvError::Disconnected) => Err(projekt_i18n::t!("node.texture.image_layers.error.damaged")),
        };
        self.job = None;
        match result {
            Ok(loaded) => {
                self.info = Some(info_text(&loaded));
                match loaded.picture {
                    Ok(p) => {
                        self.upload(ctx, &p);
                        self.failure = None;
                    }
                    Err(e) => {
                        // A missing layer shows nothing rather than another one.
                        self.image = None;
                        self.drawn = None;
                        self.failure = Some(e);
                    }
                }
            }
            // Unreadable file (still being written...): the previous image stays.
            Err(e) => self.failure = Some(e),
        }
    }

    fn start(&mut self, key: Key) {
        if self.started.as_ref().is_some_and(|k| k.path != key.path) {
            self.image = None;
            self.info = None;
            self.drawn = None;
        }
        self.failure = None;
        self.started = Some(key.clone());
        let (tx, rx) = channel();
        let spawned = std::thread::Builder::new().name("projekt-psd-decoding".into()).spawn(move || {
            let _ = tx.send(load(&key.path, &key.request));
        });
        match spawned {
            Ok(_) => self.job = Some(rx),
            Err(e) => self.failure = Some(projekt_i18n::t!("node.texture.image_layers.error.thread", e = e)),
        }
    }
}

fn file_of(params: &Params<'_>, project_folder: Option<&Path>) -> Option<PathBuf> {
    let file = params.text("file");
    (!file.trim().is_empty()).then(|| resolve_path(&file, project_folder))
}

impl Operator for ImageLayers {
    fn external_signature(&self, params: &Params<'_>, project_folder: Option<&Path>) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let Some(path) = file_of(params, project_folder) else { return 0 };
        let mut h = DefaultHasher::new();
        stamp(&path).hash(&mut h);
        h.finish()
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let Some(path) = file_of(&ctx.params, ctx.project_folder) else {
            *self = Self::default();
            ctx.clear(&output.view, [0.0; 4]);
            return Ok(OpResult::Image);
        };
        let request = Request {
            layer: ctx.params.text("layer"),
            crop: ctx.params.bool("crop"),
            max_side: ctx.device.limits().max_texture_dimension_2d,
        };
        let key = Key { stamp: stamp(&path), path, request };
        self.collect(ctx);
        if self.job.is_none() && self.started.as_ref() != Some(&key) {
            self.start(key);
        }
        let Some(image) = &self.image else {
            if let Some(e) = &self.failure {
                return Err(e.clone());
            }
            ctx.clear(&output.view, [0.0; 4]);
            self.drawn = None;
            return Ok(OpResult::Image);
        };
        let scale = Fit::from_int(ctx.params.int("fit")).scale((image.width, image.height), (output.width, output.height));
        let current = Draw { output: output.texture.clone(), scale: [scale[0].to_bits(), scale[1].to_bits()] };
        let changed = self.drawn.as_ref() != Some(&current);
        if changed {
            let pipeline =
                ctx.pipeline("texture.image_layers", &["image"], || format!("{}{}{}", header(&["image"]), WGSL_FIT, FRAGMENT))?;
            ctx.draw(&pipeline, &output.view, &Uniforms::p([scale[0], scale[1], 0.0, 0.0]), &[&image.view]);
            self.drawn = Some(current);
        }
        match &self.failure {
            Some(e) => Err(e.clone()),
            None if changed => Ok(OpResult::Image),
            None => Ok(OpResult::Unchanged),
        }
    }

    /// Not ready while the decoding runs: the node is evaluated again until its result arrives.
    fn ready(&self) -> bool {
        self.job.is_none()
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }
}

operator!("texture.image_layers", ImageLayers);

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use crate::psd::fixtures::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    /// Evaluates until the decoding is over.
    fn settle(e: &mut crate::Engine, g: &History, n: NodeId) {
        let start = Instant::now();
        loop {
            e.evaluate(g.graph(), 0.0, &[n]).unwrap();
            if !e.awaiting_data().contains(&n) {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "decoding does not end");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn layer_of_a_psd_and_readable_errors() {
        let Some(mut e) = engine() else { return };
        let d = std::env::temp_dir().join(format!("projekt-image-layers-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("a.psd");
        let layers = [layer("Red", (0, 0, 64, 36), [255, 0, 0, 255]), layer("Green", (0, 0, 32, 36), [0, 255, 0, 255])];
        let bytes = psd(64, 36, RLE8, &layers, [0, 0, 255, 255]);
        std::fs::write(&f, &bytes).unwrap();
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.image_layers");
        param(&mut g, n, "file", ParamValue::Text(f.to_string_lossy().into_owned()));
        settle(&mut e, &g, n);
        assert_eq!(e.error(n), None);
        assert_eq!(e.read_rgba8(n).unwrap().get_pixel(50, 5).0, [0, 0, 255, 255]);
        assert!(e.info(n).unwrap().contains("Green"), "{:?}", e.info(n));

        param(&mut g, n, "layer", ParamValue::Text("Green".into()));
        settle(&mut e, &g, n);
        let read = e.read_rgba8(n).unwrap();
        assert_eq!(read.get_pixel(5, 5).0, [0, 255, 0, 255]);
        assert_eq!(read.get_pixel(50, 5).0[3], 0);

        param(&mut g, n, "layer", ParamValue::Text("Absent".into()));
        settle(&mut e, &g, n);
        assert!(e.error(n).unwrap().contains("Absent"));

        // Truncated file: an error, no panic.
        std::fs::write(&f, &bytes[..bytes.len() / 2]).unwrap();
        crate::files::expire_stamp(&f);
        settle(&mut e, &g, n);
        assert!(e.error(n).is_some());
        let _ = std::fs::remove_dir_all(d);
    }
}
