// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{ANIMATED_WEBP, Frames, GifEncoder, animated_gif};
use crate::images::{MAX_ANIMATION_FRAMES, decode};
use image::{Frame, ImageError, RgbaImage};

#[test]
fn covers_match_the_first_frame_and_charge_the_entire_animation() {
    for bytes in [animated_gif().as_slice(), ANIMATED_WEBP] {
        let mut full = 8;
        let mut cover = 8;
        let animation = decode(bytes, Frames::All, &mut full).unwrap();
        let still = decode(bytes, Frames::First, &mut cover).unwrap();
        assert_eq!(animation.frame_count(), 2);
        assert_eq!(still.frame_count(), 1);
        assert_eq!(still.size(0), animation.size(0));
        assert_eq!(still.as_bytes(0), animation.as_bytes(0));
        assert_eq!(still.delay(0), animation.delay(0));
        assert_eq!((cover, full), (0, 0));

        let mut short = 7;
        assert!(matches!(
            decode(bytes, Frames::First, &mut short),
            Err(ImageError::Limits(_))
        ));
        assert_eq!(short, 7);
    }
}

#[test]
fn broken_second_frames_reject_the_cover_and_restore_the_budget() {
    let gif = animated_gif();
    let mut webp = ANIMATED_WEBP.to_vec();
    let second = webp.windows(4).rposition(|chunk| chunk == b"VP8L").unwrap();
    webp[second + 8] = 0;
    for bytes in [&gif[..gif.len() - 5], &webp] {
        for frames in [Frames::First, Frames::All] {
            let mut budget = 8;
            assert!(decode(bytes, frames, &mut budget).is_err());
            assert_eq!(budget, 8);
        }
    }
}

#[test]
fn discarded_frames_still_count_towards_the_limit() {
    for count in [MAX_ANIMATION_FRAMES, MAX_ANIMATION_FRAMES + 1] {
        let mut bytes = Vec::new();
        GifEncoder::new(&mut bytes)
            .encode_frames((0..count).map(|_| Frame::new(RgbaImage::new(1, 1))))
            .unwrap();
        check_limit(&bytes, count, Frames::First, 1);
        check_limit(&bytes, count, Frames::All, count);
    }
}

fn check_limit(bytes: &[u8], count: usize, frames: Frames, expected: usize) {
    let mut budget = count * 4;
    let result = decode(bytes, frames, &mut budget);
    if count == MAX_ANIMATION_FRAMES {
        assert_eq!(result.unwrap().frame_count(), expected);
        assert_eq!(budget, 0);
    } else {
        assert!(matches!(result, Err(ImageError::Limits(_))));
        assert_eq!(budget, count * 4);
    }
}
