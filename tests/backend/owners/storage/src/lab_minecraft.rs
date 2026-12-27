use super::*;
use std::fs;

#[test]
fn warm_cache_reuses_the_verified_bundle() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let first = cached_lab_minecraft(&data)?;
    let expected = data
        .path(DataPath::Cache)
        .join(CACHE_DIRECTORY)
        .join(minecraft::archive_digest_hex());
    assert_eq!(first.root(), expected);
    minecraft::verify(first.root())?;
    let second = cached_lab_minecraft(&data)?;
    assert_eq!(second.root(), expected);
    assert_eq!(
        fs::read_dir(data.path(DataPath::Cache).join(CACHE_DIRECTORY))?
            .filter_map(Result::ok)
            .count(),
        1
    );
    Ok(())
}

#[test]
fn a_missing_or_modified_file_is_rebuilt_before_use() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let bundle = cached_lab_minecraft(&data)?;
    let potions = bundle.root().join("vanilla/potions.json");
    let original = fs::read(&potions)?;
    fs::remove_file(&potions)?;
    let rebuilt = cached_lab_minecraft(&data)?;
    assert_eq!(rebuilt.root(), bundle.root());
    assert_eq!(fs::read(&potions)?, original);

    fs::write(&potions, b"[]")?;
    let rebuilt = cached_lab_minecraft(&data)?;
    assert_eq!(fs::read(&potions)?, original);
    minecraft::verify(rebuilt.root())?;
    Ok(())
}

#[test]
fn a_blocked_cache_falls_back_to_removable_scratch() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let cache = data.path(DataPath::Cache);
    fs::create_dir_all(cache)?;
    let blocked = cache.join(CACHE_DIRECTORY);
    fs::write(&blocked, b"unrelated")?;
    let scratch_root = {
        let bundle = cached_lab_minecraft(&data)?;
        assert_ne!(bundle.root(), blocked.as_path());
        minecraft::verify(bundle.root())?;
        bundle.root().to_path_buf()
    };
    assert_eq!(fs::read(&blocked)?, b"unrelated");
    assert!(!scratch_root.exists());
    Ok(())
}

#[test]
fn a_non_directory_cache_entry_is_left_intact() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let entry = data
        .path(DataPath::Cache)
        .join(CACHE_DIRECTORY)
        .join(minecraft::archive_digest_hex());
    fs::create_dir_all(entry.parent().expect("cache parent"))?;
    fs::write(&entry, b"unrelated")?;
    let bundle = cached_lab_minecraft(&data)?;
    assert_ne!(bundle.root(), entry.as_path());
    minecraft::verify(bundle.root())?;
    assert_eq!(fs::read(entry)?, b"unrelated");
    Ok(())
}
