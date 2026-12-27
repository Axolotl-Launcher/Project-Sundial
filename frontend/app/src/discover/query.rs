// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::bootstrap::DataRoot;
use axlauncher_core::desktop::content_catalog::{Lookup, Query, SearchOrder};
use axlauncher_core::desktop::discovery::{LookupError, lookup};
use axlauncher_core::desktop::events::DesktopEvents;
use futures::FutureExt as _;

/// Merging providers can exhaust a whole batch on duplicates. Bound the work
/// per click even if a provider repeatedly sends an empty batch with a cursor.
const MAX_EMPTY_SKIPS: usize = 2;

pub(super) async fn lookup_page(
    events: DesktopEvents,
    paths: Option<DataRoot>,
    mut query: Query,
    cancelled: impl Future<Output = ()> + Send + 'static,
) -> Result<Lookup, LookupError> {
    let cancelled = cancelled.shared();
    for _ in 0..MAX_EMPTY_SKIPS {
        let result = lookup(&events, paths.clone(), query.clone(), cancelled.clone()).await?;
        let (cursor, next) = match (&mut query, &result) {
            (Query::Search { cursor, .. }, Lookup::Search { page, .. })
                if page.items.is_empty() =>
            {
                (cursor, &page.next)
            }
            (Query::Versions { cursor, .. }, Lookup::Versions(page)) if page.items.is_empty() => {
                (cursor, &page.next)
            }
            _ => return Ok(result),
        };
        if next.is_none() {
            return Ok(result);
        }
        cursor.clone_from(next);
    }
    lookup(&events, paths, query, cancelled).await
}

pub(super) fn sort_options() -> impl Iterator<Item = (SearchOrder, &'static str)> {
    [
        (SearchOrder::Automatic, "discover.sort.automatic"),
        (SearchOrder::Downloads, "discover.sort.downloads"),
        (SearchOrder::Follows, "discover.sort.follows"),
        (SearchOrder::Updated, "discover.sort.updated"),
        (SearchOrder::Newest, "discover.sort.newest"),
    ]
    .into_iter()
}
