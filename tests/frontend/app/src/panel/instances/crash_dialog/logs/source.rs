// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Lines, excerpt};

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
    let hits = lines.matches("error").hits;
    assert_eq!(hits.len(), 3);
    for hit in hits {
        let line = lines.get(hit.line).unwrap();
        assert_eq!(line[hit.offset..].to_lowercase(), "error");
    }
}

#[test]
fn log_width_follows_the_rendered_rows_and_the_filtered_preview() {
    let line = format!("{}error 模组", "0123456789".repeat(90));
    let text = format!("ok\r\n{line}\nerror {}\nerror short", "stack".repeat(45));
    let lines = Lines::new(text);
    assert_eq!(lines.width_row(None), 1);
    let matches = lines.matches("error");
    assert_eq!(matches.hits.len(), 3);
    assert_eq!(lines.width_row(Some(matches.hits[0])), 2);
    assert_eq!(matches.widest, 1);
    assert_eq!(matches.hits[matches.widest].line, 2);
    assert_eq!(lines.get(matches.hits[0].line), Some(line.as_str()));
}

#[test]
fn long_lines_show_a_bounded_excerpt_near_the_match_on_character_boundaries() {
    let short = "[Stdout] [12:43:01] [main/ERROR]: example";
    assert_eq!(excerpt("", 0), "");
    assert_eq!(excerpt(short, short.find("ERROR").unwrap()), short);
    let line = format!(
        "{}🌐{}异常{}",
        "a".repeat(511),
        "模组".repeat(500),
        "🌐".repeat(200)
    );
    assert_eq!(excerpt(&line, 0), format!("{}…", "a".repeat(511)));
    let preview = excerpt(&line, line.find("异常").unwrap());
    assert!(preview.starts_with('…') && preview.ends_with('…'));
    assert!(preview.contains("模组异常🌐"));
    assert!(preview.len() <= 512 + 2 * '…'.len_utf8());
    let last = excerpt(&line, line.rfind('🌐').unwrap());
    assert!(last.starts_with('…') && last.ends_with('🌐'));
}
