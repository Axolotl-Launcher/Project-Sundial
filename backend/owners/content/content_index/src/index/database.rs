// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, LazyLock, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use axlauncher_storage::remove_database_files;
use rusqlite::{Connection, ErrorCode, OpenFlags};

use super::{IndexError, schema};

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
static INITIALIZATIONS: LazyLock<Mutex<HashMap<PathBuf, Arc<Initialization>>>> =
    LazyLock::new(Mutex::default);

#[derive(Default)]
struct Initialization {
    verified: AtomicBool,
    exclusive: Mutex<()>,
}

#[derive(Clone)]
pub(super) struct Database {
    path: PathBuf,
    initialization: Arc<Initialization>,
}

impl Database {
    pub(super) fn new(path: &Path) -> Self {
        let mut paths = INITIALIZATIONS.lock().expect("content index paths");
        Self {
            path: path.to_owned(),
            initialization: paths.entry(path.to_owned()).or_default().clone(),
        }
    }

    pub(super) fn connect(&self) -> Result<Connection, IndexError> {
        if let Some(connection) = self.open_verified()? {
            return Ok(connection);
        }
        self.initialize()
    }

    fn open_verified(&self) -> Result<Option<Connection>, IndexError> {
        if !self.initialization.verified.load(Ordering::Acquire) {
            return Ok(None);
        }
        match self.open_existing() {
            Ok(connection) => Ok(Some(connection)),
            Err(error) if corrupt(&error) || self.missing(&error)? => Ok(None),
            Err(error) => Err(IndexError::Unavailable(error)),
        }
    }

    fn open_existing(&self) -> rusqlite::Result<Connection> {
        let flags = OpenFlags::default() & !OpenFlags::SQLITE_OPEN_CREATE;
        configure(Connection::open_with_flags(&self.path, flags)?)
    }

    fn missing(&self, error: &rusqlite::Error) -> Result<bool, IndexError> {
        Ok(error.sqlite_error_code() == Some(ErrorCode::CannotOpen) && !self.path.try_exists()?)
    }

    fn initialize(&self) -> Result<Connection, IndexError> {
        let _guard = self
            .initialization
            .exclusive
            .lock()
            .expect("content index initialization");
        if let Some(connection) = self.open_verified()? {
            return Ok(connection);
        }
        self.initialization.verified.store(false, Ordering::Release);
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let connection = match self.open_initialized() {
            Ok(Some(connection)) => Ok(connection),
            Ok(None) => self.rebuild(),
            Err(error) if corrupt(&error) => self.rebuild(),
            Err(error) => Err(IndexError::Unavailable(error)),
        }?;
        self.initialization.verified.store(true, Ordering::Release);
        Ok(connection)
    }

    fn rebuild(&self) -> Result<Connection, IndexError> {
        remove_database_files(&self.path)?;
        match self.open_initialized() {
            Ok(Some(connection)) => Ok(connection),
            Ok(None) => Err(IndexError::Unavailable(rusqlite::Error::InvalidQuery)),
            Err(error) => Err(IndexError::Unavailable(error)),
        }
    }

    fn open_initialized(&self) -> rusqlite::Result<Option<Connection>> {
        let connection = Connection::open(&self.path)?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        let connection = match schema::prepare(connection)? {
            schema::Prepared::Ready(connection) => connection,
            schema::Prepared::Rebuild => return Ok(None),
        };
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        Ok(Some(connection))
    }
}
fn configure(connection: Connection) -> rusqlite::Result<Connection> {
    connection.busy_timeout(BUSY_TIMEOUT)?;
    connection.pragma_update(None, "foreign_keys", "ON")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(connection)
}
fn corrupt(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    )
}
