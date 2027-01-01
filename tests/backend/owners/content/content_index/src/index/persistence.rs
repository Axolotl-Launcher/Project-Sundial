// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::time::Duration;

use super::*;

#[test]
fn cache_creates_wal_schema_and_recreates_unknown_versions() {
    let (root, index, _) = fixture();
    let path = DataDir::isolated(root.path()).unwrap();
    std::fs::create_dir_all(path.path(DataPath::ContentIndex).parent().unwrap()).unwrap();
    let connection = Connection::open(path.path(DataPath::ContentIndex)).unwrap();
    connection.execute_batch("CREATE TABLE extra(x); CREATE VIEW extra_view AS SELECT * FROM extra; PRAGMA user_version = 12;").unwrap();
    drop(connection);
    let connection = index.session().unwrap().connection;
    let mode: String = connection
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 8);
    let remaining: i64 = connection
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name LIKE 'extra%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(remaining, 0);
}
#[test]
fn unknown_version_rebuild_discards_hostile_schema_objects() {
    let (root, index, _) = fixture();
    let path = DataDir::isolated(root.path()).unwrap();
    let database = path.path(DataPath::ContentIndex);
    std::fs::create_dir_all(database.parent().unwrap()).unwrap();
    let connection = Connection::open(database).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE \"odd\"\"name\" (x);
         CREATE INDEX \"idx\"\"quoted\" ON \"odd\"\"name\"(x);
         CREATE VIEW \"view\"\"quoted\" AS SELECT x FROM \"odd\"\"name\";
         INSERT INTO \"odd\"\"name\" VALUES (1);
         PRAGMA user_version = 13;",
        )
        .unwrap();
    drop(connection);
    let session = index.session().unwrap();
    let connection = &session.connection;
    let objects: i64 = connection
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name LIKE '%quoted%' OR name = 'odd\"name'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(objects, 0);
    let leftovers: i64 = connection
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name IN ('meta', 'version', 'project_icon', 'update_check')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(leftovers, 4);
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 8);
    let tables: i64 = connection
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'reachable%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(tables, 9);
}
#[test]
fn version_five_rebuild_removes_unconfirmed_project_equivalences() {
    let (root, index, _) = fixture();
    let data = DataDir::isolated(root.path()).unwrap();
    let path = data.path(DataPath::ContentIndex);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let connection = Connection::open(path).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE meta(key TEXT, value INTEGER);
         INSERT INTO meta VALUES ('old', 1);
         CREATE TABLE project_equivalence (modrinth_ref TEXT, curseforge_ref TEXT);
         INSERT INTO project_equivalence VALUES ('modrinth:old', 'curseforge:42');
         PRAGMA user_version = 5;",
        )
        .unwrap();
    drop(connection);

    let connection = index.session().unwrap().connection;
    for table in ["meta", "version_dependency", "version_file"] {
        let count: i64 = connection
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0);
    }
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 8);
    let old_table: i64 = connection
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name = 'project_equivalence'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(old_table, 0);
}

#[test]
fn version_dependencies_are_replaced_and_collected_with_their_version() {
    let (_root, index, _) = fixture();
    let index = index.session().unwrap();
    let hash = hash('a');
    let mut record = version("installed", 10, hash.clone());
    record.dependencies = vec![
        Dependency {
            project: Some(ProjectRef::new(PLATFORM, "required")),
            version: None,
            kind: DependencyKind::Required,
        },
        Dependency {
            project: None,
            version: Some(VersionRef::new(PLATFORM, "pinned")),
            kind: DependencyKind::Optional,
        },
        Dependency {
            project: Some(ProjectRef::new(PLATFORM, "embedded")),
            version: None,
            kind: DependencyKind::Embedded,
        },
    ];
    let lookup = Lookup {
        sha1: hash.clone(),
        platform: PLATFORM,
        version: Some(record.reference.clone()),
    };
    let expected = || {
        index
            .describe(std::slice::from_ref(&hash), None)
            .unwrap()
            .remove(0)
            .installed
            .unwrap()
            .dependencies
    };
    index
        .store(std::slice::from_ref(&record), &[], &[lookup], &[])
        .unwrap();
    assert_eq!(expected(), record.dependencies);

    record.dependencies.drain(..2);
    let orphan = VersionRecord {
        reference: VersionRef::new(PLATFORM, "orphan"),
        ..record.clone()
    };
    index.store(&[record, orphan], &[], &[], &[]).unwrap();
    assert_eq!(expected().len(), 1);
    index.collect().unwrap();
    let connection = &index.connection;
    let count: i64 = connection
        .query_row("SELECT count(*) FROM version_dependency", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn malformed_database_reopens_and_accepts_writes() {
    let (root, index, _) = fixture();
    let data = DataDir::isolated(root.path()).unwrap();
    let path = data.path(DataPath::ContentIndex);
    drop(index.session().unwrap());
    std::fs::write(path, b"not sqlite").unwrap();
    let index = index.session().unwrap();
    let sha1 = hash('c');
    index.store_fingerprints(&[(sha1.clone(), 42)]).unwrap();
    assert_eq!(index.fingerprint(&sha1).unwrap(), Some(42));
}

#[test]
fn concurrent_writers_wait_for_the_same_database() {
    let (_root, index, _) = fixture();
    let mut connection = index.session().unwrap().connection;
    let write = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    let (started, receive) = std::sync::mpsc::channel();
    let other = index.clone();
    let writer = std::thread::spawn(move || {
        started.send(()).unwrap();
        other
            .session()
            .unwrap()
            .store_fingerprints(&[(hash('d'), 5)])
            .unwrap();
    });
    receive.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(!writer.is_finished());
    write.commit().unwrap();
    writer.join().unwrap();
    assert_eq!(
        index.session().unwrap().fingerprint(&hash('d')).unwrap(),
        Some(5)
    );
}
#[test]
fn every_connection_enforces_foreign_keys_busy_timeout_and_wal() {
    let (_root, index, _) = fixture();
    for session in [index.session().unwrap(), index.session().unwrap()] {
        let connection = &session.connection;
        let foreign_keys: i64 = connection
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .unwrap();
        assert_eq!(foreign_keys, 1);
        let busy_timeout: i64 = connection
            .pragma_query_value(None, "busy_timeout", |row| row.get(0))
            .unwrap();
        assert_eq!(busy_timeout, 5000);
        let journal: String = connection
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .unwrap();
        assert_eq!(journal, "wal");
    }
    let (_root, reopened, _) = fixture();
    drop(reopened.session().unwrap());
    let other = reopened.session().unwrap();
    let foreign_keys: i64 = other
        .connection
        .pragma_query_value(None, "foreign_keys", |row| row.get(0))
        .unwrap();
    assert_eq!(foreign_keys, 1);
}
#[test]
fn failed_collection_rolls_back_the_whole_transaction() {
    let (_root, index, _) = fixture();
    let session = index.session().unwrap();
    let (old, _, project, _) = add_content(&session);
    let icons = session.icons().to_path_buf();
    drop(session);
    if icons.exists() {
        std::fs::remove_dir_all(&icons).unwrap();
    }
    if let Some(parent) = icons.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&icons, b"not a directory").unwrap();
    let session = index.session().unwrap();
    let error = session.collect().unwrap_err();
    assert!(matches!(error, IndexError::Io(_)), "{error}");
    let connection = &session.connection;
    let files: i64 = connection
        .query_row(
            "SELECT count(*) FROM file WHERE sha1 = ?1",
            [old.as_str()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(files, 1);
    let collected: i64 = connection
        .query_row(
            "SELECT count(*) FROM meta WHERE key = 'collected_at'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(collected, 0);
    let projects: i64 = connection
        .query_row(
            "SELECT count(*) FROM project WHERE project_ref = ?1",
            [project.as_str()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(projects, 1);
}
fn stored_file_rows(
    session: &IndexSession<'_>,
    reference: &str,
    sha: &str,
) -> Vec<(Option<String>, Option<String>)> {
    session
        .connection
        .prepare("SELECT sha512, url FROM version_file WHERE version_ref = ?1 AND sha1 = ?2")
        .unwrap()
        .query_map(rusqlite::params![reference, sha], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}
fn collected_stamp(session: &IndexSession<'_>) -> i64 {
    session
        .connection
        .query_row(
            "SELECT value FROM meta WHERE key = 'collected_at'",
            [],
            |row| row.get(0),
        )
        .unwrap()
}
#[test]
fn stored_versions_upsert_files_and_refresh_the_collection_timestamp() {
    let (_root, index, _) = fixture();
    let session = index.session().unwrap();
    let sha = hash('e');
    let mut record = version("upsert", 10, sha.clone());
    record.files = vec![
        FileRecord {
            sha1: sha.clone(),
            sha512: Some("a".repeat(128)),
            url: Some("https://cdn.example.invalid/first.jar".into()),
        },
        FileRecord {
            sha1: sha.clone(),
            sha512: Some("b".repeat(128)),
            url: Some("https://cdn.example.invalid/second.jar".into()),
        },
    ];
    session.store(&[record.clone()], &[], &[], &[]).unwrap();
    let files = stored_file_rows(&session, record.reference.as_str(), sha.as_str());
    assert_eq!(
        files,
        [(
            Some("b".repeat(128)),
            Some("https://cdn.example.invalid/second.jar".into())
        )]
    );
    let sha2 = hash('f');
    record.files = vec![FileRecord {
        sha1: sha2,
        sha512: Some("c".repeat(128)),
        url: None,
    }];
    session.store(&[record.clone()], &[], &[], &[]).unwrap();
    let rows: i64 = session
        .connection
        .query_row(
            "SELECT count(*) FROM version_file WHERE version_ref = ?1",
            [record.reference.as_str()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(rows, 1);
    assert!(session.collect().unwrap());
    assert_eq!(collected_stamp(&session), NOW);
    drop(session);
    let session = index.session().unwrap();
    assert!(!session.collect().unwrap());
    assert_eq!(collected_stamp(&session), NOW);
}
