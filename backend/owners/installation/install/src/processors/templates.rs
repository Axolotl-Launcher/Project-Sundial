// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use axlauncher_launch::version::Version;

use super::{CLIENT, ProcessorError};

pub(super) const SIDE: &str = "SIDE";

pub(super) const MINECRAFT_JAR: &str = "MINECRAFT_JAR";

pub(super) const MINECRAFT_VERSION: &str = "MINECRAFT_VERSION";

pub(super) const ROOT: &str = "ROOT";

pub(super) const LIBRARY_DIR: &str = "LIBRARY_DIR";

pub fn launcher_data(
    instance_directory: &Path,
    game_version: &str,
    libraries: &Path,
    client: &Path,
) -> Vec<(&'static str, OsString)> {
    vec![
        (SIDE, CLIENT.into()),
        (MINECRAFT_JAR, client.as_os_str().to_owned()),
        (MINECRAFT_VERSION, game_version.into()),
        (ROOT, instance_directory.as_os_str().to_owned()),
        (LIBRARY_DIR, libraries.as_os_str().to_owned()),
    ]
}

pub fn resolve_template(
    template: &str,
    libraries: &Path,
    version: &Version,
    values: &[(&str, OsString)],
) -> Result<OsString, ProcessorError> {
    if let Some(coordinate) = bracket(template) {
        return coordinate_path(libraries, coordinate);
    }

    let mut resolved = OsString::new();
    let mut remaining = template;
    while let Some((prefix, parameter)) = remaining.split_once('{')
        && let Some((name, suffix)) = parameter.split_once('}')
    {
        resolved.push(prefix);
        if let Some((_, value)) = values.iter().find(|(key, _)| *key == name) {
            resolved.push(value);
        } else if let Some(value) = version.data.get(name) {
            resolved.push(match bracket(&value.client) {
                Some(coordinate) => coordinate_path(libraries, coordinate)?,
                None => unquote(&value.client).into(),
            });
        } else {
            let literal = OsString::from(format!("{{{name}}}"));
            resolved.push(literal);
        }
        remaining = suffix;
    }
    resolved.push(remaining);
    Ok(resolved)
}

fn coordinate_path(libraries: &Path, coordinate: &str) -> Result<OsString, ProcessorError> {
    library_path(libraries, coordinate)
        .map(PathBuf::into_os_string)
        .ok_or_else(|| ProcessorError::ToolMissing {
            coordinate: coordinate.to_owned(),
        })
}

fn bracket(template: &str) -> Option<&str> {
    template
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
}

fn unquote(value: &str) -> &str {
    value
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
        .unwrap_or(value)
}

pub fn library_path(libraries: &Path, coordinate: &str) -> Option<PathBuf> {
    axlauncher_launch::version::maven_path(coordinate).map(|path| libraries.join(path))
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/installation/install/src/processors/templates.rs"]
mod tests;
