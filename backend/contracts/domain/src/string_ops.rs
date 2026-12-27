// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Standard-library string operations used by the verified path rules.

use vstd::prelude::*;

verus! {

broadcast use vstd::string::group_string_axioms;

/// Whether `s` ends in `.` or an ASCII space; false for the empty sequence.
pub open spec fn spec_ends_with_dot_or_space(s: Seq<char>) -> bool {
    if s.len() == 0 {
        false
    } else {
        let last = s.last();
        last == '.' || last == ' '
    }
}

/// The ASCII device-name literals agree with the sequences used by the path specification.
pub proof fn lemma_ascii_name_literals()
    ensures
        "CON"@ =~= seq!['C', 'O', 'N'],
        "PRN"@ =~= seq!['P', 'R', 'N'],
        "AUX"@ =~= seq!['A', 'U', 'X'],
        "NUL"@ =~= seq!['N', 'U', 'L'],
        "CONIN$"@ =~= seq!['C', 'O', 'N', 'I', 'N', '$'],
        "CONOUT$"@ =~= seq!['C', 'O', 'N', 'O', 'U', 'T', '$'],
        "COM"@ =~= seq!['C', 'O', 'M'],
        "LPT"@ =~= seq!['L', 'P', 'T'],
        "COM0"@ =~= seq!['C', 'O', 'M', '0'],
        "LPT0"@ =~= seq!['L', 'P', 'T', '0'],
{
    reveal_strlit("CON");
    assert("CON"@ =~= seq!['C', 'O', 'N']);
    reveal_strlit("PRN");
    assert("PRN"@ =~= seq!['P', 'R', 'N']);
    reveal_strlit("AUX");
    assert("AUX"@ =~= seq!['A', 'U', 'X']);
    reveal_strlit("NUL");
    assert("NUL"@ =~= seq!['N', 'U', 'L']);
    reveal_strlit("CONIN$");
    assert("CONIN$"@ =~= seq!['C', 'O', 'N', 'I', 'N', '$']);
    reveal_strlit("CONOUT$");
    assert("CONOUT$"@ =~= seq!['C', 'O', 'N', 'O', 'U', 'T', '$']);
    reveal_strlit("COM");
    assert("COM"@ =~= seq!['C', 'O', 'M']);
    reveal_strlit("LPT");
    assert("LPT"@ =~= seq!['L', 'P', 'T']);
    reveal_strlit("COM0");
    assert("COM0"@ =~= seq!['C', 'O', 'M', '0']);
    reveal_strlit("LPT0");
    assert("LPT0"@ =~= seq!['L', 'P', 'T', '0']);
}

// The wrapper assumes Rust str::len returns the UTF-8 byte length that vstd models with encode_utf8, and a runtime str fits usize.
#[verifier::external_body]
pub(crate) fn str_len_bytes(s: &str) -> (n: usize)
    ensures
        n as nat == vstd::utf8::encode_utf8(s@).len(),
{
    s.len()
}

// The wrapper assumes Rust str::ends_with with a char pattern checks the final Unicode scalar value, matching spec_ends_with_dot_or_space.
#[verifier::external_body]
pub(crate) fn str_ends_with_dot_or_space(s: &str) -> (r: bool)
    ensures
        r == spec_ends_with_dot_or_space(s@),
{
    s.ends_with(['.', ' '])
}

// The wrapper assumes Rust str::contains with the listed ASCII chars finds exactly the forbidden portable characters in spec_contains_forbidden.
#[verifier::external_body]
pub(crate) fn str_contains_forbidden(s: &str) -> (r: bool)
    ensures
        r == crate::pack::spec_contains_forbidden(s@),
{
    s.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
}

// The wrapper assumes Rust char::is_control is Unicode category Cc, the ranges in spec_is_control.
#[verifier::external_body]
pub(crate) fn str_has_control(s: &str) -> (r: bool)
    ensures
        r == crate::pack::spec_contains_control(s@),
{
    s.chars().any(char::is_control)
}

// The wrapper assumes Rust str::split('.') and next return the prefix before the first dot, or the whole str, matching spec_before_first_dot.
#[verifier::external_body]
pub(crate) fn str_before_first_dot(s: &str) -> (r: &str)
    ensures
        r@ == crate::pack::spec_before_first_dot(s@),
{
    s.split('.').next().unwrap_or_default()
}

// The wrapper assumes Rust str::trim_end_matches(' ') removes trailing ASCII spaces, matching spec_trim_end_ascii_spaces.
#[verifier::external_body]
pub(crate) fn str_trim_end_ascii_spaces(s: &str) -> (r: &str)
    ensures
        r@ == crate::pack::spec_trim_end_ascii_spaces(s@),
{
    s.trim_end_matches(' ')
}

// The wrapper assumes Rust str::trim_end removes trailing Unicode White_Space, matching spec_trim_end_whitespace.
#[verifier::external_body]
pub(crate) fn str_trim_end_whitespace(s: &str) -> (r: &str)
    ensures
        r@ == crate::pack::spec_trim_end_whitespace(s@),
{
    s.trim_end()
}

// The wrapper assumes Rust str::eq_ignore_ascii_case compares characters after ASCII case folding, matching spec_ascii_ieq.
#[verifier::external_body]
pub(crate) fn str_eq_ignore_ascii_case(a: &str, b: &str) -> (r: bool)
    ensures
        r == crate::pack::spec_ascii_ieq(a@, b@),
{
    a.eq_ignore_ascii_case(b)
}

// The wrapper assumes Rust str::split('/') yields the slash-separated segments and RESERVED_ROOTS is the literal list in spec_reserved_root.
#[verifier::external_body]
pub(crate) fn str_first_segment_is_reserved_root(path: &str) -> (r: bool)
    ensures
        r == crate::pack::spec_reserved_root(crate::pack::spec_first_segment(path@)),
{
    const RESERVED_ROOTS: &[&str] = &[
        ".axlprofile",
        ".axlpack",
        ".axl-pack-backup",
        ".axl-runtime",
        ".axlcache",
        ".axl-staging",
        "AXLauncher",
    ];
    let first = path.split('/').next().unwrap_or_default();
    RESERVED_ROOTS
        .iter()
        .any(|name| first.eq_ignore_ascii_case(name))
}
} // verus!
