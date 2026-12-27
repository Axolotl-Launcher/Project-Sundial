// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use image::Limits;
use resvg::usvg::fontdb::{Database, FaceInfo, Family, Weight};
use resvg::usvg::layout::PositionedGlyph;
use resvg::usvg::{self, FontdbResolver, Node, Resolvers, Tree};

use super::{configure_sans_serif, rasterize};

const STATUS_BADGE: &str = include_str!("../../fixtures/status-badge.svg");
const RELEASE_BADGE: &str = include_str!("../../fixtures/release-badge.svg");
// Synthetic Latin and symbol faces make these tests independent of host fonts.
const BADGE_FONTS: &[u8] = include_bytes!("../../fixtures/badge-test-fonts.ttc");
const TEST_SANS: &str = "Axolotl Test Sans";
const TEST_SYMBOLS: &str = "Axolotl Test Symbols";
const FALLBACK_SANS: &str = "Liberation Sans";

struct Fixture {
    options: usvg::Options,
    resolver: FontdbResolver,
    faces: Vec<FaceInfo>,
    sans_serif: String,
    serif: String,
}

impl Fixture {
    fn new() -> Self {
        let mut fonts = Database::new();
        fonts.load_font_data(BADGE_FONTS.to_vec());
        // Model a host with a missing generic alias but an installed fallback family.
        let sans_faces: Vec<_> = fonts
            .faces()
            .filter(|face| face.families[0].0 == TEST_SANS)
            .cloned()
            .collect();
        assert_eq!(sans_faces.len(), 2);
        for mut face in sans_faces {
            face.families[0].0 = FALLBACK_SANS.to_owned();
            fonts.push_face_info(face);
        }
        configure_sans_serif(&mut fonts);
        let sans_serif = fonts.family_name(&Family::SansSerif).to_owned();
        let serif = fonts.family_name(&Family::Serif).to_owned();
        let faces: Vec<_> = fonts.faces().cloned().collect();
        let fonts = Arc::new(fonts);
        let resolver = FontdbResolver::new({
            let fonts = Arc::clone(&fonts);
            move || fonts
        });
        Self {
            options: usvg::Options::default(),
            resolver,
            faces,
            sans_serif,
            serif,
        }
    }

    fn parse(&self, source: &str) -> Tree {
        let resolvers = Resolvers {
            font: &self.resolver,
            ..Resolvers::default()
        };
        Tree::from_str(source, &self.options, &resolvers).unwrap()
    }
}

#[test]
fn svg_badge_honors_text_anchor_and_length() {
    let fixture = Fixture::new();
    let tree = fixture.parse(STATUS_BADGE);
    let mut remaining = 96 * 20 * 4;
    let frame = rasterize(&tree, &Limits::default(), &mut remaining).unwrap();
    let pixels = frame.buffer();
    assert_eq!(pixels.dimensions(), (96, 20));
    assert_eq!(remaining, 0);
    assert_eq!(pixels.get_pixel(0, 0).0, [85, 85, 85, 255]);
    assert_eq!(pixels.get_pixel(42, 0).0, [17, 204, 68, 255]);

    for (left, right, text_length) in [(0, 42, 27), (42, 96, 38)] {
        let columns: Vec<_> = pixels
            .enumerate_pixels()
            .filter(|(x, _, pixel)| {
                (left..right).contains(x) && pixel.0[..3].iter().all(|&c| c > 220)
            })
            .inspect(|(_, y, _)| {
                assert!((5..14).contains(y), "badge text outside its baseline");
            })
            .map(|(x, _, _)| x)
            .collect();
        let start = *columns.iter().min().expect("badge text should be visible");
        let end = *columns.iter().max().unwrap();
        assert!((text_length - 4..=text_length).contains(&(end - start + 1)));
        assert!((start + end + 1).abs_diff(left + right) <= 2);
    }
}

#[test]
fn svg_badge_shapes_ligatures_and_falls_back_for_missing_glyphs() {
    let fixture = Fixture::new();
    assert_eq!(fixture.sans_serif, FALLBACK_SANS);
    assert_eq!(fixture.serif, FALLBACK_SANS);
    let tree = fixture.parse(RELEASE_BADGE);
    let label = glyphs(&tree, "label");
    let shaped: Vec<_> = label.iter().map(|glyph| glyph.text.as_str()).collect();
    assert_eq!(shaped, ["v", "e", "r", "i", "fi", "e", "d"]);
    for glyph in label {
        assert_face(&tree, &fixture.faces, glyph, TEST_SANS, Weight::NORMAL);
    }

    let version = glyphs(&tree, "version");
    let [letter, digit, symbol] = version.as_slice() else {
        panic!("expected a letter, a digit and a check mark");
    };
    assert_face(&tree, &fixture.faces, letter, FALLBACK_SANS, Weight::BOLD);
    assert_face(&tree, &fixture.faces, digit, FALLBACK_SANS, Weight::BOLD);
    assert_eq!(symbol.text, "✓");
    assert_face(&tree, &fixture.faces, symbol, TEST_SYMBOLS, Weight::NORMAL);
    assert!(digit.transform().tx < symbol.transform().tx);

    let mut remaining = 110 * 20 * 4;
    let frame = rasterize(&tree, &Limits::default(), &mut remaining).unwrap();
    assert!(frame.buffer().enumerate_pixels().any(|(x, _, pixel)| {
        x as f32 >= symbol.transform().tx && pixel.0[..3].iter().all(|&c| c > 220)
    }));
}

fn glyphs<'a>(tree: &'a Tree, id: &str) -> Vec<&'a PositionedGlyph> {
    let Some(Node::Text(text)) = tree.node_by_id(id) else {
        panic!("missing text node {id}");
    };
    text.layouted()
        .iter()
        .flat_map(|span| &span.positioned_glyphs)
        .collect()
}

fn assert_face(
    tree: &Tree,
    faces: &[FaceInfo],
    glyph: &PositionedGlyph,
    family: &str,
    weight: Weight,
) {
    let index = usize::try_from(glyph.font.0).unwrap();
    let face = &faces[index];
    assert_eq!(face.families[0].0, family, "glyph {}", glyph.text);
    assert_eq!(face.weight, weight, "glyph {}", glyph.text);
    assert_ne!(glyph.id.0, 0, "missing glyph {}", glyph.text);
    assert!(tree.font(glyph.font).is_some(), "glyph {}", glyph.text);
}
