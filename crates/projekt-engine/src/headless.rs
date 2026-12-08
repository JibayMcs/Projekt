//! Windowless GPU device creation: the only headless creation path, used by the engine
//! tests, offline export and the CLI (`--info`, `--snapshot`).

use crate::EngineError;

/// Environment variable that forces the graphics backend (`vulkan`, `dx12`, `metal`, `gl`).
pub const BACKEND_VAR: &str = "PROJEKT_BACKEND";

/// Allowed backends, according to `PROJEKT_BACKEND` (default: the primary backends).
pub fn backends() -> wgpu::Backends {
    backends_from(std::env::var(BACKEND_VAR).ok().as_deref())
}

pub fn backends_from(value: Option<&str>) -> wgpu::Backends {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("vulkan" | "vk") => wgpu::Backends::VULKAN,
        Some("dx12" | "d3d12") => wgpu::Backends::DX12,
        Some("metal") => wgpu::Backends::METAL,
        Some("gl" | "opengl") => wgpu::Backends::GL,
        _ => wgpu::Backends::PRIMARY,
    }
}

/// Windowless GPU device and description of the chosen adapter.
pub struct Headless {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: wgpu::AdapterInfo,
}

/// Creates the windowless device, on the backend chosen by `PROJEKT_BACKEND`.
pub fn new_headless() -> Result<Headless, EngineError> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = backends();
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .map_err(|e| EngineError::Adapter(e.to_string()))?;
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("projekt.headless"),
        required_features: crate::timing_features(adapter.features()),
        ..Default::default()
    }))
    .map_err(|e| EngineError::Device(e.to_string()))?;
    crate::gpu_errors::install_error_handler(&device);
    Ok(Headless { device, queue, info })
}

/// True when the windowless adapter is a software renderer (for example lavapipe on a CI
/// runner without GPU): timing budgets are meaningless there. Used by the cost tests only.
#[cfg(test)]
pub fn adapter_is_software() -> bool {
    new_headless().is_ok_and(|h| h.info.device_type == wgpu::DeviceType::Cpu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backend_is_forced_by_variable() {
        assert_eq!(backends_from(Some("vulkan")), wgpu::Backends::VULKAN);
        assert_eq!(backends_from(Some("DX12")), wgpu::Backends::DX12);
        assert_eq!(backends_from(None), wgpu::Backends::PRIMARY);
        assert_eq!(backends_from(Some("n'importe quoi")), wgpu::Backends::PRIMARY);
    }
}
