// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    collections::{HashMap, hash_map::Entry},
    io::{self, Read},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axlauncher_domain::content::ProjectRef;
use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};
use xz2::read::XzDecoder;

use super::{NameIndex, Row};

struct IndexCache {
    index: Arc<NameIndex>,
    idle_since: Option<Instant>,
}

static INDEX: Mutex<Option<IndexCache>> = Mutex::new(None);
const CHECK_INTERVAL: Duration = Duration::from_secs(5);
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
pub enum NameIndexError {
    #[error("content names cache lock is poisoned")]
    Lock,
    #[error(transparent)]
    Cache(#[from] io::Error),
    #[error("processed content names database is invalid: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("unsupported content names database schema version {0}")]
    Schema(u32),
    #[error("processed content names database contains invalid references")]
    InvalidData,
}

/// The bundled index is decoded on the first lookup and shared by all data roots.
pub fn embedded() -> Result<Arc<NameIndex>, NameIndexError> {
    let mut cache = INDEX.lock().map_err(|_| NameIndexError::Lock)?;
    if let Some(cache) = cache.as_mut() {
        cache.idle_since = None;
        return Ok(cache.index.clone());
    }
    let index = Arc::new(load_embedded()?);
    match std::thread::Builder::new()
        .name("content-names-idle".into())
        .spawn(release_when_idle)
    {
        Ok(_) => {
            *cache = Some(IndexCache {
                index: index.clone(),
                idle_since: None,
            })
        }
        Err(error) => tracing::warn!(%error, "Using the names index without caching"),
    }
    Ok(index)
}

fn release_when_idle() {
    loop {
        std::thread::sleep(CHECK_INTERVAL);
        match expire(Instant::now()) {
            Ok(false) => continue,
            Ok(true) => return,
            Err(error) => {
                tracing::warn!(%error, "Could not release the names index");
                return;
            }
        }
    }
}

pub(super) fn expire(now: Instant) -> Result<bool, NameIndexError> {
    let mut slot = INDEX.lock().map_err(|_| NameIndexError::Lock)?;
    let Some(cache) = slot.as_mut() else {
        return Ok(true);
    };
    if Arc::strong_count(&cache.index) > 1 {
        cache.idle_since = None;
        return Ok(false);
    }
    if now.duration_since(*cache.idle_since.get_or_insert(now)) < IDLE_TIMEOUT {
        return Ok(false);
    }
    let expired = slot.take();
    drop(slot);
    drop(expired);
    Ok(true)
}

impl NameIndex {
    /// Opens a processed names database with read-only SQLite access.
    pub fn open(path: &Path) -> Result<Self, NameIndexError> {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Self::from_connection(&connection)
    }

    fn from_connection(connection: &Connection) -> Result<Self, NameIndexError> {
        let version: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version != 2 {
            return Err(NameIndexError::Schema(version));
        }
        let mut index = Self::default();
        index.load_rows(connection)?;
        let mut pairs = connection
            .prepare("SELECT modrinth_ref, curseforge_ref FROM project_pair ORDER BY 1")?;
        let rows = pairs.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (modern, forge) = row?;
            let modern = ProjectRef::parse(&modern).ok_or(NameIndexError::InvalidData)?;
            let forge = ProjectRef::parse(&forge).ok_or(NameIndexError::InvalidData)?;
            index.add_pair(modern, forge)?;
        }
        Ok(index)
    }

    fn load_rows(&mut self, connection: &Connection) -> Result<(), NameIndexError> {
        let mut names = connection.prepare(
            "SELECT project.reference, name.id, name.zh, name.en, name.abbreviations,
             COALESCE((SELECT group_concat(tag.value, '|') FROM tag WHERE tag.name_id = name.id), '')
             FROM project JOIN name ON name.id = project.name_id ORDER BY project.reference",
        )?;
        let mut by_id = HashMap::new();
        let mut rows = names.query([])?;
        while let Some(row) = rows.next()? {
            let reference = row.get::<_, String>(0)?;
            let project = ProjectRef::parse(&reference).ok_or(NameIndexError::InvalidData)?;
            let name = match by_id.entry(row.get::<_, i64>(1)?) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(self.read_name(row)?),
            };
            self.add_row(project, Arc::clone(name));
        }
        Ok(())
    }

    fn read_name(&mut self, row: &rusqlite::Row<'_>) -> Result<Arc<Row>, NameIndexError> {
        let name = Row::new(
            row.get(2)?,
            row.get(3)?,
            &row.get::<_, String>(4)?,
            &row.get::<_, String>(5)?,
        );
        self.terms.extend(name.terms().cloned());
        Ok(Arc::new(name))
    }
}

/// Reads the bundled SQLite image directly into a read-only in-memory connection.
pub(super) fn load_embedded() -> Result<NameIndex, NameIndexError> {
    let compressed = include_bytes!(env!("CONTENT_NAMES_ARCHIVE"));
    let mut bytes = Vec::new();
    XzDecoder::new(compressed.as_slice()).read_to_end(&mut bytes)?;
    if hex::encode(Sha256::digest(&bytes)) != env!("CONTENT_NAMES_VERSION") {
        return Err(NameIndexError::InvalidData);
    }
    let mut connection = Connection::open_in_memory()?;
    connection.deserialize_read_exact(rusqlite::MAIN_DB, bytes.as_slice(), bytes.len(), true)?;
    NameIndex::from_connection(&connection)
}
