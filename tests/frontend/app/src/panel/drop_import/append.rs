// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Batch, MAX_DROP_FILES, PathBuf, additional_paths};

#[test]
fn append_ignores_existing_paths_and_keeps_each_new_file_once() {
    let mut batch = Batch::default();
    batch.add("old.zip".into(), None);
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
    batch.add("old.zip".into(), None);
    let paths: Vec<_> = (0..MAX_DROP_FILES)
        .map(|i| PathBuf::from(format!("{i}.jar")))
        .collect();
    assert!(additional_paths(&batch, &paths).is_none());
    assert_eq!(additional_paths(&batch, &paths[1..]).unwrap(), &paths[1..]);
}

#[test]
fn standalone_drops_appear_as_skipped_when_appended_one_at_a_time() {
    use super::SingleDrop;
    use axlauncher_core::desktop::{bootstrap::modpack_client, events::DesktopLifecycle};
    use futures::executor::block_on;

    let lifecycle = DesktopLifecycle::start().unwrap();
    let client = modpack_client(&lifecycle.events());
    let scratch = crate::test_tempfile::tempdir().unwrap();
    let folder = scratch.path().to_owned();
    let link = folder.join("login.url");
    std::fs::write(
        &link,
        "[InternetShortcut]\nURL=https://littleskin.cn/api/yggdrasil\n",
    )
    .unwrap();
    assert!(matches!(
        block_on(Batch::inspect(vec![folder.clone()], client.clone())),
        Err(SingleDrop::Launcher(_))
    ));
    assert!(matches!(
        block_on(Batch::inspect(vec![link.clone()], client.clone())),
        Err(SingleDrop::Login(_))
    ));
    for path in [folder, link] {
        let extra = block_on(Batch::additions(vec![path.clone()], client.clone()));
        assert_eq!(extra.skipped.len(), 1);
        assert_eq!(extra.skipped[0].source, path);
        assert_eq!(extra.skipped[0].reason, "drop.separate");
    }
}
