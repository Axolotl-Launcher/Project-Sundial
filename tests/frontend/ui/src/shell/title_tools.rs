// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[cfg(feature = "test-support")]
use crate::{AppContext, Context, Render, Window, WindowOptions, kit, v_flex};

#[test]
fn title_tools_share_one_height_inside_the_44px_bar() {
    assert_eq!(TOOL_HEIGHT, px(34.));
    assert_eq!(COUNT_LIMIT, 99);
    assert!(CAPSULE_AVATAR < TOOL_HEIGHT && COUNT_SIZE < TOOL_HEIGHT);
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
        v_flex().children(
            samples.map(|progress| {
                title_download_active("Modpack", None, 1, progress, cx).w(px(200.))
            }),
        )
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
        let color = rgb(Palette::current(cx).colors().progress_fill).into();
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
    let mut area = 0.;
    let mut covered_right = f32::MIN;
    for piece in pieces {
        let clip = piece.content_mask.bounds;
        assert!(clip.origin.x.0 >= bounds.origin.x.0);
        assert!(clip.origin.y.0 >= bounds.origin.y.0);
        assert!(clip.origin.x.0 + clip.size.width.0 <= right + 0.01);
        assert!(clip.origin.y.0 + clip.size.height.0 <= bottom + 0.01);
        area += clip.size.width.0 * clip.size.height.0;
        covered_right = covered_right.max(clip.origin.x.0 + clip.size.width.0);
    }
    assert!((covered_right - right).abs() < 0.01);
    area
}
