// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Component, Path, PathBuf};

pub fn path(coordinate: &str) -> Option<PathBuf> {
    let (body, extension) = match coordinate.split_once('@') {
        Some((body, extension)) => (body, extension),
        None => (coordinate, "jar"),
    };
    if !safe_component(extension) {
        return None;
    }
    let mut parts = body.split(':');
    let group = parts.next().filter(|part| !part.is_empty())?;
    let artifact = parts.next().filter(|part| !part.is_empty())?;
    let version = parts.next().filter(|part| !part.is_empty())?;
    let classifier = parts.next().filter(|part| !part.is_empty());
    if parts.next().is_some() {
        return None;
    }
    let usable = group.split('.').all(safe_segment)
        && safe_component(artifact)
        && safe_component(version)
        && classifier.is_none_or(safe_component);
    if !usable {
        return None;
    }

    let file = match classifier {
        Some(classifier) => format!("{artifact}-{version}-{classifier}.{extension}"),
        None => format!("{artifact}-{version}.{extension}"),
    };
    let mut path = PathBuf::new();
    for segment in group.split('.') {
        path.push(segment);
    }
    Some(path.join(artifact).join(version).join(file))
}

fn safe_component(value: &str) -> bool {
    if value.is_empty() || value.contains(['/', '\\', ':']) || value.chars().any(char::is_control) {
        return false;
    }
    let mut components = Path::new(value).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

fn safe_segment(value: &str) -> bool {
    !value.is_empty() && value != "." && value != ".." && safe_component(value)
}

#[cfg(test)]
#[path = "../../../../tests/backend/contracts/domain/src/maven.rs"]
mod tests;
