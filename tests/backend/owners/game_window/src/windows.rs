// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn visible_windows_accepts_an_empty_process_set() {
    assert!(matches!(
        visible_windows(&[]).unwrap(),
        WindowProbe::Windows(_)
    ));
}
