// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{AppContext, Context, Palette, Render, WindowOptions, kit, size};
use gpui::{TestAppContext, VisualTestContext};

struct Stack(f32);

impl Render for Stack {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let pixels =
            axlauncher_ui::RenderImage::new([image::Frame::new(image::RgbaImage::new(256, 256))]);
        let mut art = HeaderArt {
            background: Some(background(img(std::sync::Arc::new(pixels)), cx)),
            icons: (0..6)
                .map(|i| axlauncher_ui::card_art(cx).debug_selector(move || format!("badge-{i}")))
                .collect(),
            ..Default::default()
        };
        let icons = art.stack(div().debug_selector(|| "missing".into()));
        axlauncher_ui::v_flex()
            .w_full()
            .child(art.banner(h_flex().px_5().py_3().child(icons), false, self.0, cx))
            .child(div().h(px(96.)).debug_selector(|| "stages".into()))
    }
}

#[test]
fn header_clips_its_cover_rounds_top_layers_and_limits_overlapping_icons() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, stack) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Stack(1.)))
    })?;
    let mut test = VisualTestContext::from_window(handle, &app);
    for (width, palette) in [(640., Palette::Light), (1128., Palette::Dark)] {
        test.simulate_resize(size(px(width), px(240.)));
        test.update(|window, cx| {
            palette.install(cx);
            window.refresh();
            window.draw(cx).clear(cx);
        });
        let header = test.debug_bounds("download-header").unwrap();
        assert_eq!(test.debug_bounds("download-header-image").unwrap(), header);
        assert_eq!(header.bottom(), test.debug_bounds("stages").unwrap().top());
        test.update(|window, _| {
            check_layers(window, width, header.size.height);
        });
        check_icons(&mut test, width);
    }
    for amount in [0.5, 0., 1.] {
        stack.update(&mut test, |view, cx| {
            view.0 = amount;
            cx.notify();
        });
        test.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(
            test.debug_bounds("download-header-image").is_some(),
            amount > 0.
        );
        assert!(test.debug_bounds("badge-0").is_some());
    }
    app.quit();
    Ok(())
}

fn check_icons(test: &mut VisualTestContext, width: f32) {
    let first = test.debug_bounds("badge-0").unwrap();
    let second = test.debug_bounds("badge-1").unwrap();
    let third = test.debug_bounds("badge-2").unwrap();
    assert!(first.left() < second.left() && first.right() > second.left());
    assert!(second.left() < third.left() && second.right() > third.left());
    assert!(first.left() >= px(0.) && third.right() <= px(width));
    let fourth = test.debug_bounds("badge-3").unwrap();
    let fifth = test.debug_bounds("badge-4").unwrap();
    assert_eq!(fourth.right() - fifth.left(), px(22.));
    assert!(fifth.right() <= px(width));
    assert!(test.debug_bounds("badge-5").is_none());
    assert!(test.debug_bounds("missing").is_none());
}

fn check_layers(window: &Window, width: f32, height: axlauncher_ui::Pixels) {
    let scale = window.scale_factor();
    let layers: Vec<_> = window
        .painted_quads()
        .into_iter()
        .filter(|q| {
            q.content_mask.bounds.contains(&q.bounds.origin)
                && q.bounds.size.width.as_f32() == width * scale
                && q.bounds.size.height.as_f32() == f32::from(height) * scale
        })
        .collect();
    assert!(layers.len() >= 4);
    for layer in layers {
        assert_eq!(
            layer.corner_radii.top_left.as_f32(),
            f32::from(INNER_RADIUS) * scale
        );
        assert_eq!(
            layer.corner_radii.top_right.as_f32(),
            f32::from(INNER_RADIUS) * scale
        );
        assert_eq!(layer.corner_radii.bottom_left.as_f32(), 0.);
    }
}
