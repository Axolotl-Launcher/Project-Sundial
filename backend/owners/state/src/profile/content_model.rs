// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Content mutation values shared by the mods folder and the content facade.

use std::io;
use std::path::Path;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct ContentFileStamp {
    pub size: u64,
    pub modified: SystemTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentRemoval {
    Recycle,
    Permanent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovedContent {
    Recycled,
    PermanentlyDeleted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupOutcome {
    Recycled,
    PermanentlyDeleted,
    Kept { file_name: String },
}

pub struct ContentReplacement<'a> {
    pub old_relative_path: &'a str,
    pub expected: ContentFileStamp,
    pub staged: &'a Path,
    pub new_file_name: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplacedContent {
    pub relative_path: String,
    pub backup: BackupOutcome,
}

#[derive(Debug, thiserror::Error)]
pub enum ContentFileError {
    #[error("the selected instance has changed")]
    InstanceChanged,
    #[error("invalid instance content path")]
    InvalidPath,
    #[error("the selected file has changed")]
    Changed,
    #[error("the file is in use")]
    InUse,
    #[error("the destination already exists")]
    TargetExists,
    #[error("the recycle bin is unavailable")]
    RecycleUnsupported,
    #[error(transparent)]
    Io(#[from] io::Error),
}
