// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{fmt, io, path::PathBuf};

use axlauncher_launch::ChainError;

use super::MAX_ID_LEN;

#[derive(Debug)]
pub enum PlaceError {
    InvalidId {
        id: String,
    },
    InvalidPath {
        path: String,
    },
    Document {
        id: String,
        source: serde_json::Error,
    },
    Inheritance {
        source: ChainError,
    },
    Write {
        path: PathBuf,
        source: io::Error,
    },
}

impl fmt::Display for PlaceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidId { id } => write!(
                formatter,
                "\"{id}\" is not a usable version id: use 1-{MAX_ID_LEN} characters from a-z, A-Z, 0-9, '-', '_', '.' and '+'"
            ),
            Self::InvalidPath { path } => {
                write!(formatter, "\"{path}\" is not a path inside the game root")
            }
            Self::Document { id, source } => {
                write!(formatter, "cannot process profile {id}: {source}")
            }
            Self::Inheritance { source } => {
                write!(formatter, "cannot resolve the loader profile: {source}")
            }
            Self::Write { path, source } => {
                write!(formatter, "cannot write {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for PlaceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Write { source, .. } => Some(source),
            Self::Document { source, .. } => Some(source),
            Self::Inheritance { source } => Some(source),
            Self::InvalidId { .. } | Self::InvalidPath { .. } => None,
        }
    }
}

#[derive(Debug)]
pub enum LoaderInstallError {
    Vanilla(String),
    Provider(axlauncher_spi::LoaderError),
    Installer(String),
    Place(PlaceError),
    Prepare(axlauncher_install::prepare::PrepareError),
    Incomplete { failure: String },
    Java { required: u32 },
    Processors(axlauncher_install::processors::ProcessorError),
    Cancelled,
}

impl fmt::Display for LoaderInstallError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vanilla(message) => formatter.write_str(message),
            Self::Provider(error) => write!(formatter, "cannot resolve the loader: {error}"),
            Self::Installer(error) => {
                write!(formatter, "cannot download the loader installer: {error}")
            }
            Self::Place(error) => write!(formatter, "cannot write the loader profile: {error}"),
            Self::Prepare(error) => write!(formatter, "cannot prepare the loader's files: {error}"),
            Self::Incomplete { failure } => {
                write!(formatter, "cannot prepare the loader's files: {failure}")
            }
            Self::Java { required } => write!(
                formatter,
                "this loader needs Java {required}, and no matching runtime was found"
            ),
            Self::Processors(error) => {
                write!(formatter, "cannot patch the loader's client: {error}")
            }
            Self::Cancelled => formatter.write_str("Installation cancelled."),
        }
    }
}

impl std::error::Error for LoaderInstallError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Provider(source) => Some(source),
            Self::Place(source) => Some(source),
            Self::Prepare(source) => Some(source),
            Self::Processors(source) => Some(source),
            Self::Incomplete { .. }
            | Self::Java { .. }
            | Self::Vanilla(_)
            | Self::Installer(_)
            | Self::Cancelled => None,
        }
    }
}
