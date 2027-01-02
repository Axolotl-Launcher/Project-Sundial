// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn pending_edits_coalesce_and_reopening_loads_the_last_saved_snapshot() {
    let directory = tempfile::tempdir().unwrap();
    let root: DataRoot = axlauncher_storage::DataDir::isolated(directory.path())
        .unwrap()
        .into();
    let mut io = ProjectIo::default();
    io.enqueue(root.clone(), Some(RecipeProject::default()));
    let first = io.next().unwrap();
    io.enqueue(root.clone(), Some(RecipeProject::default()));
    let last = RecipeProject::default();
    io.enqueue(root.clone(), Some(last.clone()));
    assert!(io.next().is_none());
    io.invalidate();
    io.enqueue(root, None);
    assert_eq!(io.pending.len(), 2);
    let original = first.epoch;
    first.run().unwrap();
    assert!(!io.complete(original));
    let pending = io.next().unwrap();
    assert!(pending.run().unwrap().is_none());
    assert!(!io.complete(original));
    assert_eq!(io.next().unwrap().run().unwrap(), Some(last));
}
