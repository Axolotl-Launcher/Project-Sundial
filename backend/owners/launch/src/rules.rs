// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::version::{Argument, Library, Rule};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub os: String,
    pub arch: String,
}

impl Target {
    pub fn host() -> Self {
        Self {
            os: host_os().to_string(),
            arch: host_arch().to_string(),
        }
    }
}

fn host_os() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

fn host_arch() -> &'static str {
    if cfg!(target_arch = "x86") {
        "x86"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    }
}

// no-trace: pure rule evaluation for version metadata
pub fn allows(rules: Option<&[Rule]>, target: &Target) -> bool {
    let Some(rules) = rules.filter(|rules| !rules.is_empty()) else {
        return true;
    };

    match rules.iter().rev().find(|rule| matches(rule, target)) {
        Some(rule) => rule.action == "allow",
        None => false,
    }
}

fn matches(rule: &Rule, target: &Target) -> bool {
    if rule.features.values().flatten().any(|enabled| *enabled) {
        return false;
    }
    let Some(os) = &rule.os else {
        return true;
    };
    os.name.as_deref().is_none_or(|name| name == target.os)
        && os.arch.as_deref().is_none_or(|arch| arch == target.arch)
}

pub fn library_applies(library: &Library, target: &Target) -> bool {
    allows(library.rules.as_deref(), target)
}

pub fn applicable(arguments: &[Argument], target: &Target) -> Vec<String> {
    arguments
        .iter()
        .flat_map(|argument| match argument {
            Argument::Plain(value) => vec![value.clone()],
            Argument::Conditional { rules, value } => {
                if allows(Some(rules), target) {
                    value.as_slice().to_vec()
                } else {
                    Vec::new()
                }
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/launch/src/rules.rs"]
mod tests;
