// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use vstd::pervasive::runtime_assert;

verus! {

spec fn seq_mods_a_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'a', '.', 'j', 'a', 'r']
}

spec fn seq_saves_world() -> Seq<char> {
    seq!['s', 'a', 'v', 'e', 's', '/', '世', '界', '/', 'l', 'e', 'v', 'e', 'l', '.', 'd', 'a', 't']
}

spec fn seq_config_axlpack() -> Seq<char> {
    seq!['c', 'o', 'n', 'f', 'i', 'g', '/', '.', 'a', 'x', 'l', 'p', 'a', 'c', 'k']
}

spec fn seq_my_pack_config() -> Seq<char> {
    seq!['m', 'y', ' ', 'p', 'a', 'c', 'k', '/', 'c', 'o', 'n', 'f', 'i', 'g', ' ', 'f', 'i', 'l', 'e', '.', 't', 'o', 'm', 'l']
}

spec fn seq_files_json() -> Seq<char> {
    seq!['f', 'i', 'l', 'e', 's', '.', 'j', 's', 'o', 'n']
}

spec fn seq_config_launcher() -> Seq<char> {
    seq!['c', 'o', 'n', 'f', 'i', 'g', '/', 'A', 'X', 'L', 'a', 'u', 'n', 'c', 'h', 'e', 'r', '/', 'p', 'a', 'c', 'k', '-', 'l', 'o', 'c', 'k', '.', 'j', 's', 'o', 'n']
}

spec fn seq_mods_com10_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'C', 'O', 'M', '1', '0', '.', 'j', 'a', 'r']
}

spec fn seq_mods_com0x_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'C', 'O', 'M', '0', 'x', '.', 'j', 'a', 'r']
}

spec fn seq_mods_a_nbsp() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'a', '\u{a0}']
}

spec fn seq_mods_a_tilde_b() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'a', '~', 'b']
}

spec fn seq_mods_conx() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'C', 'O', 'N', 'X']
}

spec fn seq_mods_com() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'C', 'O', 'M']
}

spec fn seq_axlpackx_file() -> Seq<char> {
    seq!['.', 'a', 'x', 'l', 'p', 'a', 'c', 'k', 'X', '/', 'f', 'i', 'l', 'e']
}

/// Contract test: portable nested paths are accepted and keep their exact text.
#[test]
fn accepts_portable_relative_paths() {
    proof {
        reveal_strlit("mods/a.jar");
        assert("mods/a.jar"@ =~= seq_mods_a_jar());
        assert(spec_valid_pack_path(seq_mods_a_jar())) by (compute);
        assert(spec_valid_pack_path("mods/a.jar"@));
    }
    match PackPath::parse("mods/a.jar") {
        Ok(value) => runtime_assert(value.as_str() == "mods/a.jar"),
        Err(_) => runtime_assert(false),
    }
    proof {
        reveal_strlit("saves/世界/level.dat");
        assert("saves/世界/level.dat"@ =~= seq_saves_world());
        assert(spec_valid_pack_path(seq_saves_world())) by (compute);
        assert(spec_valid_pack_path("saves/世界/level.dat"@));
    }
    match PackPath::parse("saves/世界/level.dat") {
        Ok(value) => runtime_assert(value.as_str() == "saves/世界/level.dat"),
        Err(_) => runtime_assert(false),
    }
    proof {
        reveal_strlit("config/.axlpack");
        assert("config/.axlpack"@ =~= seq_config_axlpack());
        assert(spec_valid_pack_path(seq_config_axlpack())) by (compute);
        assert(spec_valid_pack_path("config/.axlpack"@));
    }
    match PackPath::parse("config/.axlpack") {
        Ok(value) => runtime_assert(value.as_str() == "config/.axlpack"),
        Err(_) => runtime_assert(false),
    }
    proof {
        reveal_strlit("my pack/config file.toml");
        assert("my pack/config file.toml"@ =~= seq_my_pack_config());
        assert(spec_valid_pack_path(seq_my_pack_config())) by (compute);
        assert(spec_valid_pack_path("my pack/config file.toml"@));
    }
    match PackPath::parse("my pack/config file.toml") {
        Ok(value) => runtime_assert(value.as_str() == "my pack/config file.toml"),
        Err(_) => runtime_assert(false),
    }
    proof {
        reveal_strlit("files.json");
        assert("files.json"@ =~= seq_files_json());
        assert(spec_valid_pack_path(seq_files_json())) by (compute);
        assert(spec_valid_pack_path("files.json"@));
    }
    match PackPath::parse("files.json") {
        Ok(value) => runtime_assert(value.as_str() == "files.json"),
        Err(_) => runtime_assert(false),
    }
}

/// Contract test: reserved-root-like later segments, non-device prefixes and non-control text are accepted.
#[test]
fn accepts_segments_that_only_resemble_reserved_names() {
    proof {
        reveal_strlit("config/AXLauncher/pack-lock.json");
        assert("config/AXLauncher/pack-lock.json"@ =~= seq_config_launcher());
        assert(spec_valid_pack_path(seq_config_launcher())) by (compute);
        assert(spec_valid_pack_path("config/AXLauncher/pack-lock.json"@));
    }
    match PackPath::parse("config/AXLauncher/pack-lock.json") {
        Ok(value) => runtime_assert(value.as_str() == "config/AXLauncher/pack-lock.json"),
        Err(_) => runtime_assert(false),
    }
    proof {
        reveal_strlit("mods/COM10.jar");
        assert("mods/COM10.jar"@ =~= seq_mods_com10_jar());
        assert(spec_valid_pack_path(seq_mods_com10_jar())) by (compute);
        assert(spec_valid_pack_path("mods/COM10.jar"@));
    }
    match PackPath::parse("mods/COM10.jar") {
        Ok(value) => runtime_assert(value.as_str() == "mods/COM10.jar"),
        Err(_) => runtime_assert(false),
    }
    proof {
        reveal_strlit("mods/COM0x.jar");
        assert("mods/COM0x.jar"@ =~= seq_mods_com0x_jar());
        assert(spec_valid_pack_path(seq_mods_com0x_jar())) by (compute);
        assert(spec_valid_pack_path("mods/COM0x.jar"@));
    }
    match PackPath::parse("mods/COM0x.jar") {
        Ok(value) => runtime_assert(value.as_str() == "mods/COM0x.jar"),
        Err(_) => runtime_assert(false),
    }
    proof {
        reveal_strlit("mods/a\u{a0}");
        assert("mods/a\u{a0}"@ =~= seq_mods_a_nbsp());
        assert(spec_valid_pack_path(seq_mods_a_nbsp())) by (compute);
        assert(spec_valid_pack_path("mods/a\u{a0}"@));
    }
    match PackPath::parse("mods/a\u{a0}") {
        Ok(value) => runtime_assert(value.as_str() == "mods/a\u{a0}"),
        Err(_) => runtime_assert(false),
    }
}

/// Contract test: near-device names, non-device prefixes and non-reserved root spellings are accepted.
#[test]
fn accepts_near_device_and_non_reserved_names() {
    proof {
        reveal_strlit("mods/a~b");
        assert("mods/a~b"@ =~= seq_mods_a_tilde_b());
        assert(spec_valid_pack_path(seq_mods_a_tilde_b())) by (compute);
        assert(spec_valid_pack_path("mods/a~b"@));
    }
    match PackPath::parse("mods/a~b") {
        Ok(value) => runtime_assert(value.as_str() == "mods/a~b"),
        Err(_) => runtime_assert(false),
    }
    proof {
        reveal_strlit("mods/CONX");
        assert("mods/CONX"@ =~= seq_mods_conx());
        assert(spec_valid_pack_path(seq_mods_conx())) by (compute);
        assert(spec_valid_pack_path("mods/CONX"@));
    }
    match PackPath::parse("mods/CONX") {
        Ok(value) => runtime_assert(value.as_str() == "mods/CONX"),
        Err(_) => runtime_assert(false),
    }
    proof {
        reveal_strlit("mods/COM");
        assert("mods/COM"@ =~= seq_mods_com());
        assert(spec_valid_pack_path(seq_mods_com())) by (compute);
        assert(spec_valid_pack_path("mods/COM"@));
    }
    match PackPath::parse("mods/COM") {
        Ok(value) => runtime_assert(value.as_str() == "mods/COM"),
        Err(_) => runtime_assert(false),
    }
    proof {
        reveal_strlit(".axlpackX/file");
        assert(".axlpackX/file"@ =~= seq_axlpackx_file());
        assert(spec_valid_pack_path(seq_axlpackx_file())) by (compute);
        assert(spec_valid_pack_path(".axlpackX/file"@));
    }
    match PackPath::parse(".axlpackX/file") {
        Ok(value) => runtime_assert(value.as_str() == ".axlpackX/file"),
        Err(_) => runtime_assert(false),
    }
}

} // verus!
