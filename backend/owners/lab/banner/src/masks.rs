// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Front-face alpha masks for the vanilla banner pattern textures.
//!
//! The banner texture is a 42 × 41 wrap-around of the whole banner: only rows
//! 1..40 of columns 1..20 are the front face, so each mask stores that 20 × 40
//! face as alpha coverage.

use crate::patterns::BannerPattern;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use std::{collections::HashMap, sync::LazyLock};

pub const BANNER_FACE_WIDTH: u32 = 20;
pub const BANNER_FACE_HEIGHT: u32 = 40;
pub const MASK_LEN: usize = (BANNER_FACE_WIDTH * BANNER_FACE_HEIGHT) as usize;

const MASK_DATA: &str = include_str!("../assets/banner-pattern-masks.json");

#[derive(Deserialize)]
struct MaskFile {
    face: Face,
    patterns: HashMap<String, String>,
}

#[derive(Deserialize)]
struct Face {
    width: u32,
    height: u32,
}

static MASKS: LazyLock<HashMap<BannerPattern, Vec<u8>>> = LazyLock::new(|| match load_masks() {
    Ok(masks) => masks,
    Err(error) => {
        tracing::warn!(%error, "Could not load the bundled banner pattern masks");
        HashMap::new()
    }
});

fn load_masks() -> Result<HashMap<BannerPattern, Vec<u8>>, String> {
    let file: MaskFile = serde_json::from_str(MASK_DATA).map_err(|error| error.to_string())?;
    if file.face.width != BANNER_FACE_WIDTH || file.face.height != BANNER_FACE_HEIGHT {
        return Err(format!(
            "unexpected banner face size {}x{}",
            file.face.width, file.face.height
        ));
    }
    let mut masks = HashMap::new();
    for (id, encoded) in file.patterns {
        let Some(pattern) = crate::patterns::normalize_banner_pattern(&id) else {
            continue;
        };
        let alpha = STANDARD
            .decode(&encoded)
            .map_err(|error| format!("invalid banner mask {id}: {error}"))?;
        if alpha.len() != MASK_LEN {
            return Err(format!("unexpected banner mask size for {id}"));
        }
        masks.insert(pattern, alpha);
    }
    Ok(masks)
}

/// Alpha coverage of a pattern mask, or `None` for `base`, which paints the
/// whole face instead of using a texture.
// no-trace: pure banner domain computation; no I/O or span context.
pub fn pattern_mask(pattern: BannerPattern) -> Option<&'static [u8]> {
    MASKS.get(&pattern).map(Vec::as_slice)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/banner/src/masks.rs"]
mod tests;
