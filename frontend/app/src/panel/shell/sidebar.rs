// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::Page;
use axlauncher_ui::Icon;

impl Page {
    pub(super) fn navigation_id(self) -> &'static str {
        match self {
            Self::Home => "navigate-home",
            Self::Article => "news-reader-page",
            Self::NewInstance(_) => "new-instance-page",
            Self::Instances
            | Self::InstanceContent(_)
            | Self::InstanceUpgrade(_)
            | Self::InstanceExport(_) => "navigate-instances",
            Self::Screenshots => "navigate-screenshots",
            Self::Discover => "navigate-discover",
            Self::Downloads => "navigate-downloads",
            Self::Rooms => "navigate-rooms",
            Self::Lab => "navigate-lab",
            Self::Accounts => "navigate-accounts",
            Self::Settings => "navigate-settings",
            #[cfg(feature = "dev-tools")]
            Self::Debug => "navigate-debug",
            #[cfg(feature = "dev-tools")]
            Self::ComponentPreview => "navigate-component-preview",
        }
    }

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
