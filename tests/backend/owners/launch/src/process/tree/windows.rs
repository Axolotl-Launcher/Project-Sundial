// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn job_buffer_lengths_are_checked() {
    assert!(byte_len(0).is_ok());
    assert!(byte_len(1).is_ok());
    assert_eq!(
        byte_len(usize::MAX).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
}
