// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Normalizing a loader's version document into the loader-independent view.
//!
//! Loader JSON stays owned by its adapter: this module reads the fields every
//! caller needs and leaves rule-conditioned arguments and loader-specific
//! structures in the opaque document.

use axlauncher_spi::{LaunchProfile, LoaderError, LoaderKind, ProfileLibrary};
use serde_json::Value;

/// Builds the normalized view of `document` for `kind`.
pub(crate) fn launch(kind: LoaderKind, document: &[u8]) -> Result<LaunchProfile, LoaderError> {
    let value: Value = serde_json::from_slice(document).map_err(|error| {
        malformed(
            kind,
            format!("a version document that does not parse: {error}"),
        )
    })?;
    let Some(object) = value.as_object() else {
        return Err(malformed(
            kind,
            "a version document that is not an object".into(),
        ));
    };
    let text = |key: &str| {
        object
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let arguments = object.get("arguments").and_then(Value::as_object);
    let plain = |key: &str| -> Vec<String> {
        arguments
            .and_then(|arguments| arguments.get(key))
            .and_then(Value::as_array)
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    };
    let libraries = object
        .get("libraries")
        .and_then(Value::as_array)
        .map(|entries| entries.iter().filter_map(library).collect())
        .unwrap_or_default();
    Ok(LaunchProfile {
        main_class: text("mainClass"),
        inherits_from: text("inheritsFrom"),
        game_arguments: plain("game"),
        jvm_arguments: plain("jvm"),
        libraries,
    })
}

fn library(entry: &Value) -> Option<ProfileLibrary> {
    let name = entry.get("name")?.as_str()?.to_owned();
    let artifact = entry.get("downloads").and_then(|downloads| downloads.get("artifact"));
    Some(ProfileLibrary {
        name,
        url: artifact
            .and_then(|artifact| artifact.get("url"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        path: artifact
            .and_then(|artifact| artifact.get("path"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        sha1: artifact
            .and_then(|artifact| artifact.get("sha1"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        size: artifact
            .and_then(|artifact| artifact.get("size"))
            .and_then(Value::as_u64),
    })
}

fn malformed(kind: LoaderKind, reason: String) -> LoaderError {
    LoaderError::Malformed { loader: kind, reason }
}
