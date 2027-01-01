// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    AccountRuntime,
    model::{AccountKey, AccountSnapshot, Action, Change, ChoiceId, Identity, Reply, SignInCommit},
    response::{ObserveCommit, Responder},
    runtime::Request,
};
use axlauncher_network::DnsResolution;
use axlauncher_network_spi::ServiceHost;
use axlauncher_storage::DataDir;
use std::sync::Mutex;

pub struct Client {
    data: Mutex<DataDir>,
    runtime: AccountRuntime,
    dns: fn() -> DnsResolution,
}

impl Client {
    pub fn new(data: DataDir, runtime: AccountRuntime, dns: fn() -> DnsResolution) -> Self {
        Self {
            data: Mutex::new(data),
            runtime,
            dns,
        }
    }
    pub fn data_dir(&self) -> DataDir {
        self.data.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn update_paths(&self, data: &DataDir) {
        let mut active = self.data.lock().unwrap_or_else(|e| e.into_inner());
        if active.account_home() == data.account_home() {
            *active = data.clone();
        }
    }

    // no-trace: forwards a discard request to the existing account runtime span
    pub fn discard_choice(&self, choice: ChoiceId) {
        let (sender, _receiver) = tokio::sync::mpsc::channel(1);
        if self
            .runtime
            .submit(Request {
                data: self.data_dir(),
                dns: (self.dns)(),
                action: Action::DiscardChoice(choice),
                cancel: SignInCommit::default(),
                reply: Responder::new(sender, None),
            })
            .is_err()
        {}
    }
    pub async fn room_access(&self) -> Result<crate::rooms::Access, crate::rooms::Error> {
        match self.exchange(Action::SakuraRoom, None, None, |_| {}).await {
            Ok(Some(Reply::SakuraRoom(grant))) => grant.map(|access| *access),
            _ => Err(crate::rooms::Error::Unavailable),
        }
    }
    pub async fn external(
        &self,
        command: crate::external::Command,
        cancel: &SignInCommit,
        observe: Option<ObserveCommit>,
    ) -> Result<crate::external::Outcome, String> {
        match self
            .exchange(Action::External(command), Some(cancel), observe, |_| {})
            .await?
        {
            Some(Reply::External(outcome)) => Ok(outcome),
            None => Ok(crate::external::Outcome::Cancelled),
            _ => Err("The account service sent an invalid connection result.".into()),
        }
    }
    pub async fn change(
        &self,
        change: Change,
        observe: Option<ObserveCommit>,
    ) -> Result<(AccountSnapshot, Option<String>), String> {
        match self
            .exchange(Action::Change(change), None, observe, |_| {})
            .await?
        {
            Some(Reply::Snapshot {
                snapshot, notice, ..
            }) => Ok((snapshot, notice)),
            _ => Err("The account service sent an invalid snapshot.".into()),
        }
    }

    pub async fn sign_in(
        &self,
        action: Action,
        commit: &SignInCommit,
        observe: ObserveCommit,
        stage: impl FnMut(Reply),
    ) -> Result<Option<Reply>, String> {
        let choice = match &action {
            Action::Choose { choice, .. } => Some(*choice),
            _ => None,
        };
        let result = self
            .exchange(action, Some(commit), Some(observe), stage)
            .await;
        if !commit.is_pending()
            && let Some(choice) = choice
        {
            self.discard_choice(choice);
        }
        result
    }

    pub async fn resolve(
        &self,
        key: AccountKey,
        proxy: Option<ServiceHost>,
    ) -> Result<Identity, String> {
        match self
            .exchange(Action::Resolve { key, proxy }, None, None, |_| {})
            .await?
        {
            Some(Reply::Identity(identity)) => Ok(identity),
            _ => Err("The account service sent an invalid identity.".into()),
        }
    }

    pub async fn capes(
        &self,
        key: AccountKey,
        proxy: Option<ServiceHost>,
    ) -> Result<Vec<crate::model::Cape>, String> {
        match self
            .exchange(Action::Capes { key, proxy }, None, None, |_| {})
            .await?
        {
            Some(Reply::Capes(capes)) => Ok(capes),
            _ => Err("The account service sent an invalid cape list.".into()),
        }
    }

    async fn exchange(
        &self,
        action: Action,
        commit: Option<&SignInCommit>,
        observe: Option<ObserveCommit>,
        mut stage: impl FnMut(Reply),
    ) -> Result<Option<Reply>, String> {
        if commit.is_some_and(|commit| !commit.is_pending()) {
            return Ok(None);
        }

        let cancel = commit.cloned().unwrap_or_default();
        let mut guard = CancelOnDrop(Some(cancel.clone()));
        let (sender, mut receiver) = tokio::sync::mpsc::channel(5);
        self.runtime.submit(Request {
            data: self.data_dir(),
            dns: (self.dns)(),
            action,
            cancel,
            reply: Responder::new(sender, observe),
        })?;
        receive(&mut receiver, &mut guard, &mut stage).await
    }
}
async fn receive(
    receiver: &mut tokio::sync::mpsc::Receiver<Result<Reply, String>>,
    guard: &mut CancelOnDrop,
    stage: &mut impl FnMut(Reply),
) -> Result<Option<Reply>, String> {
    while let Some(result) = receiver.recv().await {
        match result? {
            progress @ (Reply::Browser { .. } | Reply::Device { .. }) => stage(progress),
            Reply::WriteUnchanged => (),
            Reply::Cancelled => return Ok(None),
            reply => {
                guard.0 = None;
                return Ok(Some(reply));
            }
        }
    }
    Err("Account service interrupted. Retry and sign in again for temporary accounts.".into())
}

struct CancelOnDrop(Option<SignInCommit>);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        if let Some(cancel) = &self.0 {
            cancel.cancel();
        }
    }
}
