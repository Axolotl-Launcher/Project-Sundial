// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{Failure, Node};
use axlauncher_network::minecraft_status::rooms::valid_hostname;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use std::num::NonZeroU16;

const INVITE_LIMIT: usize = 384;
const SAKURA_CODE_LIMIT: usize = 2 + (4 * INVITE_LIMIT).div_ceil(3);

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
        pin: Option<[u8; 32]>,
    },
}

impl Invite {
    /// Anyone with this code can recover the included room password.
    pub fn sakura_code(invitation: &str) -> String {
        format!("S/{}", URL_SAFE_NO_PAD.encode(invitation))
    }

    pub fn parse(text: &str, separate: &str) -> Result<Self, Failure> {
        if text.len() > SAKURA_CODE_LIMIT || text.chars().any(char::is_control) {
            return Err(Failure::Invite);
        }
        let input = text.trim();
        if let Some(code) = input.strip_prefix("S/") {
            return Self::decode_sakura(code, separate);
        }
        if text.len() > INVITE_LIMIT || input.contains(char::is_whitespace) {
            return Err(Failure::Invite);
        }
        if input.contains(':') {
            return Self::sakura(input, separate);
        }
        if !separate.is_empty() {
            return Err(Failure::Invite);
        }
        let (hint, code) = input
            .split_once('#')
            .map_or((None, input), |(id, code)| (Some(id), code));
        if hint.is_some_and(|id| !valid_id(id)) {
            return Err(Failure::Invite);
        }
        let code = normalize(code)?;
        let suggestion = hint.and_then(Node::lookup);
        Ok(Self::Terracotta {
            code,
            suggestion,
            unknown: hint.is_some() && suggestion.is_none(),
        })
    }

    fn decode_sakura(code: &str, separate: &str) -> Result<Self, Failure> {
        if !separate.is_empty() {
            return Err(Failure::Invite);
        }
        let bytes = URL_SAFE_NO_PAD.decode(code).map_err(|_| Failure::Invite)?;
        let invitation = std::str::from_utf8(&bytes).map_err(|_| Failure::Invite)?;
        Self::sakura(invitation, "")
    }

    fn sakura(invitation: &str, separate: &str) -> Result<Self, Failure> {
        let (address, combined) = invitation
            .split_once('#')
            .map_or((invitation, None), |(address, pw)| (address, Some(pw)));
        let (host, port) = address.split_once(':').ok_or(Failure::Invite)?;
        if !valid_hostname(host) || !port.bytes().all(|b| b.is_ascii_digit()) || port.len() > 5 {
            return Err(Failure::Invite);
        }
        let port = port.parse().map_err(|_| Failure::Invite)?;
        if combined.is_some() && !separate.is_empty() {
            return Err(Failure::Invite);
        }
        let (pw, pin) = match combined.and_then(|value| value.split_once('#')) {
            Some((pw, encoded)) => {
                let digest = URL_SAFE_NO_PAD
                    .decode(encoded)
                    .map_err(|_| Failure::Invite)?;
                let pin = digest.try_into().map_err(|_| Failure::Invite)?;
                (Some(pw), Some(pin))
            }
            None => (
                combined.or_else(|| (!separate.is_empty()).then_some(separate)),
                None,
            ),
        };
        if pw.is_some_and(|s| {
            s.is_empty() || s.len() > 96 || !s.bytes().all(|b| b.is_ascii_graphic() && b != b'#')
        }) {
            return Err(Failure::Invite);
        }
        Ok(Self::Sakura {
            host: host.to_ascii_lowercase(),
            port,
            password: pw.map(str::to_owned),
            pin,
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
