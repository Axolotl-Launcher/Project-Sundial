// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{Failure, Node};
use std::num::NonZeroU16;

/// Only the last step of a confirmed join can turn an invitation into a destination.
#[derive(Clone)]
pub enum Invite {
    Terracotta {
        code: String,
        suggestion: Option<Node>,
        unknown: bool,
    },
    Sakura {
        host: String,
        port: NonZeroU16,
        password: Option<String>,
    },
}

impl Invite {
    pub fn parse(text: &str, separate: &str) -> Result<Self, Failure> {
        if text.len() > 384 || text.chars().any(char::is_control) {
            return Err(Failure::Invite);
        }
        let text = text.trim();
        if text.contains(char::is_whitespace) || text.matches('#').count() > 1 {
            return Err(Failure::Invite);
        }
        let (left, right) = text
            .split_once('#')
            .map_or((text, None), |(a, b)| (a, Some(b)));
        if let Some((host, port)) = left.split_once(':') {
            return Self::sakura(host, port, right, separate);
        }
        if !separate.is_empty() {
            return Err(Failure::Invite);
        }
        let hint = right.map(|_| left);
        if hint.is_some_and(|id| !valid_id(id)) {
            return Err(Failure::Invite);
        }
        let code = normalize(right.unwrap_or(left))?;
        let suggestion = hint.and_then(Node::lookup);
        Ok(Self::Terracotta {
            code,
            suggestion,
            unknown: hint.is_some() && suggestion.is_none(),
        })
    }

    fn sakura(
        host: &str,
        port: &str,
        combined: Option<&str>,
        separate: &str,
    ) -> Result<Self, Failure> {
        if !valid_hostname(host) || !port.bytes().all(|b| b.is_ascii_digit()) || port.len() > 5 {
            return Err(Failure::Invite);
        }
        let port = port.parse().map_err(|_| Failure::Invite)?;
        if combined.is_some() && !separate.is_empty() {
            return Err(Failure::Invite);
        }
        let pw = combined.or_else(|| (!separate.is_empty()).then_some(separate));
        if pw.is_some_and(|s| {
            s.is_empty() || s.len() > 96 || !s.bytes().all(|b| b.is_ascii_graphic() && b != b'#')
        }) {
            return Err(Failure::Invite);
        }
        Ok(Self::Sakura {
            host: host.to_ascii_lowercase(),
            port,
            password: pw.map(str::to_owned),
        })
    }

    pub fn destination(&self) -> String {
        match self {
            Self::Terracotta { code, .. } => code.clone(),
            Self::Sakura { host, port, .. } => format!("{host}:{port}"),
        }
    }
}

fn valid_id(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn valid_hostname(host: &str) -> bool {
    (3..=247).contains(&host.len())
        && host
            .rsplit_once('.')
            .is_some_and(|(_, tld)| tld.bytes().all(|b| b.is_ascii_alphabetic()))
        && host.split('.').all(valid_id_label)
}

fn valid_id_label(label: &str) -> bool {
    !label.starts_with('-')
        && !label.ends_with('-')
        && (1..=63).contains(&label.len())
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

const ALPHABET: &[u8] = b"0123456789ABCDEFGHJKLMNPQRSTUVWXYZ";

fn normalize(input: &str) -> Result<String, Failure> {
    let code = input
        .to_ascii_uppercase()
        .replace('O', "0")
        .replace('I', "1");
    let groups = code.strip_prefix("U/").ok_or(Failure::Invite)?;
    if groups.len() != 19 || !groups.split('-').all(|group| group.len() == 4) {
        return Err(Failure::Invite);
    }
    let mut remainder = 0;
    for byte in groups.bytes().rev().filter(|b| *b != b'-') {
        let digit = ALPHABET
            .iter()
            .position(|b| *b == byte)
            .ok_or(Failure::Invite)?;
        remainder = (remainder * 34 + digit) % 7;
    }
    if remainder != 0 {
        return Err(Failure::Checksum);
    }
    Ok(code)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/minecraft/multiplayer/src/invite.rs"]
mod tests;
