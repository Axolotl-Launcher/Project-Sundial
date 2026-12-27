// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use vstd::pervasive::runtime_assert;

verus! {

spec fn seq_empty() -> Seq<char> {
    seq![]
}

spec fn seq_slash_mods_jar() -> Seq<char> {
    seq!['/', 'm', 'o', 'd', 's', '/', 'a', '.', 'j', 'a', 'r']
}

spec fn seq_mods_slash() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/']
}

spec fn seq_mods_dotdot_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', '.', '.', '/', 'a', '.', 'j', 'a', 'r']
}

spec fn seq_config_spaces() -> Seq<char> {
    seq!['c', 'o', 'n', 'f', 'i', 'g', '/', 's', 'p', 'a', 'c', 'e', 's', ' ']
}

spec fn seq_axlpack_settings() -> Seq<char> {
    seq!['.', 'A', 'X', 'L', 'P', 'A', 'C', 'K', '/', 's', 'e', 't', 't', 'i', 'n', 'g', 's']
}

spec fn seq_mods_colon_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'a', ':', 'b', '.', 'j', 'a', 'r']
}

spec fn seq_mods_backslash_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'a', '\\', 'b', '.', 'j', 'a', 'r']
}

spec fn seq_mods_ctl_low() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'a', '\u{1f}', 'b']
}

spec fn seq_mods_ctl_del() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'a', '\u{7f}', 'b']
}

spec fn seq_mods_ctl_high() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'a', '\u{9f}', 'b']
}

spec fn seq_mods_con_txt() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'C', 'O', 'N', '.', 't', 'x', 't']
}

spec fn seq_mods_com_sup_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'C', 'O', 'M', '¹', '.', 'j', 'a', 'r']
}

spec fn seq_mods_com0_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'C', 'O', 'M', '0', '.', 'j', 'a', 'r']
}

spec fn seq_mods_con_nbsp_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'C', 'O', 'N', '\u{a0}', '.', 'j', 'a', 'r']
}

/// Contract test: empty, absolute, trailing-separator, traversal and trailing-space paths are refused.
#[test]
fn refuses_empty_absolute_traversal_and_trailing_space_paths() {
    proof {
        reveal_strlit("");
        assert(""@ =~= seq_empty());
        assert(!spec_valid_pack_path(seq_empty())) by (compute);
        assert(!spec_valid_pack_path(""@));
    }
    match PackPath::parse("") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("/mods/a.jar");
        assert("/mods/a.jar"@ =~= seq_slash_mods_jar());
        assert(!spec_valid_pack_path(seq_slash_mods_jar())) by (compute);
        assert(!spec_valid_pack_path("/mods/a.jar"@));
    }
    match PackPath::parse("/mods/a.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/");
        assert("mods/"@ =~= seq_mods_slash());
        assert(!spec_valid_pack_path(seq_mods_slash())) by (compute);
        assert(!spec_valid_pack_path("mods/"@));
    }
    match PackPath::parse("mods/") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/../a.jar");
        assert("mods/../a.jar"@ =~= seq_mods_dotdot_jar());
        assert(!spec_valid_pack_path(seq_mods_dotdot_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/../a.jar"@));
    }
    match PackPath::parse("mods/../a.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("config/spaces ");
        assert("config/spaces "@ =~= seq_config_spaces());
        assert(!spec_valid_pack_path(seq_config_spaces())) by (compute);
        assert(!spec_valid_pack_path("config/spaces "@));
    }
    match PackPath::parse("config/spaces ") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
}

/// Contract test: launcher-reserved roots are refused regardless of ASCII case.
#[test]
fn refuses_reserved_first_segment_ignoring_ascii_case() {
    proof {
        reveal_strlit(".AXLPACK/settings");
        assert(".AXLPACK/settings"@ =~= seq_axlpack_settings());
        assert(!spec_valid_pack_path(seq_axlpack_settings())) by (compute);
        assert(!spec_valid_pack_path(".AXLPACK/settings"@));
    }
    match PackPath::parse(".AXLPACK/settings") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
}

/// Contract test: forbidden portable characters and Unicode control characters are refused.
#[test]
fn refuses_forbidden_and_control_characters() {
    proof {
        reveal_strlit("mods/a:b.jar");
        assert("mods/a:b.jar"@ =~= seq_mods_colon_jar());
        assert(!spec_valid_pack_path(seq_mods_colon_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/a:b.jar"@));
    }
    match PackPath::parse("mods/a:b.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/a\\b.jar");
        assert("mods/a\\b.jar"@ =~= seq_mods_backslash_jar());
        assert(!spec_valid_pack_path(seq_mods_backslash_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/a\\b.jar"@));
    }
    match PackPath::parse("mods/a\\b.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/a\u{1f}b");
        assert("mods/a\u{1f}b"@ =~= seq_mods_ctl_low());
        assert(!spec_valid_pack_path(seq_mods_ctl_low())) by (compute);
        assert(!spec_valid_pack_path("mods/a\u{1f}b"@));
    }
    match PackPath::parse("mods/a\u{1f}b") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/a\u{7f}b");
        assert("mods/a\u{7f}b"@ =~= seq_mods_ctl_del());
        assert(!spec_valid_pack_path(seq_mods_ctl_del())) by (compute);
        assert(!spec_valid_pack_path("mods/a\u{7f}b"@));
    }
    match PackPath::parse("mods/a\u{7f}b") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/a\u{9f}b");
        assert("mods/a\u{9f}b"@ =~= seq_mods_ctl_high());
        assert(!spec_valid_pack_path(seq_mods_ctl_high())) by (compute);
        assert(!spec_valid_pack_path("mods/a\u{9f}b"@));
    }
    match PackPath::parse("mods/a\u{9f}b") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
}

/// Contract test: Windows device names, superscript-numbered devices and pack-reserved stems are refused.
#[test]
fn refuses_windows_device_and_reserved_pack_device_names() {
    proof {
        reveal_strlit("mods/CON.txt");
        assert("mods/CON.txt"@ =~= seq_mods_con_txt());
        assert(!spec_valid_pack_path(seq_mods_con_txt())) by (compute);
        assert(!spec_valid_pack_path("mods/CON.txt"@));
    }
    match PackPath::parse("mods/CON.txt") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/COM¹.jar");
        assert("mods/COM¹.jar"@ =~= seq_mods_com_sup_jar());
        assert(!spec_valid_pack_path(seq_mods_com_sup_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/COM¹.jar"@));
    }
    match PackPath::parse("mods/COM¹.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/COM0.jar");
        assert("mods/COM0.jar"@ =~= seq_mods_com0_jar());
        assert(!spec_valid_pack_path(seq_mods_com0_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/COM0.jar"@));
    }
    match PackPath::parse("mods/COM0.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/CON\u{a0}.jar");
        assert("mods/CON\u{a0}.jar"@ =~= seq_mods_con_nbsp_jar());
        assert(!spec_valid_pack_path(seq_mods_con_nbsp_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/CON\u{a0}.jar"@));
    }
    match PackPath::parse("mods/CON\u{a0}.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
}

} // verus!
