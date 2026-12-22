// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use skrifa::{
    FontRef, MetadataProvider,
    attribute::Weight,
    instance::{LocationRef, Size},
    string::StringId,
};
use std::collections::BTreeSet;

#[test]
fn all_weights_cover_the_ui_and_have_distinct_latin_and_chinese_outlines() {
    let characters: BTreeSet<_> = include_str!("../../../../../shared/i18n/locales/en-US.json")
        .chars()
        .chain(include_str!("../../../../../shared/i18n/locales/zh-CN.json").chars())
        .filter(|ch| !ch.is_control())
        .collect();
    let mut previous = None;
    let faces = decode().expect("bundled faces must decompress");
    assert_eq!(faces.len(), DIGESTS.len());
    for (weight, data) in [400., 500., 600., 700., 800.].into_iter().zip(faces) {
        // An intact sfnt, including checkSumAdjustment, has this OpenType checksum.
        let (words, tail) = data.as_chunks::<4>();
        assert!(tail.is_empty());
        let checksum = words
            .iter()
            .map(|word| u32::from_be_bytes(*word))
            .fold(0_u32, u32::wrapping_add);
        assert_eq!(checksum, 0xb1b0_afba, "TrueType checksum at {weight}");
        let face = FontRef::new(&data).expect("valid bundled TrueType face");
        assert_eq!(face.attributes().weight, Weight::new(weight));
        assert!(face.axes().is_empty());
        let family = face
            .localized_strings(StringId::TYPOGRAPHIC_FAMILY_NAME)
            .english_or_first()
            .expect("typographic family");
        assert_eq!(family.to_string(), FAMILY);
        let charmap = face.charmap();
        for &ch in &characters {
            assert!(charmap.map(ch).is_some(), "missing {ch} at weight {weight}");
        }
        let metrics = face.glyph_metrics(Size::unscaled(), LocationRef::default());
        let bounds = ['A', '启'].map(|ch| {
            let glyph = charmap.map(ch).expect("representative glyph");
            metrics.bounds(glyph).expect("non-empty outline")
        });
        if let Some([latin, chinese]) = previous.replace(bounds) {
            assert_ne!(bounds[0], latin, "Latin weight {weight}");
            assert_ne!(bounds[1], chinese, "Chinese weight {weight}");
        }
    }
}

// macOS requires the process main thread to construct its platform. Windows
// uses a no-op text system in headless mode, even when DirectWrite is present.
#[cfg(any(target_os = "windows", target_os = "linux"))]
#[test]
fn native_layout_keeps_mixed_text_in_one_face_per_weight() -> crate::kit::Result<()> {
    use crate::{TextSystem, kit};
    use kit::{FontRun, FontWeight, RenderGlyphParams, font, point, px};
    use std::collections::HashSet;

    let platform = kit::platform::current_platform(cfg!(target_os = "linux"));
    let backend = platform.text_system();
    TextSystem::new(backend.clone())
        .add_fonts(decode()?.into_iter().map(std::borrow::Cow::Owned).collect())?;
    let text = "Axolotl 启动器";
    let mut latin = HashSet::new();
    let mut chinese = HashSet::new();
    for weight in [
        FontWeight::NORMAL,
        FontWeight::MEDIUM,
        FontWeight::SEMIBOLD,
        FontWeight::BOLD,
        FontWeight::EXTRA_BOLD,
    ] {
        let mut face = font(FAMILY);
        face.weight = weight;
        let font_id = backend.font_id(&face)?;
        let run = FontRun {
            len: text.len(),
            font_id,
        };
        let layout = backend.layout_line(text, px(16.), &[run]);
        assert!(!layout.runs.is_empty());
        assert!(layout.runs.iter().all(|run| run.font_id == font_id));
        for (ch, bitmaps) in [('A', &mut latin), ('启', &mut chinese)] {
            let params = RenderGlyphParams {
                font_id,
                glyph_id: backend
                    .glyph_for_char(font_id, ch)
                    .expect("covered by primary face"),
                font_size: px(32.),
                subpixel_variant: point(0, 0),
                scale_factor: 1.,
                is_emoji: false,
                subpixel_rendering: false,
                dilation: 0,
            };
            let bounds = backend.glyph_raster_bounds(&params)?;
            let (_, bitmap) = backend.rasterize_glyph(&params, bounds)?;
            assert!(
                bitmaps.insert(bitmap),
                "duplicate glyph for {ch} at {weight:?}"
            );
        }
    }
    Ok(())
}
