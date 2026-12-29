// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Minecraft compares both parts of a data format when enabling an overlay.

use super::invalid;
use axlauncher_attributes::compat;
use serde_json::Value;
use std::io;

type Format = (u64, u64);

/// Maximum number of version-specific overlays declared by one data pack.
const MAX_OVERLAYS: usize = 64;

fn data_format(version: i32) -> Format {
    match version {
        260400.. => (129, 0),
        260300.. => (121, 0),
        260200.. => (107, 1),
        260100.. => (101, 1),
        12111.. => (94, 1),
        12109.. => (88, 0),
        12107.. => (81, 0),
        12106.. => (80, 0),
        12105.. => (71, 0),
        12104.. => (61, 0),
        12103.. => (57, 0),
        12101.. => (48, 0),
        12006.. => (41, 0),
        12003.. => (26, 0),
        12002.. => (18, 0),
        12000.. => (15, 0),
        11904.. => (12, 0),
        11902.. => (10, 0),
        11802.. => (9, 0),
        _ => (8, 0),
    }
}

fn bound(value: &Value, upper: bool) -> Option<Format> {
    if let Some(major) = value.as_u64() {
        return Some((major, if upper { u64::MAX } else { 0 }));
    }
    Some((value[0].as_u64()?, value[1].as_u64()?))
}

#[compat(
    reason = "Older pack.mcmeta overlays encode formats as a number, a pair or an inclusive range",
    remove_when = "All supported data pack versions use min_format and max_format"
)]
fn legacy_range(formats: &Value) -> Option<(Format, Format)> {
    let (min, max) = match formats {
        Value::Number(_) => (formats, formats),
        Value::Array(_) => (&formats[0], &formats[1]),
        Value::Object(_) => (&formats["min_inclusive"], &formats["max_inclusive"]),
        _ => return None,
    };
    Some((bound(min, false)?, bound(max, true)?))
}

fn range(entry: &Value) -> Option<(Format, Format)> {
    if entry.get("min_format").is_none() && entry.get("max_format").is_none() {
        return legacy_range(&entry["formats"]);
    }
    Some((
        bound(&entry["min_format"], false)?,
        bound(&entry["max_format"], true)?,
    ))
}

pub(super) fn active_roots(meta: &Value, version: i32) -> io::Result<Vec<&str>> {
    let mut roots = vec![""];
    let format = data_format(version);
    let Some(entries) = meta["overlays"]["entries"].as_array() else {
        return Ok(roots);
    };
    if entries.len() > MAX_OVERLAYS {
        return Err(invalid("Too many data pack overlays"));
    }
    for entry in entries {
        let (min, max) = range(entry).ok_or_else(|| invalid("Invalid data pack overlay format"))?;
        if !(min..=max).contains(&format) {
            continue;
        }
        let name = entry["directory"]
            .as_str()
            .ok_or_else(|| invalid("Missing overlay directory"))?;
        if name.is_empty() || matches!(name, "." | "..") || name.contains(['/', '\\', ':']) {
            return Err(invalid("Invalid overlay directory"));
        }
        roots.push(name);
    }
    Ok(roots)
}
