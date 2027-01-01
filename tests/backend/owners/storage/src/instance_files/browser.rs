// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::fs;

fn selected<'a>(root: &'a Path, relative: &'a Path) -> Entry<'a> {
    let metadata = root.join(relative).metadata().unwrap();
    Entry::open(
        root,
        relative,
        metadata.is_file().then_some(metadata.len()),
        metadata.modified().unwrap(),
    )
    .unwrap()
}

#[test]
fn changed_source_is_not_published_and_staging_is_cleaned_up() {
    let root = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let name = Path::new("notes.txt");
    let file = root.path().join(name);
    for replacement in ["x", "two"] {
        fs::write(&file, "one").unwrap();
        let entry = selected(root.path(), name);
        fs::write(&file, replacement).unwrap();
        File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(entry.modified - std::time::Duration::from_secs(60))
            .unwrap();
        assert!(
            entry
                .copy_to(destination.path(), &destination.path().join(name))
                .is_err()
        );
        assert_eq!(fs::read_dir(destination.path()).unwrap().count(), 0);
    }
}

#[test]
fn recycle_requires_the_original_entry_even_when_stamps_match() {
    let root = tempfile::tempdir().unwrap();
    let name = Path::new("notes.txt");
    let file = root.path().join(name);
    fs::write(&file, "one").unwrap();
    let entry = selected(root.path(), name);
    fs::rename(&file, root.path().join("old")).unwrap();
    fs::write(&file, "two").unwrap();
    File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(entry.modified)
        .unwrap();
    assert!(
        entry
            .recycle_with(|_| panic!("replacement sent to trash"))
            .is_err()
    );
    selected(root.path(), name)
        .recycle_with(|path| {
            assert_eq!(path, file);
            Ok(())
        })
        .unwrap();
}

#[cfg(unix)]
#[test]
fn changed_parent_cannot_redirect_a_folder_copy_or_recycle() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("instance");
    let other = temp.path().join("other");
    let parent = root.join("saves");
    let name = Path::new("saves/world");
    fs::create_dir_all(root.join(name)).unwrap();
    fs::create_dir_all(other.join("world")).unwrap();
    fs::write(root.join(name).join("data"), "selected").unwrap();
    fs::write(other.join("world/data"), "unrelated").unwrap();
    let copy = selected(&root, name);
    let recycle = selected(&root, name);
    fs::rename(&parent, root.join("original")).unwrap();
    std::os::unix::fs::symlink(&other, &parent).unwrap();
    let dest = temp.path().join("copy");
    copy.copy_to(temp.path(), &dest).unwrap();
    assert_eq!(fs::read_to_string(dest.join("data")).unwrap(), "selected");
    assert!(
        recycle
            .recycle_with(|_| panic!("redirected path sent to trash"))
            .is_err()
    );
}
