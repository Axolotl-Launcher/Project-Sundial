// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded SNBT parser state and component reader.

use super::{MAX_DEPTH, Tag, invalid, is_component_char, is_token_delimiter, token_tag, unescape};
use crate::serialization::BannerParseError;

fn parse_compound(parser: &mut Parser<'_>, depth: usize) -> Result<Tag, BannerParseError> {
    parser.require_char('{')?;
    let mut entries = std::collections::BTreeMap::new();
    parser.skip_ws();
    if parser.peek() == Some('}') {
        parser.bump();
        return Ok(Tag::Compound(entries));
    }
    let mut done = false;
    while !done {
        let key = parser.parse_key()?;
        let value = parser.parse_value(depth + 1)?;
        entries.insert(key, value);
        done = parser.next_separator('}')?;
    }
    Ok(Tag::Compound(entries))
}

fn parse_list(parser: &mut Parser<'_>, depth: usize) -> Result<Tag, BannerParseError> {
    parser.require_char('[')?;
    parser.skip_ws();
    parser.skip_array_prefix();
    parser.skip_ws();
    let mut items = Vec::new();
    if parser.peek() == Some(']') {
        parser.bump();
        return Ok(Tag::List(items));
    }
    let mut done = false;
    while !done {
        items.push(parser.parse_value(depth + 1)?);
        done = parser.next_separator(']')?;
    }
    Ok(Tag::List(items))
}

fn parse_quoted(parser: &mut Parser<'_>, quote: char) -> Result<String, BannerParseError> {
    let mut value = String::new();
    loop {
        let ch = parser
            .bump()
            .ok_or_else(|| invalid("unterminated string"))?;
        if ch == quote {
            return Ok(value);
        }
        if ch != '\\' {
            value.push(ch);
            continue;
        }
        let escaped = parser
            .bump()
            .ok_or_else(|| invalid("unterminated string"))?;
        value.push(unescape(escaped));
    }
}

pub(super) struct Parser<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self { text, pos: 0 }
    }

    pub(super) fn peek(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }

    pub(super) fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    pub(super) fn skip_ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.bump();
        }
    }

    pub(super) fn require_char(&mut self, expected: char) -> Result<(), BannerParseError> {
        if self.peek() != Some(expected) {
            return Err(invalid(format!("expected {expected}")));
        }
        self.bump();
        Ok(())
    }

    pub(super) fn parse_value(&mut self, depth: usize) -> Result<Tag, BannerParseError> {
        if depth > MAX_DEPTH {
            return Err(invalid("nesting too deep"));
        }
        self.skip_ws();
        match self.peek() {
            Some('{') => parse_compound(self, depth),
            Some('[') => parse_list(self, depth),
            Some(quote @ ('"' | '\'')) => self.parse_quoted_value(quote),
            Some(_) => self.parse_unquoted_value(),
            None => Err(invalid("unexpected end")),
        }
    }

    pub(super) fn parse_quoted_value(&mut self, quote: char) -> Result<Tag, BannerParseError> {
        self.bump();
        Ok(Tag::String(parse_quoted(self, quote)?))
    }

    pub(super) fn parse_unquoted_value(&mut self) -> Result<Tag, BannerParseError> {
        let token = self.parse_unquoted(false);
        if token.is_empty() {
            return Err(invalid("unexpected character"));
        }
        Ok(token_tag(&token))
    }

    pub(super) fn parse_key(&mut self) -> Result<String, BannerParseError> {
        self.skip_ws();
        let key = match self.peek() {
            Some(quote @ ('"' | '\'')) => {
                self.bump();
                parse_quoted(self, quote)?
            }
            Some(_) => self.parse_unquoted(true),
            None => return Err(invalid("unexpected end")),
        };
        if key.is_empty() {
            return Err(invalid("missing key"));
        }
        self.skip_ws();
        self.require_char(':')?;
        Ok(key)
    }

    /// Consumes the `,` between entries, or the closing bracket that ends the list.
    pub(super) fn next_separator(&mut self, end: char) -> Result<bool, BannerParseError> {
        self.skip_ws();
        let separator = self.bump();
        if separator == Some(end) {
            return Ok(true);
        }
        if separator != Some(',') {
            return Err(invalid(format!("expected , or {end}")));
        }
        self.skip_ws();
        if self.peek() != Some(end) {
            return Ok(false);
        }
        self.bump();
        Ok(true)
    }

    /// SNBT arrays start with `B;`, `I;` or `L;`; the banner data never reads them,
    /// so the type marker is skipped and the elements parse as ordinary values.
    pub(super) fn skip_array_prefix(&mut self) {
        let start = self.pos;
        while self.peek().is_some_and(|ch| ch.is_ascii_alphabetic()) {
            self.bump();
        }
        let single_letter = self.pos == start + 1;
        self.skip_ws();
        if single_letter && self.peek() == Some(';') {
            self.bump();
            return;
        }
        self.pos = start;
    }

    pub(super) fn parse_unquoted(&mut self, stop_at_colon: bool) -> String {
        let start = self.pos;
        while self
            .peek()
            .is_some_and(|ch| !is_token_delimiter(ch, stop_at_colon))
        {
            self.bump();
        }
        self.text[start..self.pos].to_owned()
    }

    pub(super) fn parse_component_name(&mut self) -> Result<String, BannerParseError> {
        let start = self.pos;
        while self.peek().is_some_and(is_component_char) {
            self.bump();
        }
        if self.pos == start {
            return Err(invalid("missing component name"));
        }
        Ok(self.text[start..self.pos].to_owned())
    }

    pub(super) fn parse_component(&mut self) -> Result<(String, Tag), BannerParseError> {
        let name = self.parse_component_name()?;
        self.skip_ws();
        self.require_char('=')?;
        let value = self.parse_value(0)?;
        Ok((name, value))
    }
}
