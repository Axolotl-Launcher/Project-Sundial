use super::*;
use axlauncher_lab_minecraft::LATEST_JAVA_VERSION;
use axlauncher_storage::DataDir;

fn data_root(directory: &tempfile::TempDir) -> Result<DataRoot, String> {
    DataDir::isolated(directory.path())
        .map(Into::into)
        .map_err(|error| error.to_string())
}

#[test]
fn bundle_is_reused_per_data_root_and_separate_across_roots() -> Result<(), String> {
    let first_dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    let root = data_root(&first_dir)?;
    let first = bundle(&root)?;
    let second = bundle(&root)?;
    assert!(Arc::ptr_eq(&first, &second));
    let items = first
        .resources()
        .items(LATEST_JAVA_VERSION)
        .map_err(|error| error.to_string())?;
    assert!(items.iter().any(|item| item.id == "minecraft:dirt"));

    let other_dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    let other = bundle(&data_root(&other_dir)?)?;
    assert!(!Arc::ptr_eq(&first, &other));
    Ok(())
}
