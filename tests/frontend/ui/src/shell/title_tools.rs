// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[cfg(feature = "test-support")]
use crate::{AppContext, Context, Render, Window, WindowOptions, kit, v_flex};

#[test]
fn download_geometry_is_independent_of_the_account_capsule() {
    assert_eq!(TOOL_HEIGHT, px(34.));
    assert_eq!(COUNT_LIMIT, 99);
    assert_eq!(PILL_RADIUS, px(12.));
    assert_eq!(PILL_RING, px(30.));
    assert_eq!(CAPSULE_AVATAR, px(28.));
    assert!(CAPSULE_AVATAR < TOOL_HEIGHT && COUNT_SIZE < TOOL_HEIGHT);
}

#[cfg(feature = "test-support")]
struct CompactDownload(Option<f32>);

#[cfg(feature = "test-support")]
impl Render for CompactDownload {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        match self.0 {
            Some(shrink) => title_download_active("Pack", None, 1, Some(42.), Some(shrink), cx),
            None => title_download_idle(false, 0., cx),
        }
        .debug_selector(|| "download-hit-area".into())
    }
}

#[cfg(feature = "test-support")]
fn compact_bounds(shrink: Option<f32>) -> kit::Result<(Pixels, Pixels)> {
    let app = kit::TestAppContext::single();
    let (handle, _) = crate::test_window!(&app, |cx| {
        Palette::Light.install(cx);
        kit::open_window(WindowOptions::default(), cx, move |_, cx| {
            cx.new(|_| CompactDownload(shrink))
        })
    })?;
    let mut window = kit::VisualTestContext::from_window(handle, &app);
    window.update(|w, cx| w.draw(cx).clear(cx));
    let glyph = window.debug_bounds("download-glyph").unwrap();
    let hit = window.debug_bounds("download-hit-area").unwrap();
    assert!(hit.contains(&glyph.center()));
    app.quit();
    Ok((glyph.size.width, hit.size.width))
}

#[cfg(feature = "test-support")]
#[test]
fn compact_download_shrinks_only_the_arrow() -> kit::Result<()> {
    let (middle, hit) = compact_bounds(Some(0.5))?;
    let (active, target) = compact_bounds(Some(1.))?;
    assert!(middle > active && middle < px(18.));
    assert!((active - px(14.)).abs() < px(0.1));
    assert!((hit - target).abs() < px(0.1) && target >= px(34.));
    Ok(())
}

#[cfg(feature = "test-support")]
#[test]
fn idle_download_does_not_keep_the_ring_size() -> kit::Result<()> {
    let (idle, hit) = compact_bounds(None)?;
    assert!((idle - px(18.)).abs() < px(0.1));
    assert!(hit >= px(34.));
    Ok(())
}

#[cfg(feature = "test-support")]
struct Downloads;

#[cfg(feature = "test-support")]
impl Render for Downloads {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let samples = [
            None,
            Some(0.),
            Some(1.),
            Some(6.),
            Some(67.),
            Some(99.),
            Some(100.),
        ];
        v_flex().children(samples.map(|progress| {
            title_download_active("Modpack", None, 1, progress, None, cx).w(px(200.))
        }))
    }
}

#[cfg(feature = "test-support")]
#[test]
fn download_progress_clips_the_rounded_button_at_a_straight_edge() -> kit::Result<()> {
    let app = kit::TestAppContext::single();
    let (handle, _) = crate::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Downloads))
    })?;
    let mut window = kit::VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let scale = window.scale_factor();
        let color = rgb(0x3D485F).into();
        assert_eq!(PILL_RADIUS, px(12.));
        assert_eq!(PILL_RING, px(30.));
        let mut rows: std::collections::BTreeMap<_, Vec<_>> = std::collections::BTreeMap::new();
        for quad in window
            .painted_quads()
            .into_iter()
            .filter(|quad| quad.background.as_solid() == Some(color))
        {
            rows.entry(quad.bounds.origin.y).or_default().push(quad);
        }
        let expected = [2., 12., 134., 198., 200.];
        assert_eq!(rows.len(), expected.len());
        for ((_, pieces), width) in rows.iter().zip(expected) {
            let bounds = pieces[0].bounds;
            assert!(pieces.iter().all(|quad| quad.bounds == bounds));
            assert_eq!(bounds.size.width, px(200.).scale(scale));
            assert_eq!(bounds.size.height, TOOL_HEIGHT.scale(scale));
            let expected_width = px(width).scale(scale).0;
            let covered_area = progress_clip_coverage(pieces, bounds, expected_width);
            assert!(
                (covered_area - expected_width * bounds.size.height.0).abs() < 0.5,
                "the clipped fill must cover the whole progress slice without gaps"
            );
        }
    });
    app.quit();
    Ok(())
}

fn progress_clip_coverage(
    pieces: &[crate::Quad],
    bounds: crate::Bounds<crate::ScaledPixels>,
    expected_width: f32,
) -> f32 {
    let right = bounds.origin.x.0 + expected_width;
    let bottom = bounds.origin.y.0 + bounds.size.height.0;
    let mut xs = vec![bounds.origin.x.0, right];
    let mut ys = vec![bounds.origin.y.0, bottom];
    for piece in pieces {
        let clip = piece.content_mask.bounds;
        assert!(clip.origin.x.0 >= bounds.origin.x.0);
        assert!(clip.origin.y.0 >= bounds.origin.y.0);
        assert!(clip.origin.x.0 + clip.size.width.0 <= right + 0.01);
        assert!(clip.origin.y.0 + clip.size.height.0 <= bottom + 0.01);
        xs.push(clip.origin.x.0);
        xs.push(clip.origin.x.0 + clip.size.width.0);
        ys.push(clip.origin.y.0);
        ys.push(clip.origin.y.0 + clip.size.height.0);
    }
    xs.sort_by(f32::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    ys.sort_by(f32::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    union_clip_area(pieces, &xs, &ys)
}

fn union_clip_area(pieces: &[crate::Quad], xs: &[f32], ys: &[f32]) -> f32 {
    let mut covered = 0.;
    let cells = xs
        .windows(2)
        .flat_map(|x| ys.windows(2).map(move |y| (x, y)));
    for (x, y) in cells {
        let (mx, my) = ((x[0] + x[1]) / 2., (y[0] + y[1]) / 2.);
        if covered_at(pieces, mx, my) {
            covered += (x[1] - x[0]) * (y[1] - y[0]);
        }
    }
    covered
}

fn covered_at(pieces: &[crate::Quad], x: f32, y: f32) -> bool {
    pieces.iter().any(|piece| clip_covers(piece, x, y))
}

fn clip_covers(piece: &crate::Quad, x: f32, y: f32) -> bool {
    let clip = piece.content_mask.bounds;
    x >= clip.origin.x.0
        && x <= clip.origin.x.0 + clip.size.width.0
        && y >= clip.origin.y.0
        && y <= clip.origin.y.0 + clip.size.height.0
}

#[cfg(feature = "test-support")]
struct Capsule {
    reveal: f32,
    name: &'static str,
    confirmed: std::rc::Rc<std::cell::Cell<bool>>,
}

#[cfg(feature = "test-support")]
impl Render for Capsule {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        let confirmed = self.confirmed.clone();
        div()
            .key_context("Popover")
            .on_action(move |_: &kit::base::actions::Confirm, _, _| {
                confirmed.set(true);
            })
            .child(AccountCapsule {
                avatar: div().into_any_element(),
                name: self.name.to_owned(),
                current: true,
                open: false,
                slot: AccountSlot {
                    action: TitleAccount {
                        width: px(160.),
                        requires_label: false,
                    },
                    visible: true,
                    avatar_only: self.reveal == 0.,
                    presence: 1.,
                    reveal: self.reveal,
                },
            })
    }
}

#[cfg(feature = "test-support")]
#[test]
fn account_capsule_keeps_accessible_name_when_name_collapses() -> kit::Result<()> {
    for (reveal, expected, other) in [
        (0., "Collapsed Player", "Expanded Player"),
        (1., "Expanded Player", "Collapsed Player"),
    ] {
        let confirmed = std::rc::Rc::new(std::cell::Cell::new(false));
        let probe = confirmed.clone();
        let app = kit::TestAppContext::single();
        let (handle, _) = crate::test_window!(&app, move |cx| {
            kit::init(cx);
            Palette::Dark.install(cx);
            cx.set_reduce_motion(true);
            kit::open_window(WindowOptions::default(), cx, move |_, cx| {
                cx.new(move |_| Capsule {
                    reveal,
                    name: expected,
                    confirmed: confirmed.clone(),
                })
            })
        })?;
        let mut window = kit::VisualTestContext::from_window(handle, &app);
        window.simulate_accessibility_activation();
        window.update(|window, cx| {
            window.draw(cx).clear(cx);
            let tree = window
                .debug_a11y_tree_json()
                .expect("accessibility tree for the drawn frame");
            assert!(
                tree.contains(expected),
                "capsule at reveal {reveal} must report its own name {expected}, got {tree}"
            );
            assert!(
                !tree.contains(other),
                "capsule at reveal {reveal} must not report the other state's name {other}, got {tree}"
            );
            assert!(
                !tree.contains("Missing Player"),
                "capsule at reveal {reveal} must not report another name, got {tree}"
            );
        });
        window.simulate_keystrokes("tab");
        window.simulate_keystrokes("enter");
        assert!(
            probe.get(),
            "capsule at reveal {reveal} must be keyboard focusable and Confirm must reach the popover wrapper"
        );
        app.quit();
    }
    Ok(())
}
