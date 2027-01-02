// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemRef {
    pub namespace: String,
    pub id: String,
    pub data: Option<u32>,
}

impl ItemRef {
    // no-trace: pure item identifier parsing and normalization.
    pub fn parse(raw: &str) -> Self {
        let Some((namespace, rest)) = raw.split_once(':') else {
            return Self {
                namespace: "minecraft".to_string(),
                id: raw.to_string(),
                data: None,
            };
        };
        if let Some((id, data)) = split_item_damage(rest) {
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

    // no-trace: pure item identifier parsing and normalization.
    pub fn raw_id(&self) -> String {
        format!("{}:{}", self.namespace, self.id)
    }

    // no-trace: pure item identifier parsing and normalization.
    pub fn full_id(&self) -> String {
        match self.data {
            Some(data) => format!("{}:{}:{}", self.namespace, self.id, data),
            None => self.raw_id(),
        }
    }
}

fn split_item_damage(rest: &str) -> Option<(&str, u32)> {
    let (id, data) = rest.rsplit_once(':')?;
    let data = data.parse().ok()?;
    Some((id, data))
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/recipe/src/identifier.rs"]
mod tests;
