// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded SNBT reader for banner item data and its `[key=value]` component syntax.

use super::{
    BannerDesign, BannerLayer, BannerParseError, BannerParseErrorCode, MAX_BANNER_LAYERS,
    require_pattern,
};
use crate::colors::{DyeColor, DyeColor as Color};
use std::collections::BTreeMap;

/// Nesting limit for untrusted item data; a real banner nests at most four deep.
const MAX_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Tag {
    Compound(BTreeMap<String, Tag>),
    List(Vec<Tag>),
    String(String),
    Number(f64),
    Bool(bool),
}

impl Tag {
    fn as_list(&self) -> Option<&[Tag]> {
        match self {
            Self::List(items) => Some(items),
            _ => None,
        }
    }

    fn is_string(&self) -> bool {
        matches!(self, Self::String(_))
    }

    fn is_number(&self) -> bool {
        matches!(self, Self::Number(_))
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    fn as_nbt_index(&self) -> Option<i64> {
        match self {
            Self::Number(value) if value.is_finite() && value.fract() == 0. && *value >= 0. => {
                Some(*value as i64)
            }
            _ => None,
        }
    }

    /// The text a pattern field holds, whether quoted or a bare number.
    fn text(&self) -> Option<String> {
        match self {
            Self::String(value) => Some(value.clone()),
            Self::Number(value) => Some(format_number(*value)),
            _ => None,
        }
    }

    /// How the importer renders a tag in an error detail.
    fn describe(&self) -> String {
        match self {
            Self::String(value) => value.clone(),
            Self::Number(value) => format_number(*value),
            Self::Bool(value) => value.to_string(),
            Self::Compound(_) => "[compound]".into(),
            Self::List(_) => "[list]".into(),
        }
    }
}

fn format_number(value: f64) -> String {
    if value.fract() == 0. && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn invalid(detail: impl Into<String>) -> BannerParseError {
    BannerParseError::new(BannerParseErrorCode::InvalidData, detail)
}

struct Parser<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Self { text, pos: 0 }
    }

    fn peek(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.bump();
        }
    }

    fn expect(&mut self, expected: char) -> Result<(), BannerParseError> {
        if self.peek() != Some(expected) {
            return Err(invalid(format!("expected {expected}")));
        }
        self.bump();
        Ok(())
    }

    fn parse_value(&mut self, depth: usize) -> Result<Tag, BannerParseError> {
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

    fn parse_quoted_value(&mut self, quote: char) -> Result<Tag, BannerParseError> {
        self.bump();
        Ok(Tag::String(parse_quoted(self, quote)?))
    }

    fn parse_unquoted_value(&mut self) -> Result<Tag, BannerParseError> {
        let token = self.parse_unquoted(false);
        if token.is_empty() {
            return Err(invalid("unexpected character"));
        }
        Ok(token_tag(&token))
    }

    fn parse_key(&mut self) -> Result<String, BannerParseError> {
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
        self.expect(':')?;
        Ok(key)
    }

    /// Consumes the `,` between entries, or the closing bracket that ends the list.
    fn next_separator(&mut self, end: char) -> Result<bool, BannerParseError> {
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
    fn skip_array_prefix(&mut self) {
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

    fn parse_unquoted(&mut self, stop_at_colon: bool) -> String {
        let start = self.pos;
        while self
            .peek()
            .is_some_and(|ch| !is_token_delimiter(ch, stop_at_colon))
        {
            self.bump();
        }
        self.text[start..self.pos].to_owned()
    }

    fn parse_component_name(&mut self) -> Result<String, BannerParseError> {
        let start = self.pos;
        while self.peek().is_some_and(is_component_char) {
            self.bump();
        }
        if self.pos == start {
            return Err(invalid("missing component name"));
        }
        Ok(self.text[start..self.pos].to_owned())
    }

    fn parse_component(&mut self) -> Result<(String, Tag), BannerParseError> {
        let name = self.parse_component_name()?;
        self.skip_ws();
        self.expect('=')?;
        let value = self.parse_value(0)?;
        Ok((name, value))
    }
}

fn parse_compound(parser: &mut Parser<'_>, depth: usize) -> Result<Tag, BannerParseError> {
    parser.expect('{')?;
    let mut entries = BTreeMap::new();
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
    parser.expect('[')?;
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

fn is_token_delimiter(ch: char, stop_at_colon: bool) -> bool {
    ch.is_whitespace() || matches!(ch, ',' | ']' | '}' | '[' | '{') || (stop_at_colon && ch == ':')
}

fn is_component_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | ':' | '.' | '/' | '-')
}

fn unescape(ch: char) -> char {
    match ch {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        other => other,
    }
}

fn token_tag(token: &str) -> Tag {
    match token {
        "true" => return Tag::Bool(true),
        "false" => return Tag::Bool(false),
        _ => {}
    }
    parse_number(token).map_or_else(|| Tag::String(token.to_owned()), Tag::Number)
}

fn parse_number(token: &str) -> Option<f64> {
    let lower = token.to_ascii_lowercase();
    let core = lower
        .strip_suffix(['b', 's', 'l', 'f', 'd'])
        .unwrap_or(&lower);
    if core.is_empty() {
        return None;
    }
    core.parse().ok()
}

/// Item data components use the `[key=value,…]` command syntax, which is not
/// SNBT; each value is parsed as an SNBT tag.
pub(super) fn from_component_data(
    text: &str,
    fallback: Color,
) -> Result<BannerDesign, BannerParseError> {
    let mut parser = Parser::new(text);
    parser.skip_ws();
    parser.expect('[')?;
    parser.skip_ws();
    while parser.peek().is_some() && parser.peek() != Some(']') {
        let (name, value) = parser.parse_component()?;
        if name == "banner_patterns" || name == "minecraft:banner_patterns" {
            let mut design = BannerDesign {
                base_color: fallback,
                layers: read_pattern_list(&value)?,
            };
            design.clamp_layers();
            return Ok(design);
        }
        parser.skip_ws();
        if parser.peek() == Some(']') {
            break;
        }
        parser.expect(',')?;
        parser.skip_ws();
    }
    parser.skip_ws();
    parser.expect(']')?;
    Err(BannerParseError::bare(BannerParseErrorCode::Unsupported))
}

pub(super) fn from_snbt(text: &str, fallback: Color) -> Result<BannerDesign, BannerParseError> {
    let mut parser = Parser::new(text);
    let root = parser.parse_value(0)?;
    let Tag::Compound(compound) = root else {
        return Err(BannerParseError::bare(BannerParseErrorCode::Unsupported));
    };
    let compound = match compound.get("BlockEntityTag") {
        Some(Tag::Compound(inner)) => inner,
        _ => &compound,
    };
    if compound.contains_key("Base") || compound.contains_key("Patterns") {
        return from_block_entity(compound, fallback);
    }
    if let Some(layers) = read_component_patterns(compound)? {
        let mut design = BannerDesign {
            base_color: fallback,
            layers,
        };
        design.clamp_layers();
        return Ok(design);
    }
    Err(BannerParseError::bare(BannerParseErrorCode::Unsupported))
}

fn read_component_patterns(
    compound: &BTreeMap<String, Tag>,
) -> Result<Option<Vec<BannerLayer>>, BannerParseError> {
    let key = if compound.contains_key("banner_patterns") {
        "banner_patterns"
    } else if compound.contains_key("minecraft:banner_patterns") {
        "minecraft:banner_patterns"
    } else {
        return Ok(None);
    };
    compound.get(key).map(read_pattern_list).transpose()
}

fn read_pattern_list(tag: &Tag) -> Result<Vec<BannerLayer>, BannerParseError> {
    let Some(items) = tag.as_list() else {
        return Ok(Vec::new());
    };
    let mut layers = Vec::new();
    for entry in items {
        // Stop at the layer limit instead of building a list the game would cut.
        if layers.len() >= MAX_BANNER_LAYERS {
            break;
        }
        if let Some(layer) = pattern_layer(entry)? {
            layers.push(layer);
        }
    }
    Ok(layers)
}

fn pattern_layer(entry: &Tag) -> Result<Option<BannerLayer>, BannerParseError> {
    let Tag::Compound(record) = entry else {
        return Ok(None);
    };
    let Some(pattern_tag) = record.get("pattern").or_else(|| record.get("Pattern")) else {
        return Ok(None);
    };
    let color_tag = record.get("color").or_else(|| record.get("Color"));
    let color = color_from_tag(color_tag).ok_or_else(|| {
        let detail = color_tag.map_or_else(|| "undefined".into(), Tag::describe);
        BannerParseError::new(BannerParseErrorCode::InvalidColor, detail)
    })?;
    let pattern = require_pattern(pattern_tag.text().as_deref())?;
    Ok(Some(BannerLayer { pattern, color }))
}

fn color_from_tag(tag: Option<&Tag>) -> Option<DyeColor> {
    let tag = tag?;
    if tag.is_string() {
        return tag.as_str().and_then(DyeColor::normalize);
    }
    if tag.is_number() {
        return tag.as_nbt_index().and_then(DyeColor::from_nbt_index);
    }
    None
}

fn from_block_entity(
    compound: &BTreeMap<String, Tag>,
    fallback: Color,
) -> Result<BannerDesign, BannerParseError> {
    let mut base_color = fallback;
    if let Some(base_tag) = compound.get("Base") {
        base_color = base_tag
            .as_nbt_index()
            .and_then(DyeColor::from_nbt_index)
            .ok_or_else(|| {
                BannerParseError::new(BannerParseErrorCode::InvalidColor, base_tag.describe())
            })?;
    }
    let layers = match compound.get("Patterns") {
        Some(tag) => read_pattern_list(tag)?,
        None => Vec::new(),
    };
    let mut design = BannerDesign { base_color, layers };
    design.clamp_layers();
    Ok(design)
}
