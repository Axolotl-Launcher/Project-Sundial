// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Project icons in the catalog rows and the install list.

use axlauncher_content_render::ContentImages;
use axlauncher_ui::{
    AnyElement, App, IntoElement, ListRowKind, ParentElement, Window, img, list_art,
    project_icon_image, px,
};

pub(super) fn project_icon(
    url: Option<&str>,
    images: &ContentImages,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    list_art(ListRowKind::Resource, cx).child(icon_image(url, images, window, cx))
}

/// The loaded icon filling its well, or a package glyph until it arrives.
pub(super) fn icon_image(
    url: Option<&str>,
    images: &ContentImages,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let image = url.and_then(|url| images.load(url, window, cx)).map(img);
    project_icon_image(image, px(0.), cx)
}
