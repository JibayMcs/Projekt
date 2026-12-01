//! wgpu configuration of the interface (eframe). Windowless device creation
//! (`--info`, `--snapshot`) goes through `projekt_engine::new_headless`, and the backend choice
//! by `PROJEKT_BACKEND` is the engine's.

use projekt_engine::backends;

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

/// Text shown by `projekt --info`.
pub fn description(info: &wgpu::AdapterInfo) -> String {
    format!(
        "Adaptateur : {}\nType : {:?}\nBackend : {:?}\nPilote : {}\nInfos du pilote : {}",
        info.name, info.device_type, info.backend, info.driver, info.driver_info
    )
}
