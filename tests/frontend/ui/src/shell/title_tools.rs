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
    let (handle, _) = app.update(|cx| {
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Downloads))
    })?;
    let mut window = kit::VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let scale = window.scale_factor();
        let color = rgb(Palette::current(cx).colors().progress_fill).into();
        let mut fills: Vec<_> = window
            .painted_quads()
            .into_iter()
            .filter(|quad| quad.background.as_solid() == Some(color))
            .collect();
        fills.sort_by_key(|quad| quad.content_mask.bounds.size.width);
        let expected = [2., 12., 134., 198., 200.];
        assert_eq!(fills.len(), expected.len());
        for (quad, width) in fills.iter().zip(expected) {
            assert_eq!(quad.bounds.size.width, px(200.).scale(scale));
            assert_eq!(quad.bounds.size.height, TOOL_HEIGHT.scale(scale));
            assert_eq!(
                quad.corner_radii,
                crate::Corners::all(PILL_RADIUS.scale(scale))
            );
            let clip = quad.content_mask.bounds;
            assert_eq!(clip.origin, quad.bounds.origin);
            assert_eq!(clip.size.width, px(width).scale(scale));
            assert_eq!(clip.size.height, quad.bounds.size.height);
        }
    });
    app.quit();
    Ok(())
}
