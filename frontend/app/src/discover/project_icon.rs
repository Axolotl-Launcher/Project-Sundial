// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_content_render::ContentImages;
use axlauncher_ui::{AnyElement, App, Window, img, project_icon_image, px};

pub(super) fn icon_image(
    url: Option<&str>,
    images: &ContentImages,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let image = url.and_then(|url| images.load(url, window, cx)).map(img);
    project_icon_image(image, px(0.), cx)
}
