// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn unreadable_cached_icon_is_preserved_and_retried() {
    let directory = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(directory.path()).unwrap();
    let index = ContentIndex::new(&data);
    let index = index.session().unwrap();
    let project = ProjectRef::new(Platform::Modrinth, "unreadable-icon");
    let projects = std::slice::from_ref(&project);
    index
        .store_icon(&project, URL, PreparedIcon::from_bytes(PNG.to_vec()))
        .unwrap();
    let path = index
        .project_icons(projects)
        .unwrap()
        .remove(&project)
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(
        index
            .icon_needs(&[(project.clone(), URL.into())])
            .unwrap()
            .contains(&project)
    );
    assert!(path.is_dir());
    assert_eq!(icon_rows(&index, &project), 1);
    std::fs::remove_dir(&path).unwrap();
    std::fs::write(&path, PNG).unwrap();
    assert!(
        !index
            .icon_needs(&[(project.clone(), URL.into())])
            .unwrap()
            .contains(&project)
    );
    assert!(
        index
            .project_icons(projects)
            .unwrap()
            .contains_key(&project)
    );
}

#[test]
fn stale_cleanup_does_not_remove_a_newer_icon() {
    struct FixedClock;
    impl crate::Clock for FixedClock {
        fn now(&self) -> i64 {
            100
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(directory.path()).unwrap();
    let index = ContentIndex::with_clock(
        &data,
        std::sync::Arc::new(FixedClock),
        fastrand::Rng::with_seed(7),
    );
    let index = index.session().unwrap();
    let project = ProjectRef::new(Platform::Modrinth, "fresh-icon");
    let projects = std::slice::from_ref(&project);
    index
        .store_icon(
            &project,
            URL,
            PreparedIcon::from_bytes(b"\x89PNG\r\n\x1a\nold".to_vec()),
        )
        .unwrap();
    let path = index
        .project_icons(projects)
        .unwrap()
        .remove(&project)
        .unwrap();
    index
        .store_icon(&project, URL, PreparedIcon::from_bytes(PNG.to_vec()))
        .unwrap();
    let stale = InvalidIcon {
        project: project.clone(),
        format: IconFormat::Png,
        source_url: URL.into(),
        generation: 1,
    };
    index.discard_icons(vec![stale]);
    assert!(path.exists());
    assert_eq!(icon_rows(&index, &project), 1);
    assert_eq!(std::fs::read(&path).unwrap(), PNG);
    assert!(
        !index
            .icon_needs(&[(project.clone(), URL.into())])
            .unwrap()
            .contains(&project)
    );
}

#[test]
fn failed_cleanup_keeps_valid_icons_available() {
    let directory = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(directory.path()).unwrap();
    let index = ContentIndex::new(&data);
    let index = index.session().unwrap();
    let good = ProjectRef::new(Platform::Modrinth, "good-icon");
    let bad = ProjectRef::new(Platform::Modrinth, "bad-icon");
    index
        .store_icon(&good, URL, PreparedIcon::from_bytes(PNG.to_vec()))
        .unwrap();
    index
        .store_icon(&bad, URL, PreparedIcon::from_bytes(PNG.to_vec()))
        .unwrap();
    let bad_path = index
        .project_icons(std::slice::from_ref(&bad))
        .unwrap()
        .remove(&bad)
        .unwrap();
    std::fs::write(&bad_path, b"not an image").unwrap();
    index
        .connection
        .execute_batch(
            "CREATE TRIGGER block_icon_delete BEFORE DELETE ON project_icon \
             BEGIN SELECT RAISE(ABORT, 'blocked'); END;",
        )
        .unwrap();
    let needed = index
        .icon_needs(&[(good.clone(), URL.into()), (bad.clone(), URL.into())])
        .unwrap();
    assert!(!needed.contains(&good));
    assert!(needed.contains(&bad));
    assert_eq!(icon_rows(&index, &bad), 1);
    assert!(bad_path.exists());
    assert!(
        index
            .project_icons(std::slice::from_ref(&good))
            .unwrap()
            .contains_key(&good)
    );
}

#[test]
fn corrupt_cached_icons_are_discarded_before_reuse() {
    let directory = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(directory.path()).unwrap();
    let index = ContentIndex::new(&data);
    let index = index.session().unwrap();
    let project = ProjectRef::new(Platform::Modrinth, "corrupt-icon");
    let projects = std::slice::from_ref(&project);
    index
        .store_icon(&project, URL, PreparedIcon::from_bytes(PNG.to_vec()))
        .unwrap();
    let path = index
        .project_icons(projects)
        .unwrap()
        .remove(&project)
        .unwrap();
    std::fs::write(&path, b"<svg/>").unwrap();
    assert!(
        index
            .project_icons(projects)
            .unwrap()
            .contains_key(&project)
    );
    assert_eq!(icon_rows(&index, &project), 1);
    assert!(path.exists());
    assert!(
        index
            .icon_needs(&[(project.clone(), URL.into())])
            .unwrap()
            .contains(&project)
    );
    assert!(!path.exists());
    assert_eq!(icon_rows(&index, &project), 0);
    assert!(index.project_icons(projects).unwrap().is_empty());
    index
        .store_icon(&project, URL, PreparedIcon::from_bytes(PNG.to_vec()))
        .unwrap();
    let replacement = index
        .project_icons(projects)
        .unwrap()
        .remove(&project)
        .unwrap();
    std::fs::write(&replacement, &PNG[..8]).unwrap();
    assert!(
        index
            .icon_needs(&[(project.clone(), URL.into())])
            .unwrap()
            .contains(&project)
    );
    assert!(!replacement.exists());
    assert_eq!(icon_rows(&index, &project), 0);
}

fn icon_rows(index: &IndexSession<'_>, project: &ProjectRef) -> i64 {
    index
        .connection
        .query_row(
            "SELECT COUNT(*) FROM project_icon WHERE project_ref = ?1",
            [project.as_str()],
            |row| row.get(0),
        )
        .unwrap()
}
