//! Owns Minecraft account documents, sessions and authentication.

mod accounts;
mod client;
mod dispatch;
pub mod model;
mod runtime;
mod wardrobe;
pub use client::{Client, ObserveCommit};
pub use runtime::AccountRuntime;

#[cfg(test)]
#[path = "../../../../tests/backend/owners/accounts/src/test_support.rs"]
mod test_support;
