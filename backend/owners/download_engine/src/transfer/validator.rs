// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_network_spi::{
    DownloadBody, DownloadEtag, DownloadRepresentation, DownloadResponse,
};
use bytes::Bytes;
pub(crate) struct RangeValidator {
    resource: String,
    tag: Bytes,
    has_digest: bool,
}

impl RangeValidator {
    pub(crate) fn resumable_identity(
        &self,
        size: u64,
    ) -> std::io::Result<axlauncher_storage::PartialIdentity> {
        axlauncher_storage::PartialIdentity::validated(size, &self.resource, &self.tag)
    }

    pub(super) fn tag(&self) -> &[u8] {
        &self.tag
    }

    pub(crate) fn from_response(
        response: &DownloadResponse<impl DownloadBody>,
        has_digest: bool,
    ) -> Option<Self> {
        let representation = response.representation.as_ref()?;
        let DownloadEtag::Strong(tag) = representation.etag.as_ref()? else {
            return None;
        };
        Some(Self {
            resource: representation.resource.clone(),
            tag: tag.clone(),
            has_digest,
        })
    }

    pub(super) fn matches(&self, actual: Option<&DownloadRepresentation>) -> bool {
        actual.is_some_and(|actual| {
            (self.has_digest || actual.resource == self.resource)
                && actual.etag.as_ref().is_none_or(
                    |etag| matches!(etag, DownloadEtag::Strong(tag) if *tag == self.tag),
                )
        })
    }
}
