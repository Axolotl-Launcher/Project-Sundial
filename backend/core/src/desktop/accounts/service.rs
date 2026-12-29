// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The desktop account facade and its committed observations.

use std::sync::Arc;
use std::{fmt, num::NonZeroU16};

use axlauncher_accounts::{
    Client, ObserveCommit,
    model::{Action, Identity, Reply, SignInCommit as Cancellation},
};
use axlauncher_event::{
    EventCategory, EventOrigin, EventPayload, EventScope, LifecyclePhase, ReserveError,
};
use axlauncher_network_spi::ServiceHost;
use axlauncher_observability::{TraceContext, instrument_result, metric};
use axlauncher_storage::DataDir;
use uuid::Uuid;

use super::data::DataRoot;
use super::events::{DesktopEvents, RootEvents, RootScope, publish_reserved};

pub use super::events::accounts::{
    AccountRequestSettled, AccountRootSession, AccountSessionApplied, AccountSnapshotSlot,
    LaunchAccountSettled,
};
pub use axlauncher_accounts::external;
pub use axlauncher_accounts::model::{
    Account, AccountCommit, AccountId, AccountKey, AccountSnapshot, Change, ChoiceId,
    CommittedChange, Method, Persistence, Profile, SelectionChange,
};

/// GPUI exposes files only. Resolve the native drop on the background executor,
/// keeping untrusted text out of UI state and event payloads.
pub fn dropped_server(window: Option<u32>) -> Option<&'static str> {
    #[cfg(target_os = "linux")]
    {
        let text = axlauncher_launch::take_drop_text(window?)?;
        axlauncher_accounts::dropped_server(&text)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _window = window;
        None
    }
}
pub use axlauncher_network_spi::ServiceHost as SignInProxy;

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
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::OBSERVE_ONLY;
    const CATEGORY: EventCategory = EventCategory::Account;
    const PHASE: LifecyclePhase = LifecyclePhase::Observed;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

#[derive(Debug)]
pub enum AccountRequestError {
    Admission(ReserveError),
    Service(String),
}

impl fmt::Display for AccountRequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Admission(error) => error.fmt(formatter),
            Self::Service(error) => formatter.write_str(error),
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
    let data = axlauncher_storage::AccountPaths::context().map_err(|error| error.to_string())?;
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
            events.account_runtime(),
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

    pub fn update_root_paths(&self, data: &DataRoot) {
        self.client.update_paths(&data.0);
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

    pub async fn external(
        &self,
        command: external::Command,
        cancel: &SignInCommit,
    ) -> Result<external::Outcome, AccountRequestError> {
        let receipt = if command.writes() {
            Some(self.commit_receipt().await?)
        } else {
            None
        };
        self.client
            .external(command, &cancel.0, receipt)
            .await
            .map_err(AccountRequestError::Service)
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
            .map_err(AccountRequestError::Service)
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
            .map_err(AccountRequestError::Service)?;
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
            _ => Err(AccountRequestError::Service(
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

    pub fn room_cleanup_pending(&self) -> bool {
        self.events.room_pending()
    }
    pub(super) fn room_events(&self) -> &DesktopEvents {
        &self.events
    }
    pub(super) async fn room_access(
        &self,
    ) -> Result<axlauncher_accounts::rooms::Access, axlauncher_accounts::rooms::Error> {
        self.client.room_access().await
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

pub(super) async fn resolve_for_launch(
    service: &DesktopAccounts,
    resolve: impl Future<Output = Result<axlauncher_launch::plan::Session, String>>,
) -> Result<axlauncher_launch::plan::Session, AccountRequestError> {
    let scope = EventScope::System;
    let slot = service.events.reserve(scope)?;
    let result = resolve.await.map_err(AccountRequestError::Service);
    let event = slot.envelope(
        EventOrigin::System,
        LaunchAccountSettled(service.session),
        None,
    );
    publish_reserved(slot, event);
    result
}

#[derive(Clone, Default)]
pub struct SignInCommit(Cancellation);

impl SignInCommit {
    pub fn cancel(&self) {
        self.0.cancel();
    }

    pub fn is_pending(&self) -> bool {
        self.0.is_pending()
    }

    pub fn is_saving(&self) -> bool {
        self.0.is_saving()
    }
}

pub enum SignInRequest {
    Microsoft {
        method: Method,
        expected: Option<AccountKey>,
        proxy: Option<SignInProxy>,
    },
    Yggdrasil {
        url: String,
        username: String,
        password: String,
        expected: Option<AccountKey>,
    },
    Choose {
        choice: ChoiceId,
        profile: Profile,
    },
}

impl From<SignInRequest> for Action {
    fn from(request: SignInRequest) -> Self {
        match request {
            SignInRequest::Microsoft {
                method,
                expected,
                proxy,
            } => Self::Microsoft {
                method,
                expected,
                proxy,
            },
            SignInRequest::Yggdrasil {
                url,
                username,
                password,
                expected,
            } => Self::Yggdrasil {
                url,
                username,
                password,
                expected,
            },
            SignInRequest::Choose { choice, profile } => Self::Choose { choice, profile },
        }
    }
}

pub enum SignInStage {
    Browser { url: String },
    Device { url: String, code: String },
}

pub enum SignInOutcome {
    Saved(AccountSnapshot),
    Profiles {
        choice: ChoiceId,
        profiles: Vec<Profile>,
    },
}
