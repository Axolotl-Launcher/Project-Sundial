// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::ffi::OsStr;
use std::path::Path;

use axlauncher_storage::{CURSEFORGE_API_KEY, WorkerLibrary};

use super::*;
#[test]
fn verify_accepts_only_the_exact_embedded_image() {
    let image = Image::new(WorkerLibrary::SeedMap, b"image-bytes");
    let mut exact = &b"image-bytes"[..];
    assert!(verify(image, &mut exact).is_ok());
    let mut truncated = &b"image"[..];
    assert_eq!(
        verify(image, &mut truncated).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    let mut extended = &b"image-bytes!"[..];
    assert_eq!(
        verify(image, &mut extended).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    let mut different = &b"image-bytez"[..];
    assert_eq!(
        verify(image, &mut different).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
}

#[test]
fn worker_command_carries_the_log_root_and_sanitizes_credentials() {
    let image = Image::new(WorkerLibrary::SeedMap, b"");
    let command = image.command(
        Path::new("/launcher"),
        Path::new("/worker/library.so"),
        Path::new("/data/logs"),
    );
    let arguments: Vec<_> = command.get_args().collect();
    assert_eq!(
        arguments,
        [
            OsStr::new(WORKER_ARGUMENT),
            OsStr::new("seed-map"),
            OsStr::new("/worker/library.so"),
        ]
    );
    let environment: Vec<_> = command.get_envs().collect();
    assert!(environment.iter().any(|(key, value)| {
        *key == OsStr::new(LOG_ROOT_VARIABLE) && *value == Some(OsStr::new("/data/logs"))
    }));
    assert!(environment.iter().any(|(key, value)| {
        *key == OsStr::new(LOG_KIND_VARIABLE) && *value == Some(OsStr::new("seed-map"))
    }));
    assert!(
        !environment
            .iter()
            .any(|(key, value)| { *key == OsStr::new(CURSEFORGE_API_KEY) && value.is_some() })
    );
    assert!(environment.iter().all(|(key, _)| {
        key.to_str().is_some_and(|name| {
            name.starts_with("AXLAUNCHER_") || axlauncher_storage::inherits_child_environment(name)
        })
    }));
}
