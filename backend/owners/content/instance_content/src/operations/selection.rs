// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::cmp::Reverse;

use axlauncher_content_index::{Channel, Target};

use super::PublishedVersion;

/// The least stable channel considered while selecting a version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelPolicy {
    Release,
    Beta,
    Alpha,
}

impl ChannelPolicy {
    fn maximum(self) -> Channel {
        match self {
            Self::Release => Channel::Release,
            Self::Beta => Channel::Beta,
            Self::Alpha => Channel::Alpha,
        }
    }
}

/// Default checkout order within one project. Missing catalog metadata sorts last.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct DependencyRank {
    channel: (bool, Option<Channel>),
    fallback_loader: bool,
    missing_filename: bool,
    published: Reverse<Option<i64>>,
}

impl DependencyRank {
    pub fn new(
        channel: Option<Channel>,
        target: &Target,
        loaders: &[String],
        has_filename: bool,
        published_at: Option<i64>,
    ) -> Self {
        Self {
            channel: (channel.is_none(), channel),
            fallback_loader: !target
                .loaders()
                .first()
                .is_some_and(|loader| loaders.contains(loader)),
            missing_filename: !has_filename,
            published: Reverse(published_at),
        }
    }

    pub fn key(self, id: &str) -> (Self, &str) {
        (self, id)
    }
}

/// The highest-ranked version matching the exact target game and a supported loader.
pub fn pick_version<'a>(
    versions: &'a [PublishedVersion],
    target: &Target,
    channels: ChannelPolicy,
) -> Option<&'a PublishedVersion> {
    versions
        .iter()
        .filter(|version| {
            let record = &version.record;
            record.channel <= channels.maximum()
                && crate::targets::matches_target(record, target, false)
        })
        .min_by_key(|version| {
            let record = &version.record;
            let native = target
                .loaders()
                .first()
                .is_some_and(|loader| record.loaders.contains(loader));
            (
                !native,
                record.file_name.is_none(),
                record.channel,
                Reverse(record.published_at),
                &record.reference,
            )
        })
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/content/instance_content/src/operations/selection.rs"]
mod tests;
