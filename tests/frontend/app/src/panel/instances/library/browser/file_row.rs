// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn disabled_schematics_are_previewable_but_unrelated_disabled_files_are_not() {
    for name in ["tower.litematic.disabled", "dir/bridge.SCHEM.disabled"] {
        assert!(matches!(
            file_target(name, InstanceFolder::Schematics),
            FileTarget::Preview
        ));
    }
    assert!(matches!(
        file_target("run.exe.disabled", InstanceFolder::Schematics),
        FileTarget::Reveal
    ));
}

#[test]
fn only_open_known_documents_with_the_system_from_the_files_tab() {
    for name in [
        "mod.jar",
        "start.cmd",
        "run.exe",
        "image.png.lnk",
        "unknown",
    ] {
        assert!(matches!(
            file_target(name, InstanceFolder::Files),
            FileTarget::Reveal
        ));
    }
    for name in ["options.txt", "config.TOML", "screen.png"] {
        assert!(matches!(
            file_target(name, InstanceFolder::Files),
            FileTarget::System
        ));
        assert!(matches!(
            file_target(name, InstanceFolder::Worlds),
            FileTarget::Reveal
        ));
    }
    assert!(matches!(
        file_target("tower.schem", InstanceFolder::Files),
        FileTarget::Preview
    ));
}
