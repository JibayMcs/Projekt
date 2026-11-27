//! Passes compute : un shader WGSL `@compute` qui lit des textures, écrit des textures de
//! stockage et lit/écrit des tampons de stockage.
//!
//! Les pipelines sont mis en cache par clé dans le moteur ([`Contexte::pipeline_compute`]).
//! Les ressources sont déclarées dans le groupe 0 (voir [`crate::liaisons`]).

use crate::liaisons::{Liaison, TypeLiaison, disposition, groupe};
use crate::plein_ecran::nettoyer_erreur;

/// Pipeline compute et sa disposition de liaison.
pub struct PipelineCompute {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    types: Vec<TypeLiaison>,
}

impl PipelineCompute {
    /// Compile `source` (WGSL complet) et son point d'entrée `entree`. L'erreur est un
    /// message lisible (ligne du WGSL comprise).
    pub fn compiler(
        device: &wgpu::Device,
        nom: &str,
        source: &str,
        entree: &str,
        types: &[TypeLiaison],
    ) -> Result<Self, String> {
        let garde = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let layout = disposition(device, nom, types, wgpu::ShaderStages::COMPUTE);
        let layout_pipeline = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(nom),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(nom),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(nom),
            layout: Some(&layout_pipeline),
            module: &module,
            entry_point: Some(entree),
            compilation_options: Default::default(),
            cache: None,
        });
        match pollster::block_on(garde.pop()) {
            None => Ok(Self { pipeline, layout, types: types.to_vec() }),
            Some(e) => Err(nettoyer_erreur(&e.to_string())),
        }
    }

    /// Encode une passe compute de `groupes` groupes de travail (x, y, z).
    pub fn executer(
        &self,
        device: &wgpu::Device,
        encodeur: &mut wgpu::CommandEncoder,
        liaisons: &[Liaison<'_>],
        groupes: [u32; 3],
    ) {
        let liaison = groupe(device, &self.layout, &self.types, liaisons);
        let mut passe = encodeur.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("projekt.passe_compute"),
            timestamp_writes: None,
        });
        passe.set_pipeline(&self.pipeline);
        passe.set_bind_group(0, &liaison, &[]);
        passe.dispatch_workgroups(groupes[0], groupes[1], groupes[2]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::moteur;

    /// Passe 1 : le compute écrit un dégradé dans une texture de stockage. Passe 2 : un autre
    /// compute relit cette texture et recopie ses pixels dans un tampon de stockage, relu
    /// côté CPU.
    #[test]
    fn un_compute_ecrit_une_texture_puis_un_autre_la_relit() {
        let Some(e) = moteur() else { return };
        let (device, queue) = (e.device(), e.queue());
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test.compute"),
            size: wgpu::Extent3d { width: 8, height: 4, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let vue = texture.create_view(&Default::default());

        let ecrit = PipelineCompute::compiler(
            device,
            "test.ecrit",
            "@group(0) @binding(0) var sortie: texture_storage_2d<rgba8unorm, write>;
             @compute @workgroup_size(8, 4)
             fn main(@builtin(global_invocation_id) id: vec3<u32>) {
                 textureStore(sortie, vec2<i32>(id.xy), vec4<f32>(f32(id.x) / 8.0, f32(id.y) / 4.0, 0.5, 1.0));
             }",
            "main",
            &[TypeLiaison::TextureStockage(format)],
        )
        .expect("compilation du compute d'écriture");
        let lit = PipelineCompute::compiler(
            device,
            "test.lit",
            "@group(0) @binding(0) var entree: texture_2d<f32>;
             @group(0) @binding(1) var<storage, read_write> sortie: array<vec4<f32>>;
             @compute @workgroup_size(8, 4)
             fn main(@builtin(global_invocation_id) id: vec3<u32>) {
                 sortie[id.y * 8u + id.x] = textureLoad(entree, vec2<i32>(id.xy), 0);
             }",
            "main",
            &[TypeLiaison::Texture, TypeLiaison::Stockage { lecture_seule: false }],
        )
        .expect("compilation du compute de lecture");

        let taille = 8 * 4 * 16;
        let tampon = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.tampon"),
            size: taille,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let lecture = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.lecture"),
            size: taille,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = device.create_command_encoder(&Default::default());
        ecrit.executer(device, &mut enc, &[Liaison::TextureStockage(&vue)], [1, 1, 1]);
        lit.executer(device, &mut enc, &[Liaison::Texture(&vue), Liaison::Stockage(&tampon)], [1, 1, 1]);
        enc.copy_buffer_to_buffer(&tampon, 0, &lecture, 0, taille);
        queue.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        lecture.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        rx.recv().unwrap().unwrap();
        let donnees = lecture.slice(..).get_mapped_range().unwrap();
        let v: &[f32] = bytemuck::cast_slice(&donnees);
        let px = |x: usize, y: usize| &v[(y * 8 + x) * 4..][..4];
        // Quantification en Rgba8Unorm : tolérance d'un pas.
        let proche = |a: f32, b: f32| (a - b).abs() < 1.0 / 255.0 + 1e-4;
        for (x, y) in [(0, 0), (3, 1), (7, 3)] {
            let p = px(x, y);
            assert!(proche(p[0], x as f32 / 8.0), "r en ({x},{y}) : {p:?}");
            assert!(proche(p[1], y as f32 / 4.0), "g en ({x},{y}) : {p:?}");
            assert!(proche(p[2], 0.5) && proche(p[3], 1.0), "b/a en ({x},{y}) : {p:?}");
        }
    }
}
