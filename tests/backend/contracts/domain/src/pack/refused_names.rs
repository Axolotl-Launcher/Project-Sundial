// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use vstd::pervasive::runtime_assert;

verus! {

spec fn seq_axlprofile_x() -> Seq<char> {
    seq!['.', 'a', 'x', 'l', 'p', 'r', 'o', 'f', 'i', 'l', 'e', '/', 'x']
}

spec fn seq_axl_pack_backup_x() -> Seq<char> {
    seq!['.', 'a', 'x', 'l', '-', 'p', 'a', 'c', 'k', '-', 'b', 'a', 'c', 'k', 'u', 'p', '/', 'x']
}

spec fn seq_axl_runtime_x() -> Seq<char> {
    seq!['.', 'a', 'x', 'l', '-', 'r', 'u', 'n', 't', 'i', 'm', 'e', '/', 'x']
}

spec fn seq_axlcache_x() -> Seq<char> {
    seq!['.', 'a', 'x', 'l', 'c', 'a', 'c', 'h', 'e', '/', 'x']
}

spec fn seq_axl_staging_x() -> Seq<char> {
    seq!['.', 'a', 'x', 'l', '-', 's', 't', 'a', 'g', 'i', 'n', 'g', '/', 'x']
}

spec fn seq_axlauncher_lock() -> Seq<char> {
    seq!['A', 'X', 'L', 'a', 'u', 'n', 'c', 'h', 'e', 'r', '/', 'p', 'a', 'c', 'k', '-', 'l', 'o', 'c', 'k', '.', 'j', 's', 'o', 'n']
}

spec fn seq_mods_prn_txt() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'P', 'R', 'N', '.', 't', 'x', 't']
}

spec fn seq_mods_aux_txt() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'A', 'U', 'X', '.', 't', 'x', 't']
}

spec fn seq_mods_nul_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'N', 'U', 'L', '.', 'j', 'a', 'r']
}

spec fn seq_mods_conin_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'C', 'O', 'N', 'I', 'N', '$', '.', 'j', 'a', 'r']
}

spec fn seq_mods_conout_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'C', 'O', 'N', 'O', 'U', 'T', '$', '.', 'j', 'a', 'r']
}

spec fn seq_mods_com1_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'C', 'O', 'M', '1', '.', 'j', 'a', 'r']
}

spec fn seq_mods_lpt9() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'L', 'P', 'T', '9']
}

spec fn seq_mods_lpt0_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'L', 'P', 'T', '0', '.', 'j', 'a', 'r']
}

spec fn seq_mods_com_sup2_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'C', 'O', 'M', '²', '.', 'j', 'a', 'r']
}

spec fn seq_mods_lpt_sup3() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'L', 'P', 'T', '³']
}

spec fn seq_mods_con_space_txt() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'C', 'O', 'N', ' ', '.', 't', 'x', 't']
}

/// Contract test: launcher-reserved roots and near-reserved spellings are refused or accepted by exact rule.
#[test]
fn refuses_remaining_reserved_roots_and_windows_device_names() {
    proof {
        reveal_strlit(".axlprofile/x");
        assert(".axlprofile/x"@ =~= seq_axlprofile_x());
        assert(!spec_valid_pack_path(seq_axlprofile_x())) by (compute);
        assert(!spec_valid_pack_path(".axlprofile/x"@));
    }
    match PackPath::parse(".axlprofile/x") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit(".axl-pack-backup/x");
        assert(".axl-pack-backup/x"@ =~= seq_axl_pack_backup_x());
        assert(!spec_valid_pack_path(seq_axl_pack_backup_x())) by (compute);
        assert(!spec_valid_pack_path(".axl-pack-backup/x"@));
    }
    match PackPath::parse(".axl-pack-backup/x") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit(".axl-runtime/x");
        assert(".axl-runtime/x"@ =~= seq_axl_runtime_x());
        assert(!spec_valid_pack_path(seq_axl_runtime_x())) by (compute);
        assert(!spec_valid_pack_path(".axl-runtime/x"@));
    }
    match PackPath::parse(".axl-runtime/x") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit(".axlcache/x");
        assert(".axlcache/x"@ =~= seq_axlcache_x());
        assert(!spec_valid_pack_path(seq_axlcache_x())) by (compute);
        assert(!spec_valid_pack_path(".axlcache/x"@));
    }
    match PackPath::parse(".axlcache/x") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
}

/// Contract test: reserved roots, listed Windows devices and numbered devices are refused.
#[test]
fn refuses_more_reserved_roots_and_listed_windows_devices() {
    proof {
        reveal_strlit(".axl-staging/x");
        assert(".axl-staging/x"@ =~= seq_axl_staging_x());
        assert(!spec_valid_pack_path(seq_axl_staging_x())) by (compute);
        assert(!spec_valid_pack_path(".axl-staging/x"@));
    }
    match PackPath::parse(".axl-staging/x") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("AXLauncher/pack-lock.json");
        assert("AXLauncher/pack-lock.json"@ =~= seq_axlauncher_lock());
        assert(!spec_valid_pack_path(seq_axlauncher_lock())) by (compute);
        assert(!spec_valid_pack_path("AXLauncher/pack-lock.json"@));
    }
    match PackPath::parse("AXLauncher/pack-lock.json") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/PRN.txt");
        assert("mods/PRN.txt"@ =~= seq_mods_prn_txt());
        assert(!spec_valid_pack_path(seq_mods_prn_txt())) by (compute);
        assert(!spec_valid_pack_path("mods/PRN.txt"@));
    }
    match PackPath::parse("mods/PRN.txt") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/AUX.txt");
        assert("mods/AUX.txt"@ =~= seq_mods_aux_txt());
        assert(!spec_valid_pack_path(seq_mods_aux_txt())) by (compute);
        assert(!spec_valid_pack_path("mods/AUX.txt"@));
    }
    match PackPath::parse("mods/AUX.txt") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
}

/// Contract test: listed Windows devices and numbered device names are refused.
#[test]
fn refuses_listed_windows_and_numbered_devices() {
    proof {
        reveal_strlit("mods/NUL.jar");
        assert("mods/NUL.jar"@ =~= seq_mods_nul_jar());
        assert(!spec_valid_pack_path(seq_mods_nul_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/NUL.jar"@));
    }
    match PackPath::parse("mods/NUL.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/CONIN$.jar");
        assert("mods/CONIN$.jar"@ =~= seq_mods_conin_jar());
        assert(!spec_valid_pack_path(seq_mods_conin_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/CONIN$.jar"@));
    }
    match PackPath::parse("mods/CONIN$.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/CONOUT$.jar");
        assert("mods/CONOUT$.jar"@ =~= seq_mods_conout_jar());
        assert(!spec_valid_pack_path(seq_mods_conout_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/CONOUT$.jar"@));
    }
    match PackPath::parse("mods/CONOUT$.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/COM1.jar");
        assert("mods/COM1.jar"@ =~= seq_mods_com1_jar());
        assert(!spec_valid_pack_path(seq_mods_com1_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/COM1.jar"@));
    }
    match PackPath::parse("mods/COM1.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
}

/// Contract test: numbered device digits, superscripts, port zero and padded stems are refused.
#[test]
fn refuses_numbered_superscript_zero_and_padded_devices() {
    proof {
        reveal_strlit("mods/LPT9");
        assert("mods/LPT9"@ =~= seq_mods_lpt9());
        assert(!spec_valid_pack_path(seq_mods_lpt9())) by (compute);
        assert(!spec_valid_pack_path("mods/LPT9"@));
    }
    match PackPath::parse("mods/LPT9") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/LPT0.jar");
        assert("mods/LPT0.jar"@ =~= seq_mods_lpt0_jar());
        assert(!spec_valid_pack_path(seq_mods_lpt0_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/LPT0.jar"@));
    }
    match PackPath::parse("mods/LPT0.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/COM².jar");
        assert("mods/COM².jar"@ =~= seq_mods_com_sup2_jar());
        assert(!spec_valid_pack_path(seq_mods_com_sup2_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/COM².jar"@));
    }
    match PackPath::parse("mods/COM².jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/LPT³");
        assert("mods/LPT³"@ =~= seq_mods_lpt_sup3());
        assert(!spec_valid_pack_path(seq_mods_lpt_sup3())) by (compute);
        assert(!spec_valid_pack_path("mods/LPT³"@));
    }
    match PackPath::parse("mods/LPT³") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
}

/// Contract test: a device stem followed by ASCII space before its extension is refused.
#[test]
fn refuses_padded_device_stem_before_extension() {
    proof {
        reveal_strlit("mods/CON .txt");
        assert("mods/CON .txt"@ =~= seq_mods_con_space_txt());
        assert(!spec_valid_pack_path(seq_mods_con_space_txt())) by (compute);
        assert(!spec_valid_pack_path("mods/CON .txt"@));
    }
    match PackPath::parse("mods/CON .txt") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
}

} // verus!
