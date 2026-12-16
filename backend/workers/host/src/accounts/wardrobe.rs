// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSkin {
    pub name: String,
    pub png: String,
    pub slim: bool,
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wardrobe {
    pub saved: Vec<SavedSkin>,
    pub offline: Option<SavedSkin>,
}

#[derive(Serialize, Deserialize)]
pub struct Cape {
    pub id: Uuid,
    pub alias: String,
    pub url: String,
    pub state: String,
}

#[derive(Serialize, Deserialize)]
pub enum SkinEdit {
    Cape(Option<Uuid>),
    Save(SavedSkin),
    Remove(String),
    Equip {
        skin: Option<SavedSkin>,
        previous: Option<SavedSkin>,
    },
}
