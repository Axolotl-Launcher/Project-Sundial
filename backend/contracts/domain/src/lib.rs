// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Domain types shared by every system.

use vstd::prelude::*;

pub mod content;
pub mod home;
pub mod maven;
pub mod memory;
pub mod minecraft_version;
pub mod pack;
pub mod playtime;
mod string_ops;

/// The kind of local Minecraft resource represented by an inventory entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceKind {
    Mod,
    ResourcePack,
    ShaderPack,
    DataPack,
    Schematic,
    World,
    Screenshot,
}

/// Instance names are visible text, independent of the instance directory.
pub fn is_visible_instance_name(name: &str) -> bool {
    !name.trim().is_empty() && !name.chars().any(char::is_control)
}

/// A portable directory name for a Minecraft version. The official catalog
/// includes IDs with internal spaces, including historical pre-releases.
pub fn is_version_id(id: &str) -> bool {
    is_portable_directory_name(id)
}

verus! {

/// A single directory or file name usable on Windows, macOS, and Linux.
pub fn is_portable_directory_name(name: &str) -> (result: bool)
    ensures
        result == crate::pack::spec_portable_directory_name(name@),
{
    if name.is_empty() {
        return false;
    }
    if crate::string_ops::str_ends_with_dot_or_space(name) {
        return false;
    }
    if crate::string_ops::str_contains_forbidden(name) {
        return false;
    }
    if crate::string_ops::str_has_control(name) {
        return false;
    }
    // A device name remains reserved on Windows even with an extension.
    let stem = crate::string_ops::str_before_first_dot(name);
    let stem = crate::string_ops::str_trim_end_ascii_spaces(stem);
    !is_windows_device(stem)
}

fn is_windows_device(stem: &str) -> (result: bool)
    ensures
        result == crate::pack::spec_windows_device(stem@),
{
    proof {
        crate::string_ops::lemma_ascii_name_literals();
    }
    let listed = crate::string_ops::str_eq_ignore_ascii_case(stem, "CON")
        || crate::string_ops::str_eq_ignore_ascii_case(stem, "PRN")
        || crate::string_ops::str_eq_ignore_ascii_case(stem, "AUX")
        || crate::string_ops::str_eq_ignore_ascii_case(stem, "NUL")
        || crate::string_ops::str_eq_ignore_ascii_case(stem, "CONIN$")
        || crate::string_ops::str_eq_ignore_ascii_case(stem, "CONOUT$");
    listed || is_numbered_device(stem)
}

fn is_numbered_device(stem: &str) -> (result: bool)
    ensures
        result == crate::pack::spec_numbered_device(stem@),
{
    proof {
        crate::string_ops::lemma_ascii_name_literals();
    }
    let len = stem.unicode_len();
    if len < 3 {
        return false;
    }
    let prefix = stem.substring_char(0, 3);
    let is_com = crate::string_ops::str_eq_ignore_ascii_case(prefix, "COM");
    let is_lpt = crate::string_ops::str_eq_ignore_ascii_case(prefix, "LPT");
    if !(is_com || is_lpt) {
        return false;
    }
    if len != 4 {
        return false;
    }
    let suffix = stem.get_char(3);
    ('1'..='9').contains(&suffix) || suffix == '¹' || suffix == '²' || suffix == '³'
}

} // verus!

/// A Minecraft language code in its modern spelling, or an empty preference.
pub fn normalize_game_language(value: &str) -> Option<String> {
    let value = value.trim();
    if !value.is_empty()
        && !value
            .split(['-', '_'])
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric()))
    {
        return None;
    }
    Some(value.replace('-', "_").to_ascii_lowercase())
}

#[cfg(test)]
#[path = "../../../../tests/backend/contracts/domain/src/lib.rs"]
mod tests;
