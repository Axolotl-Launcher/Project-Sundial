// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_network_spi::{
    DownloadBody, DownloadEtag, DownloadRepresentation, DownloadResponse,
};
use bytes::Bytes;
pub(crate) struct RangeValidator {
    resource: String,
    tag: Bytes,
    validation: Validation,
}

enum Validation {
    Digest,
    Conditional,
    Persistent,
}

impl RangeValidator {
    pub(crate) fn resumable_identity(
        &mut self,
        size: u64,
    ) -> std::io::Result<axlauncher_storage::PartialIdentity> {
        self.validation = Validation::Persistent;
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
            validation: if has_digest {
                Validation::Digest
            } else {
                Validation::Conditional
            },
        })
    }

    pub(super) fn matches(&self, actual: Option<&DownloadRepresentation>) -> bool {
        actual.is_some_and(|actual| {
            (matches!(self.validation, Validation::Digest) || actual.resource == self.resource)
                && match &actual.etag {
                    Some(DownloadEtag::Strong(tag)) => *tag == self.tag,
                    Some(DownloadEtag::Unusable) => false,
                    None => !matches!(self.validation, Validation::Persistent),
                }
        })
    }
}
