//! Configuration wgpu de l'interface (eframe). La création du périphérique sans fenêtre
//! (`--info`, `--snapshot`) passe par `projekt_engine::creer_headless`, et le choix du backend
//! par `PROJEKT_BACKEND` est celui du moteur.

use projekt_engine::backends;

/// Configuration wgpu d'eframe : mêmes backends, adaptateur haute performance.
pub fn configuration_eframe() -> eframe::egui_wgpu::WgpuConfiguration {
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = backends();
    setup.power_preference = wgpu::PowerPreference::HighPerformance;
    // Requêtes de temps GPU (mesure du coût par nœud), seulement si l'adaptateur les a.
    let base = setup.device_descriptor.clone();
    setup.device_descriptor = std::sync::Arc::new(move |adapter| {
        let mut d = base(adapter);
        d.required_features |= projekt_engine::fonctionnalites_mesure(adapter.features());
        d
    });
    eframe::egui_wgpu::WgpuConfiguration {
        wgpu_setup: eframe::egui_wgpu::WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
}

/// Texte affiché par `projekt --info`.
pub fn description(info: &wgpu::AdapterInfo) -> String {
    format!(
        "Adaptateur : {}\nType : {:?}\nBackend : {:?}\nPilote : {}\nInfos du pilote : {}",
        info.name, info.device_type, info.backend, info.driver, info.driver_info
    )
}
