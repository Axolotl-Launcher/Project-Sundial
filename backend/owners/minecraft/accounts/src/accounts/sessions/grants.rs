// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::{
    CredentialRef,
    document::{Grant, Root},
};
use super::shimu;
use crate::external::*;
use axlauncher_network_spi::auth::ApiKey;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Age after which a pending login attempt expires.
const ATTEMPT_AGE: std::time::Duration = Duration::from_secs(300);

type Result<T> = std::result::Result<T, Failure>;

#[derive(Default)]
pub(super) struct State {
    pub(super) sakura: Slot,
    pub(super) shimu: Slot,
}

impl State {
    pub(super) fn slot(&mut self, provider: Provider) -> &mut Slot {
        match provider {
            Provider::SakuraFrp => &mut self.sakura,
            Provider::Shimu => &mut self.shimu,
        }
    }
}

#[derive(Default)]
pub(super) struct Slot {
    pub(super) attempt: Option<Attempt>,
    pub(super) temporary: Option<Candidate>,
}

pub(super) struct Attempt {
    id: AttemptId,
    created: Instant,
    target: Option<Uuid>,
    pub(super) candidate: Option<Candidate>,
    pub(super) allow_temporary: bool,
    login: Option<shimu::Login>,
}

pub(super) struct Candidate {
    pub(super) grant: Grant,
    pub(super) key: ApiKey,
    target: Option<Uuid>,
}

pub(super) struct Profile {
    pub(super) id: u64,
    pub(super) name: String,
    pub(super) restricted: bool,
}

pub(super) struct Verified {
    pub(super) profile: Profile,
    pub(super) key: ApiKey,
    pub(super) expires: Option<u64>,
}

impl Slot {
    pub(super) fn cancel(&mut self, id: AttemptId) {
        self.attempt = self.attempt.take().filter(|a| a.id != id);
    }

    pub(super) fn review(
        &mut self,
        id: AttemptId,
        root: &Root,
        verified: Verified,
    ) -> Result<(Outcome, bool)> {
        self.check_prompt(id)?;
        let info = verified.profile;
        let replacing = self
            .current(root, id.0)
            .is_some_and(|g| g.user_id != info.id.to_string());
        let attempt = self.pending(id)?;
        let grant = Grant {
            user_id: info.id.to_string(),
            name: info.name.clone(),
            expires: verified.expires,
            restricted: info.restricted,
            credential: CredentialRef::new(),
            generation: Uuid::new_v4(),
        };
        let target = root.grant(id.0).map(|g| g.generation);
        attempt.candidate = Some(Candidate {
            grant,
            key: verified.key,
            target,
        });
        Ok((
            Outcome::Review {
                attempt: id,
                name: info.name,
                replacing,
                restricted: info.restricted,
            },
            false,
        ))
    }

    pub(super) fn begin(&mut self, provider: Provider, root: &Root) -> Result<Outcome> {
        let id = AttemptId(provider, Uuid::new_v4());
        let (login, outcome) = match provider {
            Provider::SakuraFrp => (None, Outcome::Key(id)),
            Provider::Shimu => {
                let (login, auth) = shimu::Login::begin(id)?;
                (Some(login), Outcome::Browser(auth))
            }
        };
        self.attempt = Some(Attempt {
            id,
            login,
            created: Instant::now(),
            target: self.current(root, provider).map(|g| g.generation),
            candidate: None,
            allow_temporary: false,
        });
        Ok(outcome)
    }
    pub(super) fn take_login(&mut self, id: AttemptId) -> Result<(shimu::Login, Instant)> {
        let attempt = self.pending(id)?;
        Ok((
            attempt.login.take().ok_or(Failure::Changed)?,
            attempt.created,
        ))
    }

    pub(super) fn current<'a>(&'a self, root: &'a Root, provider: Provider) -> Option<&'a Grant> {
        self.temporary
            .as_ref()
            .map(|c| &c.grant)
            .or(root.grant(provider))
    }

    pub(super) fn reconcile(&mut self, root: &Root, provider: Provider) {
        let generation = root.grant(provider).map(|g| g.generation);
        if self
            .temporary
            .as_ref()
            .is_some_and(|c| c.target != generation)
        {
            self.temporary = None;
        }
        let target = self.current(root, provider).map(|g| g.generation);
        if self
            .attempt
            .as_ref()
            .is_some_and(|a| a.target != target || a.created.elapsed() >= ATTEMPT_AGE)
        {
            self.attempt = None;
        }
    }

    pub(super) fn check_prompt(&mut self, id: AttemptId) -> Result<()> {
        if self.pending(id)?.candidate.is_some() {
            return Err(Failure::Changed);
        }
        Ok(())
    }
    pub(super) fn pending(&mut self, id: AttemptId) -> Result<&mut Attempt> {
        self.attempt
            .as_mut()
            .filter(|a| a.id == id)
            .ok_or(Failure::Changed)
    }

    pub(super) fn verify(&self, root: &Root, id: ConnectionId) -> Result<Grant> {
        self.current(root, id.0)
            .filter(|g| g.generation == id.1)
            .cloned()
            .ok_or(Failure::Changed)
    }
}
