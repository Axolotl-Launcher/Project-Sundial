// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::future::pending;
use std::sync::Arc;
use std::time::Duration;

use axlauncher_content_render::{ContentImages, ContentRenderer, ImageFetchError, ImageState};
use axlauncher_core::desktop::content_catalog::{Provider, SearchScope};
use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Context, IntoElement, Palette, Render, RenderImage, Window, WindowOptions,
    cover_fallback_background, kit, project_cover_height, px, size,
};
use gpui::{
    Bounds, Modifiers, Pixels, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point,
};
use image::{Frame, RgbaImage};

use super::{card_cover, visible_loaders, visible_source};
use crate::discover::presentation::{LIST_ROW_HEIGHT, ResultLayout};
use crate::discover::tests::{pending_lookup, test_discover};

struct ScrollCards(gpui::ScrollHandle);

fn scroll_slot(index: usize, window: &mut Window, cx: &mut gpui::App) -> gpui::Div {
    use axlauncher_ui::{project_card, project_cover};
    let visible = window.use_keyed_state(("test-slot", index), cx, |_, _| true);
    let slot =
        super::super::result_slot(axlauncher_ui::project_card_height(false), visible.clone());
    if !*visible.read(cx) {
        return slot;
    }
    let card = project_card(("test-card", index), false, false, window, cx);
    slot.child(
        card.frame
            .size_full()
            .debug_selector(move || format!("card-{index}"))
            .child(card.surface.child(project_cover(None, cx))),
    )
}

impl Render for ScrollCards {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        use axlauncher_ui::{page_scroll, v_flex};
        let slots = (0..8).map(|index| scroll_slot(index, window, cx));
        let body = v_flex().children(slots);
        v_flex()
            .size(px(300.))
            .child(page_scroll("card-scroll", body).track_scroll(&self.0))
    }
}

#[test]
fn offscreen_cards_keep_the_scroll_extent_and_remount_after_a_jump() {
    let mut app = TestAppContext::single();
    app.update(|cx| Palette::Dark.install(cx));
    let scroll = gpui::ScrollHandle::new();
    let (_, window) = app.add_window_view(|_, _| ScrollCards(scroll.clone()));
    let draw = |window: &mut VisualTestContext| {
        window.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.draw(cx).clear(cx);
        });
        scroll.max_offset().y
    };
    let extent = draw(window);
    assert!(window.debug_bounds("card-0").is_some());
    assert!(window.debug_bounds("card-7").is_none());
    scroll.set_offset(point(px(0.), -extent));
    assert_eq!(draw(window), extent);
    assert!(window.debug_bounds("card-0").is_none());
    assert!(window.debug_bounds("card-7").is_some());
    app.quit();
}

fn first_placeholder(window: &mut VisualTestContext, layout: ResultLayout) -> Bounds<Pixels> {
    let height = match layout {
        ResultLayout::Grid => project_cover_height(false),
        ResultLayout::List => LIST_ROW_HEIGHT,
    };
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let scale = window.scale_factor();
        window
            .painted_quads()
            .into_iter()
            .map(|quad| quad.bounds.map(|value| px(value.as_f32() / scale)))
            .find(|bounds| bounds.size.height == height && bounds.size.width > px(200.))
            .expect("visible cover or list row placeholder")
    })
}

fn assert_wheel_glide(app: &TestAppContext, window: &mut VisualTestContext, layout: ResultLayout) {
    let clock = app.executor();
    window.update(|window, cx| window.draw(cx).clear(cx));
    clock.advance_clock(Duration::from_millis(300));
    let position = first_placeholder(window, layout).center();
    window.simulate_mouse_move(position, None, Modifiers::default());
    let filters = window.debug_bounds("discover-version-filter").unwrap();
    let start = window.debug_bounds("page-body").unwrap().top();
    let frame = |window: &mut VisualTestContext, elapsed| {
        clock.advance_clock(Duration::from_millis(elapsed));
        window.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(
            window.debug_bounds("discover-version-filter"),
            Some(filters)
        );
        window.debug_bounds("page-body").unwrap().top()
    };
    window.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0., -3.)),
        ..ScrollEvent::default()
    });
    let moving = frame(window, 50);
    let gliding = frame(window, 50);
    let settled = frame(window, 50);
    assert!(
        start > moving && moving > gliding && gliding > settled,
        "{start:?} → {moving:?} → {gliding:?} → {settled:?}"
    );
    assert_eq!(frame(window, 200), settled);
}

#[test]
fn grid_and_list_placeholders_glide_under_fixed_filters() -> gpui::Result<()> {
    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let events = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            test_discover(events, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(1024.), px(680.)));
    discover.update(&mut window, |view, cx| {
        view.request = Some(pending_lookup(view.input_query(cx)));
        cx.notify();
    });
    for layout in [ResultLayout::Grid, ResultLayout::List] {
        discover.update(&mut window, |view, cx| {
            view.set_layout(layout, cx);
            view.presentation.scroll_to_top();
        });
        assert_wheel_glide(&app, &mut window, layout);
    }
    app.quit();
    Ok(())
}

#[test]
fn card_info_omits_only_facts_already_known_from_filters() {
    let loaders = vec!["fabric".to_owned(), "quilt".to_owned()];
    let source = Provider::Modrinth;
    for scope in [SearchScope::Primary, SearchScope::All] {
        assert_eq!(visible_source(scope, source), Some(source));
    }
    assert_eq!(visible_source(SearchScope::Only(source), source), None);
    assert_eq!(visible_loaders(&loaders, None), loaders);
    assert!(visible_loaders(&loaders, Some("fabric")).is_empty());
}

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
        if let ImageState::Ready(image) = &state {
            self.showcase = Some(image.clone());
        }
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
            images: renderer.images(cx),
            preview: renderer.images(cx),
            preview_open: false,
            preview_image: None,
            icon: Arc::new(RenderImage::new([Frame::new(RgbaImage::new(32, 32))])),
            url,
            inspect: false,
            backdrop: None,
            showcase: None,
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

fn cover_bytes() -> Vec<u8> {
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16"/>"#.to_vec()
}

#[test]
fn showcase_recovers_once_after_transport_failure_and_replaces_the_blur() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    for recover in [true, false] {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            Palette::Dark.install(cx);
            cx.set_reduce_motion(false);
        });
        let requests = Arc::new(AtomicUsize::new(0));
        let counter = requests.clone();
        let renderer = ContentRenderer::new(move |_| {
            let attempt = counter.fetch_add(1, Ordering::Relaxed);
            async move {
                if attempt == 0 || !recover {
                    return Err(ImageFetchError::retryable("timeout", Duration::ZERO));
                }
                Ok(cover_bytes())
            }
        });
        let handle = app.add_window(|_, cx| Cover {
            images: renderer.images(cx),
            preview: ContentRenderer::new(|_| async { Ok(cover_bytes()) }).images(cx),
            preview_open: false,
            preview_image: None,
            icon: Arc::new(RenderImage::new([Frame::new(RgbaImage::new(32, 32))])),
            url: Some("https://example.com/cover"),
            inspect: false,
            backdrop: None,
            showcase: None,
        });
        let mut window = VisualTestContext::from_window(*handle, &app);
        window.simulate_resize(size(px(320.), px(160.)));
        let mut draw = || {
            window.update(|window, cx| window.draw(cx).clear(cx));
            app.run_until_parked();
            app.executor().advance_clock(Duration::from_millis(250));
        };
        for _ in 0..6 {
            draw();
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
            draw();
            draw();
            draw();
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
}

#[test]
fn grid_loading_cards_align_the_badge_title_and_metadata_with_the_cover() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let events = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        axlauncher_ui::Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            test_discover(events, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(1024.), px(820.)));
    let quads = window.update(|window, cx| {
        discover.update(cx, |view, cx| {
            view.request = Some(pending_lookup(view.input_query(cx)));
            cx.notify();
        });
        window.draw(cx).clear(cx);
        window.draw(cx).clear(cx);
        let mut painted = window.painted_quads();
        painted.dedup_by(|a, b| a.bounds == b.bounds);
        painted
            .into_iter()
            .map(|quad| quad.bounds.map(|v| px(v.as_f32() / window.scale_factor())))
            .collect::<Vec<_>>()
    });
    let cover = quads
        .iter()
        .find(|b| b.size.height == px(160.))
        .expect("cover");
    let across = |w, h| {
        quads
            .iter()
            .find(|b| {
                b.size == size(px(w), px(h))
                    && b.top() < cover.bottom()
                    && b.bottom() > cover.bottom()
            })
            .copied()
            .expect("overlapping placeholder")
    };
    let badge = across(50., 50.);
    assert_eq!(badge.left(), cover.left() + px(10.));
    assert_eq!(badge.top(), cover.bottom() - px(26.));
    assert!(quads.iter().any(|line| line.size.height == px(16.)
        && line.left() > badge.right()
        && line.right() <= cover.right()
        && line.top() >= cover.bottom()
        && line.top() < badge.bottom()));
    let text = quads.iter().filter(|b| {
        b.left() >= cover.left()
            && b.right() <= cover.right()
            && b.top() > badge.bottom()
            && b.bottom() <= cover.bottom() + px(120.)
    });
    assert_eq!(text.filter(|b| b.size.height == px(12.)).count(), 4);
    app.quit();
    Ok(())
}
