// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Owns Minecraft account documents, sessions and authentication.

mod accounts;
mod client;
mod dispatch;
pub mod external;
pub mod model;
mod response;
pub mod rooms;
mod runtime;
mod wardrobe;
pub use accounts::yggdrasil::dropped_server;
pub use client::Client;
pub use response::ObserveCommit;
pub use runtime::AccountRuntime;

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/minecraft/accounts/src/test_support.rs"]
mod test_support;
