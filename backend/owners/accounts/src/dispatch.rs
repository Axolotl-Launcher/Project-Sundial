use std::sync::{Arc, Mutex};

use crate::model::{
    AccountCommit, AccountId, AccountKey, Action, Change, CommittedChange, Identity, LauncherId,
    Reply, SelectionChange,
};
use crate::runtime::{Responder, blocking};
use axlauncher_network::DnsResolution;
use axlauncher_network::auth::AuthHttp;
use axlauncher_network_spi::ServiceHost;
use axlauncher_network_spi::auth::AuthNetwork;
use axlauncher_spi::Cancellation;
use axlauncher_spi::credentials::CredentialStore;
use axlauncher_storage::{DataDir, SystemCredentials};
use base64::{Engine as _, engine::general_purpose::STANDARD};

use crate::accounts::{AccountError, AccountService, LaunchIdentity, yggdrasil};

mod login;

#[derive(Clone, Default)]
pub(crate) struct Session {
    service: Arc<tokio::sync::OnceCell<Arc<AccountService<SystemCredentials>>>>,
    choices: Arc<Mutex<login::Choices>>,
}

impl Session {
    pub async fn handle(
        self,
        data: DataDir,
        dns: DnsResolution,
        action: Action,
        reply: Arc<Responder>,
        cancel: Cancellation,
    ) -> Result<(), String> {
        let service = self
            .service
            .get_or_try_init(|| async move {
                blocking(move || AccountService::new(data, SystemCredentials))
                    .await?
                    .map(Arc::new)
                    .map_err(|e| e.to_string())
            })
            .await?;
        let accounts = Arc::new(Accounts {
            service: Arc::clone(service),
            choices: self.choices,
            dns,
        });
        accounts.dispatch(action, reply, cancel).await
    }
}

struct Accounts<Store> {
    service: Arc<AccountService<Store>>,
    choices: Arc<Mutex<login::Choices>>,
    dns: DnsResolution,
}

impl<Store: CredentialStore + Send + Sync + 'static> Accounts<Store> {
    #[cfg(test)]
    fn new(data: DataDir, store: Store) -> Result<Self, AccountError> {
        Ok(Self {
            service: Arc::new(AccountService::new(data, store)?),
            choices: Default::default(),
            dns: Default::default(),
        })
    }
    async fn dispatch(
        self: Arc<Self>,
        action: Action,
        reply: Arc<Responder>,
        cancel: Cancellation,
    ) -> Result<(), String> {
        let commit = &cancel;
        match action {
            Action::Change(change) => self.change(change, &reply, &cancel).await,
            Action::Microsoft {
                launcher,
                method,
                expected,
                proxy,
            } => {
                self.microsoft(
                    method,
                    login::Target::new(launcher, expected),
                    proxy,
                    &reply,
                    commit,
                )
                .await
            }
            Action::Yggdrasil {
                launcher,
                url,
                username,
                password,
                expected,
            } => {
                self.third_party(
                    login::ThirdParty::SignIn {
                        url,
                        username,
                        password,
                        target: login::Target::new(launcher, expected),
                    },
                    &reply,
                    commit,
                )
                .await
            }
            Action::Choose { choice, profile } => {
                self.third_party(
                    login::ThirdParty::Choose {
                        choice,
                        profile: profile.id(),
                    },
                    &reply,
                    commit,
                )
                .await
            }
            Action::DiscardChoice(choice) => {
                self.choices
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&choice);
                Ok(())
            }
            Action::Capes { key, proxy } => {
                run_storage(async move { self.capes(key, proxy, &reply).await }).await?
            }
            Action::Resolve { key, proxy } => {
                run_storage(async move { self.resolve(key, proxy, &reply, &cancel).await }).await?
            }
        }
    }

    async fn capes(
        &self,
        key: AccountKey,
        proxy: Option<ServiceHost>,
        reply: &Responder,
    ) -> Result<(), String> {
        let network = self
            .skin_network(proxy)
            .map_err(|error| error.to_string())?;
        let capes = self
            .service
            .capes(key, &network)
            .await
            .map_err(|error| error.to_string())?;
        reply.send(Reply::Capes(capes))
    }

    async fn change(
        self: &Arc<Self>,
        change: Change,
        reply: &Responder,
        cancel: &Cancellation,
    ) -> Result<(), String> {
        let writes = !matches!(change, Change::Read);
        if !cancel.is_pending() || (writes && !cancel.begin_commit()) {
            return reply.send(Reply::Cancelled);
        }
        let service = self.clone();
        let (committed, notice) =
            match run_storage(async move { service.apply(change).await }).await? {
                Ok((committed, notice)) => (committed, notice.map(str::to_owned)),
                Err(error) => (None, Some(error.to_string())),
            };
        if writes && committed.is_none() {
            reply.send(Reply::WriteUnchanged)?;
        }
        self.snapshot(|observation| reply.send(observation), notice, committed)
            .await
    }

    async fn apply(
        &self,
        change: Change,
    ) -> Result<(Option<AccountCommit>, Option<&'static str>), AccountError> {
        let committed = match change {
            Change::Read => None,
            Change::Skin { key, edit, proxy } => {
                let network = || self.skin_network(proxy);
                self.service.edit_skin(key, edit, network).await?;
                Some(AccountCommit::new(CommittedChange::SkinChanged(key), None))
            }
            Change::CreateLauncher { name } => {
                let launcher = self.service.create_launcher(&name)?;
                Some(AccountCommit::new(
                    CommittedChange::LauncherCreated(launcher),
                    Some(SelectionChange::Launcher {
                        launcher,
                        minecraft: None,
                    }),
                ))
            }
            Change::SelectLauncher(id) => self.service.select_launcher(id)?.map(|selection| {
                AccountCommit::new(CommittedChange::LauncherSelected(id), Some(selection))
            }),
            Change::SwitchPlayer(key) => {
                self.service
                    .switch_player(key)?
                    .then_some(AccountCommit::new(
                        CommittedChange::LauncherSelected(key.launcher()),
                        Some(SelectionChange::Launcher {
                            launcher: key.launcher(),
                            minecraft: Some(key.id()),
                        }),
                    ))
            }
            Change::AddOffline {
                launcher,
                name,
                uuid,
            } => {
                let key = self.service.add_offline(launcher, &name, Some(&uuid))?;
                Some(AccountCommit::new(
                    CommittedChange::OfflineAdded(key),
                    Some(SelectionChange::Minecraft {
                        launcher,
                        selected: Some(key.id()),
                    }),
                ))
            }
            Change::Select { launcher, id } => self.select_account(launcher, id)?,
            Change::Remove(key) => {
                let (cleared, selection) = self.service.remove(key).await?;
                let notice = (!cleared).then_some(
                    "The account was removed. The launcher will retry clearing its system credential.",
                );
                let committed = AccountCommit::new(CommittedChange::Removed(key), selection);
                return Ok((Some(committed), notice));
            }
        };
        Ok((committed, None))
    }

    fn select_account(
        &self,
        launcher: LauncherId,
        id: Option<AccountId>,
    ) -> Result<Option<AccountCommit>, AccountError> {
        if !self.service.select(launcher, id)? {
            return Ok(None);
        }
        let change = CommittedChange::MinecraftSelected {
            launcher,
            selected: id,
        };
        let selection = SelectionChange::Minecraft {
            launcher,
            selected: id,
        };
        Ok(Some(AccountCommit::new(change, Some(selection))))
    }

    fn skin_network(&self, proxy: Option<ServiceHost>) -> Result<AuthHttp, AccountError> {
        auth(self.dns, proxy).map_err(|_| {
            AccountError::Microsoft(crate::accounts::microsoft::MicrosoftError::Unavailable(
                "Minecraft",
            ))
        })
    }

    async fn snapshot(
        &self,
        mut send: impl FnMut(Reply) -> Result<(), String>,
        notice: Option<String>,
        committed: Option<AccountCommit>,
    ) -> Result<(), String> {
        if let Some(committed) = committed {
            send(Reply::Committed(committed))?;
        }
        let service = self.service.clone();
        let snapshot = run_storage(async move { service.snapshot().await })
            .await?
            .map_err(|error| error.to_string())?;
        send(Reply::Snapshot { snapshot, notice })
    }

    async fn resolve(
        &self,
        key: AccountKey,
        proxy: Option<ServiceHost>,
        reply: &Responder,
        cancel: &Cancellation,
    ) -> Result<(), String> {
        if !key.id().is_online() {
            return reply.send(self.offline_reply(key, cancel)?);
        }
        let network = auth(self.dns, proxy)?;
        reply.send(self.launch_reply(key, &network, cancel).await?)
    }

    fn offline_reply(&self, key: AccountKey, cancel: &Cancellation) -> Result<Reply, String> {
        if !cancel.begin_commit() {
            return Ok(Reply::Cancelled);
        }
        let (name, skin) = self
            .service
            .offline_player(key)
            .map_err(|error| error.to_string())?;
        Ok(Reply::Identity(Identity::Offline { name, skin }))
    }

    async fn launch_reply(
        &self,
        key: AccountKey,
        network: &impl AuthNetwork,
        cancel: &Cancellation,
    ) -> Result<Reply, String> {
        let identity = tokio::select! {
            biased;
            () = cancel.cancelled() => return Ok(Reply::Cancelled),
            result = self.launch_identity(key, network) => result?,
        };
        Ok(if cancel.begin_commit() {
            Reply::Identity(identity)
        } else {
            Reply::Cancelled
        })
    }

    async fn launch_identity(
        &self,
        key: AccountKey,
        network: &impl AuthNetwork,
    ) -> Result<Identity, String> {
        let identity = self
            .service
            .resolve(key, network)
            .await
            .map_err(|error| error.to_string())?;
        Ok(match identity {
            LaunchIdentity::Microsoft {
                account,
                access_token,
                xuid,
            } => Identity::Microsoft {
                name: account.name().to_owned(),
                access_token,
                xuid,
            },
            LaunchIdentity::Yggdrasil {
                account,
                access_token,
            } => {
                let server = account
                    .server()
                    .ok_or("The third-party account is missing its server.")?;
                let metadata = yggdrasil::launch_metadata(network, server)
                    .await
                    .map_err(|error| error.to_string())?;
                Identity::Yggdrasil {
                    name: account.name().to_owned(),
                    access_token,
                    url: server.url().to_owned(),
                    metadata: STANDARD.encode(metadata),
                }
            }
        })
    }
}

async fn run_storage<T: Send + 'static>(
    future: impl Future<Output = T> + Send + 'static,
) -> Result<T, String> {
    let runtime = tokio::runtime::Handle::current();
    blocking(move || runtime.block_on(future)).await
}

fn auth(dns: DnsResolution, proxy: Option<ServiceHost>) -> Result<AuthHttp, String> {
    AuthHttp::desktop(dns)
        .map(|network| network.with_fallen_proxy(proxy))
        .map_err(|_| "Could not initialize online sign-in.".to_owned())
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/accounts/src/dispatch.rs"]
mod tests;
