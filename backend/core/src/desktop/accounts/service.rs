// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The desktop account facade and its committed observations.

use std::sync::Arc;
use std::{fmt, num::NonZeroU16};

use axlauncher_accounts::{
    Client, ObserveCommit,
    model::{Action, Identity, Reply},
};
use axlauncher_event::{
    EventCategory, EventOrigin, EventPayload, EventScope, LifecyclePhase, Reservation, ReserveError,
};
use axlauncher_network_spi::ServiceHost;
use axlauncher_observability::{TraceContext, instrument_result, metric};
use axlauncher_storage::DataDir;
use uuid::Uuid;

use super::data::DataRoot;
use super::events::{DesktopEvents, RequestCompletion, RootEvents, RootScope, publish_reserved};

pub use axlauncher_accounts::model::{
    Account, AccountCommit, AccountId, AccountKey, AccountSnapshot, Change, ChoiceId,
    CommittedChange, Method, Persistence, Profile, SelectionChange,
};
pub use axlauncher_network_spi::ServiceHost as SignInProxy;
mod sign_in;
pub use sign_in::{SignInCommit, SignInOutcome, SignInRequest, SignInStage};

/// Local launch identity for diagnostics; never contains a live access token.
#[derive(Clone)]
#[cfg(feature = "dev-tools")]
pub struct PreviewSession(pub(super) axlauncher_launch::plan::Session);

/// The account service committed a mutation before reading its next snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountCommitted(AccountCommit);

impl AccountCommitted {
    pub const fn commit(self) -> AccountCommit {
        self.0
    }
}

impl EventPayload for AccountCommitted {
    const CATEGORY: EventCategory = EventCategory::Account;
    const PHASE: LifecyclePhase = LifecyclePhase::Observed;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

#[derive(Debug)]
pub enum AccountRequestError {
    Admission(ReserveError),
    Worker(String),
}

impl fmt::Display for AccountRequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Admission(error) => error.fmt(formatter),
            Self::Worker(error) => formatter.write_str(error),
        }
    }
}

impl std::error::Error for AccountRequestError {}

impl From<ReserveError> for AccountRequestError {
    fn from(error: ReserveError) -> Self {
        Self::Admission(error)
    }
}

/// One desktop handle to the account service for the current OS user.
pub struct DesktopAccounts {
    client: Client,
    events: DesktopEvents,
    root: Arc<RootEvents>,
    session: Uuid,
}

/// User accounts remain available when game storage fails to load.
pub fn for_user(events: &DesktopEvents) -> Result<Arc<DesktopAccounts>, String> {
    if !crate::desktop::system_access::enabled() {
        return Err("User account storage is disabled in this process.".into());
    }
    let data = axlauncher_storage::AccountPaths::current()
        .and_then(|paths| paths.context())
        .map_err(|error| error.to_string())?;
    Ok(for_root(data, events))
}

/// A fresh handle keeps its session identity even across service restarts.
pub fn for_root(data: impl Into<DataRoot>, events: &DesktopEvents) -> Arc<DesktopAccounts> {
    let data = data.into().0;
    let data = if data.account_home().is_none() && !crate::desktop::system_access::enabled() {
        data.with_isolated_accounts()
    } else {
        data
    };
    let root = events.account_events(data.account_home());
    Arc::new(DesktopAccounts {
        client: Client::new(
            data,
            events.accounts.clone(),
            axlauncher_worker::dns_resolution,
        ),
        events: events.clone(),
        root,
        session: Uuid::new_v4(),
    })
}

impl DesktopAccounts {
    #[cfg(feature = "dev-tools")]
    pub fn preview(&self, account: &Account, proxy: Option<SignInProxy>) -> PreviewSession {
        PreviewSession(
            crate::launch_accounts::preview(account, &self.client.data_dir())
                .with_fallen_proxy(proxy),
        )
    }

    pub fn data_dir(&self) -> DataDir {
        self.client.data_dir()
    }

    pub fn update_paths(&self, data: &DataDir) {
        self.client.update_paths(data);
    }

    pub fn update_root_paths(&self, data: &DataRoot) {
        self.update_paths(&data.0);
    }

    pub fn discard_choice(&self, choice: ChoiceId) {
        self.client.discard_choice(choice);
    }

    pub(super) async fn capes(
        &self,
        key: AccountKey,
        proxy: Option<SignInProxy>,
    ) -> Result<Vec<axlauncher_accounts::model::Cape>, String> {
        self.client.capes(key, proxy).await
    }

    pub async fn change(
        &self,
        change: Change,
    ) -> Result<(AccountSnapshot, Option<String>), AccountRequestError> {
        let metrics = self.events.metrics();
        metrics.counter(metric::ACCOUNT_REQUESTS).inc();
        let result = instrument_result(
            "account.change",
            TraceContext::root(),
            self.change_inner(change),
        )
        .await;
        if result.is_err() {
            metrics.counter(metric::ACCOUNT_FAILURES).inc();
        }
        result
    }

    async fn change_inner(
        &self,
        change: Change,
    ) -> Result<(AccountSnapshot, Option<String>), AccountRequestError> {
        let receipt = if matches!(change, Change::Read) {
            None
        } else {
            Some(self.commit_receipt().await?)
        };
        self.client
            .change(change, receipt)
            .await
            .map_err(AccountRequestError::Worker)
    }

    pub async fn sign_in(
        &self,
        request: SignInRequest,
        commit: &SignInCommit,
        stage: impl FnMut(SignInStage),
    ) -> Result<Option<SignInOutcome>, AccountRequestError> {
        let metrics = self.events.metrics();
        metrics.counter(metric::ACCOUNT_REQUESTS).inc();
        let result = instrument_result(
            "account.sign_in",
            TraceContext::root(),
            self.sign_in_inner(request.into(), commit, stage),
        )
        .await;
        if result.is_err() {
            metrics.counter(metric::ACCOUNT_FAILURES).inc();
        }
        result
    }

    async fn sign_in_inner(
        &self,
        action: Action,
        commit: &SignInCommit,
        mut stage: impl FnMut(SignInStage),
    ) -> Result<Option<SignInOutcome>, AccountRequestError> {
        if !commit.is_pending() {
            return Ok(None);
        }
        let receipt = tokio::select! {
            biased;
            () = commit.0.cancelled() => {
                if let Action::Choose { choice, .. } = action {
                    self.discard_choice(choice);
                }
                return Ok(None);
            }
            receipt = self.commit_receipt() => receipt?,
        };
        let reply = self
            .client
            .sign_in(action, &commit.0, receipt, |reply| match reply {
                Reply::Browser { url } => stage(SignInStage::Browser { url }),
                Reply::Device { url, code } => stage(SignInStage::Device { url, code }),
                _ => (),
            })
            .await
            .map_err(AccountRequestError::Worker)?;
        match reply {
            Some(Reply::Snapshot { snapshot, .. }) => Ok(Some(SignInOutcome::Saved(snapshot))),
            Some(Reply::Profiles { choice, profiles }) if commit.is_pending() => {
                Ok(Some(SignInOutcome::Profiles { choice, profiles }))
            }
            Some(Reply::Profiles { choice, .. }) => {
                self.discard_choice(choice);
                Ok(None)
            }
            None => Ok(None),
            _ => Err(AccountRequestError::Worker(
                "The account service sent an invalid sign-in result.".into(),
            )),
        }
    }

    pub(super) async fn resolve(
        &self,
        key: AccountKey,
        proxy: Option<ServiceHost>,
    ) -> Result<Identity, String> {
        instrument_result("account.resolve", TraceContext::root(), async {
            self.client.resolve(key, proxy).await
        })
        .await
    }

    pub fn session(&self) -> Uuid {
        self.session
    }

    pub fn root(&self) -> RootScope {
        self.root.scope()
    }

    async fn commit_receipt(&self) -> Result<ObserveCommit, ReserveError> {
        let scope = self.root().event_scope();
        let slot = self.events.reserve(scope)?;
        let order = self.events.order_account_commits(&self.root).await?;
        let metrics = self.events.metrics();
        Ok(Box::new(move |commit| {
            let event = slot.envelope(EventOrigin::User, AccountCommitted(commit), None);
            publish_reserved(slot, event);
            metrics.counter(metric::ACCOUNT_COMMITS).inc();
            drop(order);
        }))
    }
}

/// An accepted account snapshot changed the view within the current desktop session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountSessionApplied {
    Initialized { root: RootScope, revision: u64 },
    Snapshot { root: RootScope, revision: u64 },
}

impl EventPayload for AccountSessionApplied {
    const CATEGORY: EventCategory = EventCategory::Account;
    const PHASE: LifecyclePhase = LifecyclePhase::Observed;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

/// Tracks the last account root accepted into the view across service replacements.
#[derive(Default)]
pub struct AccountRootSession(Option<RootScope>);

impl AccountRootSession {
    pub fn reserve_snapshot(events: &DesktopEvents) -> Result<AccountSnapshotSlot, ReserveError> {
        Ok(AccountSnapshotSlot(events.try_reserve(EventScope::System)?))
    }
}

/// Capacity held while the view waits for a credential-free account snapshot.
pub struct AccountSnapshotSlot(Reservation);

impl AccountSnapshotSlot {
    pub fn applied(
        self,
        session: &mut AccountRootSession,
        root: RootScope,
        revision: u64,
        changed: bool,
    ) {
        let change = if session.0 != Some(root) {
            session.0 = Some(root);
            AccountSessionApplied::Initialized { root, revision }
        } else if changed {
            AccountSessionApplied::Snapshot { root, revision }
        } else {
            return;
        };
        let event = self.0.envelope(EventOrigin::System, change, None);
        publish_reserved(self.0, event);
    }
}

/// A desktop account request has finished and its caller can consume the result.
#[derive(Clone, Copy)]
pub struct AccountRequestSettled;

impl EventPayload for AccountRequestSettled {
    const CATEGORY: EventCategory = EventCategory::Account;
    const PHASE: LifecyclePhase = LifecyclePhase::Completed;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

impl AccountRequestSettled {
    pub fn reserve(events: &DesktopEvents) -> Result<RequestCompletion<Self>, ReserveError> {
        RequestCompletion::reserve(events, Self)
    }
}

/// Account resolution finished and the matching account handle can load a fresh snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchAccountSettled(Uuid);

impl LaunchAccountSettled {
    pub const fn session(self) -> Uuid {
        self.0
    }
}

impl EventPayload for LaunchAccountSettled {
    const CATEGORY: EventCategory = EventCategory::Account;
    const PHASE: LifecyclePhase = LifecyclePhase::Observed;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

pub(super) async fn resolve_for_launch(
    service: &DesktopAccounts,
    resolve: impl Future<Output = Result<axlauncher_launch::plan::Session, String>>,
) -> Result<axlauncher_launch::plan::Session, AccountRequestError> {
    let scope = EventScope::System;
    let slot = service.events.reserve(scope)?;
    let result = resolve.await.map_err(AccountRequestError::Worker);
    let event = slot.envelope(
        EventOrigin::System,
        LaunchAccountSettled(service.session),
        None,
    );
    publish_reserved(slot, event);
    result
}
