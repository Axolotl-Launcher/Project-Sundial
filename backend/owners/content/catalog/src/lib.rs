//! Remote content catalog queries and provider-specific request handling.

#![forbid(unsafe_code)]

pub mod bbsmc;
pub mod curseforge;
pub mod modrinth;
pub mod news;

const USER_AGENT: &str = concat!(
    "Axolotl-Launcher/",
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("CARGO_PKG_REPOSITORY"),
    ")"
);
