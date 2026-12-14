// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The application asset source: GPUI Kit's component icons plus the Lucide
//! glyphs the Ardot design uses beyond that bundle.

use std::borrow::Cow;

mod catalog;
mod loader;
pub use catalog::CatalogMark;
pub use loader::{LoaderMark, loader_mark};

use gpui_kit::assets::{Assets as KitAssets, icon_assets};

use crate::{AssetSource, Result, SharedString};

/// Lucide glyphs from the full catalog; each one must also be listed in [`DesignIcons`].
pub use gpui_kit::assets::IconName as DesignIcon;

icon_assets!(
    DesignIcons,
    [
        ArrowUpDown,
        BookOpen,
        Box,
        Boxes,
        Bug,
        Building2,
        CalendarDays,
        ChevronsRight,
        ClipboardCopy,
        Clock,
        CodeXml,
        Coffee,
        Compass,
        Crosshair,
        Dices,
        Download,
        Expand,
        ExternalLink,
        FileBox,
        FileCode,
        Flag,
        FolderPlus,
        Funnel,
        Hash,
        Heart,
        Hourglass,
        House,
        Landmark,
        Layers,
        Layers2,
        LayoutGrid,
        LibraryBig,
        Link,
        List,
        ListChecks,
        LocateFixed,
        Lock,
        MapPin,
        MessageCircle,
        Monitor,
        MoveDiagonal,
        Package,
        Pickaxe,
        Pin,
        Puzzle,
        Scale,
        Server,
        Share,
        Share2,
        Shrink,
        Sun,
        Trash,
        Unlink,
        UserRound,
    ]
);

/// Serves the design's extra icons first and falls back to the Kit bundle.
#[derive(Clone, Copy, Debug, Default)]
pub struct LauncherAssets;

impl AssetSource for LauncherAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match DesignIcons.load(path)? {
            Some(asset) => Ok(Some(asset)),
            None => KitAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = DesignIcons.list(path)?;
        paths.extend(KitAssets.list(path)?);
        Ok(paths)
    }
}
