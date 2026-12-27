// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Catalog links and file ownership shared by modpack readers and instance owners.

use serde::{Deserialize, Serialize};
use std::fmt;
use vstd::prelude::*;
mod locks;

pub use locks::{LockedFile, PackLink, PackLock};

verus! {

broadcast use vstd::string::group_string_axioms;

/// The ASCII case-fold of one character: `a`..`z` become `A`..`Z`, other characters stay unchanged.
pub open spec fn spec_ascii_upper_char(c: char) -> char {
    if 'a' <= c && c <= 'z' {
        ((c as int) - 32) as char
    } else {
        c
    }
}

/// Two character sequences agree after ASCII case folding.
pub open spec fn spec_ascii_ieq(a: Seq<char>, b: Seq<char>) -> bool
    decreases a.len(),
{
    if a.len() != b.len() {
        false
    } else if a.len() == 0 {
        true
    } else {
        spec_ascii_upper_char(a[0]) == spec_ascii_upper_char(b[0])
            && spec_ascii_ieq(a.skip(1), b.skip(1))
    }
}

/// Unicode general category Control (`Cc`), as Rust's `char::is_control` defines it.
pub open spec fn spec_is_control(c: char) -> bool {
    let n = c as int;
    n <= 0x1f || (0x7f <= n && n <= 0x9f)
}

/// Unicode White_Space, as Rust's `char::is_whitespace` defines it.
pub open spec fn spec_is_whitespace(c: char) -> bool {
    c.is_whitespace()
}

/// Characters refused on every host by the portable directory-name rule.
pub open spec fn spec_is_forbidden_portable_char(c: char) -> bool {
    c == '/' || c == '\\' || c == ':' || c == '<' || c == '>' || c == '"' || c == '|' || c == '?'
        || c == '*'
}

/// The index of the first `target` at or after `i`, or `s.len()` when absent.
pub open spec fn spec_first_index_of(s: Seq<char>, target: char, i: nat) -> nat
    decreases s.len() - i,
{
    if i >= s.len() {
        s.len()
    } else if s[i as int] == target {
        i
    } else {
        spec_first_index_of(s, target, i + 1)
    }
}

/// The prefix before the first `.`, or the whole sequence when it has no `.`.
pub open spec fn spec_before_first_dot(s: Seq<char>) -> Seq<char> {
    s.take(spec_first_index_of(s, '.', 0) as int)
}

/// The prefix before the first `/`, or the whole sequence when it has no `/`.
pub open spec fn spec_first_segment(s: Seq<char>) -> Seq<char> {
    s.take(spec_first_index_of(s, '/', 0) as int)
}

/// Some character of `s` is refused by the portable directory-name rule.
pub open spec fn spec_contains_forbidden(s: Seq<char>) -> bool
    decreases s.len(),
{
    if s.len() == 0 {
        false
    } else {
        spec_is_forbidden_portable_char(s[0]) || spec_contains_forbidden(s.skip(1))
    }
}

/// Some character of `s` is a Unicode control character.
pub open spec fn spec_contains_control(s: Seq<char>) -> bool
    decreases s.len(),
{
    if s.len() == 0 {
        false
    } else {
        spec_is_control(s[0]) || spec_contains_control(s.skip(1))
    }
}

/// The length left after removing trailing ASCII spaces, as `trim_end_matches(' ')` does.
pub open spec fn spec_trim_end_ascii_spaces_len(s: Seq<char>) -> nat
    decreases s.len(),
{
    if s.len() == 0 {
        0nat
    } else if s.last() == ' ' {
        spec_trim_end_ascii_spaces_len(s.take((s.len() - 1) as int))
    } else {
        s.len()
    }
}

/// `s` without trailing ASCII spaces.
pub open spec fn spec_trim_end_ascii_spaces(s: Seq<char>) -> Seq<char> {
    s.take(spec_trim_end_ascii_spaces_len(s) as int)
}

/// The length left after removing trailing Unicode whitespace, as `trim_end` does.
pub open spec fn spec_trim_end_whitespace_len(s: Seq<char>) -> nat
    decreases s.len(),
{
    if s.len() == 0 {
        0nat
    } else if spec_is_whitespace(s.last()) {
        spec_trim_end_whitespace_len(s.take((s.len() - 1) as int))
    } else {
        s.len()
    }
}

/// `s` without trailing Unicode whitespace.
pub open spec fn spec_trim_end_whitespace(s: Seq<char>) -> Seq<char> {
    s.take(spec_trim_end_whitespace_len(s) as int)
}

/// A `COM1`..`COM9`, `LPT1`..`LPT9`, or superscript-digit suffix after the prefix.
pub open spec fn spec_numbered_device_suffix(suffix: Seq<char>) -> bool {
    if suffix.len() == 1 {
        ('1' <= suffix[0] && suffix[0] <= '9')
            || suffix[0] == '¹'
            || suffix[0] == '²'
            || suffix[0] == '³'
    } else {
        false
    }
}

/// `stem` is `COM` or `LPT` followed by a numbered-device suffix, ignoring ASCII case.
pub open spec fn spec_numbered_device(stem: Seq<char>) -> bool {
    stem.len() >= 3
        && (spec_ascii_ieq(stem.take(3), seq!['C', 'O', 'M'])
            || spec_ascii_ieq(stem.take(3), seq!['L', 'P', 'T']))
        && spec_numbered_device_suffix(stem.skip(3))
}

/// Windows device names are reserved with any extension, ignoring ASCII case.
pub open spec fn spec_windows_device(stem: Seq<char>) -> bool {
    spec_ascii_ieq(stem, seq!['C', 'O', 'N'])
        || spec_ascii_ieq(stem, seq!['P', 'R', 'N'])
        || spec_ascii_ieq(stem, seq!['A', 'U', 'X'])
        || spec_ascii_ieq(stem, seq!['N', 'U', 'L'])
        || spec_ascii_ieq(stem, seq!['C', 'O', 'N', 'I', 'N', '$'])
        || spec_ascii_ieq(stem, seq!['C', 'O', 'N', 'O', 'U', 'T', '$'])
        || spec_numbered_device(stem)
}

/// A single file or directory name that is portable across Windows, macOS, and Linux.
pub open spec fn spec_portable_directory_name(name: Seq<char>) -> bool {
    if name.len() == 0 {
        false
    } else {
        let last = name.last();
        !(last == '.' || last == ' ')
            && !spec_contains_forbidden(name)
            && !spec_contains_control(name)
            && !spec_windows_device(spec_trim_end_ascii_spaces(spec_before_first_dot(name)))
    }
}

/// Pack segments also reserve port zero and device stems followed by Unicode whitespace.
pub open spec fn spec_reserved_pack_device(segment: Seq<char>) -> bool {
    let stem = spec_trim_end_whitespace(spec_before_first_dot(segment));
    spec_ascii_ieq(stem, seq!['C', 'O', 'M', '0'])
        || spec_ascii_ieq(stem, seq!['L', 'P', 'T', '0'])
        || spec_windows_device(stem)
}

/// One pack path segment: at most 255 UTF-8 bytes, portable, and not a reserved device.
pub open spec fn spec_valid_segment(segment: Seq<char>) -> bool {
    vstd::utf8::encode_utf8(segment).len() <= 255
        && spec_portable_directory_name(segment)
        && !spec_reserved_pack_device(segment)
}

/// Launcher-managed root names that no pack may use as its first segment.
pub open spec fn spec_reserved_root(name: Seq<char>) -> bool {
    spec_ascii_ieq(name, seq!['.', 'a', 'x', 'l', 'p', 'r', 'o', 'f', 'i', 'l', 'e'])
        || spec_ascii_ieq(name, seq!['.', 'a', 'x', 'l', 'p', 'a', 'c', 'k'])
        || spec_ascii_ieq(
            name,
            seq!['.', 'a', 'x', 'l', '-', 'p', 'a', 'c', 'k', '-', 'b', 'a', 'c', 'k', 'u', 'p'],
        )
        || spec_ascii_ieq(name, seq!['.', 'a', 'x', 'l', '-', 'r', 'u', 'n', 't', 'i', 'm', 'e'])
        || spec_ascii_ieq(name, seq!['.', 'a', 'x', 'l', 'c', 'a', 'c', 'h', 'e'])
        || spec_ascii_ieq(name, seq!['.', 'a', 'x', 'l', '-', 's', 't', 'a', 'g', 'i', 'n', 'g'])
        || spec_ascii_ieq(name, seq!['A', 'X', 'L', 'a', 'u', 'n', 'c', 'h', 'e', 'r'])
}

/// Every `/`-separated segment of the remaining text and current segment is valid.
pub open spec fn spec_segments_valid(s: Seq<char>, segment: Seq<char>) -> bool
    decreases s.len(),
{
    if s.len() == 0 {
        spec_valid_segment(segment)
    } else if s[0] == '/' {
        spec_valid_segment(segment) && spec_segments_valid(s.skip(1), Seq::empty())
    } else {
        spec_segments_valid(s.skip(1), segment.push(s[0]))
    }
}

/// A portable pack-relative path at most 4096 UTF-8 bytes long outside launcher-managed roots.
pub open spec fn spec_valid_pack_path(path: Seq<char>) -> bool {
    vstd::utf8::encode_utf8(path).len() <= 4096
        && !spec_reserved_root(spec_first_segment(path))
        && spec_segments_valid(path, Seq::empty())
}

/// The supplied path could not safely name a file in a pack.
#[derive(Debug, PartialEq, Eq)]
pub struct PackPathError;

/// A portable pack-relative path outside launcher-managed locations.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PackPath(String);

impl View for PackPath {
    type V = Seq<char>;

    closed spec fn view(&self) -> Seq<char> {
        self.0@
    }
}

impl PackPath {
    pub fn parse(path: &str) -> (result: Result<Self, PackPathError>)
        ensures
            // Pack paths accept exactly portable relative names within the size and reserved-name rules
            result.is_ok() == spec_valid_pack_path(path@),
            // An accepted pack path preserves the caller's text exactly
            match result {
                Ok(value) => value@ == path@,
                Err(_) => true,
            },
    {
        validate_path(path)?;
        Ok(Self(path.to_owned()))
    }

    pub fn as_str(&self) -> (res: &str)
        ensures
            // An accepted pack path preserves the caller's text exactly
            res@ == self@,
    {
        &self.0
    }
}

} // verus!

impl PackPath {
    /// Player data that a pack upgrade keeps once it exists.
    pub fn is_preserved(&self) -> bool {
        let root = self.0.split('/').next().unwrap_or_default();
        ["saves", "options.txt", "servers.dat"]
            .into_iter()
            .any(|name| root.eq_ignore_ascii_case(name))
    }
}

// Thin conversion over the verified validate_path, outside the parse unit.
impl TryFrom<String> for PackPath {
    type Error = PackPathError;

    fn try_from(path: String) -> Result<Self, Self::Error> {
        validate_path(&path)?;
        Ok(Self(path))
    }
}

impl Serialize for PackPath {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_newtype_struct("PackPath", &self.0)
    }
}

impl<'de> Deserialize<'de> for PackPath {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let path = String::deserialize(deserializer)?;
        Self::try_from(path).map_err(serde::de::Error::custom)
    }
}

// Fixed error text outside the verified parse contract.
impl fmt::Display for PackPathError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invalid pack-relative path")
    }
}

impl std::error::Error for PackPathError {}

verus! {

// The wrapper assumes Rust str::split('/') and Iterator::all apply the verified valid_segment contract to every segment, matching spec_segments_valid.
#[verifier::external_body]
fn str_all_segments_valid(path: &str) -> (r: bool)
    ensures
        r == spec_segments_valid(path@, Seq::empty()),
{
    path.split('/').all(valid_segment)
}

pub(crate) fn validate_path(path: &str) -> (result: Result<(), PackPathError>)
    ensures
        result.is_ok() == spec_valid_pack_path(path@),
{
    if crate::string_ops::str_len_bytes(path) > 4096 {
        return Err(PackPathError);
    }
    if crate::string_ops::str_first_segment_is_reserved_root(path) {
        return Err(PackPathError);
    }
    if !str_all_segments_valid(path) {
        return Err(PackPathError);
    }
    Ok(())
}

pub(crate) fn valid_segment(segment: &str) -> (result: bool)
    ensures
        result == spec_valid_segment(segment@),
{
    if crate::string_ops::str_len_bytes(segment) > 255 {
        return false;
    }
    if !crate::is_portable_directory_name(segment) {
        return false;
    }
    !is_reserved_pack_device(segment)
}

fn is_reserved_pack_device(segment: &str) -> (result: bool)
    ensures
        result == spec_reserved_pack_device(segment@),
{
    proof {
        crate::string_ops::lemma_ascii_name_literals();
    }
    let stem = crate::string_ops::str_before_first_dot(segment);
    let stem = crate::string_ops::str_trim_end_whitespace(stem);
    let zero = crate::string_ops::str_eq_ignore_ascii_case(stem, "COM0")
        || crate::string_ops::str_eq_ignore_ascii_case(stem, "LPT0");
    zero || crate::is_windows_device(stem)
}

} // verus!

#[cfg(test)]
#[path = "../../../../tests/backend/contracts/domain/src/pack.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/backend/contracts/domain/src/pack/accepted_paths.rs"]
mod accepted_paths;

#[cfg(test)]
#[path = "../../../../tests/backend/contracts/domain/src/pack/refused_paths.rs"]
mod refused_paths;

#[cfg(test)]
#[path = "../../../../tests/backend/contracts/domain/src/pack/refused_chars.rs"]
mod refused_chars;

#[cfg(test)]
#[path = "../../../../tests/backend/contracts/domain/src/pack/refused_names.rs"]
mod refused_names;

#[cfg(test)]
#[path = "../../../../tests/backend/contracts/domain/src/pack/length_limits.rs"]
mod length_limits;
