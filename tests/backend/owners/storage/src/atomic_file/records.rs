// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::AccountPaths;

#[test]
fn each_history_moves_once_and_an_existing_destination_wins() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let old = root.path().join("settings");
    fs::create_dir(&old)?;
    for (kind, name) in [
        (Document::BannerDesigner, "banner-designer.json"),
        (Document::RecipeGenerator, "recipe-generator.json"),
        (Document::Schematics, "schematics.json"),
        (Document::SeedMap, "seed-map.json"),
    ] {
        let source = old.join(name);
        let target = root.path().join("data").join(name);
        fs::write(&source, b"original")?;
        drop(lock_history(&data, kind)?);
        assert!(!source.exists());
        assert_eq!(fs::read(&target)?, b"original");
        fs::write(&source, b"stale")?;
        drop(lock_history(&data, kind)?);
        assert_eq!(fs::read(&target)?, b"original");
        assert_eq!(fs::read(&source)?, b"stale");
    }
    assert!(lock_history(&data, Document::Locations).is_err());
    Ok(())
}

#[test]
fn account_move_resumes_before_publishing_the_document_and_preserves_other_roots() -> io::Result<()>
{
    let root = tempfile::tempdir()?;
    let home = root.path().join("user");
    let active = root.path().join("portable");
    let data = DataDir::isolated(&active)?.with_account_home(home.clone())?;
    let accounts = AccountPaths::for_data(&data)?;
    let old = home.join("settings");
    let records = home.join("data");
    fs::create_dir_all(&old)?;
    fs::create_dir_all(&records)?;
    fs::write(old.join("accounts.json"), b"original")?;
    fs::write(old.join("accounts.recovery.json"), b"pending")?;
    fs::write(old.join("accounts.pre-v5.json"), b"backup")?;
    fs::write(records.join("accounts.recovery.json"), b"conflict")?;
    assert!(accounts.lock().is_err());
    assert_eq!(fs::read(old.join("accounts.json"))?, b"original");
    assert_eq!(fs::read(records.join("accounts.pre-v5.json"))?, b"backup");
    assert_eq!(fs::read(accounts.journal())?, b"conflict");
    fs::remove_file(accounts.journal())?;
    drop(accounts.lock()?);
    assert_eq!(accounts.document(), records.join("accounts.json"));
    assert_eq!(fs::read(accounts.document())?, b"original");
    assert_eq!(fs::read(accounts.journal())?, b"pending");
    assert!(records.join("accounts.lock").is_file());
    assert!(!old.join("accounts.json").exists());
    assert!(!active.join("data").exists());
    fs::write(old.join("accounts.json"), b"stale")?;
    drop(accounts.lock()?);
    assert_eq!(fs::read(accounts.document())?, b"original");
    assert_eq!(fs::read(old.join("accounts.json"))?, b"stale");
    Ok(())
}

#[test]
fn invalid_record_paths_leave_original_data_in_place() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let old = root.path().join("settings");
    fs::create_dir_all(old.join("seed-map.json"))?;
    assert!(lock_history(&data, Document::SeedMap).is_err());
    assert!(old.join("seed-map.json").is_dir());
    let accounts = AccountPaths::for_data(&data)?;
    fs::write(old.join("accounts.json"), b"original")?;
    fs::create_dir(accounts.document())?;
    assert!(accounts.lock().is_err());
    assert_eq!(fs::read(old.join("accounts.json"))?, b"original");
    Ok(())
}
