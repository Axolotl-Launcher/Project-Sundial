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

impl<T> Setting<std::collections::BTreeMap<String, Vec<T>>> {
    pub(super) fn entries(&self, key: &str) -> &[T] {
        self.value.get(key).map_or(&[], Vec::as_slice)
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

fn overlay<T: DeserializeOwned>(value: &mut T, patch: &Patch, key: &str) -> bool {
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

macro_rules! preferences {
    ($($field:ident),+; $($group:ident { $($leaf:ident),+ }),+ $(,)?) => {
        impl SettingsData {
            // no-trace: Pure in-memory resolution of a single JSON layer.
            pub(crate) fn overlay(&mut self, patch: &Patch, local: bool) {
                $(
                    self.$field.apply(patch, stringify!($field), local);
                )+
                $(
                    if let Some(Value::Object(group)) = patch.get(stringify!($group)) {
                        $(self.$group.$leaf.apply(group, stringify!($leaf), local);)+
                    }
                )+
            }

            // no-trace: Computes a JSON patch in memory before the settings.commit write.
            pub(crate) fn write_changes(
                &self,
                before: &Self,
                inherited: &Self,
                patch: &mut Patch,
            ) -> serde_json::Result<()> {
                $(
                    if self.$field != before.$field {
                        store(patch, stringify!($field), self.$field.get(), inherited.$field.get())?;
                    }
                )+
                $(
                    if self.$group != before.$group {
                        let key = stringify!($group);
                        let mut group = match patch.remove(key) {
                            Some(Value::Object(raw)) => raw,
                            _ => Patch::new(),
                        };
                        $(
                            if self.$group.$leaf != before.$group.$leaf {
                                store(&mut group, stringify!($leaf), self.$group.$leaf.get(), inherited.$group.$leaf.get())?;
                            }
                        )+
                        if !group.is_empty() {
                            patch.insert(key.into(), Value::Object(group));
                        }
                    }
                )+
                Ok(())
            }
        }
    };
}

pub(super) use preferences;
