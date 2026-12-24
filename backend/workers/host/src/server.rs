// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::protocol::{self, Output};
use std::io;

/// Reports a bootstrap failure before accepting any requests.
pub(super) fn startup_failed(error: impl std::fmt::Display) -> i32 {
    if let Err(failure) = protocol::write(
        &mut io::stdout().lock(),
        &Output::<()>::StartupFailed(error.to_string()),
    ) {
        eprintln!("Failed to report worker startup: {failure}");
    }
    1
}
