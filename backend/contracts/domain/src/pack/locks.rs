// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Catalog links and lock-file ownership checks for modpack operations.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{PackPath, valid_segment};
use crate::content::{ProjectRef, VersionRef};

/// The catalog release and optional files used to install an instance.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct PackLink {
    pub project: ProjectRef,
    pub version: VersionRef,
    pub version_label: String,
    pub file_name: String,
    pub archive_sha1: String,
    pub options: BTreeSet<String>,
}

impl PackLink {
    pub fn validate(&self) -> Result<(), &'static str> {
        validate_origin(&self.project, &self.version)?;
        if !crate::is_visible_instance_name(&self.version_label) {
            return Err("the pack version label must be visible text");
        }
        if !valid_segment(&self.file_name) {
            return Err("the pack archive must have a portable file name");
        }
        if !valid_sha1(&self.archive_sha1) {
            return Err("the pack archive must have a valid SHA-1");
        }
        Ok(())
    }
}

/// Files recorded at installation, keyed by their enabled paths.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct PackLock {
    pub files: BTreeMap<PackPath, LockedFile>,
}

impl PackLock {
    pub fn validate(&self) -> Result<(), &'static str> {
        self.files
            .iter()
            .try_for_each(|(path, file)| file.validate_at(path))
    }
}

/// The installed bytes, provider origin and optional-file choice for one path.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct LockedFile {
    pub sha1: String,
    pub size: u64,
    pub origin: Option<(ProjectRef, VersionRef)>,
    pub option: Option<String>,
    pub preserved: bool,
}

impl LockedFile {
    fn validate_at(&self, path: &PackPath) -> Result<(), &'static str> {
        if path.as_str().ends_with(".disabled") {
            return Err("pack locks must use the enabled file name");
        }
        if !valid_sha1(&self.sha1) {
            return Err("a locked file must have a valid SHA-1");
        }
        if let Some((project, version)) = &self.origin {
            validate_origin(project, version)?;
        }
        Ok(())
    }
}

fn valid_sha1(value: &str) -> bool {
    const SHA1_HEX_LENGTH: usize = 40;
    value.len() == SHA1_HEX_LENGTH && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn validate_origin(project: &ProjectRef, version: &VersionRef) -> Result<(), &'static str> {
    if ProjectRef::parse(project.as_str()).is_none()
        || VersionRef::parse(version.as_str()).is_none()
    {
        return Err("invalid catalog reference");
    }
    if project.platform() != version.platform() {
        return Err("the catalog project and version must use the same provider");
    }
    Ok(())
}
