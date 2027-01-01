// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::lexer::{Comment, block_end, line_end};

pub(super) fn comments(source: &str) -> Vec<Comment> {
    let bytes = source.as_bytes();
    let mut comments = Vec::new();
    scan_code(bytes, 0, false, &mut comments);
    comments
}

fn scan_code(
    bytes: &[u8],
    start: usize,
    stop_at_brace: bool,
    comments: &mut Vec<Comment>,
) -> usize {
    let mut index = start;
    let mut depth = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        let next = bytes.get(index + 1).copied();
        if byte == b'/' && next == Some(b'*') {
            let end = block_end(bytes, index);
            comments.push(Comment { start: index, end });
            index = end;
            continue;
        }
        if byte == b'#' {
            let end = line_end(bytes, index);
            comments.push(Comment { start: index, end });
            index = end;
            continue;
        }
        if byte == b'"' {
            index = skip_double(bytes, index, comments);
            continue;
        }
        if byte == b'\'' && next == Some(b'\'') {
            index = skip_indented(bytes, index, comments);
            continue;
        }
        if stop_at_brace && byte == b'}' && depth == 0 {
            return index + 1;
        }
        depth = brace_depth(depth, byte, stop_at_brace);
        index += 1;
    }
    index
}

fn brace_depth(depth: usize, byte: u8, enabled: bool) -> usize {
    if !enabled {
        return depth;
    }
    match byte {
        b'{' => depth + 1,
        b'}' if depth > 0 => depth - 1,
        _ => depth,
    }
}

fn skip_double(bytes: &[u8], start: usize, comments: &mut Vec<Comment>) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == b'\\' {
            index += 2;
            continue;
        }
        if bytes[index] == b'"' {
            return index + 1;
        }
        if bytes[index] == b'$' && bytes.get(index + 1) == Some(&b'{') {
            index = scan_code(bytes, index + 2, true, comments);
            continue;
        }
        index += 1;
    }
    index
}

fn indented_escape_len(bytes: &[u8], index: usize) -> Option<usize> {
    if bytes.get(index) != Some(&b'\'') || bytes.get(index + 1) != Some(&b'\'') {
        return None;
    }
    match bytes.get(index + 2) {
        Some(b'\'' | b'$') => Some(3),
        Some(b'\\') => Some(4),
        _ => Some(0),
    }
}

fn skip_indented(bytes: &[u8], start: usize, comments: &mut Vec<Comment>) -> usize {
    let mut index = start + 2;
    while index < bytes.len() {
        let step = indented_escape_len(bytes, index);
        if step == Some(0) {
            return index + 2;
        }
        if let Some(step) = step {
            index += step;
            continue;
        }
        if bytes[index] == b'$' && bytes.get(index + 1) == Some(&b'{') {
            index = scan_code(bytes, index + 2, true, comments);
            continue;
        }
        index += 1;
    }
    index
}
