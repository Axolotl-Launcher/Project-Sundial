// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::data::DataRoot;

// Minimal Sponge v2 compound with a single stone block.
const STONE: &[u8] = b"\x0a\0\0\
    \x03\0\x07Version\0\0\0\x02\
    \x03\0\x0bDataVersion\0\0\x0e\x74\
    \x02\0\x05Width\0\x01\x02\0\x06Height\0\x01\x02\0\x06Length\0\x01\
    \x0a\0\x07Palette\x03\0\x0fminecraft:stone\0\0\0\0\0\
    \x07\0\x09BlockData\0\0\0\x01\0\0";

#[test]
fn workshop_round_trips_files_and_records_history() {
    let folder = tempfile::tempdir().unwrap();
    let data = DataRoot(axlauncher_storage::DataDir::isolated(folder.path()).unwrap());
    let source = folder.path().join("stone.schem");
    let cancel = AtomicBool::new(false);
    files::save(&source, STONE).unwrap();
    let doc = open(&source, &cancel).unwrap();
    assert_eq!(doc.metadata().file, "stone.schem");
    assert_eq!(doc.metadata().source_path, source.to_string_lossy());
    assert_eq!(doc.metadata().block_count, 1);
    for litematic in [true, false] {
        let path = folder.path().join(if litematic {
            "out.litematic"
        } else {
            "out.schem"
        });
        files::save(&path, &export(&doc, litematic).unwrap()).unwrap();
        let reopened = open(&path, &cancel).unwrap();
        assert_eq!(reopened.materials()[0].name, "minecraft:stone");
        if litematic {
            assert_eq!(reopened.metadata().author, Some(crate::BRAND_NAME));
        } else {
            assert_eq!(reopened.metadata().format_version, 3);
        }
    }
    files::recent(&data, Some(files::Change::Visit(source.clone()))).unwrap();
    assert_eq!(files::recent(&data, None).unwrap(), [source]);
}

#[test]
fn cancellation_precedes_opening_a_missing_source() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("missing.schem");
    assert_eq!(
        open(&path, &AtomicBool::new(true)).err().as_deref(),
        Some("Schematic preview request was cancelled")
    );
}
