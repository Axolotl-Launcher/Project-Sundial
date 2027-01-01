// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_network_spi::{Phase, TransportFailure};
pub(super) fn classify(error: &reqwest::Error, phase: Phase) -> TransportFailure {
    use std::error::Error as _;
    use std::io::{Error, ErrorKind};
    let phase = if error.is_connect() {
        Phase::Connect
    } else {
        phase
    };
    if error.is_timeout() {
        return TransportFailure::Timeout(phase);
    }
    let mut cause = error.source();
    while let Some(inner) = cause {
        cause = inner.source();
        let Some(io) = inner.downcast_ref::<Error>() else {
            continue;
        };
        if let Some(nested) = io.get_ref() {
            cause = Some(nested);
        }
        match io.kind() {
            ErrorKind::NotFound | ErrorKind::HostUnreachable if error.is_connect() => {
                return TransportFailure::Dns;
            }
            ErrorKind::InvalidData if error.is_connect() => return TransportFailure::Tls,
            ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::BrokenPipe
            | ErrorKind::UnexpectedEof => return TransportFailure::Reset,
            ErrorKind::TimedOut => return TransportFailure::Timeout(phase),
            _ => {}
        }
    }
    if error.is_connect() {
        TransportFailure::Connect
    } else {
        TransportFailure::Protocol
    }
}

pub(super) fn detail(error: &reqwest::Error) -> String {
    use std::error::Error as _;
    let mut detail = error.to_string();
    let mut cause = error.source();
    while let Some(inner) = cause {
        cause = inner.source();
        let message = inner.to_string();
        if !message.contains("://") && !detail.ends_with(&message) {
            detail.push_str(": ");
            detail.push_str(&message);
        }
    }
    detail
}
