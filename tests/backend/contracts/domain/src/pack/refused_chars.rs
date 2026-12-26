// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use vstd::pervasive::runtime_assert;

verus! {

spec fn seq_mods_lt_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'a', '<', 'b', '.', 'j', 'a', 'r']
}

spec fn seq_mods_gt_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'a', '>', 'b', '.', 'j', 'a', 'r']
}

spec fn seq_mods_quote_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'a', '"', 'b', '.', 'j', 'a', 'r']
}

spec fn seq_mods_pipe_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'a', '|', 'b', '.', 'j', 'a', 'r']
}

spec fn seq_mods_question_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'a', '?', 'b', '.', 'j', 'a', 'r']
}

spec fn seq_mods_star_jar() -> Seq<char> {
    seq!['m', 'o', 'd', 's', '/', 'a', '*', 'b', '.', 'j', 'a', 'r']
}

/// Contract test: every remaining forbidden portable character is refused.
#[test]
fn refuses_remaining_forbidden_portable_characters() {
    proof {
        reveal_strlit("mods/a<b.jar");
        assert("mods/a<b.jar"@ =~= seq_mods_lt_jar());
        assert(!spec_valid_pack_path(seq_mods_lt_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/a<b.jar"@));
    }
    match PackPath::parse("mods/a<b.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/a>b.jar");
        assert("mods/a>b.jar"@ =~= seq_mods_gt_jar());
        assert(!spec_valid_pack_path(seq_mods_gt_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/a>b.jar"@));
    }
    match PackPath::parse("mods/a>b.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/a\"b.jar");
        assert("mods/a\"b.jar"@ =~= seq_mods_quote_jar());
        assert(!spec_valid_pack_path(seq_mods_quote_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/a\"b.jar"@));
    }
    match PackPath::parse("mods/a\"b.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/a|b.jar");
        assert("mods/a|b.jar"@ =~= seq_mods_pipe_jar());
        assert(!spec_valid_pack_path(seq_mods_pipe_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/a|b.jar"@));
    }
    match PackPath::parse("mods/a|b.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/a?b.jar");
        assert("mods/a?b.jar"@ =~= seq_mods_question_jar());
        assert(!spec_valid_pack_path(seq_mods_question_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/a?b.jar"@));
    }
    match PackPath::parse("mods/a?b.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
    proof {
        reveal_strlit("mods/a*b.jar");
        assert("mods/a*b.jar"@ =~= seq_mods_star_jar());
        assert(!spec_valid_pack_path(seq_mods_star_jar())) by (compute);
        assert(!spec_valid_pack_path("mods/a*b.jar"@));
    }
    match PackPath::parse("mods/a*b.jar") {
        Ok(_) => runtime_assert(false),
        Err(_) => runtime_assert(true),
    }
}

} // verus!
