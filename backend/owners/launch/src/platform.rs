// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::ffi::OsStr;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use axlauncher_spi::JavaMode;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
// no-trace: checked integer conversion helper; callers own process lifecycle spans.
pub(crate) fn checked_u32(
    value: usize,
    kind: std::io::ErrorKind,
    message: &'static str,
) -> std::io::Result<u32> {
    u32::try_from(value).map_err(|_| std::io::Error::new(kind, message))
}

#[cfg(windows)]
// no-trace: checked byte length helper; callers own process lifecycle spans.
pub(crate) fn checked_byte_len(length: usize, item: usize) -> std::io::Result<u32> {
    let bytes = length.checked_mul(item).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "buffer length overflow")
    })?;
    checked_u32(
        bytes,
        std::io::ErrorKind::InvalidInput,
        "buffer exceeds u32",
    )
}

#[cfg(windows)]
const CONSOLE: &str = "java.exe";
#[cfg(not(windows))]
const CONSOLE: &str = "java";

#[cfg(windows)]
const WINDOWED: &str = "javaw.exe";
#[cfg(not(windows))]
const WINDOWED: &str = CONSOLE;

pub(crate) fn name(mode: JavaMode) -> &'static str {
    match mode {
        JavaMode::Windowed => WINDOWED,
        JavaMode::Console => CONSOLE,
    }
}

pub fn executable_in(directory: &Path, mode: JavaMode) -> Option<PathBuf> {
    let candidate = directory.join(name(mode));
    candidate.is_file().then_some(candidate)
}

pub fn executable_in_home(home: &Path, mode: JavaMode) -> Option<PathBuf> {
    executable_in(&java_bin(home), mode)
}

pub(crate) fn java_bin(home: &Path) -> PathBuf {
    home.join("bin")
}

pub(crate) fn managed_home(root: &Path) -> PathBuf {
    let bundle = bundle_home(&root.join("jre.bundle"));
    if bundle.is_dir() {
        return bundle;
    }
    root.to_path_buf()
}

pub fn bundle_home(root: &Path) -> PathBuf {
    root.join("Contents").join("Home")
}

pub fn managed_executable(root: &Path, mode: JavaMode) -> Option<PathBuf> {
    executable_in_home(&managed_home(root), mode)
}

#[cfg(windows)]
const EXCLUDED_JAVA_DIRECTORIES: &[&str] = &[
    "javapath",
    "java8path",
    "common files",
    "netease",
    "wpsystem",
];

pub fn excluded_from_discovery(path: &Path) -> bool {
    #[cfg(windows)]
    return path
        .components()
        .filter_map(|part| part.as_os_str().to_str())
        .any(|name| {
            EXCLUDED_JAVA_DIRECTORIES
                .iter()
                .any(|excluded| name.eq_ignore_ascii_case(excluded))
        });

    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

#[cfg(windows)]
pub fn contains_excluded_java_directory(lowercase_name: &str) -> bool {
    EXCLUDED_JAVA_DIRECTORIES
        .iter()
        .any(|excluded| lowercase_name.contains(excluded))
}

pub(crate) fn search_all(search_path: &OsStr, mode: JavaMode) -> Option<Vec<PathBuf>> {
    let found: Vec<PathBuf> = std::env::split_paths(search_path)
        .filter_map(|directory| executable_in(&directory, mode))
        .collect();
    (!found.is_empty()).then_some(found)
}

pub(crate) fn sibling(path: &Path, mode: JavaMode) -> Option<PathBuf> {
    let candidate = path.with_file_name(name(mode));
    candidate.is_file().then_some(candidate)
}

pub(crate) fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/launch/src/platform.rs"]
mod test_support;
#[cfg(test)]
pub(crate) use test_support::executable_name;
