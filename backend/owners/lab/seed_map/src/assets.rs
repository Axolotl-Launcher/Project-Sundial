// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

pub(super) fn templates(version: i32) -> Option<&'static [u8]> {
    Some(match version {
        // The 81 non-jigsaw templates only changed their DataVersion in 26.4.
        260400 | 260300 => include_bytes!("assets/26.3/structures.xz"),
        260200 => include_bytes!("assets/26.2/structures.xz"),
        260102 => include_bytes!("assets/26.1.2/structures.xz"),
        260100 => include_bytes!("assets/26.1/structures.xz"),
        12111 => include_bytes!("assets/1.21.11/structures.xz"),
        12109 => include_bytes!("assets/1.21.9/structures.xz"),
        12106 => include_bytes!("assets/1.21.6/structures.xz"),
        12105 => include_bytes!("assets/1.21.5/structures.xz"),
        12104 => include_bytes!("assets/1.21.4/structures.xz"),
        12103 => include_bytes!("assets/1.21.3/structures.xz"),
        12101 => include_bytes!("assets/1.21.1/structures.xz"),
        12006 | 12000 => include_bytes!("assets/1.20.6/structures.xz"),
        11904 => include_bytes!("assets/1.19.4/structures.xz"),
        11902 => include_bytes!("assets/1.19.2/structures.xz"),
        11802 | 11800 => include_bytes!("assets/1.18.2/structures.xz"),
        11701 | 11700 => include_bytes!("assets/1.17.1/structures.xz"),
        11605 | 11600 => include_bytes!("assets/1.16.5/structures.xz"),
        11601 => include_bytes!("assets/1.16.1/structures.xz"),
        11502 | 11500 => include_bytes!("assets/1.15.2/structures.xz"),
        11404 | 11400 => include_bytes!("assets/1.14.4/structures.xz"),
        11302 | 11300 => include_bytes!("assets/1.13.2/structures.xz"),
        11202 | 11200 => include_bytes!("assets/1.12.2/structures.xz"),
        11102 | 11100 => include_bytes!("assets/1.11.2/structures.xz"),
        11002 | 11000 => include_bytes!("assets/1.10.2/structures.xz"),
        10904 | 10900 => include_bytes!("assets/1.9.4/structures.xz"),
        _ => return None,
    })
}

pub(super) const JIGSAW: &[u8] = include_bytes!("assets/jigsaw.xz");
