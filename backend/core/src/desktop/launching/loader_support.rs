// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_spi::{LoaderCapabilities, LoaderError, LoaderKind};

pub const PROVIDED: LoaderCapabilities = LoaderCapabilities::ALL;

pub const ADJUNCT_KINDS: [LoaderKind; 1] = [LoaderKind::OptiFine];

// no-trace: pure capability query over loader kinds.
pub fn is_adjunct(kind: LoaderKind) -> bool {
    ADJUNCT_KINDS.contains(&kind)
}

// no-trace: pure compatibility query over loader kinds.
pub fn supports_adjunct(primary: LoaderKind, adjunct: LoaderKind) -> bool {
    match adjunct {
        LoaderKind::OptiFine => matches!(
            primary,
            LoaderKind::Forge
                | LoaderKind::NeoForge
                | LoaderKind::Fabric
                | LoaderKind::LegacyFabric
        ),
        _ => false,
    }
}

// no-trace: pure compatibility query over loader kinds.
pub fn optifabric_required(primary: LoaderKind, adjunct: LoaderKind) -> bool {
    matches!(
        (primary, adjunct),
        (
            LoaderKind::Fabric | LoaderKind::LegacyFabric,
            LoaderKind::OptiFine
        )
    )
}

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
    // no-trace: pure availability query over capabilities.
    pub fn is_available(self) -> bool {
        matches!(self, Self::Available { .. })
    }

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

// no-trace: pure capability projection over loader kinds.
pub fn supported_kinds() -> impl Iterator<Item = LoaderKind> {
    LoaderKind::ALL
        .into_iter()
        .filter(|kind| loader_availability(*kind).is_available())
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/launching/loader_support.rs"]
mod tests;
