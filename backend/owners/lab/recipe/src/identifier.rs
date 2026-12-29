// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Resource identifier parsing, including legacy numeric data values.

/// A namespaced item or tag identifier with an optional legacy data value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemRef {
    pub namespace: String,
    pub id: String,
    pub data: Option<u32>,
}

impl ItemRef {
    /// Parses `namespace:path` or the legacy `namespace:path:data` form.
    pub fn parse(raw: &str) -> Self {
        let Some((namespace, rest)) = raw.split_once(':') else {
            return Self {
                namespace: "minecraft".to_string(),
                id: raw.to_string(),
                data: None,
            };
        };
        if let Some((id, data)) = split_legacy_data(rest) {
            return Self {
                namespace: namespace.to_string(),
                id: id.to_string(),
                data: Some(data),
            };
        }
        Self {
            namespace: namespace.to_string(),
            id: rest.to_string(),
            data: None,
        }
    }

    /// `namespace:path`, without the legacy data suffix.
    pub fn raw_id(&self) -> String {
        format!("{}:{}", self.namespace, self.id)
    }

    /// `namespace:path[:data]`, the identity used to match cells in a pattern.
    pub fn full_id(&self) -> String {
        match self.data {
            Some(data) => format!("{}:{}:{}", self.namespace, self.id, data),
            None => self.raw_id(),
        }
    }
}

fn split_legacy_data(rest: &str) -> Option<(&str, u32)> {
    let (id, data) = rest.rsplit_once(':')?;
    let data = data.parse().ok()?;
    Some((id, data))
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/recipe/src/identifier.rs"]
mod tests;
