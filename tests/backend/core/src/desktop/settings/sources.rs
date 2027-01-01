// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_network_spi::Network;

#[test]
fn desktop_downloads_can_route_to_each_built_in_mirror() {
    let drivers = crate::desktop::composition::DesktopDrivers::desktop();
    let network = SettingsSnapshot::download_options(None)
        .network(&drivers)
        .unwrap();
    for (official, expected) in [
        (
            "https://libraries.minecraft.net/test/artifact.jar",
            "https://bmclapi2.bangbang93.com/maven/test/artifact.jar",
        ),
        (
            "https://cdn.modrinth.com/data/test/artifact.jar",
            "https://mod.mcimirror.top/data/test/artifact.jar",
        ),
        (
            "https://repo.maven.apache.org/maven2/test/artifact.jar",
            "https://maven.aliyun.com/repository/public/test/artifact.jar",
        ),
    ] {
        let candidates = network.download_candidates(&[official], true, None);
        let mirror = &candidates[1];
        assert_eq!(mirror.url, expected);
        assert_eq!(mirror.role, axlauncher_network_spi::Role::Mirror);
    }
}
