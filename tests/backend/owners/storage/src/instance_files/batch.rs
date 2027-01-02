// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn schematic_batch_rolls_back_earlier_files_on_late_collision() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path();
    let source = folder.join("source");
    fs::write(&source, b"data").unwrap();
    let mut batch = FileBatch::new(folder).unwrap();
    for name in ["one.schem", "two.schem", "three.schem"] {
        batch
            .stage(Path::new(name), &mut fs::File::open(&source).unwrap(), 4)
            .unwrap();
    }
    fs::write(folder.join("two.schem"), b"other").unwrap();
    assert!(batch.publish().is_err());
    assert_eq!(fs::read(folder.join("two.schem")).unwrap(), b"other");
    assert_eq!(fs::read(source).unwrap(), b"data");
    assert_eq!(fs::read_dir(folder).unwrap().count(), 2);
}

#[test]
fn schematic_rollback_leaves_a_replacement_alone() {
    let temp = tempfile::tempdir().unwrap();
    let directory = DiagnosticDirectory::open(temp.path()).unwrap();
    let original = temp.path().join("original");
    let replacement = temp.path().join("tower.nbt");
    fs::write(&original, b"one").unwrap();
    fs::write(&replacement, b"two").unwrap();
    let handle = fs::File::open(original).unwrap();
    assert!(undo(&directory, &replacement, handle).is_err());
    assert_eq!(fs::read(replacement).unwrap(), b"two");
}
