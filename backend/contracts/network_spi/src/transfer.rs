// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use bytes::Bytes;

use crate::FetchError;

#[derive(
    Debug, Clone, Copy, Default, Hash, PartialEq, Eq, serde::Serialize, serde::Deserialize,
)]
pub enum DownloadProtocol {
    Automatic,
    #[default]
    Http1,
    Http2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RangeRequest<'a> {
    pub interval: ByteRange,
    pub if_range: Option<&'a [u8]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResponseRange {
    pub interval: ByteRange,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadEtag {
    Strong(Bytes),
    Unusable,
}

pub struct DownloadRepresentation {
    pub resource: String,
    pub etag: Option<DownloadEtag>,
}

pub struct DownloadResponse<Body> {
    pub length: Option<u64>,
    pub range: Option<ResponseRange>,
    pub representation: Option<DownloadRepresentation>,
    pub body: Body,
}

pub trait DownloadBody {
    fn next_chunk(&mut self) -> impl Future<Output = Result<Option<Bytes>, FetchError>>;
}

impl DownloadBody for Option<Bytes> {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, FetchError> {
        Ok(self.take())
    }
}
