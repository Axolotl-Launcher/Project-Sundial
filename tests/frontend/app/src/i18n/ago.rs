// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn elapsed_time_uses_the_largest_unit_that_fits() {
    let now = 10 * DAY;
    assert_eq!(Ago::since(None, now), Ago::Never);
    assert_eq!(Ago::since(Some(now - 20), now), Ago::JustNow);
    assert_eq!(Ago::since(Some(now - 5 * MINUTE), now), Ago::Minutes(5));
    assert_eq!(Ago::since(Some(now - 3 * HOUR), now), Ago::Hours(3));
    assert_eq!(Ago::since(Some(now - 30 * HOUR), now), Ago::Yesterday);
    assert_eq!(Ago::since(Some(now - 4 * DAY), now), Ago::Days(4));
}

#[test]
fn a_clock_behind_the_timestamp_reads_as_just_now() {
    assert_eq!(Ago::since(Some(500), 100), Ago::JustNow);
}
