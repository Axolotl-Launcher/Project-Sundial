// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{fs::File, future::Future, path::Path};

use super::RuntimeError;

pub trait RuntimeLock {
    type Guard;

    fn release(&self, guard: Self::Guard) -> Result<(), RuntimeError> {
        drop(guard);
        Ok(())
    }

    fn hold(&self, directory: &Path) -> impl Future<Output = Result<Self::Guard, RuntimeError>>;
}

pub struct LocalRuntimeLock;

impl RuntimeLock for LocalRuntimeLock {
    type Guard = File;

    async fn hold(&self, directory: &Path) -> Result<Self::Guard, RuntimeError> {
        lock_runtime(directory)
            .await
            .map_err(|source| RuntimeError::Write {
                path: directory.to_owned(),
                source,
            })
    }
}

const LOCK_RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(100);

pub async fn lock_runtime(directory: &Path) -> std::io::Result<File> {
    loop {
        match axlauncher_storage::DirectoryDocument::RuntimeReceipt
            .lock(directory)
            .map_err(std::io::Error::from)
        {
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                tokio::time::sleep(LOCK_RETRY_DELAY).await;
            }
            result => return result,
        }
    }
}
