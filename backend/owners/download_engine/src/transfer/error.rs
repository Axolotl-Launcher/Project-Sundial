// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::retry::origin_throttle;
use axlauncher_network_spi::FetchError;
use std::{fmt, io, time::Duration};
#[derive(Debug)]
pub(crate) enum TransferError {
    Open(FetchError),
    Body(FetchError),
    Disk(io::Error),
    Invalid(String),
    IntegrityMismatch(String),
    InvalidResume,
    RangeUnavailable,
    CoolingDown(u16),
    RetryWaitExceeded,
    RecoveryExhausted,
    RangeRecoveryExhausted(Box<TransferError>),
    RangeWaitExceeded(Box<TransferError>),
}

impl From<FetchError> for TransferError {
    fn from(error: FetchError) -> Self {
        Self::Open(error)
    }
}

impl From<io::Error> for TransferError {
    fn from(error: io::Error) -> Self {
        Self::Disk(error)
    }
}

impl TransferError {
    pub(crate) fn retryable(&self) -> bool {
        matches!(self,Self::Open(error)|Self::Body(error) if error.is_retryable())
    }

    pub(crate) fn retry_hint(&self) -> Option<Duration> {
        match self {
            Self::Open(FetchError::HttpRetryable { retry_after, .. }) => *retry_after,
            _ => None,
        }
    }

    pub(crate) fn origin_throttle(&self) -> bool {
        self.throttle_status().is_some()
    }

    pub(crate) fn throttle_status(&self) -> Option<u16> {
        match self {
            Self::CoolingDown(status) => Some(*status),
            Self::Open(error) => origin_throttle(error).map(|(status, _)| status),
            _ => None,
        }
    }
}

impl fmt::Display for TransferError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // Rejection bodies can contain credentials or signed URLs from the server.
            Self::Open(FetchError::Rejected { status, .. }) => {
                write!(formatter, "opening download: HTTP {status}")
            }
            Self::Open(error) => write!(formatter, "opening download: {error}"),
            Self::Body(error) => write!(formatter, "reading download body: {error}"),
            Self::Invalid(reason) | Self::IntegrityMismatch(reason) => formatter.write_str(reason),
            Self::Disk(error) => write!(formatter, "cannot write download: {error}"),
            Self::InvalidResume => formatter.write_str("resumed bytes failed verification"),
            Self::RangeUnavailable => formatter.write_str("source did not honor the byte range"),
            Self::CoolingDown(status) => write!(formatter, "HTTP {status}: origin is cooling down"),
            Self::RetryWaitExceeded => formatter.write_str("retry delay exceeds the wait budget"),
            Self::RecoveryExhausted => formatter.write_str("retry budget exhausted"),
            Self::RangeRecoveryExhausted(error) => {
                write!(formatter, "retry budget exhausted: {error}")
            }
            Self::RangeWaitExceeded(error) => write!(
                formatter,
                "range recovery exceeded the wait budget: {error}"
            ),
        }
    }
}
