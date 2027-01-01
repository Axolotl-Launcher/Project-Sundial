// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Language {
    Rust,
    TypeScript,
    C,
    Wgsl,
    Nix,
    Shell,
    Sql,
}

impl Language {
    pub(super) fn from_name(name: &str) -> Option<Self> {
        match Path::new(name).extension()?.to_str()? {
            "rs" => Some(Self::Rust),
            "ts" | "tsx" | "js" => Some(Self::TypeScript),
            "c" | "h" => Some(Self::C),
            "wgsl" => Some(Self::Wgsl),
            "nix" => Some(Self::Nix),
            "sh" => Some(Self::Shell),
            "sql" => Some(Self::Sql),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Comment {
    pub(super) start: usize,
    pub(super) end: usize,
}

pub(super) fn comments(language: Language, source: &str) -> Option<Vec<Comment>> {
    match language {
        Language::Rust => Some(rust_comments(source)),
        Language::TypeScript => Some(typescript_comments(source)),
        Language::C => Some(c_comments(source, false)),
        Language::Wgsl => Some(c_comments(source, true)),
        Language::Nix => None,
        Language::Shell => Some(shell_comments(source)),
        Language::Sql => Some(sql_comments(source)),
    }
}

pub(super) fn line_end(bytes: &[u8], from: usize) -> usize {
    bytes[from..]
        .iter()
        .position(|&byte| byte == b'\n')
        .map_or(bytes.len(), |offset| from + offset)
}

fn nested_block_end(bytes: &[u8], start: usize) -> usize {
    let mut depth = 1usize;
    let mut index = start + 2;
    while index < bytes.len() && depth > 0 {
        if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'*') {
            depth += 1;
            index += 2;
        } else if bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/') {
            depth -= 1;
            index += 2;
        } else {
            index += 1;
        }
    }
    index
}

pub(super) fn block_end(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 2;
    while index + 1 < bytes.len() {
        if bytes[index] == b'*' && bytes[index + 1] == b'/' {
            return index + 2;
        }
        index += 1;
    }
    bytes.len()
}

fn quoted_end(bytes: &[u8], start: usize, quote: u8, doubled: bool) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        let escaped = !doubled && bytes[index] == b'\\';
        let doubled_quote =
            doubled && bytes[index] == quote && bytes.get(index + 1) == Some(&quote);
        if escaped || doubled_quote {
            index += 2;
        } else if bytes[index] == quote {
            return index + 1;
        } else {
            index += 1;
        }
    }
    bytes.len()
}

fn raw_string_closes(bytes: &[u8], index: usize, hashes: usize) -> bool {
    bytes[index] == b'"' && (0..hashes).all(|offset| bytes.get(index + 1 + offset) == Some(&b'#'))
}

fn rust_raw_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut quote = start + 1;
    while bytes.get(quote) == Some(&b'#') {
        quote += 1;
    }
    if bytes.get(quote) != Some(&b'"') {
        return None;
    }
    let hashes = quote - start - 1;
    let closing =
        (quote + 1..bytes.len()).find(|&index| raw_string_closes(bytes, index, hashes))?;
    Some(closing + 1 + hashes)
}

fn rust_char_end(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let next = source[start + 1..].chars().next()?;
    if next == '\'' || next == '\n' {
        return None;
    }
    if next != '\\' {
        let after = start + 1 + next.len_utf8();
        return (bytes.get(after) == Some(&b'\'')).then_some(after + 1);
    }
    let search_start = start + 3;
    if search_start >= bytes.len() {
        return None;
    }
    let search_end = (search_start + 16).min(bytes.len());
    let offset = bytes[search_start..search_end]
        .iter()
        .position(|&byte| byte == b'\'' || byte == b'\n')?;
    let quote = search_start + offset;
    (bytes[quote] == b'\'').then_some(quote + 1)
}

fn rust_comments(source: &str) -> Vec<Comment> {
    let bytes = source.as_bytes();
    let mut comments = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let next = bytes.get(index + 1).copied();
        if bytes[index] == b'/' && next == Some(b'/') {
            let end = line_end(bytes, index);
            comments.push(Comment { start: index, end });
            index = end;
        } else if bytes[index] == b'/' && next == Some(b'*') {
            let end = nested_block_end(bytes, index);
            comments.push(Comment { start: index, end });
            index = end;
        } else if bytes[index] == b'r' && matches!(next, Some(b'"' | b'#')) {
            index = rust_raw_end(bytes, index).unwrap_or(index + 1);
        } else if bytes[index] == b'"' {
            index = quoted_end(bytes, index, b'"', false);
        } else if bytes[index] == b'\'' {
            index = rust_char_end(source, index).unwrap_or(index + 1);
        } else {
            index += 1;
        }
    }
    comments
}

fn regex_end(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 1;
    let mut class = false;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            b'\n' => return index,
            b'[' => {
                class = true;
                index += 1;
            }
            b']' => {
                class = false;
                index += 1;
            }
            b'/' if !class => return index + 1,
            _ => index += 1,
        }
    }
    bytes.len()
}

fn regex_may_start(bytes: &[u8], index: usize) -> bool {
    let mut end = index;
    while end > 0 && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    if end == 0 {
        return true;
    }
    if b"=(:,![&|?{};".contains(&bytes[end - 1]) {
        return true;
    }
    let mut start = end;
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    matches!(
        &bytes[start..end],
        b"return"
            | b"typeof"
            | b"case"
            | b"delete"
            | b"void"
            | b"throw"
            | b"else"
            | b"do"
            | b"in"
            | b"of"
            | b"new"
            | b"yield"
            | b"await"
            | b"instanceof"
    )
}

fn typescript_comments(source: &str) -> Vec<Comment> {
    let bytes = source.as_bytes();
    let mut comments = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let next = bytes.get(index + 1).copied();
        if bytes[index] == b'/' && next == Some(b'/') {
            let end = line_end(bytes, index);
            comments.push(Comment { start: index, end });
            index = end;
        } else if bytes[index] == b'/' && next == Some(b'*') {
            let end = block_end(bytes, index);
            comments.push(Comment { start: index, end });
            index = end;
        } else if bytes[index] == b'/'
            && matches!(next, Some(byte) if !matches!(byte, b'/' | b'*' | b'='))
            && regex_may_start(bytes, index)
        {
            index = regex_end(bytes, index);
        } else if matches!(bytes[index], b'"' | b'\'' | b'`') {
            index = quoted_end(bytes, index, bytes[index], false);
        } else {
            index += 1;
        }
    }
    comments
}

fn block_comment_end(bytes: &[u8], start: usize, nested: bool) -> usize {
    if nested {
        nested_block_end(bytes, start)
    } else {
        block_end(bytes, start)
    }
}

fn c_comments(source: &str, nested: bool) -> Vec<Comment> {
    let bytes = source.as_bytes();
    let mut comments = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let next = bytes.get(index + 1).copied();
        if bytes[index] == b'/' && next == Some(b'/') {
            let end = line_end(bytes, index);
            comments.push(Comment { start: index, end });
            index = end;
        } else if bytes[index] == b'/' && next == Some(b'*') {
            let end = block_comment_end(bytes, index, nested);
            comments.push(Comment { start: index, end });
            index = end;
        } else if matches!(bytes[index], b'"' | b'\'') {
            index = quoted_end(bytes, index, bytes[index], false);
        } else {
            index += 1;
        }
    }
    comments
}

fn shell_quote_step(bytes: &[u8], index: usize, quote: &mut Option<u8>) -> usize {
    let Some(open) = *quote else {
        return index + 1;
    };
    let byte = bytes[index];
    if open == b'"' && byte == b'\\' {
        return index + 2;
    }
    if byte == open {
        *quote = None;
    }
    index + 1
}

fn shell_comment_start(bytes: &[u8], index: usize) -> bool {
    let previous = if index == 0 { b'\n' } else { bytes[index - 1] };
    previous.is_ascii_whitespace() || b";|&()".contains(&previous)
}

fn shell_comments(source: &str) -> Vec<Comment> {
    let bytes = source.as_bytes();
    let mut comments = Vec::new();
    let mut index = 0usize;
    let mut quote: Option<u8> = None;
    while index < bytes.len() {
        let byte = bytes[index];
        if quote.is_some() {
            index = shell_quote_step(bytes, index, &mut quote);
            continue;
        }
        if byte == b'"' || byte == b'\'' {
            quote = Some(byte);
            index += 1;
            continue;
        }
        if byte == b'#' && shell_comment_start(bytes, index) {
            let end = line_end(bytes, index);
            comments.push(Comment { start: index, end });
            index = end;
            continue;
        }
        index += 1;
    }
    comments
}

fn sql_comments(source: &str) -> Vec<Comment> {
    let bytes = source.as_bytes();
    let mut comments = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let next = bytes.get(index + 1).copied();
        if bytes[index] == b'-' && next == Some(b'-') {
            let end = line_end(bytes, index);
            comments.push(Comment { start: index, end });
            index = end;
        } else if bytes[index] == b'/' && next == Some(b'*') {
            let end = block_end(bytes, index);
            comments.push(Comment { start: index, end });
            index = end;
        } else if matches!(bytes[index], b'\'' | b'"') {
            index = quoted_end(bytes, index, bytes[index], true);
        } else {
            index += 1;
        }
    }
    comments
}
