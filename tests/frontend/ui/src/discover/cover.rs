// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn pending_backdrop_keeps_the_project_tint_in_both_themes() {
    let app = crate::kit::TestAppContext::single();
    app.update(|cx| {
        for palette in [Palette::Light, Palette::Dark] {
            palette.install(cx);
            let tint = name_color("Alpha").mix_oklab(cx.theme().background, 0.8);
            let plain = cover_fill(cx);
            assert_ne!(tint, plain);
            assert_eq!(fallback_fill("Alpha", cx), tint);
            assert_ne!(fallback_fill("Beta", cx), tint);
        }
    });
}

#[cfg(feature = "test-support")]
struct Artwork(Arc<RenderImage>);

#[cfg(feature = "test-support")]
impl crate::Render for Artwork {
    fn render(
        &mut self,
        _: &mut crate::Window,
        cx: &mut crate::Context<'_, Self>,
    ) -> impl IntoElement {
        project_cover(Some(self.0.clone().into()), cx).w(px(280.))
    }
}

#[cfg(feature = "test-support")]
#[test]
fn cover_dimming_and_the_lower_fade_are_exclusive_to_dark_cards() {
    let mut app = crate::kit::TestAppContext::single();
    app.update(|cx| Palette::Dark.install(cx));
    let image = Arc::new(RenderImage::new(vec![image::Frame::new(
        image::RgbaImage::new(4, 4),
    )]));
    let (_, host) = app.add_window_view(|_, _| Artwork(image));
    for palette in [Palette::Dark, Palette::Light] {
        host.update(|window, cx| {
            let bottom = crate::Hsla::from(rgb(0x21202F));
            let gradient = linear_gradient(
                180.,
                linear_color_stop(bottom.opacity(0.), 0.55),
                linear_color_stop(bottom, 1.),
            );
            palette.apply(cx);
            window.draw(cx).clear(cx);
            let quads = window.painted_quads();
            let dimmed = quads
                .iter()
                .filter_map(|quad| quad.background.as_solid())
                .any(|ink| ink.l == 0. && (ink.a - 0.12).abs() < 0.001);
            assert_eq!(dimmed, palette == Palette::Dark);
            assert_eq!(
                quads.iter().any(|quad| quad.background == gradient),
                palette == Palette::Dark
            );
        });
    }
    app.quit();
}
