// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_spi::LoaderCapabilities;

use super::{FakeNetwork, LoaderError, LoaderKind, ModLoader, supported_kinds};

#[test]
fn every_supported_adapter_declares_its_capabilities() {
    for kind in supported_kinds() {
        let declared = axlauncher_loader::capabilities(kind).expect("capabilities");
        assert!(!declared.is_empty(), "{kind} declares nothing");
        assert!(
            declared.contains(LoaderCapabilities::PROFILE_WRITE),
            "{kind}"
        );
        let provider = axlauncher_loader::provider(FakeNetwork::default(), kind).expect("provider");
        assert_eq!(provider.capabilities(), declared);
        assert_eq!(provider.kind(), kind);
    }
    assert!(matches!(
        axlauncher_loader::capabilities(LoaderKind::OptiFine),
        Err(LoaderError::Unsupported {
            loader: LoaderKind::OptiFine
        })
    ));
    assert!(matches!(
        axlauncher_loader::provider(FakeNetwork::default(), LoaderKind::OptiFine),
        Err(LoaderError::Unsupported {
            loader: LoaderKind::OptiFine
        })
    ));
}
