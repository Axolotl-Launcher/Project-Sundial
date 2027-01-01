// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Cover {
    pub(crate) fn pixels(&self) -> std::sync::Weak<RenderImage> {
        Arc::downgrade(self.image.as_ref().expect("the embedded cover decoded"))
    }
}
