// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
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
fn long_literals_are_streamed_and_truncation_fails() -> io::Result<()> {
    let len = WRITE_CHUNK_SIZE * 2 + 1;
    let mut encoded = (len as u32).to_le_bytes().to_vec();
    encoded.extend((0..len).map(|i| i as u8));
    let mut face = Vec::new();
    let mut output = Vec::new();
    let mut input = BufReader::with_capacity(1024, encoded.as_slice());
    copy_literal(&mut input, &mut face, &mut output)?;
    assert!(output.len() >= WRITE_CHUNK_SIZE);
    assert!(face.len() < WRITE_CHUNK_SIZE);
    output.extend_from_slice(&face);
    assert_eq!(output, encoded[4..]);
    encoded.pop();
    assert!(copy_literal(&mut encoded.as_slice(), &mut Vec::new(), &mut io::sink()).is_err());
    Ok(())
}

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

#[cfg(any(target_os = "windows", target_os = "linux"))]
#[test]
fn native_layout_keeps_mixed_text_in_one_face_per_weight() -> crate::kit::Result<()> {
    use crate::{TextSystem, kit};
    use kit::{FontRun, FontWeight, RenderGlyphParams, font, point, px};
    use std::collections::HashSet;

    let platform = kit::platform::current_platform(cfg!(target_os = "linux"));
    let backend = platform.text_system();
    let system = TextSystem::new(backend.clone());
    for face in decode()? {
        system.add_fonts(vec![std::borrow::Cow::Owned(face)])?;
    }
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
