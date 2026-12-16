// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Player textures and the embedded preview atlas.
use std::sync::Arc;

use axlauncher_core::desktop::{accounts::AccountId, player_skin::PlayerTextures};
use axlauncher_ui::RenderImage;
use image::{Frame, ImageFormat, RgbaImage, imageops};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "assets/player/"]
struct Artwork;

pub(super) fn art_paths() -> impl Iterator<Item = String> {
    Artwork::iter()
        .filter(|path| path.starts_with("slot/") || path.starts_with("item/"))
        .map(|path| path.into_owned())
}

pub(super) fn bundled(path: &str) -> Option<RgbaImage> {
    let asset = Artwork::get(path)?;
    image::load_from_memory_with_format(&asset.data, ImageFormat::Png)
        .ok()
        .map(|image| image.into_rgba8())
}

pub(super) fn display(mut image: RgbaImage) -> Arc<RenderImage> {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(image)]))
}

pub(super) fn icon(image: &RgbaImage) -> Arc<RenderImage> {
    display(imageops::resize(image, 64, 64, imageops::Nearest))
}

pub(super) const NAMES: [&str; 9] = [
    "Alex", "Ari", "Efe", "Kai", "Makena", "Noor", "Steve", "Sunny", "Zuri",
];

pub(super) struct Skin {
    pub pixels: RgbaImage,
    pub slim: bool,
    pub cape: Option<RgbaImage>,
}

impl Skin {
    pub fn fallback(id: Option<AccountId>) -> Self {
        let Some(id) = id else {
            return Self::preset("Steve", false);
        };
        let hash = id
            .uuid()
            .as_bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .fold(0i32, |hash, word| hash ^ i32::from_be_bytes(*word));
        let index = hash.rem_euclid(18) as usize;
        Self::preset(NAMES[index % 9], index < 9)
    }

    pub fn preset(name: &str, slim: bool) -> Self {
        let model = if slim { "slim" } else { "classic" };
        let path = format!("{}-{model}.png", name.to_ascii_lowercase());
        Self {
            pixels: bundled(&path).unwrap_or_else(|| RgbaImage::new(64, 64)),
            slim,
            cape: None,
        }
    }

    pub fn online(textures: PlayerTextures, id: AccountId) -> Result<Self, &'static str> {
        let mut skin = if let Some(bytes) = textures.skin {
            let pixels = decode(&bytes).ok_or("invalid player skin")?;
            Self {
                slim: textures.slim && pixels.height() == 64,
                pixels,
                cape: None,
            }
        } else {
            Self::fallback(Some(id))
        };
        skin.cape = textures.cape.as_deref().and_then(decode);
        Ok(skin)
    }

    pub fn head(&self) -> Arc<RenderImage> {
        let mut face = imageops::crop_imm(&self.pixels, 8, 8, 8, 8).to_image();
        let hat = imageops::crop_imm(&self.pixels, 40, 8, 8, 8);
        imageops::overlay(&mut face, &*hat, 0, 0);
        icon(&face)
    }
}

fn decode(data: &[u8]) -> Option<RgbaImage> {
    let reader = image::ImageReader::with_format(std::io::Cursor::new(data), ImageFormat::Png);
    let (width, height) = reader.into_dimensions().ok()?;
    if !(64..=1024).contains(&width)
        || !width.is_multiple_of(64)
        || (height != width && height != width / 2)
    {
        return None;
    }
    let original = image::load_from_memory_with_format(data, ImageFormat::Png)
        .ok()?
        .into_rgba8();
    Some(imageops::resize(
        &original,
        64,
        height * 64 / width,
        imageops::Nearest,
    ))
}
