// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Read absolute block positions from fields, debug text and copied teleport commands.

use super::Dimension;
use axlauncher_core::desktop::seed_map::WORLD_LIMIT;

/// Maximum bytes in a trimmed coordinate pair or teleport command.
const PASTE_LIMIT: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Destination {
    pub at: [i32; 2],
    pub dimension: Option<Dimension>,
}

fn decimal(value: &str) -> Option<f64> {
    let plain = value.strip_prefix(['-', '+']).unwrap_or(value);
    if !plain.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    value.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn axis(value: &str) -> Option<i32> {
    let n = decimal(value.trim())?;
    (n.abs() <= f64::from(WORLD_LIMIT)).then(|| n.floor() as i32)
}

fn point(x: &str, z: &str) -> Option<Destination> {
    Some(Destination {
        at: [axis(x)?, axis(z)?],
        dimension: None,
    })
}

fn xyz(x: &str, y: &str, z: &str) -> Option<Destination> {
    // The launcher's own copy action uses ~ when the elevation is unknown.
    if y != "~" {
        decimal(y)?;
    }
    point(x, z)
}

fn teleport(args: &[&str]) -> Option<Destination> {
    let args = args.strip_prefix(&["@s"]).unwrap_or(args);
    match args {
        [x, y, z] => xyz(x, y, z),
        [x, y, z, yaw, pitch] => {
            decimal(yaw)?;
            decimal(pitch)?;
            xyz(x, y, z)
        }
        _ => None,
    }
}

fn command(input: &str) -> Option<Destination> {
    let parts = input.split_whitespace().collect::<Vec<_>>();
    match parts.as_slice() {
        ["tp" | "teleport", args @ ..] => teleport(args),
        ["execute", "in", id, "run", "tp" | "teleport", args @ ..] => {
            let dimension = match *id {
                "minecraft:overworld" => Dimension::Overworld,
                "minecraft:the_nether" => Dimension::Nether,
                "minecraft:the_end" => Dimension::End,
                _ => return None,
            };
            let mut pos = teleport(args)?;
            pos.dimension = Some(dimension);
            Some(pos)
        }
        _ => None,
    }
}

fn plain(input: &str) -> Option<Destination> {
    let input = input
        .to_ascii_lowercase()
        .replace('，', ",")
        .replace('：', ":");
    let text = input.strip_prefix("xyz:").unwrap_or(&input);
    if text.split([',', '/']).any(|n| n.trim().is_empty()) {
        return None;
    }
    let normalized = text.replace([',', ':', '/'], " ");
    let values = normalized.split_whitespace().collect::<Vec<_>>();
    match values.as_slice() {
        [x, z] | ["x", x, "z", z] => point(x, z),
        [x, y, z] | ["x", x, "y", y, "z", z] => xyz(x, y, z),
        _ => None,
    }
}

pub(super) fn pasted(input: &str) -> Option<Destination> {
    let input = input.trim();
    if input.len() > PASTE_LIMIT {
        return None;
    }
    let normalized = input.replace('−', "-");
    if let Some(text) = normalized.strip_prefix('/') {
        return command(text);
    }
    if normalized.starts_with("tp ")
        || normalized.starts_with("execute ")
        || normalized.starts_with("teleport ")
    {
        return command(&normalized);
    }
    let body = normalized
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(&normalized);
    plain(body)
}

/// A pair or triple in either field replaces both values. Reject conflicting triples.
pub(super) fn fields(x: &str, z: &str) -> Option<Destination> {
    if let Some(pos) = point(x, z) {
        return Some(pos);
    }
    match (pasted(x), pasted(z)) {
        (Some(pos), None) | (None, Some(pos)) => Some(pos),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/lab/src/seed_map/navigation/coordinates/parse.rs"]
mod tests;
