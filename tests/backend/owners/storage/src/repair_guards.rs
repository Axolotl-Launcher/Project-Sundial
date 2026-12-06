// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn an_unrelated_dangling_share_shaped_link_stays_wild() {
    let fixture = Fixture::new();
    let portable = fixture.portable("pack");
    let outside = fixture.root.path().join("outside");
    let target = outside.join(".axolotl/share/mods/mod.jar");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"unrelated").unwrap();
    let sha1 = link::sha1_file(&target).unwrap();
    if !can_symlink() {
        return;
    }
    let destination = fixture.instance().join("mod.jar");
    link::create_symlink(&target, &destination).unwrap();
    fs::remove_file(&target).unwrap();
    let (copy, _) = fixture.write_hashed(
        &portable.join(".axolotl/share/mods"),
        "mod.jar",
        b"other bytes",
    );
    let linker = fixture.linker(&[portable]);

    assert_eq!(
        linker.heal(&destination, Some(&sha1)).unwrap(),
        HealOutcome::Wild
    );
    assert!(copy.is_file());
}

#[test]
fn a_hashless_broken_link_is_not_marked_repaired() {
    let fixture = Fixture::new();
    let portable = fixture.portable("pack");
    let target = portable.join(".axolotl/share/mods/mod.jar");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"hashless").unwrap();
    if !can_symlink() {
        return;
    }
    let destination = fixture.instance().join("mod.jar");
    link::create_symlink(&target, &destination).unwrap();
    fs::remove_file(&target).unwrap();
    let linker = fixture.linker(&[portable]);

    assert_eq!(
        linker.heal(&destination, None).unwrap(),
        HealOutcome::Unresolved
    );
}

#[test]
fn a_symlinked_repair_candidate_is_not_reused() {
    let fixture = Fixture::new();
    let portable = fixture.portable("pack");
    let share = portable.join(".axolotl/share/mods");
    let (outside, sha1) =
        fixture.write_hashed(&fixture.root.path().join("outside"), "mod.jar", b"x");
    let candidate = share.join("mod.jar");
    fs::create_dir_all(&share).unwrap();
    if !can_symlink() {
        return;
    }
    link::create_symlink(&outside, &candidate).unwrap();
    let destination = fixture.instance().join("mod.jar");
    let linker = fixture.linker(&[portable]);

    assert!(!linker.restore_known(&destination, &sha1, None).unwrap());
}

#[test]
fn a_corrupt_shared_object_is_replaced_from_a_verified_source() {
    let fixture = Fixture::new();
    let (source, sha1) =
        fixture.write_hashed(&fixture.root.path().join("copy"), "mod.jar", b"good");
    let prefix = &sha1[..2];
    let shared = fixture.global.join("content/sha1").join(prefix).join(&sha1);
    fs::create_dir_all(shared.parent().unwrap()).unwrap();
    fs::write(&shared, b"corrupt").unwrap();
    let destination = fixture.root.path().join("global-destination.jar");
    let linker = fixture.linker(&[]).with_capabilities(LinkCapabilities {
        symlink: false,
        reflink: false,
        hardlink: false,
        same_volume: false,
    });

    assert_eq!(
        linker
            .place(&destination, &sha1, std::slice::from_ref(&source))
            .unwrap(),
        Placement::SharedCopy
    );
    assert_eq!(fs::read(&shared).unwrap(), b"good");
    assert_eq!(fs::read(&destination).unwrap(), b"good");
}
