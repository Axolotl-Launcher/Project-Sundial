// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::future::pending;
use std::sync::Arc;
use std::time::Duration;

use axlauncher_content_render::{ContentImages, ContentRenderer, ImageFetchError, ImageState};
use axlauncher_ui::{
    Context, IntoElement, Palette, Render, RenderImage, Window, cover_fallback_background, px, size,
};
use gpui::{TestAppContext, VisualTestContext};
use image::{Frame, RgbaImage};

use super::super::card_cover;

struct Cover {
    images: ContentImages,
    preview: ContentImages,
    preview_open: bool,
    preview_image: Option<Arc<RenderImage>>,
    icon: Arc<RenderImage>,
    url: Option<&'static str>,
    inspect: bool,
    backdrop: Option<Arc<RenderImage>>,
    showcase: Option<Arc<RenderImage>>,
}

impl Render for Cover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        if self.preview_open {
            self.preview_image = self.preview.load(self.url.unwrap(), window, cx);
        }
        let state = self.images.load_cover(self.url, &self.preview, window, cx);
        self.showcase = match &state {
            ImageState::Ready(image) => Some(image.clone()),
            _ => None,
        };
        let cover = card_cover(
            "example-cover".into(),
            "Example",
            state,
            Some(&self.icon),
            &self.images,
            window,
            cx,
        );
        if std::mem::take(&mut self.inspect) {
            self.backdrop =
                self.images
                    .blurred_backdrop(&self.icon, cover_fallback_background(cx), window, cx);
        }
        cover
    }
}

fn animated_cover() -> Vec<u8> {
    let mut bytes = Vec::new();
    let frames = [[255, 0, 0, 255], [0, 0, 255, 255]]
        .map(|color| Frame::new(RgbaImage::from_pixel(8, 8, image::Rgba(color))));
    image::codecs::gif::GifEncoder::new(&mut bytes)
        .encode_frames(frames)
        .unwrap();
    bytes
}

#[test]
fn cover_motion_changes_live_without_reloading_the_source() {
    use axlauncher_mode::{Mode, ModeSource, MotionPreference};
    use axlauncher_ui::mode;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let mut app = TestAppContext::single();
    app.update(|cx| {
        Palette::Dark.install(cx);
        mode::install_mode_runtime(
            cx,
            ModeSource::new(Mode::Balanced),
            MotionPreference::Standard,
        );
    });
    let loads = Arc::new(AtomicUsize::new(0));
    let seen = loads.clone();
    let renderer = ContentRenderer::new(move |_| {
        seen.fetch_add(1, Ordering::Relaxed);
        async { Ok(animated_cover()) }
    });
    let (view, window) = app.add_window_view(|_, cx| Cover {
        url: Some("https://example.org/cover.gif"),
        ..recovery_card(&renderer, cx)
    });
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    for (mode, motion, expected) in [
        (Mode::Balanced, MotionPreference::Standard, 2),
        (Mode::Performance, MotionPreference::Standard, 1),
        (Mode::Balanced, MotionPreference::Standard, 2),
        (Mode::Balanced, MotionPreference::Reduced, 1),
        (Mode::Balanced, MotionPreference::Standard, 2),
    ] {
        window.update(|_, cx| {
            mode::set_mode(cx, mode);
            mode::set_motion_preference(cx, motion);
        });
        window.update(|window, cx| window.draw(cx).clear(cx));
        window.run_until_parked();
        let updates = window.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
            assert!(window.is_window_active());
            let image = view.read(cx).showcase.as_ref().unwrap();
            assert_eq!(image.frame_count(), expected);
            window.simulate_next_frame(cx)
        });
        assert_eq!(updates > 0, expected > 1);
    }
    assert_eq!(loads.load(Ordering::Relaxed), 1);
    app.quit();
}

#[test]
fn pending_or_missing_showcase_uses_a_backdrop() {
    for (url, expected) in [
        (Some("https://example.com/loading"), true),
        (Some("https://example.com/failed"), true),
        (None, true),
    ] {
        let mut app = TestAppContext::single();
        app.update(|cx| Palette::Dark.install(cx));
        let renderer = ContentRenderer::new(|url| async move {
            match url.as_str() {
                "https://example.com/loading" => pending().await,
                _ => Err(ImageFetchError::permanent("missing cover")),
            }
        });
        let handle = app.add_window(|_, cx| Cover {
            url,
            ..recovery_card(&renderer, cx)
        });
        let mut window = VisualTestContext::from_window(*handle, &app);
        for width in [320., 480.] {
            window.simulate_resize(size(px(width), px(160.)));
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

async fn cover_response(ready: bool) -> Result<Vec<u8>, ImageFetchError> {
    if !ready {
        return Err(ImageFetchError::retryable("timeout", Duration::ZERO));
    }
    Ok(br#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16"/>"#.to_vec())
}

#[test]
fn showcase_recovers_once_after_transport_failure_and_replaces_the_blur() {
    assert_cover_recovery(true);
    assert_cover_recovery(false);
}

fn recovery_card(renderer: &ContentRenderer, cx: &mut gpui::App) -> Cover {
    Cover {
        images: renderer.cover_images(cx),
        preview: ContentRenderer::new(|_| cover_response(true)).cover_images(cx),
        preview_open: false,
        preview_image: None,
        icon: Arc::new(RenderImage::new([Frame::new(RgbaImage::new(32, 32))])),
        url: Some("https://example.com/cover"),
        inspect: false,
        backdrop: None,
        showcase: None,
    }
}

fn assert_cover_recovery(recover: bool) {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let mut app = TestAppContext::single();
    app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
    });
    let requests = Arc::new(AtomicUsize::new(0));
    let counter = requests.clone();
    let renderer = ContentRenderer::new(move |_| {
        let attempt = counter.fetch_add(1, Ordering::Relaxed);
        cover_response(attempt > 0 && recover)
    });
    let handle = app.add_window(|_, cx| recovery_card(&renderer, cx));
    let mut window = VisualTestContext::from_window(*handle, &app);
    window.simulate_resize(size(px(320.), px(160.)));
    let mut draw = |millis| {
        window.update(|window, cx| window.draw(cx).clear(cx));
        app.run_until_parked();
        app.executor().advance_clock(Duration::from_millis(millis));
    };
    draw(0);
    draw(499);
    assert_eq!(requests.load(Ordering::Relaxed), 1);
    for _ in 0..6 {
        draw(250);
    }
    assert_eq!(requests.load(Ordering::Relaxed), 2);
    assert_eq!(
        app.update(|cx| handle.read(cx).unwrap().showcase.is_some()),
        recover
    );
    if !recover {
        app.update(|cx| {
            handle
                .update(cx, |view, _, _| view.preview_open = true)
                .unwrap()
        });
        for _ in 0..3 {
            draw(250);
        }
    }
    handle
        .update(&mut app, |view, window, _| {
            let image = view.showcase.as_ref().unwrap();
            assert!(window.has_image_atlas_entry(image));
            if !recover {
                assert!(Arc::ptr_eq(image, view.preview_image.as_ref().unwrap()));
            }
        })
        .unwrap();
    assert_eq!(requests.load(Ordering::Relaxed), 2);
    app.quit();
}
