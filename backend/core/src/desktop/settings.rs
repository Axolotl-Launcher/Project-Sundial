// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod command;
pub(crate) mod configuration;
mod facade;
mod finalize;
mod roots;
pub use roots::LauncherFolders;

pub use super::downloads::DownloadOptions;
pub use super::instance_settings::GlobalHeap;
pub use axlauncher_domain::home::{Preferences as HomePreferences, Server, Widget, WidgetKind};
pub use axlauncher_domain::memory::{MaximumHeap, MemoryAllocation};
pub use axlauncher_state::locations::{PendingWorkspace, WorkspaceAction, WorkspaceStage};
pub use axlauncher_state::{
    AccentEdit, AccentPreferences, DownloadSource, HomeEdit, LauncherLanguage, MinecraftRoot,
    MotionPreference, NavigationEdit, NavigationPosition, NavigationPreferences, SourcePreference,
    ThemeChoice,
};
pub use command::{
    DownloadLimitEdit, SettingsChangeView, SettingsCommandError, SettingsCommitted,
    SettingsOutcome, SettingsReply, SettingsRequest, SettingsRequestSettled,
};
pub use configuration::{ServiceSourceOptions, SettingsOriginView, SettingsSnapshot};
pub use facade::{SettingsCancellation, SettingsClient, fallen_proxy};
