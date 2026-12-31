// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn quick_play_checks_versions_and_preserves_one_argument_per_target() {
    assert!(!supported_version("1.19.4"));
    assert!(supported_version("1.20.1"));
    assert!(supported_version("26.2"));
    assert_eq!(
        Destination::world("Test world").unwrap().arguments(),
        ["--quickPlaySingleplayer", "Test world"]
    );
    assert!(Destination::world("../other").is_none());
    assert!(Destination::server("--foo").is_none());
    assert!(Destination::server("server:65536").is_none());
    assert_eq!(
        Destination::server("[::1]:25565").unwrap().arguments(),
        ["--quickPlayMultiplayer", "[::1]:25565"]
    );
}
