//! Desktop Lab tools and their retained view state.

mod i18n;
mod lab_home;
mod picker;
mod seed_map;
mod vector;
mod workshop;

pub use lab_home::LabHome;

pub fn is_schematic(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["schem", "litematic", "schematic", "nbt"]
                .iter()
                .any(|candidate| ext.eq_ignore_ascii_case(candidate))
        })
}

fn cover(bytes: &[u8]) -> Option<std::sync::Arc<axlauncher_ui::RenderImage>> {
    let decoded = image::load_from_memory(bytes)
        .inspect_err(|error| tracing::warn!(%error, "Could not decode the tool cover"))
        .ok()?;
    let mut pixels = decoded.into_rgba8();
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(std::sync::Arc::new(axlauncher_ui::RenderImage::new(vec![
        image::Frame::new(pixels),
    ])))
}
