// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::action_steps;

#[test]
fn only_recognized_actions_override_the_attempt_guidance() {
    assert_eq!(
        action_steps("raise-memory"),
        Some(("crash.check-memory", "crash.raise-memory"))
    );
    assert_eq!(
        action_steps("review-memory"),
        Some(("crash.check-memory", "crash.reduce-memory"))
    );
    assert_eq!(
        action_steps("review-world"),
        Some(("crash.backup", "crash.inspect-copy"))
    );
    assert_eq!(
        action_steps("change-java"),
        Some(("crash.check-java", "crash.choose-java"))
    );
    assert_eq!(action_steps("unknown"), None);
    assert_eq!(action_steps("raise-memory-extra"), None);
}
