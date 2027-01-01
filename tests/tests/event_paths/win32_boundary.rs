// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

fn rust_sources(directory: &Path) -> Vec<PathBuf> {
    let (directories, files): (Vec<_>, Vec<_>) = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .partition(|path| path.is_dir());
    let mut sources: Vec<PathBuf> = files
        .into_iter()
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .collect();
    for directory in directories {
        sources.extend(rust_sources(&directory));
    }
    sources
}

fn assert_no_direct_win32(root: &Path, path: &Path) {
    let source = std::fs::read_to_string(path).unwrap();
    for forbidden in ["windows_sys", "std::os::windows"] {
        assert!(
            !source.contains(forbidden),
            "{} imports {forbidden} directly; call the axlauncher_host_shell typed exports",
            path.strip_prefix(root).unwrap().display()
        );
    }
}

#[test]
fn migrated_owners_do_not_call_win32_directly() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for owner in [
        "backend/owners/game_window/src",
        "backend/owners/launch/src",
    ] {
        for path in rust_sources(&root.join(owner)) {
            assert_no_direct_win32(root, &path);
        }
    }
}
