// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::Lines;

#[test]
fn log_index_respects_blank_lines_crlf_and_utf8_boundaries() {
    for text in [
        "",
        "\n",
        "a\r\n\r\nb\r",
        "模组\n\n🔥\n",
        "\r\n",
        "a\n\r\n\n",
    ] {
        let lines = Lines::new(text.into());
        assert_eq!(lines.len(), text.lines().count());
        for (index, line) in text.lines().enumerate() {
            assert_eq!(lines.get(index), Some(line));
        }
        assert_eq!(lines.get(lines.len()), None);
    }
}

#[test]
fn matching_keeps_original_utf8_offsets_even_after_case_expansion() {
    let lines = Lines::new("İnput: ERROR\n模组 Error\nKELVİN error".into());
    let hits = lines.matches("error");
    assert_eq!(hits.len(), 3);
    for hit in hits {
        let line = lines.get(hit.line).unwrap();
        assert_eq!(line[hit.offset..].to_lowercase(), "error");
    }
}
