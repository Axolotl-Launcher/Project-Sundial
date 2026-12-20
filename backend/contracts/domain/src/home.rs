// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Portable Home preferences and pinned servers.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetKind {
    Calendar,
    Insights,
    Challenge,
    Instances,
    Servers,
}

impl WidgetKind {
    pub const ALL: [Self; 5] = [
        Self::Calendar,
        Self::Insights,
        Self::Challenge,
        Self::Instances,
        Self::Servers,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Widget {
    pub kind: WidgetKind,
    pub wide: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub name: String,
    pub address: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub widgets: Vec<Widget>,
    pub servers: BTreeMap<String, Vec<Server>>,
    pub challenge: usize,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            widgets: WidgetKind::ALL
                .map(|kind| Widget { kind, wide: false })
                .to_vec(),
            servers: BTreeMap::new(),
            challenge: 0,
        }
    }
}
