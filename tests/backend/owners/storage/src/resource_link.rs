// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::path::{Path, PathBuf};

use super::*;

struct Fixture {
    root: tempfile::TempDir,
    global: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let global = root.path().join("global").join(".axolotl").join("share");
        fs::create_dir_all(&global).unwrap();
        Self { root, global }
    }

    fn portable(&self, name: &str) -> PathBuf {
        let root = self.root.path().join(name);
        fs::create_dir_all(root.join(".axolotl").join("share")).unwrap();
        root
    }

    fn instance(&self) -> PathBuf {
        let directory = self.root.path().join("instance").join("mods");
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn linker(&self, portable: &[PathBuf]) -> ResourceLinker {
        ResourceLinker::new(
            ShareLinkPolicy::new(Some(self.global.clone()), portable.to_vec()),
            RunMode::Installed,
        )
    }

    fn write_hashed(&self, directory: &Path, name: &str, bytes: &[u8]) -> (PathBuf, String) {
        fs::create_dir_all(directory).unwrap();
        let path = directory.join(name);
        fs::write(&path, bytes).unwrap();
        let sha1 = link::sha1_file(&path).unwrap();
        (path, sha1)
    }
}

fn can_symlink() -> bool {
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("target");
    fs::write(&target, b"x").unwrap();
    link::create_symlink(&target, &root.path().join("link")).is_ok()
}

fn canonical(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap()
}

#[test]
fn managed_links_may_target_global_share_or_a_portable_root() {
    let fixture = Fixture::new();
    let portable = fixture.portable("pack");
    let (global_file, _) =
        fixture.write_hashed(&fixture.global.join("content"), "global.jar", b"global");
    let (portable_file, _) =
        fixture.write_hashed(&portable.join(".axolotl/share/mods"), "pack.jar", b"pack");
    let wild = fixture.root.path().join("outside.jar");
    fs::write(&wild, b"wild").unwrap();
    let policy = ShareLinkPolicy::new(Some(fixture.global.clone()), [portable]);

    if !can_symlink() {
        return;
    }
    let directory = fixture.instance();
    let global_link = directory.join("global.jar");
    let portable_link = directory.join("pack.jar");
    let wild_link = directory.join("wild.jar");
    link::create_symlink(&global_file, &global_link).unwrap();
    link::create_symlink(&portable_file, &portable_link).unwrap();
    link::create_symlink(&wild, &wild_link).unwrap();

    assert_eq!(policy.classify(&global_link).unwrap(), LinkKind::Managed);
    assert_eq!(policy.classify(&portable_link).unwrap(), LinkKind::Managed);
    assert_eq!(policy.classify(&wild_link).unwrap(), LinkKind::Wild);
    assert_eq!(policy.classify(&global_file).unwrap(), LinkKind::NotALink);
}

#[test]
fn a_managed_link_reports_target_metadata_and_a_wild_link_is_refused() {
    let fixture = Fixture::new();
    let (target, _) = fixture.write_hashed(&fixture.global, "target.jar", b"metadata");
    let wild = fixture.root.path().join("wild.jar");
    fs::write(&wild, b"wild").unwrap();
    if !can_symlink() {
        return;
    }
    let directory = fixture.instance();
    let managed = directory.join("managed.jar");
    let refused = directory.join("refused.jar");
    link::create_symlink(&target, &managed).unwrap();
    link::create_symlink(&wild, &refused).unwrap();
    let linker = fixture.linker(&[]);

    assert_eq!(
        linker.metadata(&managed).unwrap().unwrap().len(),
        b"metadata".len() as u64
    );
    assert_eq!(
        linker.metadata(&refused).unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );
    assert!(linker.unlink_managed(&managed).unwrap());
    assert!(!managed.exists());
    assert!(target.is_file());
}

#[test]
fn installed_placement_falls_back_to_a_hard_link_from_a_read_only_source() {
    let fixture = Fixture::new();
    let portable = fixture.portable("pack");
    let (source, sha1) = fixture.write_hashed(
        &portable.join(".axolotl/share/mods"),
        "mod.jar",
        b"mod bytes",
    );
    let mut permissions = fs::metadata(&source).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&source, permissions).unwrap();
    let destination = fixture.instance().join("mod.jar");
    let linker = fixture
        .linker(&[portable])
        .with_capabilities(LinkCapabilities {
            symlink: false,
            reflink: false,
            hardlink: true,
            same_volume: true,
        });

    assert_eq!(
        linker
            .place(&destination, &sha1, std::slice::from_ref(&source))
            .unwrap(),
        Placement::HardLink
    );
    assert_eq!(fs::read(&destination).unwrap(), b"mod bytes");
    assert!(same_file::is_same_file(&source, &destination).unwrap());
    assert!(fs::metadata(&destination).unwrap().permissions().readonly());
}

#[test]
fn a_read_only_hard_link_keeps_the_source_attributes() {
    let fixture = Fixture::new();
    let portable = fixture.portable("pack");
    let (source, sha1) = fixture.write_hashed(
        &portable.join(".axolotl/share/mods"),
        "mod.jar",
        b"read only",
    );
    let mut permissions = fs::metadata(&source).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&source, permissions).unwrap();
    let destination = fixture.instance().join("mod.jar");
    let linker = fixture
        .linker(&[portable])
        .with_capabilities(LinkCapabilities {
            symlink: false,
            reflink: false,
            hardlink: true,
            same_volume: true,
        });

    assert_eq!(
        linker
            .place(&destination, &sha1, std::slice::from_ref(&source))
            .unwrap(),
        Placement::HardLink
    );
    assert!(fs::metadata(&destination).unwrap().permissions().readonly());
    assert!(same_file::is_same_file(&source, &destination).unwrap());
}

#[test]
fn cross_volume_placement_lands_the_entity_in_global_share() {
    let fixture = Fixture::new();
    let portable = fixture.portable("pack");
    let (source, sha1) = fixture.write_hashed(
        &portable.join(".axolotl/share/mods"),
        "mod.jar",
        b"cross volume",
    );
    let destination = fixture.instance().join("mod.jar");
    let linker = fixture
        .linker(&[portable])
        .with_capabilities(LinkCapabilities {
            symlink: false,
            reflink: false,
            hardlink: false,
            same_volume: false,
        });

    assert_eq!(
        linker.place(&destination, &sha1, &[source]).unwrap(),
        Placement::SharedCopy
    );
    assert_eq!(fs::read(&destination).unwrap(), b"cross volume");
    let shared = fixture
        .global
        .join("content/sha1")
        .join(&sha1[..2])
        .join(&sha1);
    assert_eq!(fs::read(shared).unwrap(), b"cross volume");
}

#[test]
fn portable_placement_produces_an_independent_real_file() {
    let fixture = Fixture::new();
    let (source, sha1) = fixture.write_hashed(&fixture.global, "mod.jar", b"portable");
    let destination = fixture.instance().join("mod.jar");
    let policy = ShareLinkPolicy::new(Some(fixture.global), []);
    let linker = ResourceLinker::new(policy, RunMode::Portable);

    assert_eq!(
        linker
            .place(&destination, &sha1, std::slice::from_ref(&source))
            .unwrap(),
        Placement::PortableCopy
    );
    assert!(destination.is_file());
    assert!(!destination.is_symlink());
    assert!(!same_file::is_same_file(&source, &destination).unwrap());
    assert_eq!(fs::read(&destination).unwrap(), b"portable");
}

#[test]
fn a_moved_portable_package_relocates_a_broken_link() {
    let fixture = Fixture::new();
    let old = fixture.portable("old");
    let (old_file, sha1) =
        fixture.write_hashed(&old.join(".axolotl/share/mods"), "mod.jar", b"moved");
    if !can_symlink() {
        return;
    }
    let destination = fixture.instance().join("mod.jar");
    link::create_symlink(&old_file, &destination).unwrap();

    let new = fixture.portable("new");
    let new_file = new.join(".axolotl/share/mods/mod.jar");
    fs::create_dir_all(new_file.parent().unwrap()).unwrap();
    fs::rename(&old_file, &new_file).unwrap();
    fs::remove_dir_all(&old).unwrap();
    let linker = fixture.linker(std::slice::from_ref(&new));

    assert_eq!(
        linker.heal(&destination, Some(&sha1)).unwrap(),
        HealOutcome::Relocated
    );
    assert_eq!(fs::read(&destination).unwrap(), b"moved");
    assert_eq!(
        canonical(&fs::read_link(&destination).unwrap()),
        canonical(&new_file)
    );
}

#[test]
fn a_broken_link_relinks_to_another_local_copy() {
    let fixture = Fixture::new();
    let missing = fixture.portable("missing");
    let old_file = missing.join(".axolotl/share/mods/mod.jar");
    fs::create_dir_all(old_file.parent().unwrap()).unwrap();
    fs::write(&old_file, b"lateral").unwrap();
    let sha1 = link::sha1_file(&old_file).unwrap();
    if !can_symlink() {
        return;
    }
    let destination = fixture.instance().join("mod.jar");
    link::create_symlink(&old_file, &destination).unwrap();
    fs::remove_file(&old_file).unwrap();
    let (shared, _) = fixture.write_hashed(
        &fixture.global.join("content/sha1").join(&sha1[..2]),
        &sha1,
        b"lateral",
    );
    let linker = fixture.linker(&[missing]);

    assert_eq!(
        linker.heal(&destination, Some(&sha1)).unwrap(),
        HealOutcome::Relinked
    );
    assert_eq!(fs::read(&destination).unwrap(), b"lateral");
    assert_eq!(
        canonical(&fs::read_link(&destination).unwrap()),
        canonical(&shared)
    );
}

#[test]
fn a_broken_link_without_a_local_copy_stays_unresolved() {
    let fixture = Fixture::new();
    let portable = fixture.portable("pack");
    let target = portable.join(".axolotl/share/mods/mod.jar");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"gone").unwrap();
    let sha1 = link::sha1_file(&target).unwrap();
    if !can_symlink() {
        return;
    }
    let destination = fixture.instance().join("mod.jar");
    link::create_symlink(&target, &destination).unwrap();
    fs::remove_file(&target).unwrap();
    let linker = fixture.linker(&[portable]);

    assert_eq!(
        linker.heal(&destination, Some(&sha1)).unwrap(),
        HealOutcome::Unresolved
    );
    assert!(!linker.ensure_file(&destination, &sha1, None).unwrap());
}

#[test]
fn a_tree_repair_reports_relinked_and_unresolved_entries() {
    let fixture = Fixture::new();
    let portable = fixture.portable("pack");
    let (source, sha1) =
        fixture.write_hashed(&portable.join(".axolotl/share/mods"), "mod.jar", b"tree");
    let missing_root = fixture.portable("missing");
    let missing = missing_root.join(".axolotl/share/mods/missing.jar");
    fs::create_dir_all(missing.parent().unwrap()).unwrap();
    fs::write(&missing, b"missing").unwrap();
    let missing_sha1 = link::sha1_file(&missing).unwrap();
    if !can_symlink() {
        return;
    }
    let directory = fixture.instance();
    let relink = directory.join("mod.jar");
    let unresolved = directory.join("gone.jar");
    let unresolved_target = portable.join(".axolotl/share/mods/gone.jar");
    let wild = directory.join("wild.jar");
    link::create_symlink(&missing, &relink).unwrap();
    link::create_symlink(&unresolved_target, &unresolved).unwrap();
    link::create_symlink(&fixture.root.path().join("outside.jar"), &wild).unwrap();
    fs::remove_file(&missing).unwrap();
    let linker = fixture.linker(&[portable, missing_root]);
    let hashes = std::collections::BTreeMap::from([
        (relink.clone(), sha1),
        (unresolved.clone(), missing_sha1),
    ]);

    let summary = linker
        .heal_tree(&directory, |path| hashes.get(path).cloned())
        .unwrap();

    assert_eq!(summary.repaired, 1);
    assert_eq!(summary.unresolved, 1);
    assert_eq!(summary.wild, 1);
    assert_eq!(summary.missing, [unresolved]);
    assert_eq!(fs::read(&relink).unwrap(), b"tree");
    assert_eq!(
        canonical(&fs::read_link(&relink).unwrap()),
        canonical(&source)
    );
}

#[test]
fn portable_healing_never_creates_a_link_to_another_root() {
    let fixture = Fixture::new();
    let portable = fixture.portable("pack");
    let target = portable.join(".axolotl/share/mods/mod.jar");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"portable heal").unwrap();
    let sha1 = link::sha1_file(&target).unwrap();
    if !can_symlink() {
        return;
    }
    let destination = fixture.instance().join("mod.jar");
    link::create_symlink(&target, &destination).unwrap();
    fs::remove_file(&target).unwrap();
    let (copy, _) = fixture.write_hashed(&fixture.global, "copy.jar", b"portable heal");
    let policy = ShareLinkPolicy::new(Some(fixture.global), [portable]);
    let linker = ResourceLinker::new(policy, RunMode::Portable);

    assert_eq!(
        linker.heal(&destination, Some(&sha1)).unwrap(),
        HealOutcome::Relinked
    );
    assert!(destination.is_file());
    assert!(!destination.is_symlink());
    assert!(!same_file::is_same_file(&copy, &destination).unwrap());
    assert_eq!(fs::read(&destination).unwrap(), b"portable heal");
}

#[path = "repair_guards.rs"]
mod repair_guards;
