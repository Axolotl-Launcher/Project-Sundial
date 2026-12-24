// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Attempt, DesktopAccounts, Failure, Invite, Phase, Request, RoomClient, Terracotta};
use crate::desktop::downloads::{
    DownloadTaskKind, StageDownloader, StageKind, TaskOutcome, TaskStages,
};
use axlauncher_download_spi::{
    DownloadFailure, DownloadJob, DownloadPurpose, ExtraDigest, FileDownloader,
};
use axlauncher_storage::{
    DataDir, open_for_read,
    rooms::{HelperCache, HelperFiles},
};
use flate2::read::GzDecoder;
use hex::FromHex;
use std::{
    io::{self, Read},
    path::Path,
};

struct Release<'a> {
    label: &'static str,
    phase: Phase,
    sources: &'a [&'a str],
    size: u64,
    sha512: &'static str,
    executable: &'static str,
    runtime: Option<&'static str>,
}

const TERRACOTTA: Release<'_> = Release {
    label: "Terracotta 0.4.2",
    phase: Phase::DownloadingTerracotta,
    sources: &[
        "https://gitee.com/burningtnt/Terracotta/releases/download/v0.4.2/terracotta-0.4.2-windows-x86_64-pkg.tar.gz",
        "https://github.com/burningtnt/Terracotta/releases/download/v0.4.2/terracotta-0.4.2-windows-x86_64-pkg.tar.gz",
    ],
    size: 8_135_914,
    sha512: "6a98f524d4f00373696517306af8aa50d01d55ce4eadb27e9e4bc2f882707a0b5f20d5d4c33371d1459dcf5bf144ffed9beb414202d9ccf32b11dbbfcf19d650",
    executable: Terracotta::SHA256,
    runtime: Some(Terracotta::RUNTIME_SHA256),
};

const SAKURA: Release<'_> = Release {
    label: "SakuraFrp 0.51.0-sakura-15.1",
    phase: Phase::DownloadingSakura,
    sources: &[
        "https://nya.globalslb.net/natfrp/client/frpc/0.51.0-sakura-15.1/frpc_windows_amd64.exe",
    ],
    size: 14_209_024,
    sha512: "ad800a34d1a7fdc4eb7a1c7eb5ec853013367bd6e07e75f6654f451e1ddf676caa84fd3efd233d3cffb917e2bf6a8110bbb20fcbc4ea283ef500e23eed81a8b3",
    executable: super::Access::FRPC_SHA256,
    runtime: None,
};

impl Attempt {
    pub(super) async fn prepare_client(
        &self,
        request: &Request,
        accounts: Option<&DesktopAccounts>,
    ) -> Result<Option<RoomClient>, Failure> {
        let (release, source) = match request {
            Request::HostSakura { source, world, .. } => {
                self.worlds.verify(world)?;
                (&SAKURA, source)
            }
            Request::HostTerracotta { source, world, .. } => {
                self.worlds.verify(world)?;
                (&TERRACOTTA, source)
            }
            Request::Join {
                invite: Invite::Terracotta { .. },
                source,
                ..
            } => (&TERRACOTTA, source),
            _ => return Ok(None),
        };
        if !cfg!(all(windows, target_arch = "x86_64")) {
            return Err(Failure::Platform);
        }
        if let Some(path) = source {
            let runtime = release
                .runtime
                .map_or(Ok(None), |hash| HelperFiles::adjacent_runtime(path, hash))
                .map_err(|_| Failure::Helper)?;
            return Ok(Some(RoomClient {
                executable: path.clone(),
                runtime,
            }));
        }
        let data = accounts.ok_or(Failure::Storage)?.data_dir();
        self.acquire(release, &data, |stages| {
            stages.stage(StageKind::ContentFiles).room_downloader()
        })
        .await
        .map(Some)
    }

    async fn acquire(
        &self,
        release: &Release<'_>,
        data: &DataDir,
        transfer: impl FnOnce(&TaskStages) -> StageDownloader,
    ) -> Result<RoomClient, Failure> {
        let cache = Cache::new(release, data).map_err(|_| Failure::Storage)?;
        if cache.ready().map_err(|_| Failure::Storage)? {
            return Ok(cache.client());
        }
        let owner = self
            .events
            .download_center()
            .begin(
                DownloadTaskKind::RoomHelper,
                release.label,
                &[StageKind::ContentFiles, StageKind::Publish],
            )
            .map_err(|_| Failure::Download)?;
        self.update(|s| s.phase = release.phase);
        let stages = owner.stages();
        let downloader = transfer(&stages);
        let mut stop = self.signal.clone();
        let result = tokio::select! {
            biased;
            _ = stop.changed() => Err(Failure::Interrupted),
            result = cache.install(release, &stages, &downloader) => result,
        };
        owner.finish(match result {
            Ok(()) => TaskOutcome::Completed,
            Err(Failure::Interrupted) => {
                self.events.stop_room();
                TaskOutcome::Cancelled
            }
            Err(_) => TaskOutcome::Failed,
        });
        result.map(|()| cache.client())
    }
}

struct Cache {
    executable: HelperCache,
    runtime: Option<HelperCache>,
}

impl Cache {
    fn new(release: &Release<'_>, data: &DataDir) -> io::Result<Self> {
        let Some(digest) = release.runtime else {
            return Ok(Self {
                executable: HelperCache::sakura(data, release.executable)?,
                runtime: None,
            });
        };
        let (executable, runtime) = HelperCache::terracotta(data, release.executable, digest)?;
        Ok(Self {
            executable,
            runtime: Some(runtime),
        })
    }

    fn ready(&self) -> io::Result<bool> {
        if !self.executable.cached()? {
            return Ok(false);
        }
        self.runtime.as_ref().map_or(Ok(true), HelperCache::cached)
    }

    fn client(&self) -> RoomClient {
        RoomClient {
            executable: self.executable.executable().to_owned(),
            runtime: self
                .runtime
                .as_ref()
                .map(|item| item.executable().to_owned()),
        }
    }

    async fn install(
        &self,
        release: &Release<'_>,
        stages: &TaskStages,
        downloader: &impl FileDownloader,
    ) -> Result<(), Failure> {
        let (_scratch, path) = self.executable.scratch().map_err(|_| Failure::Storage)?;
        let files = stages.stage(StageKind::ContentFiles);
        files.start();
        files.set_expected(1, release.size);
        release.fetch(&path, downloader).await?;
        files.done();
        stages.stage(StageKind::Publish).start();
        let file = open_for_read(&path).map_err(|_| Failure::Storage)?;
        let (program, runtime) = if self.runtime.is_some() {
            let (exe, dll) = terracotta_files(file)?;
            (exe, Some(dll))
        } else {
            (read_exact_size(file, release.size)?, None)
        };
        if !stages.begin_commit() {
            return Err(Failure::Interrupted);
        }
        if let (Some(entry), Some(bytes)) = (&self.runtime, runtime) {
            entry.publish(&bytes).map_err(cache_error)?;
        }
        self.executable.publish(&program).map_err(cache_error)
    }
}

fn cache_error(error: io::Error) -> Failure {
    match error.kind() {
        io::ErrorKind::InvalidData => Failure::Download,
        _ => Failure::Storage,
    }
}

impl Release<'_> {
    async fn fetch(
        &self,
        destination: &Path,
        downloader: &impl FileDownloader,
    ) -> Result<(), Failure> {
        let digest = <[u8; 64]>::from_hex(self.sha512).map_err(|_| Failure::Download)?;
        let job = DownloadJob {
            sources: self.sources,
            destination,
            size: Some(self.size),
            sha1: None,
            sha1_alternatives: &[],
            purpose: DownloadPurpose::ContentFile { batch: false },
        };
        downloader
            .download(job, Some(ExtraDigest::sha512(digest)))
            .await
            .map_err(|e| match e {
                DownloadFailure::Cancelled => Failure::Interrupted,
                _ => Failure::Download,
            })
    }
}

fn read_exact_size(reader: impl Read, size: u64) -> Result<Vec<u8>, Failure> {
    let mut bytes = Vec::new();
    reader
        .take(size + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Failure::Download)?;
    if bytes.len() as u64 != size {
        return Err(Failure::Download);
    }
    Ok(bytes)
}

// Read the two pinned members into memory. No archive path is ever written to disk.
fn terracotta_files(reader: impl Read) -> Result<(Vec<u8>, Vec<u8>), Failure> {
    let stream = GzDecoder::new(reader).take(10 * 1024 * 1024);
    let mut archive = tar::Archive::new(stream);
    let mut program = None;
    let mut runtime = None;
    for entry in archive.entries().map_err(|_| Failure::Download)?.raw(true) {
        let entry = entry.map_err(|_| Failure::Download)?;
        if !entry.header().entry_type().is_file() {
            return Err(Failure::Download);
        }
        match entry.path_bytes().as_ref() {
            b"terracotta-0.4.2-windows-x86_64.exe" if program.is_none() => {
                program = Some(read_exact_size(entry, 9_402_880)?);
            }
            b"VCRUNTIME140.DLL" if runtime.is_none() => {
                runtime = Some(read_exact_size(entry, 97_656)?);
            }
            _ => return Err(Failure::Download),
        }
    }
    program.zip(runtime).ok_or(Failure::Download)
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/core/src/desktop/launching/rooms/helpers.rs"]
mod tests;
