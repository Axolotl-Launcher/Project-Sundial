use std::sync::Arc;

use crate::desktop::accounts::{
    self, AccountKey, AccountRequestError, DesktopAccounts, SignInProxy,
};
use crate::desktop::composition::DesktopDrivers;
use crate::desktop::downloads::untracked;
use crate::launch_accounts;

use super::{DownloadOptions, LaunchFailure, Session};

pub enum Player {
    Offline(Session),
    Saved {
        service: Arc<DesktopAccounts>,
        key: AccountKey,
        fallen_proxy: Option<SignInProxy>,
    },
}

impl Player {
    pub fn offline(name: impl Into<String>) -> Self {
        Self::Offline(Session::offline(name.into()))
    }
}

pub(super) async fn resolve_session(
    player: Player,
    options: DownloadOptions,
    drivers: DesktopDrivers,
) -> Result<Session, LaunchFailure> {
    let (service, key, fallen_proxy) = match player {
        Player::Offline(session) => return Ok(session),
        Player::Saved {
            service,
            key,
            fallen_proxy,
        } => (service, key, fallen_proxy),
    };
    accounts::resolve_for_launch(
        &service,
        saved_session(&service, key, options, fallen_proxy, drivers),
    )
    .await
    .map_err(|error| match error {
        AccountRequestError::Admission(error) => LaunchFailure::Admission(error),
        AccountRequestError::Service(error) => LaunchFailure::Failed(error),
    })
}

async fn saved_session(
    service: &DesktopAccounts,
    key: AccountKey,
    options: DownloadOptions,
    fallen_proxy: Option<SignInProxy>,
    drivers: DesktopDrivers,
) -> Result<Session, String> {
    let identity = service.resolve(key, fallen_proxy.clone()).await?;
    let data = service.data_dir();
    launch_accounts::prepare(identity, key.id(), &data, &untracked(&options, drivers))
        .await
        .map(|session| session.with_fallen_proxy(fallen_proxy))
}
