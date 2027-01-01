// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[non_exhaustive]
pub struct Game {
    pub minecraft: String,
    pub loader: Option<Loader>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adjuncts: Vec<Loader>,
    pub version_id: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    isolated_runtime: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[non_exhaustive]
pub struct Loader {
    pub kind: String,
    pub version: Option<String>,
}

impl Game {
    pub const VANILLA_KIND: &str = "vanilla";

    pub fn is_vanilla(&self) -> bool {
        self.loader
            .as_ref()
            .is_none_or(|loader| loader.kind.trim().eq_ignore_ascii_case(Self::VANILLA_KIND))
    }

    pub fn effective_version(&self) -> Option<&str> {
        self.version_id
            .as_deref()
            .or_else(|| self.is_vanilla().then_some(self.minecraft.as_str()))
    }

    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn new(minecraft: impl Into<String>) -> Self {
        Self {
            minecraft: minecraft.into(),
            loader: None,
            adjuncts: Vec::new(),
            version_id: None,
            isolated_runtime: false,
        }
    }

    pub fn with_loader(mut self, kind: impl Into<String>, version: Option<String>) -> Self {
        self.loader = Some(Loader {
            kind: kind.into(),
            version,
        });
        self
    }

    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn with_adjunct(mut self, kind: impl Into<String>, version: Option<String>) -> Self {
        self.adjuncts.push(Loader {
            kind: kind.into(),
            version,
        });
        self
    }

    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn adjuncts(&self) -> &[Loader] {
        &self.adjuncts
    }

    pub fn with_isolated_runtime(mut self) -> Self {
        self.isolated_runtime = true;
        self
    }

    pub fn is_runtime_isolated(&self) -> bool {
        self.isolated_runtime
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/state/src/profile/game.rs"]
mod tests;
