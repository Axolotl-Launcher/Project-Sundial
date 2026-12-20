// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io::Cursor;
use std::path::Path;
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use image::codecs::gif::GifEncoder;
use image::error::LimitErrorKind;
use image::{Delay, DynamicImage, Frame, ImageError, ImageFormat, Rgba, RgbaImage};

use axlauncher_ui::RenderImage;

use super::{
    BACKDROP_BRIGHTNESS, BACKDROP_GUTTER, BACKDROP_HEIGHT, BACKDROP_WIDTH, MAX_DECODED_BYTES,
    SKELETON_HEIGHT, SKELETON_WIDTH, backdrop_gain, backdrop_raster, blur_icon_backdrop, decode,
    log_target, make_skeleton,
};

#[test]
fn skeleton_pulses_without_varying_size_or_hue() {
    let Poll::Ready(image) =
        pin!(make_skeleton(0x0a141ec8)).poll(&mut Context::from_waker(Waker::noop()))
    else {
        panic!("the skeleton has no async dependencies");
    };
    let frame_count = image.frame_count();
    assert!(frame_count >= 3);
    let width = SKELETON_WIDTH as usize;
    let height = SKELETON_HEIGHT as usize;
    let interior = (width + 1) * 4;
    for index in 0..frame_count {
        assert_eq!(image.size(index), image.size(0));
        let pixels = image.as_bytes(index).unwrap();
        assert_eq!(&pixels[interior..interior + 3], &[30, 20, 10]);
        assert!(pixels[..width * 4].iter().all(|byte| *byte == 0));
        assert!(
            pixels[(height - 1) * width * 4..]
                .iter()
                .all(|byte| *byte == 0)
        );
        assert!(
            pixels
                .chunks_exact(width * 4)
                .all(|row| { row[..4] == [0; 4] && row[row.len() - 4..] == [0; 4] })
        );
    }
    let alpha = |index| image.as_bytes(index).unwrap()[interior + 3];
    assert_eq!(alpha(0), 200);
    assert_eq!(alpha(frame_count / 2), 100);
    assert_eq!(alpha(frame_count - 1), alpha(1));
    let cycle: Duration = (0..frame_count)
        .map(|index| Duration::from(image.delay(index)))
        .sum();
    assert_eq!(cycle, Duration::from_secs(2));
}

#[test]
fn decodes_png_and_webp_from_content_and_preserves_alpha() {
    for format in [ImageFormat::Png, ImageFormat::WebP] {
        let mut budget = 4;
        let image = decode(&encode(1, format), &mut budget).expect("renderable image");
        assert_eq!(image.frame_count(), 1);
        assert_eq!(image.as_bytes(0), Some([30, 20, 10, 128].as_slice()));
        assert_eq!(budget, 0);
    }
}

#[test]
fn decodes_gif_and_webp_animation_frames_and_delays() {
    for (bytes, alpha) in [(animated_gif().as_slice(), 255), (ANIMATED_WEBP, 128)] {
        let mut budget = 8;
        let image = decode(bytes, &mut budget).expect("renderable animation");
        assert_eq!(image.frame_count(), 2);
        assert_eq!(image.size(0), image.size(1));
        assert_eq!(image.as_bytes(0), Some([30, 20, 10, 255].as_slice()));
        assert_eq!(image.as_bytes(1), Some([60, 50, 40, alpha].as_slice()));
        assert_eq!(Duration::from(image.delay(0)), Duration::from_millis(80));
        assert_eq!(Duration::from(image.delay(1)), Duration::from_millis(170));
        assert_eq!(budget, 0);
    }
}

#[test]
fn failed_animation_leaves_room_for_a_smaller_image() {
    let mut budget = 7;
    assert!(matches!(
        decode(&animated_gif(), &mut budget),
        Err(image::ImageError::Limits(_))
    ));
    assert_eq!(budget, 7);
    decode(&encode(1, ImageFormat::Png), &mut budget).unwrap();
    assert_eq!(budget, 3);
    assert!(matches!(
        decode(&encode(1, ImageFormat::Png), &mut budget),
        Err(image::ImageError::Limits(_))
    ));
}

#[test]
fn rejects_oversize_and_unrecognized_images() {
    let mut budget = MAX_DECODED_BYTES;
    for format in [ImageFormat::Png, ImageFormat::Gif, ImageFormat::WebP] {
        assert!(matches!(
            decode(&encode(4097, format), &mut budget),
            Err(image::ImageError::Limits(_))
        ));
    }
    assert!(matches!(
        decode(b"not an image", &mut budget),
        Err(image::ImageError::Unsupported(_))
    ));
    assert_eq!(budget, MAX_DECODED_BYTES);
}

#[test]
fn decodes_svg_badges_by_content_and_charges_their_pixels() {
    let mut budget = 24;
    let image = decode(SVG_BADGE.as_bytes(), &mut budget).expect("renderable SVG badge");
    assert_eq!(image.frame_count(), 1);
    let pixels = image.as_bytes(0).unwrap();
    assert_eq!(pixels.len(), 24);
    assert_eq!(&pixels[..4], &[30, 20, 10, 255]);
    assert_eq!(budget, 0);
}

#[test]
fn svg_text_badges_respect_the_remaining_document_pixel_budget() {
    let source = include_bytes!("../fixtures/status-badge.svg");
    let bytes = 96 * 20 * 4;
    let mut budget = bytes - 1;
    let Err(ImageError::Limits(error)) = decode(source, &mut budget) else {
        panic!("the document pixel budget should reject the badge");
    };
    assert_eq!(error.kind(), LimitErrorKind::InsufficientMemory);
    assert_eq!(budget, bytes - 1);

    budget = bytes;
    let image = decode(source, &mut budget).unwrap();
    assert_eq!(image.as_bytes(0).unwrap().len(), bytes);
    assert_eq!(budget, 0);
}

#[test]
fn svg_rejects_oversized_width_and_height_with_enough_pixel_budget() {
    let mut budget = MAX_DECODED_BYTES;
    for source in [
        SVG_BADGE.replacen("width='3'", "width='4097'", 1),
        SVG_BADGE.replacen("height='2'", "height='4097'", 1),
    ] {
        let Err(ImageError::Limits(error)) = decode(source.as_bytes(), &mut budget) else {
            panic!("the canvas dimensions should reject the badge");
        };
        assert_eq!(error.kind(), LimitErrorKind::DimensionError);
        assert_eq!(budget, MAX_DECODED_BYTES);
    }
}

#[test]
fn svg_ignores_embedded_and_local_image_resources() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/frontend/content-render/fixtures/status-badge.svg");
    assert!(fixture.is_file());
    let path = fixture
        .to_str()
        .unwrap()
        .replace('&', "&amp;")
        .replace('\'', "&apos;")
        .replace('<', "&lt;");
    let data = concat!(
        "data:image/svg+xml,%3Csvg%20xmlns=%22http://www.w3.org/2000/svg%22",
        "%20width=%223%22%20height=%222%22%3E%3Crect%20width=%223%22%20height=%222%22",
        "%20fill=%22red%22/%3E%3C/svg%3E",
    );
    let mut budget = 24;
    let baseline = decode(SVG_BADGE.as_bytes(), &mut budget).unwrap();
    for href in [data, path.as_str()] {
        let badge = SVG_BADGE.replace(
            "</svg>",
            &format!(
                "<image width='3' height='2' preserveAspectRatio='none' href='{href}'/></svg>",
            ),
        );
        let mut budget = 24;
        let image = decode(badge.as_bytes(), &mut budget).unwrap();
        assert_eq!(image.as_bytes(0), baseline.as_bytes(0));
        assert_eq!(budget, 0);
    }
}

const SVG_BADGE: &str = "\u{feff}<?xml version='1.0'?><!-- badge --><svg xmlns='http://www.w3.org/2000/svg' width='3' height='2'><rect width='3' height='2' fill='#0a141e'/></svg>";

/// Wraps RGBA pixels in the BGRA render image GPUI expects.
fn backdrop_input(mut pixels: RgbaImage) -> RenderImage {
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    RenderImage::new(vec![Frame::new(pixels)])
}

/// Reads one RGBA pixel from the padded raster, including its hidden gutter.
fn padded_backdrop_pixel(image: &RenderImage, x: u32, y: u32) -> [u8; 4] {
    let bytes = image.as_bytes(0).expect("one backdrop frame");
    let stride = BACKDROP_WIDTH + 2 * BACKDROP_GUTTER;
    let index = ((y * stride + x) * 4) as usize;
    [
        bytes[index + 2],
        bytes[index + 1],
        bytes[index],
        bytes[index + 3],
    ]
}

/// Reads one RGBA pixel from the visible interior of a generated backdrop.
fn backdrop_pixel(image: &RenderImage, x: u32, y: u32) -> [u8; 4] {
    padded_backdrop_pixel(image, x + BACKDROP_GUTTER, y + BACKDROP_GUTTER)
}

#[test]
fn backdrop_crops_thin_strips_to_their_center_before_scaling() {
    let strip = |x, y| {
        if (2047..=2048).contains(&(x + y)) {
            Rgba([20, 80, 180, 255])
        } else {
            Rgba([255, 0, 0, 255])
        }
    };
    for (width, height) in [(1, 4096), (4096, 1)] {
        let source = backdrop_input(RgbaImage::from_fn(width, height, strip));
        let raster = backdrop_raster(&source, [0; 3]).unwrap();
        assert_eq!(raster.dimensions(), (96, 64));
        assert!(raster.pixels().all(|pixel| pixel.0 == [20, 80, 180, 255]));
    }
}

#[test]
fn backdrop_composites_translucent_svg_once() {
    let svg = SVG_BADGE.replace("fill='#0a141e'", "fill='#ff0000' fill-opacity='0.5'");
    let mut budget = MAX_DECODED_BYTES;
    let icon = decode(svg.as_bytes(), &mut budget).unwrap();
    let raster = backdrop_raster(&icon, [0, 0, 255]).unwrap();
    let [red, green, blue, alpha] = raster.get_pixel(48, 32).0;
    assert!(red.abs_diff(128) <= 1 && blue.abs_diff(128) <= 1);
    assert_eq!([green, alpha], [0, 255]);
}

#[test]
fn backdrop_downsampling_ignores_hidden_rgb() {
    let source = backdrop_input(RgbaImage::from_fn(192, 128, |x, _| {
        if x % 2 == 0 {
            Rgba([255, 0, 0, 0])
        } else {
            Rgba([0, 0, 200, 255])
        }
    }));
    let raster = backdrop_raster(&source, [0, 100, 0]).unwrap();
    assert!(raster.pixels().all(|pixel| pixel.0 == [0, 50, 100, 255]));
}

#[test]
fn blurred_icon_backdrop_is_small_opaque_and_dimmed() {
    let source = backdrop_input(RgbaImage::from_pixel(96, 64, Rgba([200, 100, 50, 255])));
    let backdrop = blur_icon_backdrop(&source, [0, 0, 0]).expect("readable icon");
    assert_eq!(backdrop.frame_count(), 1);
    assert_eq!(
        backdrop.size(0).width.0,
        (BACKDROP_WIDTH + 2 * BACKDROP_GUTTER) as i32
    );
    assert_eq!(
        backdrop.size(0).height.0,
        (BACKDROP_HEIGHT + 2 * BACKDROP_GUTTER) as i32
    );
    // Fixed values, not derived from the gain implementation: an accidental
    // change to the requested dimming must fail this test.
    let expected = [148, 74, 37, 255];
    for (x, y) in [(0, 0), (BACKDROP_WIDTH / 2, BACKDROP_HEIGHT / 2), (95, 63)] {
        let pixel = backdrop_pixel(&backdrop, x, y);
        for (actual, expected) in pixel.into_iter().zip(expected) {
            assert!(
                actual.abs_diff(expected) <= 1,
                "({x}, {y}): {pixel:?} != {expected:?}"
            );
        }
    }
}

#[test]
fn blurred_icon_backdrop_flattens_transparent_pixels_over_the_cover_base() {
    let transparent_red = backdrop_input(RgbaImage::from_pixel(8, 8, Rgba([255, 0, 0, 0])));
    let backdrop = blur_icon_backdrop(&transparent_red, [10, 20, 30]).expect("readable icon");
    let pixel = backdrop_pixel(&backdrop, BACKDROP_WIDTH / 2, BACKDROP_HEIGHT / 2);
    let expected = [8, 15, 23, 255];
    for (actual, expected) in pixel.into_iter().zip(expected) {
        assert!(actual.abs_diff(expected) <= 1, "{pixel:?} != {expected:?}");
    }
}

#[test]
fn blurred_icon_backdrop_replicates_its_edge_under_a_hidden_atlas_gutter() {
    let source = backdrop_input(RgbaImage::from_fn(96, 64, |x, y| {
        Rgba([(x * 2) as u8, (y * 3) as u8, 80, 255])
    }));
    let backdrop = blur_icon_backdrop(&source, [0, 0, 0]).expect("readable icon");
    let padded_width = BACKDROP_WIDTH + 2 * BACKDROP_GUTTER;
    let padded_height = BACKDROP_HEIGHT + 2 * BACKDROP_GUTTER;
    for y in 0..padded_height {
        let source_y = y.saturating_sub(BACKDROP_GUTTER).min(BACKDROP_HEIGHT - 1) + BACKDROP_GUTTER;
        for x in 0..padded_width {
            let source_x =
                x.saturating_sub(BACKDROP_GUTTER).min(BACKDROP_WIDTH - 1) + BACKDROP_GUTTER;
            assert_eq!(
                padded_backdrop_pixel(&backdrop, x, y),
                padded_backdrop_pixel(&backdrop, source_x, source_y),
                "gutter pixel ({x}, {y}) must replicate the visible edge"
            );
        }
    }
}

#[test]
fn blurred_icon_backdrop_damps_pale_highlights_more_than_colored_or_dark_pixels() {
    let dark = backdrop_gain(30, 30, 30);
    let saturated = backdrop_gain(20, 210, 80);
    let pale = backdrop_gain(230, 230, 230);
    assert!((dark - BACKDROP_BRIGHTNESS).abs() < f32::EPSILON);
    assert!(saturated > pale);
    assert!(pale < BACKDROP_BRIGHTNESS * 0.55);
}

#[test]
fn blurred_icon_backdrop_smooths_a_hard_edge_instead_of_scaling_the_icon() {
    let split = backdrop_input(RgbaImage::from_fn(96, 64, |x, _| {
        if x < 48 {
            Rgba([255, 255, 255, 255])
        } else {
            Rgba([0, 0, 0, 255])
        }
    }));
    let backdrop = blur_icon_backdrop(&split, [0, 0, 0]).expect("readable icon");
    let row = BACKDROP_HEIGHT / 2;
    let left = backdrop_pixel(&backdrop, 4, row)[0];
    let middle = backdrop_pixel(&backdrop, BACKDROP_WIDTH / 2 - 1, row)[0];
    let right = backdrop_pixel(&backdrop, BACKDROP_WIDTH - 5, row)[0];
    assert!(left > 70, "left side should stay bright: {left}");
    assert!(right < 10, "right side should stay dark: {right}");
    assert!(
        (15..85).contains(&middle),
        "the hard edge should become a soft transition, got {middle}"
    );
    assert!(left > middle && middle > right);
}

#[test]
fn blurred_icon_backdrop_rejects_empty_images() {
    assert!(blur_icon_backdrop(&RenderImage::new(Vec::new()), [0, 0, 0]).is_none());
}

#[test]
fn diagnostic_urls_omit_credentials_and_query_parameters() {
    assert_eq!(
        log_target("https://user:secret@example.com/image.png?token=secret#preview"),
        "https://example.com/image.png"
    );
    assert_eq!(log_target("data:image/png;base64,embedded"), "<data URL>");
}

fn encode(width: u32, format: ImageFormat) -> Vec<u8> {
    let pixels = RgbaImage::from_pixel(width, 1, Rgba([10, 20, 30, 128]));
    let mut buffer = Cursor::new(Vec::new());
    DynamicImage::from(pixels)
        .write_to(&mut buffer, format)
        .expect("encode test image");
    buffer.into_inner()
}

fn animated_gif() -> Vec<u8> {
    let mut buffer = Vec::new();
    let frames = [([10, 20, 30, 255], 80), ([40, 50, 60, 255], 170)].map(|(color, delay)| {
        Frame::from_parts(
            RgbaImage::from_pixel(1, 1, Rgba(color)),
            0,
            0,
            Delay::from_saturating_duration(Duration::from_millis(delay)),
        )
    });
    GifEncoder::new(&mut buffer).encode_frames(frames).unwrap();
    buffer
}

// Two 1x1 lossless WebP frames generated with Pillow, with delays of 80 and 170 ms.
const ANIMATED_WEBP: &[u8] = b"RIFF\x88\0\0\0WEBPVP8X\x0a\0\0\0\x12\0\0\0\0\0\0\0\0\0\
    ANIM\x06\0\0\0\0\0\0\0\0\0\
    ANMF\x2a\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x50\0\0\x02\
    VP8L\x11\0\0\0\x2f\0\0\0\0\x07\x50\x8a\x2a\xd4\xa3\xff\x81\x88\xe8\x7f\0\0\
    ANMF\x2a\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\xaa\0\0\x02\
    VP8L\x11\0\0\0\x2f\0\0\0\x10\x07\x50\x99\xa2\x94\xa7\x80\x81\x88\xe8\x7f\0\0";
