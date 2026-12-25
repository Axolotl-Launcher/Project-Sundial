// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{Failure, Invite};
use serde::Deserialize;
use std::num::NonZeroU16;

#[derive(Deserialize)]
pub(super) struct State {
    pub(super) state: String,
    pub(super) index: u32,
    profile_index: Option<u32>,
    room: Option<String>,
    url: Option<String>,
    #[serde(rename = "type")]
    reason: Option<u8>,
}

pub(super) enum Opening<'a> {
    Host {
        port: NonZeroU16,
        code: Option<String>,
    },
    Guest(&'a str),
}

pub(super) struct Room {
    pub(super) code: String,
    pub(super) port: NonZeroU16,
    host: bool,
    generation: u32,
}

impl State {
    // In v0.4.2 profile updates increment both counters. Changing rooms resets only profile_index.
    fn generation(&self) -> Result<u32, Failure> {
        self.index
            .checked_sub(self.profile_index.ok_or(Failure::Protocol)?)
            .filter(|generation| *generation > 0)
            .ok_or(Failure::Protocol)
    }

    fn host_code(&self, previous: Option<&str>) -> Result<String, Failure> {
        let raw = self.room.as_deref().ok_or(Failure::Protocol)?;
        let actual = match Invite::parse(raw, "") {
            Ok(Invite::Terracotta { code, .. }) if code == raw => code,
            _ => return Err(Failure::Protocol),
        };
        if previous.is_some_and(|code| code != raw) {
            return Err(Failure::Lost);
        }
        Ok(actual)
    }
}

impl Opening<'_> {
    pub(super) fn advance(
        &mut self,
        index: &mut u32,
        state: State,
    ) -> Result<Option<Room>, Failure> {
        if state.index <= *index {
            return Ok(None);
        }
        *index = state.index;
        let (host, code, port) = match (self, state.state.as_str()) {
            (_, "exception") => return Err(exception(state.reason)),
            (Self::Host { code: None, .. }, "host-scanning") => return Ok(None),
            (Self::Host { code, .. }, "host-starting") => {
                *code = Some(state.host_code(code.as_deref())?);
                return Ok(None);
            }
            (Self::Host { port, code }, "host-ok") => {
                (true, state.host_code(code.as_deref())?, *port)
            }
            (Self::Guest(code), "guest-connecting" | "guest-starting")
                if state.room.as_deref() == Some(*code) =>
            {
                return Ok(None);
            }
            (Self::Guest(code), "guest-ok") => {
                (false, (*code).to_owned(), address(state.url.as_deref())?)
            }
            _ => return Err(Failure::Protocol),
        };
        let room = Room {
            code,
            port,
            host,
            generation: state.generation()?,
        };
        room.verify(&state)?;
        Ok(Some(room))
    }
}

impl Room {
    pub(super) fn verify(&self, state: &State) -> Result<(), Failure> {
        if state.state == "exception" {
            return Err(exception(state.reason));
        }
        let code = state.room.as_deref();
        let valid = if self.host {
            state.state == "host-ok" && code == Some(self.code.as_str())
        } else {
            state.state == "guest-ok"
                && code.is_none_or(|value| value == self.code)
                && address(state.url.as_deref())? == self.port
        };
        if !valid || state.generation()? != self.generation {
            return Err(Failure::Lost);
        }
        Ok(())
    }
}

fn address(raw: Option<&str>) -> Result<NonZeroU16, Failure> {
    let text = match raw {
        Some("127.0.0.1") => "25565",
        Some(s) => s.strip_prefix("127.0.0.1:").ok_or(Failure::Port)?,
        None => return Err(Failure::Port),
    };
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Failure::Port);
    }
    text.parse().map_err(|_| Failure::Port)
}

fn exception(reason: Option<u8>) -> Failure {
    match reason {
        Some(0) => Failure::HostOffline,
        Some(1) => Failure::Lost,
        Some(2) => Failure::GuestProxy,
        Some(3) => Failure::HostProxy,
        Some(4) => Failure::Closed,
        _ => Failure::Protocol,
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/minecraft/multiplayer/src/terracotta/state.rs"]
mod tests;
