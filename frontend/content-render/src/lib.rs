// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Renders Markdown and HTML in GPUI with a supplied image transport.

#![forbid(unsafe_code)]

mod blocks;
mod html;
mod image_cache;
mod image_placeholder;
mod image_preview;
mod images;
mod picture;
mod preview;
mod youtube;

pub use image_cache::ImageFetchError;
pub use image_preview::{ImageViewer, ZoomAction};
pub use images::{
    BLURRED_BACKDROP_OFFSET_X, BLURRED_BACKDROP_OFFSET_Y, BLURRED_BACKDROP_SCALE_X,
    BLURRED_BACKDROP_SCALE_Y, ImageState,
};
pub use preview::{ContentDocument, ContentImages, ContentRenderer, ContentType};
