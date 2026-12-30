// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Desktop launch and installation check the capabilities a loader declares.
//!
//! An adapter states what it needs; Core compares that declaration with what
//! this desktop build can supply before a catalog query or installation uses
//! the adapter. The availability query is public so a picker can show why a
//! loader cannot be chosen without starting an install.

use axlauncher_spi::{LoaderCapabilities, LoaderError, LoaderKind};

/// The loader capabilities this desktop build can supply.
pub const PROVIDED: LoaderCapabilities = LoaderCapabilities::ALL;

/// Whether this build can use an adapter for `kind`, and why not when it cannot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoaderAvailability {
    Available {
        capabilities: LoaderCapabilities,
    },
    Missing {
        loader: LoaderKind,
        capabilities: LoaderCapabilities,
        missing: LoaderCapabilities,
    },
    Unsupported {
        loader: LoaderKind,
    },
}

impl LoaderAvailability {
    /// Whether an adapter for this kind can be used.
    // no-trace: pure availability query over capabilities.
    pub fn is_available(self) -> bool {
        matches!(self, Self::Available { .. })
    }

    /// The message a picker or error mapping shows for an unavailable loader.
    // no-trace: pure availability message projection.
    pub fn reason(self) -> Option<String> {
        match self {
            Self::Available { .. } => None,
            Self::Missing {
                loader, missing, ..
            } => Some(LoaderError::MissingCapabilities { loader, missing }.to_string()),
            Self::Unsupported { loader } => Some(LoaderError::Unsupported { loader }.to_string()),
        }
    }
}

/// Reports what this build can do with `kind`.
// no-trace: reports adapter capabilities without performing loader I/O.
pub fn loader_availability(kind: LoaderKind) -> LoaderAvailability {
    match axlauncher_loader::capabilities(kind) {
        Ok(capabilities) => {
            let missing = capabilities.uncovered_by(PROVIDED);
            if missing.is_empty() {
                LoaderAvailability::Available { capabilities }
            } else {
                LoaderAvailability::Missing {
                    loader: kind,
                    capabilities,
                    missing,
                }
            }
        }
        Err(_) => LoaderAvailability::Unsupported { loader: kind },
    }
}

/// Rejects adapters whose declared capabilities are unavailable in this build.
// no-trace: validates adapter capabilities without performing loader I/O.
pub fn supports(kind: LoaderKind) -> Result<LoaderCapabilities, LoaderError> {
    match loader_availability(kind) {
        LoaderAvailability::Available { capabilities } => Ok(capabilities),
        LoaderAvailability::Missing {
            loader, missing, ..
        } => Err(LoaderError::MissingCapabilities { loader, missing }),
        LoaderAvailability::Unsupported { loader } => Err(LoaderError::Unsupported { loader }),
    }
}

/// The loader kinds whose adapter this build can use, in picker order.
// no-trace: pure capability projection over loader kinds.
pub fn supported_kinds() -> impl Iterator<Item = LoaderKind> {
    LoaderKind::ALL
        .into_iter()
        .filter(|kind| loader_availability(*kind).is_available())
}
