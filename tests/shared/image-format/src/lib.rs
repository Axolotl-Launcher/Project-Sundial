// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{ImageFormat, png_dimensions};

const PNG_HEADER: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x40\0\0\0\x20";

#[test]
fn formats_are_sniffed_from_the_image_signature() {
    for (bytes, format) in [
        (b"\x89PNG\r\n\x1a\nmock".as_slice(), ImageFormat::Png),
        (b"\xff\xd8\xff", ImageFormat::Jpeg),
        (b"GIF87a", ImageFormat::Gif),
        (b"GIF89a", ImageFormat::Gif),
        (b"RIFF\x10\0\0\0WEBP", ImageFormat::Webp),
    ] {
        assert_eq!(ImageFormat::sniff(bytes), Some(format));
    }
}

#[test]
fn truncated_and_foreign_signatures_are_not_sniffed() {
    for bytes in [
        b"".as_slice(),
        b"\x89PNG\r\n\x1a",
        b"\xff\xd8",
        b"GIF8",
        b"RIFF\x10\0\0\0WEB",
        b"RIFF\x10\0\0\0WAVE",
        b"<svg/>",
    ] {
        assert_eq!(ImageFormat::sniff(bytes), None, "{bytes:?}");
    }
}

#[test]
fn stored_extensions_round_trip_every_format() {
    for format in ImageFormat::ALL {
        assert_eq!(ImageFormat::stored(format.extension()), Some(format));
    }
    assert_eq!(ImageFormat::stored("svg"), None);
    assert_eq!(ImageFormat::stored("jpeg"), None);
}

#[test]
fn png_dimensions_read_the_ihdr_header() {
    assert_eq!(png_dimensions(PNG_HEADER), Some((64, 32)));
    let mut longer = PNG_HEADER.to_vec();
    longer.extend_from_slice(b"\x08\x06\0\0\0");
    assert_eq!(png_dimensions(&longer), Some((64, 32)));
}

#[test]
fn png_dimensions_reject_truncated_and_forged_headers() {
    assert_eq!(png_dimensions(b""), None);
    assert_eq!(png_dimensions(b"\x89PNG\r\n\x1a\n"), None);
    assert_eq!(png_dimensions(&PNG_HEADER[..23]), None);
    let mut forged = PNG_HEADER.to_vec();
    forged[12] = b'X';
    assert_eq!(png_dimensions(&forged), None);
    let mut wrong_length = PNG_HEADER.to_vec();
    wrong_length[11] = 12;
    assert_eq!(png_dimensions(&wrong_length), None);
    assert_eq!(png_dimensions(b"\xff\xd8\xff"), None);
}
