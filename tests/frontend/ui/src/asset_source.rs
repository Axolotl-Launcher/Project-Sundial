// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{DesignIcon, LauncherAssets};
use crate::AssetSource;

#[test]
fn every_design_icon_has_a_bundled_svg() {
    for icon in DesignIcon::ALL {
        let path = icon.path();
        let bytes = LauncherAssets.load(&path).unwrap();
        assert!(bytes.is_some_and(|data| !data.is_empty()), "{path}");
    }
}
