// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::snbt::{MAX_DEPTH, from_component_data, from_snbt};
use super::{BannerDesign, BannerParseError, BannerParseErrorCode};
use crate::colors::DyeColor;
use axlauncher_attributes::compat;

fn invalid(detail: impl Into<String>) -> BannerParseError {
    BannerParseError::new(BannerParseErrorCode::InvalidData, detail)
}

#[derive(Default)]
struct Quote {
    active: Option<char>,
    escaped: bool,
}

impl Quote {
    fn consume(&mut self, ch: char) -> bool {
        let Some(active) = self.active else {
            return false;
        };
        if self.escaped {
            self.escaped = false;
        } else if ch == '\\' {
            self.escaped = true;
        } else if ch == active {
            self.active = None;
        }
        true
    }

    fn open(&mut self, ch: char) -> bool {
        if ch == '"' || ch == '\'' {
            self.active = Some(ch);
            return true;
        }
        false
    }
}

fn read_target(text: &str) -> Option<&str> {
    let mut depth = 0_usize;
    let mut quote = Quote::default();
    for (index, ch) in text.char_indices() {
        if quote.consume(ch) || quote.open(ch) {
            continue;
        }
        match ch {
            '[' | '{' if depth >= MAX_DEPTH => return None,
            '[' | '{' => depth += 1,
            ']' | '}' => depth = depth.checked_sub(1)?,
            _ if depth == 0 && ch.is_whitespace() => return Some(&text[..index]),
            _ => {}
        }
    }
    None
}

fn closing(open: char) -> char {
    if open == '[' { ']' } else { '}' }
}

fn read_balanced(text: &str, open: char, close: char) -> Result<&str, BannerParseError> {
    let mut depth = 0_usize;
    let mut quote = Quote::default();
    for (index, ch) in text.char_indices() {
        if quote.consume(ch) || quote.open(ch) {
            continue;
        }
        if ch == open && depth >= MAX_DEPTH {
            return Err(invalid("nesting too deep"));
        }
        if ch == open {
            depth += 1;
            continue;
        }
        if ch != close {
            continue;
        }
        depth = depth.saturating_sub(1);
        if depth == 0 {
            return Ok(&text[..index + ch.len_utf8()]);
        }
    }
    Err(invalid("unbalanced brackets"))
}

fn item_color_from_id(item_id: &str, damage: i64) -> Result<DyeColor, BannerParseError> {
    let normalized = item_id.trim().to_ascii_lowercase();
    let normalized = normalized.strip_prefix("minecraft:").unwrap_or(&normalized);
    if normalized == "banner" {
        return classic_item_color(damage);
    }
    normalized
        .strip_suffix("_banner")
        .and_then(DyeColor::normalize)
        .ok_or_else(|| BannerParseError::new(BannerParseErrorCode::Unsupported, item_id))
}

#[compat(
    reason = "Java 1.12 and earlier store the banner dye damage on the minecraft:banner item",
    remove_when = "Classic 1.12 banner import is dropped"
)]
fn classic_item_color(damage: i64) -> Result<DyeColor, BannerParseError> {
    DyeColor::from_dye_damage(damage).ok_or_else(|| {
        BannerParseError::new(BannerParseErrorCode::InvalidColor, damage.to_string())
    })
}

fn is_classic_item(item_id: &str) -> bool {
    let normalized = item_id.trim().to_ascii_lowercase();
    normalized.strip_prefix("minecraft:").unwrap_or(&normalized) == "banner"
}

fn validate_count(text: &str) -> Result<(), BannerParseError> {
    if text.parse::<u32>().is_ok_and(|count| count > 0) {
        return Ok(());
    }
    Err(invalid("invalid item count"))
}

fn split_item_data(rest: &str, classic: bool) -> Result<(Option<&str>, i64), BannerParseError> {
    let (prefix, tail) = rest.split_at(rest.find(['[', '{']).unwrap_or(rest.len()));
    let mut arguments = prefix.split_whitespace();
    if let Some(count) = arguments.next() {
        validate_count(count)?;
    }
    let damage = match arguments.next() {
        Some(value) if classic => value
            .parse::<i64>()
            .map_err(|_| invalid("invalid dye damage"))?,
        Some(_) => return Err(invalid("unexpected item argument")),
        None => 0,
    };
    if arguments.next().is_some() {
        return Err(invalid("unexpected item argument"));
    }
    let Some(open) = tail.chars().next() else {
        return Ok((None, damage));
    };
    let data = read_balanced(tail, open, closing(open))?;
    let suffix = tail[data.len()..].trim();
    if !suffix.is_empty() {
        if !prefix.trim().is_empty() {
            return Err(invalid("unexpected trailing item data"));
        }
        validate_count(suffix)?;
    }
    Ok((Some(data), damage))
}

pub(super) fn parse_give_command(command: &str) -> Result<BannerDesign, BannerParseError> {
    let rest = command.strip_prefix('/').unwrap_or(command);
    let rest = rest.trim_start();
    let rest = rest.get(4..).unwrap_or_default().trim_start();
    let target = read_target(rest).ok_or_else(|| invalid("missing item"))?;
    let rest = rest[target.len()..].trim_start();

    let item_len = rest
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | ':' | '-')))
        .unwrap_or(rest.len());
    if item_len == 0 {
        return Err(invalid("missing item"));
    }
    let item_id = &rest[..item_len];
    let classic = is_classic_item(item_id);
    let (data, damage) = split_item_data(&rest[item_len..], classic)?;

    let item_color = item_color_from_id(item_id, damage)?;
    let Some(data) = data else {
        return Ok(BannerDesign::new(item_color));
    };
    if data.starts_with('[') {
        from_component_data(data, item_color)
    } else {
        from_snbt(data, item_color, classic)
    }
}
