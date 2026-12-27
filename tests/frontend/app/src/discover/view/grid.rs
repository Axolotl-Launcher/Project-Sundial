// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::future::pending;
use std::sync::Arc;

use axlauncher_content_render::{ContentImages, ContentRenderer, ImageFetchError};
use axlauncher_ui::{
    Context, IntoElement, Palette, Render, RenderImage, Window, cover_fallback_background, px, size,
};
use gpui::{TestAppContext, VisualTestContext};
use image::{Frame, RgbaImage};

use super::card_cover;

struct Cover {
    images: ContentImages,
    icon: Arc<RenderImage>,
    url: Option<&'static str>,
    inspect: bool,
    backdrop: Option<Arc<RenderImage>>,
}

impl Render for Cover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let state = self.images.load_state(self.url, window, cx);
        let cover = card_cover(state, Some(&self.icon), &self.images, window, cx);
        // Sample once after loading settles. A first request can only return None.
        if std::mem::take(&mut self.inspect) {
            self.backdrop =
                self.images
                    .blurred_backdrop(&self.icon, cover_fallback_background(cx), window, cx);
        }
        cover
    }
}

#[test]
fn only_missing_or_failed_showcase_art_produces_a_backdrop() {
    for (url, expected) in [
        (Some("https://example.com/loading"), false),
        (Some("https://example.com/cover"), false),
        (Some("https://example.com/failed"), true),
        (None, true),
    ] {
        let mut app = TestAppContext::single();
        app.update(|cx| Palette::Dark.install(cx));
        let renderer = ContentRenderer::new(|url| async move {
            match url.as_str() {
                "https://example.com/loading" => pending().await,
                "https://example.com/cover" => Ok(
                    br#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16"/>"#.to_vec(),
                ),
                _ => Err(ImageFetchError::permanent("missing cover")),
            }
        });
        let handle = app.add_window(|_, cx| Cover {
            images: renderer.images(cx),
            icon: Arc::new(RenderImage::new([Frame::new(RgbaImage::new(32, 32))])),
            url,
            inspect: false,
            backdrop: None,
        });
        let mut window = VisualTestContext::from_window(*handle, &app);
        for width in [320., 480.] {
            window.simulate_resize(size(px(width), px(158.)));
            window.update(|window, cx| window.draw(cx).clear(cx));
            app.run_until_parked();
        }
        handle
            .update(&mut app, |view, _, _| view.inspect = true)
            .unwrap();
        window.update(|window, cx| window.draw(cx).clear(cx));
        let (images, backdrop) = handle
            .update(&mut app, |view, _, _| {
                assert!(!view.inspect);
                (view.images.clone(), view.backdrop.take())
            })
            .unwrap();
        assert_eq!(backdrop.is_some(), expected, "{url:?}");
        if let Some(backdrop) = backdrop {
            window.update(|window, _| assert!(window.has_image_atlas_entry(&backdrop)));
            app.update(|cx| images.clear(cx));
            window.update(|window, cx| window.draw(cx).clear(cx));
            window.update(|window, _| assert!(!window.has_image_atlas_entry(&backdrop)));
        }
        app.quit();
    }
}
