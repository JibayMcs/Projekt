//! Création du périphérique GPU sans fenêtre : la seule voie de création headless, utilisée
//! par les tests du moteur, l'export hors ligne et la CLI (`--info`, `--snapshot`).

use crate::EngineError;

/// Variable d'environnement qui force le backend graphique (`vulkan`, `dx12`, `metal`, `gl`).
pub const VARIABLE_BACKEND: &str = "PROJEKT_BACKEND";

/// Backends autorisés, selon `PROJEKT_BACKEND` (par défaut : les backends principaux).
pub fn backends() -> wgpu::Backends {
    backends_depuis(std::env::var(VARIABLE_BACKEND).ok().as_deref())
}

pub fn backends_depuis(valeur: Option<&str>) -> wgpu::Backends {
    match valeur.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("vulkan" | "vk") => wgpu::Backends::VULKAN,
        Some("dx12" | "d3d12") => wgpu::Backends::DX12,
        Some("metal") => wgpu::Backends::METAL,
        Some("gl" | "opengl") => wgpu::Backends::GL,
        _ => wgpu::Backends::PRIMARY,
    }
}

/// Périphérique GPU sans fenêtre et description de l'adaptateur choisi.
pub struct Headless {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: wgpu::AdapterInfo,
}

/// Crée le périphérique sans fenêtre, sur le backend choisi par `PROJEKT_BACKEND`.
pub fn creer_headless() -> Result<Headless, EngineError> {
    let mut descripteur = wgpu::InstanceDescriptor::new_without_display_handle();
    descripteur.backends = backends();
    let instance = wgpu::Instance::new(descripteur);
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .map_err(|e| EngineError::Adaptateur(e.to_string()))?;
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("projekt.headless"),
        required_features: crate::fonctionnalites_mesure(adapter.features()),
        ..Default::default()
    }))
    .map_err(|e| EngineError::Peripherique(e.to_string()))?;
    Ok(Headless { device, queue, info })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_backend_se_force_par_variable() {
        assert_eq!(backends_depuis(Some("vulkan")), wgpu::Backends::VULKAN);
        assert_eq!(backends_depuis(Some("DX12")), wgpu::Backends::DX12);
        assert_eq!(backends_depuis(None), wgpu::Backends::PRIMARY);
        assert_eq!(backends_depuis(Some("n'importe quoi")), wgpu::Backends::PRIMARY);
    }
}
