// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::Path;

#[test]
fn migrated_owners_do_not_call_win32_directly() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for owner in [
        "backend/owners/game_window/src",
        "backend/owners/launch/src",
    ] {
        let mut pending = vec![root.join(owner)];
        while let Some(directory) = pending.pop() {
            for entry in std::fs::read_dir(&directory).unwrap().map(Result::unwrap) {
                let path = entry.path();
                if entry.file_type().unwrap().is_dir() {
                    pending.push(path);
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    let source = std::fs::read_to_string(&path).unwrap();
                    for forbidden in ["windows_sys", "std::os::windows"] {
                        assert!(
                            !source.contains(forbidden),
                            "{} imports {forbidden} directly; call the axlauncher_host_shell typed exports",
                            path.strip_prefix(root).unwrap().display()
                        );
                    }
                }
            }
        }
    }
}
