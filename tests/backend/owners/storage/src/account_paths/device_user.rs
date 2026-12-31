// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn reads_existing_evidence_without_creating_an_identity() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    assert_eq!(resolve(home, "one", None, true), None);
    let first = resolve(home, "one", Some("machine"), true).unwrap();
    assert_ne!(
        Some(&first),
        resolve(home, "two", Some("machine"), true).as_ref()
    );
    assert!(!home.join("device-users").exists());
    let directory = home
        .join("device-users")
        .join(digest("os-principal", "one"));
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("device-user-id"), "a".repeat(64)).unwrap();
    fs::write(directory.join("native-device-id"), &first).unwrap();
    assert_eq!(
        resolve(home, "one", Some("machine"), true),
        Some("a".repeat(64))
    );
    assert_eq!(resolve(home, "one", Some("machine"), false), Some(first));
    assert_eq!(resolve(home, "one", None, false), None);
}
