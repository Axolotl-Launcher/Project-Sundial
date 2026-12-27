// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use gpui::TestAppContext;

#[test]
fn decoded_pixels_leave_with_the_last_visible_row_or_gallery() {
    let app = TestAppContext::single();
    let mut cache = Thumbnails::default();
    let image = app.update(|cx| {
        let bytes = include_bytes!("../../../../../../../frontend/ui/assets/loaders/fabric.png");
        let png = Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()));
        let pixels = png.to_image_data(cx.svg_renderer()).unwrap();
        assert!(!png.is_asset_cached(cx));
        pixels
    });
    let weak = Arc::downgrade(&image);
    cache.ready.insert(3, Some(image));
    cache.previous.insert(3);
    app.update(|cx| cache.retain(&BTreeSet::new(), cx));
    assert!(weak.upgrade().is_some());
    cache.previous.clear();
    app.update(|cx| cache.retain(&BTreeSet::new(), cx));
    assert!(weak.upgrade().is_none());
    cache.pending.insert(1, Task::ready(()));
    cache.ready.insert(0, None);
    app.update(|cx| cache.clear(cx));
    assert!(cache.pending.is_empty() && cache.ready.is_empty());
    app.quit();
}
