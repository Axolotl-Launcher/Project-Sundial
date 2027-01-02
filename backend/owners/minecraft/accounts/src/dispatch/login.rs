// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::sync::Arc;

use crate::model::{
    AccountCommit, AccountKey, ChoiceId, CommittedChange, Method, Profile, Reply, SelectionChange,
};
use crate::response::Responder;
use axlauncher_network::auth::{AuthHttp, BrowserCallback, CallbackError};
use axlauncher_network_spi::ServiceHost;
use axlauncher_network_spi::auth::AuthNetwork;
use axlauncher_spi::credentials::CredentialStore;
use uuid::Uuid;

use crate::accounts::microsoft::{
    BrowserLogin, CALLBACK_PATH, CALLBACK_PORT, DeviceLogin, VerifiedAccount,
};
use crate::accounts::{AccountError, SignInCommit, yggdrasil};

use super::{Accounts, auth};

pub(super) type Choices = HashMap<ChoiceId, (Target, yggdrasil::ProfileChoice)>;

pub(super) struct Target {
    key: Option<AccountKey>,
    expected: Option<(AccountKey, u64)>,
}
impl Target {
    pub(super) fn new(key: Option<AccountKey>) -> Self {
        Self {
            key,
            expected: None,
        }
    }
}

pub(super) enum ThirdParty {
    SignIn {
        url: String,
        username: String,
        password: String,
        target: Target,
    },
    Choose {
        choice: ChoiceId,
        profile: Uuid,
    },
}

impl<Store: CredentialStore + Send + Sync + 'static> Accounts<Store> {
    async fn validate(&self, mut target: Target) -> Result<Target, String> {
        let Some(key) = target.key else {
            return Ok(target);
        };
        let service = self.service.clone();
        let generation = super::blocking(move || service.generation(key))
            .await?
            .map_err(|e| e.to_string())?;
        if target.expected.is_some_and(|(_, old)| old != generation) {
            return Err(AccountError::SelectionChanged.to_string());
        }
        target.expected = Some((key, generation));
        Ok(target)
    }
    pub(super) async fn microsoft(
        &self,
        method: Method,
        target: Target,
        proxy: Option<ServiceHost>,
        reply: &Responder,
        commit: &SignInCommit,
    ) -> Result<(), String> {
        let target = self.validate(target).await?;
        let network = auth(self.dns, proxy)?;
        let callback = BrowserCallback::bind(CALLBACK_PORT, CALLBACK_PATH);
        let verified = tokio::select! {
            biased;
            () = commit.cancelled() => return reply.send(Reply::Cancelled),
            verified = authorize(method, &network, reply, callback) => verified?,
        };
        let service = self.service.clone();
        let commit = commit.clone();
        let saved = super::run_storage(async move {
            service
                .remember_with_commit(verified, target.expected, &commit)
                .await
        })
        .await?;
        self.finish(saved, reply).await
    }

    pub(super) async fn third_party(
        self: &Arc<Self>,
        action: ThirdParty,
        reply: &Responder,
        commit: &SignInCommit,
    ) -> Result<(), String> {
        let network = auth(self.dns, None)?;
        let (target, outcome) = tokio::select! {
            biased;
            () = commit.cancelled() => return reply.send(Reply::Cancelled),
            result = self.authenticate(action, &network) => result?,
        };
        match outcome {
            yggdrasil::SignIn::Choose(choice) if commit.is_pending() => {
                self.offer(target, choice, reply)
            }
            yggdrasil::SignIn::Choose(_) => reply.send(Reply::Cancelled),
            yggdrasil::SignIn::Complete(verified) => {
                self.save_profile(verified, target, reply, commit.clone())
                    .await
            }
        }
    }
    async fn save_profile(
        &self,
        verified: yggdrasil::VerifiedAccount,
        target: Target,
        reply: &Responder,
        commit: SignInCommit,
    ) -> Result<(), String> {
        let service = self.service.clone();
        let saved = super::run_storage(async move {
            service
                .remember_yggdrasil_with_commit(verified, target.expected, &commit)
                .await
        })
        .await?;
        self.finish(saved, reply).await
    }

    async fn finish(
        &self,
        outcome: Result<(AccountKey, Option<SelectionChange>), AccountError>,
        reply: &Responder,
    ) -> Result<(), String> {
        match outcome {
            Ok((key, selection)) => {
                self.snapshot(
                    |observation| reply.send(observation),
                    None,
                    Some(AccountCommit::new(
                        CommittedChange::SignedIn(key),
                        selection,
                    )),
                )
                .await
            }
            Err(AccountError::Cancelled) => reply.send(Reply::Cancelled),
            Err(error) => {
                reply.send(Reply::WriteUnchanged)?;
                Err(error.to_string())
            }
        }
    }

    async fn authenticate(
        &self,
        action: ThirdParty,
        network: &AuthHttp,
    ) -> Result<(Target, yggdrasil::SignIn), String> {
        let (target, outcome) = match action {
            ThirdParty::SignIn {
                url,
                username,
                password,
                target,
            } => {
                let target = self.validate(target).await?;
                (
                    target,
                    yggdrasil::sign_in(network, &url, &username, &password).await,
                )
            }
            ThirdParty::Choose { choice, profile } => {
                let (target, choice) = self
                    .choices
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&choice)
                    .ok_or(yggdrasil::YggdrasilError::Expired)
                    .map_err(|error| error.to_string())?;
                let target = self.validate(target).await?;
                (
                    target,
                    choice
                        .finish(network, profile)
                        .await
                        .map(yggdrasil::SignIn::Complete),
                )
            }
        };
        outcome
            .map(|outcome| (target, outcome))
            .map_err(|error| error.to_string())
    }

    fn offer(
        self: &Arc<Self>,
        target: Target,
        choice: yggdrasil::ProfileChoice,
        reply: &Responder,
    ) -> Result<(), String> {
        let profiles = choice
            .profiles()
            .iter()
            .map(|profile| Profile::new(profile.id(), profile.name().to_owned()))
            .collect();
        let id = ChoiceId::new(Uuid::new_v4());
        reply.send(Reply::Profiles {
            choice: id,
            profiles,
        })?;
        self.choices
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, (target, choice));
        let accounts = Arc::clone(self);

        tokio::task::spawn_local(async move {
            tokio::time::sleep(yggdrasil::CHOICE_TTL).await;
            accounts
                .choices
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id);
        });
        Ok(())
    }
}

pub(super) async fn authorize(
    method: Method,
    network: &impl AuthNetwork,
    reply: &Responder,
    bind: impl Future<Output = Result<BrowserCallback, CallbackError>>,
) -> Result<VerifiedAccount, String> {
    let callback = match method {
        Method::Device => None,
        Method::Browser => match bind.await {
            Ok(callback) => Some(callback),
            Err(CallbackError::Unavailable) => None,
            Err(error) => return Err(callback_message(error)),
        },
    };
    if let Some(callback) = callback {
        let flow = BrowserLogin::begin();
        reply.send(Reply::Browser {
            url: flow.url().to_owned(),
        })?;
        let code = callback
            .receive(flow.state())
            .await
            .map_err(callback_message)?;
        return flow
            .finish(network, &code)
            .await
            .map_err(|error| error.to_string());
    }
    let flow = DeviceLogin::begin(network)
        .await
        .map_err(|error| error.to_string())?;
    reply.send(Reply::Device {
        url: flow.url().to_owned(),
        code: flow.user_code().to_owned(),
    })?;
    flow.finish(network)
        .await
        .map_err(|error| error.to_string())
}

fn callback_message(error: CallbackError) -> String {
    match error {
        CallbackError::Unavailable => {
            "The browser callback port is unavailable. Try signing in with a device code."
        }
        CallbackError::TimedOut => "Browser sign-in timed out. Start sign-in again.",
        CallbackError::Denied => "Microsoft sign-in was declined.",
    }
    .into()
}
