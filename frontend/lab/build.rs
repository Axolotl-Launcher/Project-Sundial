// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Compress the bundled Lab JSON indexes before embedding them in the binary.
use std::{env, fs, io::Write, path::PathBuf};
use xz2::write::XzEncoder;

const ASSETS: [(&str, &str); 8] = [
    (
        "src/workshop/assets/block-state-index.json",
        "LAB_WORKSHOP_STATE_INDEX",
    ),
    (
        "src/workshop/assets/block-property-defaults.json",
        "LAB_WORKSHOP_PROPERTY_DEFAULTS",
    ),
    (
        "src/workshop/assets/block-model-index.json",
        "LAB_WORKSHOP_MODEL_INDEX",
    ),
    (
        "src/workshop/assets/texture-layout.json",
        "LAB_WORKSHOP_TEXTURE_LAYOUT",
    ),
    (
        "src/workshop/assets/block-name-index.json",
        "LAB_WORKSHOP_NAME_INDEX",
    ),
    (
        "src/seed_map/icons/items/texture-atlas.json",
        "LAB_ITEMS_TEXTURE_ATLAS",
    ),
    ("src/seed_map/icons/items/items.json", "LAB_ITEMS_MANIFEST"),
    ("src/seed_map/icons/items/names.json", "LAB_ITEMS_NAMES"),
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR").ok_or("Cargo supplies the manifest directory")?,
    );
    let out = PathBuf::from(env::var("OUT_DIR")?);
    for (relative, variable) in ASSETS {
        println!("cargo:rerun-if-changed={relative}");
        let source = root.join(relative);
        let name = source
            .file_name()
            .ok_or("Lab asset path has no file name")?
            .to_string_lossy();
        let mut encoder = XzEncoder::new(Vec::new(), 6);
        encoder.write_all(&fs::read(&source)?)?;
        let archive = out.join(&*name).with_added_extension("xz");
        fs::write(&archive, encoder.finish()?)?;
        println!("cargo:rustc-env={variable}={}", archive.display());
    }
    Ok(())
}
