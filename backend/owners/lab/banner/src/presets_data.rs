// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Preset designs documented on the Minecraft Wiki, in picker order.

use crate::colors::DyeColor;
use crate::colors::DyeColor::*;
use crate::design::{BannerDesign, BannerLayer};
use crate::patterns::BannerPattern;
use crate::patterns::BannerPattern::*;

/// Presets are grouped in the picker; the order here is the order of the sections.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BannerPresetSection {
    Patterns,
    Uppercase,
    Lowercase,
    Digits,
    Suits,
}

pub const PRESET_SECTIONS: [BannerPresetSection; 5] = [
    BannerPresetSection::Patterns,
    BannerPresetSection::Uppercase,
    BannerPresetSection::Lowercase,
    BannerPresetSection::Digits,
    BannerPresetSection::Suits,
];

pub struct BannerPreset {
    pub id: &'static str,
    pub section: BannerPresetSection,
    /// Literal caption for glyph presets such as `A` or `7`, which need no translation.
    pub label: Option<&'static str>,
    /// Base color the preset starts from; also drives the preset card preview.
    pub base: DyeColor,
    pub layers: &'static [(BannerPattern, DyeColor)],
}

impl BannerPreset {
    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn design(&self) -> BannerDesign {
        BannerDesign {
            base_color: self.base,
            layers: self
                .layers
                .iter()
                .map(|&(pattern, color)| BannerLayer { pattern, color })
                .collect(),
        }
    }
}

#[rustfmt::skip]
pub const BANNER_PRESETS: &[BannerPreset] = &[
    BannerPreset { id: "end-city", section: BannerPresetSection::Patterns, label: None, base: Magenta, layers: &[(TriangleBottom, Black), (TriangleTop, Black)] },
    BannerPreset { id: "mansion-bedroom", section: BannerPresetSection::Patterns, label: None, base: LightGray, layers: &[(Flower, White)] },
    BannerPreset { id: "creeper", section: BannerPresetSection::Patterns, label: None, base: Green, layers: &[(Creeper, Black)] },
    BannerPreset { id: "skull", section: BannerPresetSection::Patterns, label: None, base: Black, layers: &[(Skull, White)] },
    BannerPreset { id: "mojang", section: BannerPresetSection::Patterns, label: None, base: Red, layers: &[(Mojang, White)] },
    BannerPreset { id: "globe", section: BannerPresetSection::Patterns, label: None, base: Blue, layers: &[(Globe, White)] },
    BannerPreset { id: "snout", section: BannerPresetSection::Patterns, label: None, base: Pink, layers: &[(Piglin, Black)] },
    BannerPreset { id: "gradient", section: BannerPresetSection::Patterns, label: None, base: White, layers: &[(Gradient, LightBlue)] },
    BannerPreset { id: "letter-upper-a", section: BannerPresetSection::Uppercase, label: Some("A"), base: White, layers: &[(StripeRight, Black), (StripeLeft, Black), (StripeMiddle, Black), (StripeTop, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-b", section: BannerPresetSection::Uppercase, label: Some("B"), base: Black, layers: &[(Mojang, White), (StripeRight, Black), (CurlyBorder, White), (StripeLeft, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-c", section: BannerPresetSection::Uppercase, label: Some("C"), base: White, layers: &[(StripeTop, Black), (StripeLeft, Black), (StripeBottom, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-d", section: BannerPresetSection::Uppercase, label: Some("D"), base: White, layers: &[(StripeTop, Black), (StripeBottom, Black), (StripeRight, Black), (CurlyBorder, White), (StripeLeft, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-e", section: BannerPresetSection::Uppercase, label: Some("E"), base: White, layers: &[(StripeMiddle, Black), (StripeTop, Black), (StripeBottom, Black), (StripeLeft, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-f", section: BannerPresetSection::Uppercase, label: Some("F"), base: White, layers: &[(StripeLeft, Black), (StripeMiddle, Black), (StripeTop, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-g", section: BannerPresetSection::Uppercase, label: Some("G"), base: White, layers: &[(DiagonalRight, Black), (HalfHorizontal, White), (StripeBottom, Black), (StripeLeft, Black), (StripeTop, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-h", section: BannerPresetSection::Uppercase, label: Some("H"), base: White, layers: &[(StripeLeft, Black), (StripeRight, Black), (StripeMiddle, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-i", section: BannerPresetSection::Uppercase, label: Some("I"), base: White, layers: &[(StripeCenter, Black), (StripeTop, Black), (StripeBottom, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-j", section: BannerPresetSection::Uppercase, label: Some("J"), base: White, layers: &[(HalfHorizontalBottom, Black), (HalfVertical, White), (StripeCenter, White), (StripeBottom, Black), (StripeRight, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-k", section: BannerPresetSection::Uppercase, label: Some("K"), base: White, layers: &[(StripeDownright, Black), (DiagonalRight, White), (StripeDownleft, Black), (StripeLeft, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-l", section: BannerPresetSection::Uppercase, label: Some("L"), base: White, layers: &[(StripeBottom, Black), (StripeLeft, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-m", section: BannerPresetSection::Uppercase, label: Some("M"), base: White, layers: &[(TriangleTop, Black), (TrianglesTop, White), (StripeLeft, Black), (StripeRight, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-n", section: BannerPresetSection::Uppercase, label: Some("N"), base: White, layers: &[(StripeDownright, Black), (StripeRight, Black), (StripeLeft, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-o", section: BannerPresetSection::Uppercase, label: Some("O"), base: White, layers: &[(StripeLeft, Black), (StripeRight, Black), (StripeTop, Black), (StripeBottom, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-p", section: BannerPresetSection::Uppercase, label: Some("P"), base: White, layers: &[(StripeRight, Black), (HalfHorizontalBottom, White), (StripeMiddle, Black), (StripeTop, Black), (StripeLeft, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-q", section: BannerPresetSection::Uppercase, label: Some("Q"), base: Black, layers: &[(Rhombus, White), (StripeLeft, Black), (StripeRight, Black), (SquareBottomRight, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-r", section: BannerPresetSection::Uppercase, label: Some("R"), base: White, layers: &[(HalfHorizontal, Black), (Skull, White), (StripeDownright, Black), (StripeMiddle, Black), (StripeLeft, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-s", section: BannerPresetSection::Uppercase, label: Some("S"), base: White, layers: &[(TriangleTop, Black), (TriangleBottom, Black), (Rhombus, White), (StripeDownright, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-t", section: BannerPresetSection::Uppercase, label: Some("T"), base: White, layers: &[(StripeCenter, Black), (StripeTop, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-u", section: BannerPresetSection::Uppercase, label: Some("U"), base: White, layers: &[(StripeBottom, Black), (StripeRight, Black), (StripeLeft, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-v", section: BannerPresetSection::Uppercase, label: Some("V"), base: White, layers: &[(StripeDownleft, Black), (StripeLeft, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-w", section: BannerPresetSection::Uppercase, label: Some("W"), base: White, layers: &[(TriangleBottom, Black), (TrianglesBottom, White), (StripeRight, Black), (StripeLeft, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-x", section: BannerPresetSection::Uppercase, label: Some("X"), base: White, layers: &[(Cross, Black), (Border, White)] },
    BannerPreset { id: "letter-upper-y", section: BannerPresetSection::Uppercase, label: Some("Y"), base: White, layers: &[(Cross, Black), (HalfHorizontalBottom, White), (StripeCenter, Black), (TriangleTop, White), (Border, White)] },
    BannerPreset { id: "letter-upper-z", section: BannerPresetSection::Uppercase, label: Some("Z"), base: White, layers: &[(StripeDownleft, Black), (StripeTop, Black), (StripeBottom, Black), (Border, White)] },
    BannerPreset { id: "letter-lower-a", section: BannerPresetSection::Lowercase, label: Some("a"), base: Black, layers: &[(StripeDownright, White), (StripeRight, Black), (DiagonalUpLeft, White), (Mojang, Black), (StripeTop, White), (Border, White)] },
    BannerPreset { id: "letter-lower-b", section: BannerPresetSection::Lowercase, label: Some("b"), base: Black, layers: &[(Creeper, White), (StripeRight, Black), (HalfHorizontal, White), (StripeLeft, Black), (StripeMiddle, Black), (Border, White)] },
    BannerPreset { id: "letter-lower-c", section: BannerPresetSection::Lowercase, label: Some("c"), base: Black, layers: &[(Rhombus, White), (DiagonalRight, White), (StripeLeft, Black), (HalfHorizontal, White), (StripeMiddle, Black), (Border, White)] },
    BannerPreset { id: "letter-lower-d", section: BannerPresetSection::Lowercase, label: Some("d"), base: Black, layers: &[(Creeper, White), (StripeLeft, Black), (HalfHorizontal, White), (StripeRight, Black), (StripeMiddle, Black), (Border, White)] },
    BannerPreset { id: "letter-lower-e", section: BannerPresetSection::Lowercase, label: Some("e"), base: Black, layers: &[(StripeDownright, White), (Mojang, Black), (HalfHorizontal, White), (StripeMiddle, Black), (TrianglesBottom, Black), (Border, White)] },
    BannerPreset { id: "letter-lower-f", section: BannerPresetSection::Lowercase, label: Some("f"), base: White, layers: &[(SquareTopRight, Black), (Rhombus, White), (StripeCenter, Black), (StraightCross, Black), (CurlyBorder, White), (Border, White)] },
    BannerPreset { id: "letter-lower-g", section: BannerPresetSection::Lowercase, label: Some("g"), base: White, layers: &[(StripeBottom, Black), (Rhombus, White), (StripeRight, Black), (StripeTop, White), (Circle, Black), (Border, White)] },
    BannerPreset { id: "letter-lower-h", section: BannerPresetSection::Lowercase, label: Some("h"), base: White, layers: &[(StripeRight, Black), (HalfHorizontal, White), (StripeLeft, Black), (StripeCenter, White), (StripeMiddle, Black), (Border, White)] },
    BannerPreset { id: "letter-lower-i", section: BannerPresetSection::Lowercase, label: Some("i"), base: Black, layers: &[(StripeMiddle, White), (HalfHorizontal, Black), (StripeTop, White), (StripeLeft, White), (StripeRight, White), (Border, White)] },
    BannerPreset { id: "letter-lower-j", section: BannerPresetSection::Lowercase, label: Some("j"), base: White, layers: &[(SquareBottomLeft, Black), (Creeper, White), (StripeCenter, Black), (StripeMiddle, White), (StripeTop, White), (Border, White)] },
    BannerPreset { id: "letter-lower-k", section: BannerPresetSection::Lowercase, label: Some("k"), base: White, layers: &[(StripeDownright, Black), (DiagonalRight, White), (HalfHorizontal, White), (StripeMiddle, Black), (StripeLeft, Black), (Border, White)] },
    BannerPreset { id: "letter-lower-l", section: BannerPresetSection::Lowercase, label: Some("l"), base: White, layers: &[(TriangleBottom, Black), (Cross, White), (TrianglesBottom, Black), (HalfVerticalRight, White), (StripeCenter, Black), (Border, White)] },
    BannerPreset { id: "letter-lower-m", section: BannerPresetSection::Lowercase, label: Some("m"), base: Black, layers: &[(SmallStripes, White), (StripeLeft, Black), (StripeRight, Black), (HalfHorizontal, White), (StripeMiddle, Black), (Border, White)] },
    BannerPreset { id: "letter-lower-n", section: BannerPresetSection::Lowercase, label: Some("n"), base: Black, layers: &[(StripeCenter, White), (HalfHorizontal, White), (StripeMiddle, Black), (Border, White)] },
    BannerPreset { id: "letter-lower-o", section: BannerPresetSection::Lowercase, label: Some("o"), base: Black, layers: &[(Creeper, White), (StripeLeft, Black), (StripeRight, Black), (HalfHorizontal, White), (StripeMiddle, Black), (Border, White)] },
    BannerPreset { id: "letter-lower-p", section: BannerPresetSection::Lowercase, label: Some("p"), base: Black, layers: &[(StripeMiddle, White), (StripeRight, Black), (StripeBottom, White), (StripeLeft, Black), (StripeTop, White), (Border, White)] },
    BannerPreset { id: "letter-lower-q", section: BannerPresetSection::Lowercase, label: Some("q"), base: Black, layers: &[(StripeMiddle, White), (StripeLeft, Black), (StripeBottom, White), (StripeRight, Black), (StripeTop, White), (Border, White)] },
    BannerPreset { id: "letter-lower-r", section: BannerPresetSection::Lowercase, label: Some("r"), base: White, layers: &[(Rhombus, Black), (StripeDownleft, White), (HalfVertical, Black), (StripeLeft, White), (HalfHorizontal, White), (Border, White)] },
    BannerPreset { id: "letter-lower-s", section: BannerPresetSection::Lowercase, label: Some("s"), base: White, layers: &[(StripeBottom, Black), (Rhombus, White), (StripeDownright, Black), (StripeMiddle, Black), (DiagonalLeft, White), (Border, White)] },
    BannerPreset { id: "letter-lower-t", section: BannerPresetSection::Lowercase, label: Some("t"), base: White, layers: &[(SquareBottomRight, Black), (Rhombus, White), (StraightCross, Black), (CurlyBorder, White), (StripeTop, White), (Border, White)] },
    BannerPreset { id: "letter-lower-u", section: BannerPresetSection::Lowercase, label: Some("u"), base: Black, layers: &[(Creeper, White), (Creeper, White), (StripeLeft, Black), (StripeRight, Black), (HalfHorizontal, White), (Border, White)] },
    BannerPreset { id: "letter-lower-v", section: BannerPresetSection::Lowercase, label: Some("v"), base: Black, layers: &[(TrianglesBottom, White), (StripeCenter, Black), (Rhombus, White), (HalfHorizontal, White), (Border, White)] },
    BannerPreset { id: "letter-lower-w", section: BannerPresetSection::Lowercase, label: Some("w"), base: White, layers: &[(TriangleBottom, Black), (Cross, White), (StripeLeft, Black), (StripeRight, Black), (HalfHorizontal, White), (Border, White)] },
    BannerPreset { id: "letter-lower-x", section: BannerPresetSection::Lowercase, label: Some("x"), base: White, layers: &[(Rhombus, Black), (TriangleBottom, Black), (TriangleTop, White), (TrianglesBottom, White), (Border, White)] },
    BannerPreset { id: "letter-lower-y", section: BannerPresetSection::Lowercase, label: Some("y"), base: White, layers: &[(DiagonalUpRight, Black), (StripeDownleft, White), (StripeDownright, Black), (StripeRight, Black), (StripeTop, White), (Border, White)] },
    BannerPreset { id: "letter-lower-z", section: BannerPresetSection::Lowercase, label: Some("z"), base: White, layers: &[(StripeBottom, Black), (Rhombus, Black), (DiagonalLeft, White), (HalfHorizontal, Black), (StripeTop, White), (Border, White)] },
    BannerPreset { id: "digit-0", section: BannerPresetSection::Digits, label: Some("0"), base: Black, layers: &[(Rhombus, White), (StripeLeft, Black), (StripeRight, Black), (StripeDownleft, Black), (Border, White)] },
    BannerPreset { id: "digit-1", section: BannerPresetSection::Digits, label: Some("1"), base: White, layers: &[(SquareTopLeft, Black), (CurlyBorder, White), (StripeCenter, Black), (StripeBottom, Black), (Border, White)] },
    BannerPreset { id: "digit-2", section: BannerPresetSection::Digits, label: Some("2"), base: White, layers: &[(StripeTop, Black), (Rhombus, White), (StripeDownleft, Black), (CurlyBorder, White), (StripeBottom, Black), (Border, White)] },
    BannerPreset { id: "digit-3", section: BannerPresetSection::Digits, label: Some("3"), base: Black, layers: &[(Rhombus, White), (StripeMiddle, Black), (Mojang, White), (StripeRight, Black), (CurlyBorder, White), (Border, White)] },
    BannerPreset { id: "digit-4", section: BannerPresetSection::Digits, label: Some("4"), base: White, layers: &[(Rhombus, Black), (DiagonalUpRight, White), (HalfHorizontalBottom, Black), (StripeBottom, White), (StripeRight, Black), (Border, White)] },
    BannerPreset { id: "digit-5", section: BannerPresetSection::Digits, label: Some("5"), base: White, layers: &[(StripeBottom, Black), (Rhombus, White), (StripeDownright, Black), (StripeTop, Black), (Border, White)] },
    BannerPreset { id: "digit-6", section: BannerPresetSection::Digits, label: Some("6"), base: Black, layers: &[(Rhombus, White), (Creeper, White), (StripeMiddle, Black), (StripeBottom, Black), (StripeLeft, Black), (Border, White)] },
    BannerPreset { id: "digit-7", section: BannerPresetSection::Digits, label: Some("7"), base: White, layers: &[(SquareBottomLeft, Black), (StripeTop, Black), (StripeDownleft, Black), (Border, White)] },
    BannerPreset { id: "digit-8", section: BannerPresetSection::Digits, label: Some("8"), base: Black, layers: &[(Skull, White), (Creeper, White), (StripeLeft, Black), (StripeRight, Black), (StripeMiddle, Black), (Border, White)] },
    BannerPreset { id: "digit-9", section: BannerPresetSection::Digits, label: Some("9"), base: White, layers: &[(HalfHorizontal, Black), (Skull, White), (Circle, White), (StripeMiddle, Black), (StripeRight, Black), (Border, White)] },
    BannerPreset { id: "suit-heart", section: BannerPresetSection::Suits, label: None, base: Red, layers: &[(CurlyBorder, White), (StripeBottom, White), (Rhombus, Red), (TriangleTop, White), (StripeTop, White), (StripeTop, White)] },
    BannerPreset { id: "suit-diamond", section: BannerPresetSection::Suits, label: None, base: White, layers: &[(Rhombus, Red)] },
    BannerPreset { id: "suit-spade", section: BannerPresetSection::Suits, label: None, base: Black, layers: &[(CurlyBorder, White), (StripeTop, White), (Rhombus, Black), (StripeBottom, White), (Skull, Black)] },
    BannerPreset { id: "suit-club", section: BannerPresetSection::Suits, label: None, base: White, layers: &[(Skull, Black), (StripeMiddle, Black), (Circle, Black), (TriangleBottom, Black), (Border, White), (StripeBottom, White)] },
];
