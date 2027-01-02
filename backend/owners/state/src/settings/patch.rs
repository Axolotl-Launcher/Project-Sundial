// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

pub(super) type Patch = Map<String, Value>;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Setting<T> {
    value: T,
    invalid_local: bool,
}

impl<T> Setting<T> {
    pub(super) fn new(value: T) -> Self {
        Self {
            value,
            invalid_local: false,
        }
    }

    pub(super) fn update_if_changed(&mut self, value: T)
    where
        T: PartialEq,
    {
        if self.value != value {
            *self = Self::new(value);
        }
    }

    pub(super) const fn get(&self) -> &T {
        &self.value
    }

    pub(super) fn apply(&mut self, patch: &Patch, key: &str, local: bool)
    where
        T: DeserializeOwned,
    {
        let invalid = overlay(&mut self.value, patch, key);
        self.invalid_local = local && invalid;
    }
}

impl Setting<std::collections::BTreeSet<String>> {
    pub(super) fn contains(&self, key: &str) -> bool {
        self.value.contains(key)
    }

    pub(super) fn set_member(&mut self, key: String, enabled: bool) {
        self.invalid_local = false;
        if enabled {
            self.value.insert(key);
        } else {
            self.value.remove(&key);
        }
    }
}

pub(super) fn overlay<T: DeserializeOwned>(value: &mut T, patch: &Patch, key: &str) -> bool {
    let Some(raw) = patch.get(key) else {
        return false;
    };
    match T::deserialize(raw) {
        Ok(parsed) => {
            *value = parsed;
            false
        }
        Err(_) => true,
    }
}

pub(super) fn store<T: Serialize + PartialEq>(
    patch: &mut Patch,
    key: &str,
    value: &T,
    inherited: &T,
) -> serde_json::Result<()> {
    if value == inherited {
        patch.remove(key);
    } else {
        patch.insert(key.into(), serde_json::to_value(value)?);
    }
    Ok(())
}
