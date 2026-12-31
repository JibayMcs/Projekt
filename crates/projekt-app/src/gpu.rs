//! wgpu configuration of the interface (eframe). Windowless device creation
//! (`--info`, `--snapshot`) goes through `projekt_engine::new_headless`, and the backend choice
//! by `PROJEKT_BACKEND` is the engine's.

use std::sync::OnceLock;

use projekt_engine::backends;
use projekt_i18n::t;

/// eframe wgpu configuration: same backends, high-performance adapter.
pub fn configuration_eframe() -> eframe::egui_wgpu::WgpuConfiguration {
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = backends();
    setup.power_preference = wgpu::PowerPreference::HighPerformance;
    // GPU timestamp queries (per-node cost measurement), only if the adapter has them.
    let base = setup.device_descriptor.clone();
    setup.device_descriptor = std::sync::Arc::new(move |adapter| {
        let mut d = base(adapter);
        d.required_features |= projekt_engine::timing_features(adapter.features());
        d
    });
    eframe::egui_wgpu::WgpuConfiguration {
        wgpu_setup: eframe::egui_wgpu::WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
}

/// Format of the surface egui draws on: a paint callback needs it for its pipelines, and is not told.
static SURFACE_FORMAT: OnceLock<wgpu::TextureFormat> = OnceLock::new();

/// Remembers the format of the surface (every window of the application has the same one).
pub fn set_surface_format(format: wgpu::TextureFormat) {
    let _ = SURFACE_FORMAT.set(format);
}

/// `None` until the first frame, and without a window (tests).
pub fn surface_format() -> Option<wgpu::TextureFormat> {
    SURFACE_FORMAT.get().copied()
}

/// Text shown by `projekt --info`.
pub fn description(info: &wgpu::AdapterInfo) -> String {
    t!(
        "gpu.description",
        name = info.name,
        device_type = format!("{:?}", info.device_type),
        backend = format!("{:?}", info.backend),
        driver = info.driver,
        driver_info = info.driver_info
    )
}
