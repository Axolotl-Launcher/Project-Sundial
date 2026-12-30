// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Batch, MAX_DROP_FILES, PathBuf, additional_paths};

#[test]
fn append_ignores_existing_paths_and_keeps_each_new_file_once() {
    let mut batch = Batch::default();
    batch.skipped.push(("old.zip".into(), "old.zip".into()));
    let paths = ["new.jar", "old.zip", "sky.zip", "new.jar"].map(PathBuf::from);
    assert_eq!(
        additional_paths(&batch, &paths).unwrap(),
        ["new.jar", "sky.zip"].map(PathBuf::from)
    );
    batch.skipped.clear();
    assert_eq!(
        additional_paths(&batch, &paths[1..2]).unwrap(),
        &paths[1..2]
    );
}

#[test]
fn append_rejects_the_whole_addition_if_unique_files_exceed_the_limit() {
    let mut batch = Batch::default();
    batch.skipped.push(("old.zip".into(), "old.zip".into()));
    let paths: Vec<_> = (0..MAX_DROP_FILES)
        .map(|i| PathBuf::from(format!("{i}.jar")))
        .collect();
    assert!(additional_paths(&batch, &paths).is_none());
    assert_eq!(additional_paths(&batch, &paths[1..]).unwrap(), &paths[1..]);
}
