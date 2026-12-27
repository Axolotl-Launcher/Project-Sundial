// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

verus! {

proof fn lemma_windows_device_name_is_not_portable() {
    assert(!spec_portable_directory_name(seq!['C', 'O', 'N'])) by (compute);
    assert(!spec_portable_directory_name(seq!['C', 'O', 'N', ' ', '.', 't', 'x', 't'])) by (compute);
    assert(spec_portable_directory_name(seq!['C', 'O', 'N', 'X'])) by (compute);
}

proof fn lemma_segment_of_256_bytes_is_invalid(segment: Seq<char>)
    requires
        vstd::utf8::encode_utf8(segment).len() == 256,
        spec_portable_directory_name(segment),
        !spec_reserved_pack_device(segment),
    ensures
        !spec_valid_segment(segment),
{
}

proof fn lemma_path_of_4097_bytes_is_invalid(path: Seq<char>)
    requires
        vstd::utf8::encode_utf8(path).len() == 4097,
        !spec_reserved_root(spec_first_segment(path)),
        spec_segments_valid(path, Seq::empty()),
    ensures
        !spec_valid_pack_path(path),
{
}

} // verus!

fn segment_path(segment: &str) -> String {
    format!("mods/{segment}")
}

fn joined_path(segment: &str, count: usize) -> String {
    let path = vec![segment; count].join("/");
    assert_eq!(path.len(), segment.len() * count + count - 1);
    path
}

#[test]
fn pack_paths_enforce_the_255_byte_segment_limit() {
    for (segment, accepted) in [
        ("a".repeat(255), true),
        ("a".repeat(256), false),
        ("界".repeat(85), true),
        ("界".repeat(86), false),
        ("é".repeat(127), true),
        ("é".repeat(128), false),
        ("😀".repeat(63), true),
        ("😀".repeat(64), false),
    ] {
        let path = segment_path(&segment);
        let parsed = PackPath::parse(&path);
        assert_eq!(parsed.is_ok(), accepted, "{:?} bytes", segment.len());
        if let Ok(value) = parsed {
            assert_eq!(value.as_str(), path);
        }
    }
}

#[test]
fn pack_paths_enforce_the_4096_byte_path_limit() {
    let ascii_4096 = joined_path(&"a".repeat(240), 17);
    assert_eq!(ascii_4096.len(), 4096);
    assert!(PackPath::parse(&ascii_4096).is_ok());

    let mut ascii_4097 = joined_path(&"a".repeat(240), 16);
    ascii_4097.push('/');
    ascii_4097.push_str(&"a".repeat(241));
    assert_eq!(ascii_4097.len(), 4097);
    assert!(PackPath::parse(&ascii_4097).is_err());

    let wide_4096 = joined_path(&"😀".repeat(60), 17);
    assert_eq!(wide_4096.len(), 4096);
    assert!(PackPath::parse(&wide_4096).is_ok());

    let mut wide_segments = vec!["😀".repeat(57); 12];
    wide_segments.extend(vec!["😀".repeat(56); 6]);
    let wide_4097 = wide_segments.join("/");
    assert_eq!(wide_4097.len(), 4097);
    assert!(
        wide_4097
            .split('/')
            .all(|segment| PackPath::parse(&segment_path(segment)).is_ok())
    );
    assert!(PackPath::parse(&wide_4097).is_err());
}
