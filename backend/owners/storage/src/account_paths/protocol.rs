// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use sha2::{Digest, Sha256};
use std::io;
use uuid::Uuid;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

pub fn register() -> io::Result<()> {
    #[cfg(windows)]
    windows::register()?;
    #[cfg(target_os = "linux")]
    linux::register()?;
    #[cfg(target_os = "macos")]
    macos::register()?;
    Ok(())
}

fn channel(state: Uuid) -> String {
    let hash = Sha256::digest(state.as_bytes());
    format!("axolotl-{}", hex::encode(&hash[..16]))
}

pub const MAX_LINK: usize = 4096;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{Inbox, deliver};
#[cfg(windows)]
pub use windows::{Inbox, deliver};
