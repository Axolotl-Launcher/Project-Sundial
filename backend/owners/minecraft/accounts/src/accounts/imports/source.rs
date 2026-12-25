// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Decode one user's player list before importing credentials.
use super::{AccountError, AccountId, Player, Schema};
use axlauncher_attributes::compat_scope;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Deserialize)]
struct Group {
    id: Uuid,
    mc_accounts: Vec<Player>,
    selected: Option<AccountId>,
}

#[derive(Deserialize)]
struct Owner {
    launcher_accounts: Vec<Group>,
    selected_launcher: Option<Uuid>,
}

#[derive(Deserialize)]
pub(super) struct Players {
    pub(super) accounts: Vec<Player>,
    pub(super) selected: Option<AccountId>,
    #[serde(skip)]
    pub(super) repaired: bool,
}

#[compat_scope]
pub(super) fn players(bytes: &[u8], principal: Option<&str>) -> Result<Players, AccountError> {
    let schema: Schema = serde_json::from_slice(bytes).map_err(|_| AccountError::Decode)?;
    match schema.schema_version {
        #[compat(
            reason = "Import flat player lists from accounts schemas 1 through 3",
            remove_when = "Support for imports before accounts schema 5 ends"
        )]
        1..=3 => serde_json::from_slice(bytes).map_err(|_| AccountError::Decode),
        #[compat(
            reason = "Import the proven current user's groups from accounts schema 4",
            remove_when = "Support for imports before accounts schema 5 ends"
        )]
        4 => {
            #[derive(Deserialize)]
            struct File {
                device_roots: HashMap<String, Value>,
            }
            let mut file: File = serde_json::from_slice(bytes).map_err(|_| AccountError::Decode)?;
            let value = file
                .device_roots
                .remove(principal.ok_or(AccountError::Ownership)?)
                .ok_or(AccountError::Ownership)?;
            let mut owner: Owner =
                serde_json::from_value(value).map_err(|_| AccountError::Decode)?;
            let mut result = Players {
                accounts: vec![],
                selected: None,
                repaired: false,
            };
            if owner.launcher_accounts.is_empty() && owner.selected_launcher.is_none() {
                return Ok(result);
            }
            let selected = owner
                .launcher_accounts
                .iter()
                .position(|g| Some(g.id) == owner.selected_launcher)
                .ok_or(AccountError::InvalidHierarchy)?;
            let group = owner.launcher_accounts.remove(selected);
            result.selected = group.selected;
            result.accounts = group.mc_accounts;
            if result
                .selected
                .is_some_and(|id| !result.accounts.iter().any(|p| p.id == id))
            {
                result.selected = None;
                result.repaired = true;
            }
            for group in owner.launcher_accounts {
                result.accounts.extend(group.mc_accounts)
            }
            Ok(result)
        }
        other => Err(AccountError::UnsupportedSchema(other)),
    }
}
