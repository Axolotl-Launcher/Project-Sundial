mod banner_designer;
mod cover;
mod i18n;
mod lab_home;
mod picker;
mod recipe_generator;
mod seed_map;
mod vector;
mod workshop;

pub use lab_home::LabHome;

pub fn is_schematic(path: &std::path::Path) -> bool {
    let Some(name) = path.file_name() else {
        return false;
    };
    let label = name.to_string_lossy();
    std::path::Path::new(label.trim_end_matches(".disabled"))
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["schem", "litematic", "schematic", "nbt"]
                .iter()
                .any(|candidate| ext.eq_ignore_ascii_case(candidate))
        })
}
