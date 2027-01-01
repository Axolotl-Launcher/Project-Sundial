// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::time::Instant;

use axlauncher_ui::{BackgroundExecutor, SharedUri};

use super::{ImageFailure, ImageRequest, MAX_IMAGES, MAX_REVISIT_BYTES, download_failure};

#[derive(Default)]
pub(super) struct RevisitCache {
    items: HashMap<SharedUri, Result<Box<[u8]>, ImageFailure>>,
    size: usize,
}

impl RevisitCache {
    pub(super) fn drain(&mut self) -> Option<Self> {
        (!self.items.is_empty()).then(|| std::mem::take(self))
    }

    pub(super) fn take(
        &mut self,
        uri: &SharedUri,
        now: Instant,
    ) -> Result<Option<Box<[u8]>>, ImageFailure> {
        if let Some(Err(failure)) = self.items.get(uri)
            && !failure.retry_due(now)
        {
            return Err(failure.clone());
        }
        let Some(Ok(bytes)) = self.items.remove(uri) else {
            return Ok(None);
        };
        self.size -= bytes.len();
        Ok(Some(bytes))
    }

    pub(super) fn keep(&mut self, uri: SharedUri, result: Result<Box<[u8]>, ImageFailure>) {
        let size = result.as_ref().map_or(0, |bytes| bytes.len());
        if self.items.len() >= MAX_IMAGES || size > MAX_REVISIT_BYTES - self.size {
            return;
        }
        if let std::collections::hash_map::Entry::Vacant(entry) = self.items.entry(uri) {
            self.size += size;
            entry.insert(result);
        }
    }
}

impl ImageRequest {
    pub(super) async fn bytes(
        &self,
        executor: &BackgroundExecutor,
    ) -> Result<Vec<u8>, ImageFailure> {
        if let Some(images) = &self.revisit
            && let Some(bytes) = images.lock().await.take(&self.uri, executor.now())?
        {
            return Ok(bytes.into_vec());
        }
        let uri = self.uri.as_ref();
        let failure = match (self.fetch)(uri.to_owned()).await {
            Ok(bytes) => return Ok(bytes),
            Err(error) => download_failure(uri, error, executor.now()),
        };
        if let Some(images) = &self.revisit {
            images
                .lock()
                .await
                .keep(self.uri.clone(), Err(failure.clone()));
        }
        Err(failure)
    }
}
