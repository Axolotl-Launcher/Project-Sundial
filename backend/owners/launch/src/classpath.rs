// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

use crate::rules::{self, Target};
use crate::version::Library;

pub const WINDOWS_SEPARATOR: char = ';';

pub const UNIX_SEPARATOR: char = ':';

pub fn separator(os: &str) -> char {
    if os == "windows" {
        WINDOWS_SEPARATOR
    } else {
        UNIX_SEPARATOR
    }
}

pub fn artifact_path(library: &Library, target: &Target) -> Option<PathBuf> {
    if !rules::library_applies(library, target) || !library.include_in_classpath {
        return None;
    }
    if skips_legacy_native_only(library) {
        return None;
    }
    library
        .download()
        .map(|artifact| PathBuf::from(artifact.path))
        .or_else(|| library.maven_path())
}

#[axlauncher_attributes::compat(
    reason = "Pre-1.19 native-only library entries select classifier archives for extraction and have no classpath JAR",
    remove_when = "Minecraft versions prior to 1.19 and loaders using legacy natives maps are dropped"
)]
fn skips_legacy_native_only(library: &Library) -> bool {
    library.is_native_only()
}

pub fn library_jar(library_root: &Path, library: &Library, target: &Target) -> Option<PathBuf> {
    artifact_path(library, target).map(|relative| library_root.join(relative))
}

pub fn build(
    libraries_root: &Path,
    libraries: &[Library],
    client_jar: &Path,
    target: &Target,
) -> String {
    let mut jars: Vec<String> = selected_libraries(libraries_root, libraries, target)
        .map(|jar| jar.display().to_string())
        .collect();
    jars.reverse();
    jars.push(client_jar.display().to_string());
    jars.join(&separator(&target.os).to_string())
}

pub fn first_missing_library(
    libraries_root: &Path,
    libraries: &[Library],
    target: &Target,
) -> Option<PathBuf> {
    selected_libraries(libraries_root, libraries, target).find(|path| !path.is_file())
}

fn selected_libraries<'a>(
    libraries_root: &'a Path,
    libraries: &'a [Library],
    target: &'a Target,
) -> impl Iterator<Item = PathBuf> + 'a {
    let mut seen = std::collections::HashSet::new();
    libraries.iter().rev().filter_map(move |library| {
        let jar = library_jar(libraries_root, library, target)?;
        seen.insert(coordinate_key(library)).then_some(jar)
    })
}

fn coordinate_key(library: &Library) -> String {
    let mut parts = library.name.split(':');
    let group = parts.next().unwrap_or_default();
    let artifact = parts.next().unwrap_or_default();
    let classifier = parts.nth(1).unwrap_or_default();
    format!("{group}:{artifact}:{classifier}")
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/launch/src/classpath.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/backend/owners/launch/src/classpath/tool_shadow_tests.rs"]
mod tool_shadow_tests;
