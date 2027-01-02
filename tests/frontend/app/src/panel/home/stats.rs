// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn a_session_crossing_midnight_is_not_charged_to_a_single_day() {
    let mut days = BTreeMap::new();
    split(&mut days, &TimeZone::UTC, 86370, 90);
    assert_eq!(
        days.values()
            .map(|p| (p.seconds, p.last_end))
            .collect::<Vec<_>>(),
        [(30, 86400), (60, 86460)]
    );
}
