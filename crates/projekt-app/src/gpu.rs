//! Choix de l'adaptateur wgpu : GPU dédié de préférence, backend forçable par
//! la variable d'environnement `PROJEKT_BACKEND` (`vulkan` ou `dx12`, aussi `metal`, `gl`).

/// Backends autorisés, selon `PROJEKT_BACKEND` (par défaut : les backends principaux).
pub fn backends() -> wgpu::Backends {
    backends_depuis(std::env::var("PROJEKT_BACKEND").ok().as_deref())
}

pub(crate) fn backends_depuis(valeur: Option<&str>) -> wgpu::Backends {
    match valeur.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("vulkan" | "vk") => wgpu::Backends::VULKAN,
        Some("dx12" | "d3d12") => wgpu::Backends::DX12,
        Some("metal") => wgpu::Backends::METAL,
        Some("gl" | "opengl") => wgpu::Backends::GL,
        _ => wgpu::Backends::PRIMARY,
    }
}

/// Descripteur d'instance commun à l'interface et au mode sans fenêtre.
pub fn instance_descriptor() -> wgpu::InstanceDescriptor {
    let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
    d.backends = backends();
    d
}

/// Configuration wgpu d'eframe : mêmes backends, adaptateur haute performance.
pub fn configuration_eframe() -> eframe::egui_wgpu::WgpuConfiguration {
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = backends();
    setup.power_preference = wgpu::PowerPreference::HighPerformance;
    eframe::egui_wgpu::WgpuConfiguration {
        wgpu_setup: eframe::egui_wgpu::WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
}

/// Périphérique GPU sans fenêtre (mode `--snapshot`, `--info`).
pub struct Headless {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: wgpu::AdapterInfo,
}

pub fn creer_headless() -> Result<Headless, String> {
    let instance = wgpu::Instance::new(instance_descriptor());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .map_err(|e| format!("aucun adaptateur GPU disponible : {e}"))?;
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("projekt.headless"),
        ..Default::default()
    }))
    .map_err(|e| format!("création du périphérique GPU impossible : {e}"))?;
    Ok(Headless { device, queue, info })
}

/// Texte affiché par `projekt --info`.
pub fn description(info: &wgpu::AdapterInfo) -> String {
    format!(
        "Adaptateur : {}\nType : {:?}\nBackend : {:?}\nPilote : {}\nInfos du pilote : {}",
        info.name, info.device_type, info.backend, info.driver, info.driver_info
    )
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
