// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{health::Book, mirrors::Mirrors};
use axlauncher_network_spi::Gate;
use std::sync::Arc;
use url::Url;

tokio::task_local! {pub(super) static PRECONNECT: ();}

#[derive(Clone, Debug)]
pub(super) struct Policy {
    pub(super) allow: Option<fn(&Url) -> bool>,
    pub(super) mirrors: Arc<Mirrors>,
    pub(super) health: Arc<Book>,
}
impl Policy {
    pub(super) fn redirects(&self) -> reqwest::redirect::Policy {
        let policy = self.clone();
        reqwest::redirect::Policy::custom(move |attempt| policy.follow(attempt))
    }
    fn follow(&self, attempt: reqwest::redirect::Attempt<'_>) -> reqwest::redirect::Action {
        if PRECONNECT.try_with(|()| ()).is_ok() {
            return attempt.stop();
        }
        let policy = self;
        let target = attempt.url();
        let from_mirror = attempt
            .previous()
            .first()
            .and_then(Url::host_str)
            .is_some_and(|host| policy.mirrors.is_mirror_host(host));
        if let Some(allow) = policy.allow
            && !(allow(target) || from_mirror && policy.mirrors.permits_content(target, allow))
        {
            return attempt.error("redirect target is outside the download policy");
        }
        if from_mirror && !matches!(policy.health.snapshot(target.as_str()).gate, Gate::Ready) {
            return attempt.error("redirect target circuit unavailable");
        }
        redirect(attempt)
    }
}

pub(super) fn redirect_policy(allow: Option<fn(&Url) -> bool>) -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(move |attempt| {
        if allow.is_some_and(|allow| !allow(attempt.url())) {
            return attempt.error("redirect target is outside the download policy");
        }
        redirect(attempt)
    })
}

fn redirect(attempt: reqwest::redirect::Attempt<'_>) -> reqwest::redirect::Action {
    if attempt.url().scheme() != "https"
        && attempt.previous().iter().any(|url| url.scheme() == "https")
    {
        return attempt.error("refusing to downgrade an HTTPS request");
    }
    reqwest::redirect::Policy::default().redirect(attempt)
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/network/src/redirects.rs"]
mod tests;
