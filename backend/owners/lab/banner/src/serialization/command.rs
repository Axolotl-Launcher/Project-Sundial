// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::snbt::{from_component_data, from_snbt};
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
    let mut depth = 0_i32;
    let mut quote = Quote::default();
    for (index, ch) in text.char_indices() {
        if quote.consume(ch) || quote.open(ch) {
            continue;
        }
        match ch {
            '[' | '{' => depth += 1,
            ']' | '}' => depth -= 1,
            _ if depth <= 0 && ch.is_whitespace() => return Some(&text[..index]),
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

fn digit_runs(text: &str) -> Vec<&str> {
    let mut runs = Vec::new();
    let mut start = None;
    for (index, ch) in text.char_indices() {
        if ch.is_ascii_digit() {
            start.get_or_insert(index);
            continue;
        }
        if let Some(begin) = start.take() {
            runs.push(&text[begin..index]);
        }
    }
    if let Some(begin) = start {
        runs.push(&text[begin..]);
    }
    runs
}

fn split_item_data(rest: &str) -> Result<(Option<&str>, i64), BannerParseError> {
    if let Some(open @ ('[' | '{')) = rest.chars().next() {
        return Ok((Some(read_balanced(rest, open, closing(open))?), 0));
    }
    let start = rest.find(['[', '{']);
    let prefix = start.map_or(rest, |index| &rest[..index]);
    let damage = digit_runs(prefix)
        .get(1)
        .and_then(|number| number.parse().ok())
        .unwrap_or(0);
    let Some(index) = start else {
        return Ok((None, damage));
    };
    let tail = &rest[index..];
    let open = tail.chars().next().unwrap_or('[');
    Ok((Some(read_balanced(tail, open, closing(open))?), damage))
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
    let (data, damage) = split_item_data(&rest[item_len..])?;

    let item_color = item_color_from_id(item_id, damage)?;
    let Some(data) = data else {
        return Ok(BannerDesign::new(item_color));
    };
    if data.starts_with('[') {
        from_component_data(data, item_color)
    } else {
        from_snbt(data, item_color, is_classic_item(item_id))
    }
}
