// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_mod_metadata::{ArchiveKind, archive_kinds};
use axlauncher_state::profile::{
    self, ContentAddition, ContentBasis, ContentChangeSet, ContentDestination, ContentFileStamp,
    ContentStage,
};
use axlauncher_storage::{DataDir, open_selected_file};
use std::{
    io::{self, BufReader, Seek},
    path::PathBuf,
};

use super::super::{ContentInstance, ResourceKind};
use super::{
    ContentWriter, OperationError, OperationOutcome,
    install::{change_failure, file_failure},
};

#[derive(Clone)]
pub struct LocalArchive {
    source: PathBuf,
    stamp: ContentFileStamp,
    digest: [u8; 32],
    kinds: Vec<ResourceKind>,
}

fn stamp(file: &std::fs::File) -> io::Result<ContentFileStamp> {
    let metadata = file.metadata()?;
    Ok(ContentFileStamp {
        size: metadata.len(),
        modified: metadata.modified()?,
    })
}

fn detect(file: &mut std::fs::File) -> io::Result<Vec<ResourceKind>> {
    Ok(archive_kinds(BufReader::new(file))?
        .into_iter()
        .map(|kind| match kind {
            ArchiveKind::Mod => ResourceKind::Mod,
            ArchiveKind::Resources => ResourceKind::ResourcePack,
            ArchiveKind::Shaders => ResourceKind::ShaderPack,
            ArchiveKind::Data => ResourceKind::DataPack,
        })
        .collect())
}

impl LocalArchive {
    pub(in crate::desktop) fn inspect(
        source: PathBuf,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<Self> {
        if !source
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(axlauncher_domain::is_portable_directory_name)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut file = open_selected_file(&source)?;
        let original = stamp(&file)?;
        let kinds = detect(&mut file)?;
        if kinds.is_empty() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        file.rewind()?;
        let digest = axlauncher_storage::copy_selected_bytes(
            &mut file,
            io::sink(),
            original.size,
            cancelled,
        )?;
        if stamp(&file)? != original {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Self {
            source,
            stamp: original,
            digest,
            kinds,
        })
    }

    // no-trace: pure lookup of a single detected kind.
    pub fn unambiguous_kind(&self) -> Option<ResourceKind> {
        match self.kinds.as_slice() {
            [kind] => Some(*kind),
            _ => None,
        }
    }

    // no-trace: borrows the already detected kinds for the picker.
    pub fn choices(&self) -> impl Iterator<Item = ResourceKind> + '_ {
        self.kinds.iter().copied()
    }

    // no-trace: projects a reviewed choice into a plan without opening the file.
    pub fn select(&self, destination: ContentDestination) -> Option<LocalInstall> {
        if !self.kinds.contains(&destination.kind()) {
            return None;
        }
        let extension = if destination == ContentDestination::Mods {
            "jar"
        } else {
            "zip"
        };
        let name = self
            .source
            .with_extension(extension)
            .file_name()?
            .to_str()?
            .to_owned();
        destination.accepts(&name).then(|| LocalInstall {
            archive: self.clone(),
            destination,
            name,
        })
    }
}

#[derive(Clone)]
pub struct LocalInstall {
    archive: LocalArchive,
    destination: ContentDestination,
    name: String,
}

#[derive(Default)]
pub struct LocalReport {
    installed: usize,
    skipped: Vec<String>,
}

impl LocalReport {
    // no-trace: reads the completed batch count.
    pub fn installed(&self) -> usize {
        self.installed
    }
    // no-trace: borrows the report's skipped names without logging them.
    pub fn skipped(&self) -> &[String] {
        &self.skipped
    }
}

pub(in crate::desktop::events::content) struct StagedLocal {
    _stage: ContentStage,
    groups: Vec<Group>,
    report: LocalReport,
}

struct Group {
    destination: ContentDestination,
    target: axlauncher_content_index::Target,
    basis: ContentBasis,
    files: Vec<(String, PathBuf)>,
}

impl LocalInstall {
    fn stage_file(
        self,
        stage: &ContentStage,
        index: usize,
        taken: &mut std::collections::BTreeSet<String>,
        cancelled: impl Fn() -> bool,
    ) -> Result<(String, Option<PathBuf>), OperationError> {
        let key = self.name.to_lowercase();
        if taken.contains(&key) {
            return Ok((self.name, None));
        }
        let path = match self.copy(stage, index, &cancelled) {
            Ok(path) => path,
            Err(_) if cancelled() => return Err(OperationError::Cancelled),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
                ) =>
            {
                return Ok((self.name, None));
            }
            Err(error) => return Err(file_failure(profile::ContentFileError::Io(error))),
        };
        taken.insert(key);
        Ok((self.name, Some(path)))
    }

    fn copy(
        &self,
        stage: &ContentStage,
        index: usize,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<PathBuf> {
        let mut file = match open_selected_file(&self.archive.source) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(io::ErrorKind::InvalidData.into());
            }
            result => result?,
        };
        if stamp(&file)? != self.archive.stamp {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let path = stage.copy_selected(
            index,
            &mut file,
            self.archive.stamp.size,
            &self.archive.digest,
            cancelled,
        )?;
        if stamp(&file)? != self.archive.stamp
            || !detect(&mut open_selected_file(&path)?)?.contains(&self.destination.kind())
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(path)
    }
}

fn check_cancelled(cancelled: impl Fn() -> bool) -> Result<(), OperationError> {
    if cancelled() {
        return Err(OperationError::Cancelled);
    }
    Ok(())
}

pub(super) fn traced<T>(
    name: &'static str,
    trace: axlauncher_observability::TraceContext,
    work: impl FnOnce() -> Result<T, OperationError>,
) -> Result<T, OperationError> {
    use axlauncher_observability::{OperationGuard, Outcome};
    let guard = OperationGuard::new(name, trace.child());
    let result = {
        let _entered = guard.enter();
        work()
    };
    match &result {
        Ok(_) => guard.success(),
        Err(OperationError::Cancelled | OperationError::Closed) => guard.finish(Outcome::Cancelled),
        Err(OperationError::Busy | OperationError::Running) => guard.finish(Outcome::Rejected),
        Err(OperationError::Stale | OperationError::InstanceChanged) => guard.record_error("stale"),
        Err(_) => guard.record_error("content_operation"),
    }
    result
}

pub(super) fn stage(
    data: &DataDir,
    instance: &ContentInstance,
    mut items: Vec<LocalInstall>,
    cancelled: impl Fn() -> bool,
) -> Result<StagedLocal, OperationError> {
    let stage = instance
        .files(data)
        .and_then(|files| files.stage())
        .map_err(file_failure)?;
    let mut groups = Vec::new();
    let mut report = LocalReport::default();
    let mut index = 0;
    while let Some(last) = items.last() {
        let destination = last.destination.clone();
        check_cancelled(&cancelled)?;
        let Some(target) = instance.target_for(destination.kind())? else {
            report.skipped.extend(
                items
                    .extract_if(.., |item| item.destination == destination)
                    .map(|item| item.name),
            );
            continue;
        };
        let basis = profile::content_basis(instance.game_directory(), &destination)
            .map_err(change_failure)?;
        let mut taken = basis.occupied_names();
        let mut files = Vec::new();
        for item in items.extract_if(.., |item| item.destination == destination) {
            check_cancelled(&cancelled)?;
            index += 1;
            let (name, path) = item.stage_file(&stage, index, &mut taken, &cancelled)?;
            check_cancelled(&cancelled)?;
            match path {
                Some(path) => files.push((name, path)),
                None => report.skipped.push(name),
            }
        }
        if !files.is_empty() {
            groups.push(Group {
                destination,
                target,
                basis,
                files,
            });
        }
    }
    Ok(StagedLocal {
        _stage: stage,
        groups,
        report,
    })
}

impl ContentWriter {
    pub(super) fn commit_local(
        &self,
        instance: &ContentInstance,
        staged: StagedLocal,
    ) -> Result<(LocalReport, OperationOutcome), OperationError> {
        let _hold = self.tasks.hold_mutation(instance.game_directory())?;
        for group in &staged.groups {
            ensure_target(instance, group)?;
        }
        let files = instance.files(&self.data).map_err(file_failure)?;
        let mut report = staged.report;
        for group in staged.groups {
            let additions = group
                .files
                .iter()
                .map(|(name, path)| ContentAddition {
                    staged: path,
                    file_name: name,
                })
                .collect::<Vec<_>>();
            match files.apply(ContentChangeSet {
                destination: &group.destination,
                basis: &group.basis,
                additions: &additions,
                enables: &[],
            }) {
                Ok(()) => report.installed += additions.len(),
                Err(profile::ContentChangeError::TargetExists) => report
                    .skipped
                    .extend(group.files.into_iter().map(|(name, _)| name)),
                Err(error) => return Err(change_failure(error)),
            }
        }
        let outcome = OperationOutcome::Completed {
            succeeded: report.installed,
            failed: report.skipped.len(),
        };
        Ok((report, outcome))
    }
}

fn ensure_target(instance: &ContentInstance, group: &Group) -> Result<(), OperationError> {
    if instance.target_for(group.destination.kind())?.as_ref() != Some(&group.target) {
        return Err(OperationError::Stale);
    }
    Ok(())
}
