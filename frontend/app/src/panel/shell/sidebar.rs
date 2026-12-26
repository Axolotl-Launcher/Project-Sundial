// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::Page;
use axlauncher_ui::Icon;

impl Page {
    pub(super) fn sidebar_icon(self) -> Icon {
        let data: &'static [u8] = match self {
            Self::Home => include_bytes!("../../../assets/navigation/home.svg"),
            Self::Discover => include_bytes!("../../../assets/navigation/discover.svg"),
            Self::Instances => include_bytes!("../../../assets/navigation/instances.svg"),
            Self::Screenshots => include_bytes!("../../../assets/navigation/screenshots.svg"),
            Self::Rooms => include_bytes!("../../../assets/navigation/rooms.svg"),
            Self::Lab => include_bytes!("../../../assets/navigation/lab.svg"),
            Self::Settings => include_bytes!("../../../assets/navigation/settings.svg"),
            #[cfg(feature = "dev-tools")]
            Self::Debug => include_bytes!("../../../assets/navigation/terminal.svg"),
            #[cfg(feature = "dev-tools")]
            Self::ComponentPreview => include_bytes!("../../../assets/navigation/palette.svg"),
            _ => return self.icon(),
        };
        Icon::default().data(data)
    }
}
