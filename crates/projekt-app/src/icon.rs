//! Application icon: window and taskbar icon, and the window class (`app_id`) on Linux.

use std::sync::Arc;

use egui::IconData;

/// Window class (X11) and `app_id` (Wayland): matches `StartupWMClass` of `projekt.desktop`.
pub const APP_ID: &str = "projekt";

const ICON_PNG: &[u8] = include_bytes!("../assets/icons/projekt-256.png");

/// Decodes an embedded PNG into RGBA pixels.
fn decode(png: &[u8]) -> Result<IconData, image::ImageError> {
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png)?.into_rgba8();
    let (width, height) = image.dimensions();
    Ok(IconData { rgba: image.into_raw(), width, height })
}

/// The window icon (256 px; the system scales it down). `None` if the embedded PNG is invalid.
pub fn window_icon() -> Option<Arc<IconData>> {
    decode(ICON_PNG).ok().map(Arc::new)
}

/// Gives a viewport the application icon and class.
pub fn apply(builder: egui::ViewportBuilder) -> egui::ViewportBuilder {
    let builder = builder.with_app_id(APP_ID);
    match window_icon() {
        Some(icon) => builder.with_icon(icon),
        None => builder,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icon_decodes() {
        let icon = window_icon().expect("embedded icon decodes");
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        // The rounded corner is transparent, the centre is not.
        assert_eq!(icon.rgba[3], 0);
        assert!(icon.rgba.chunks(4).any(|p| p[3] == 255));
    }
}
