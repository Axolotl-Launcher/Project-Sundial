// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! One room session per desktop, with private invitation and game state.
pub use super::events::rooms::{Active, Changed, Phase, Snapshot};
use super::{
    accounts::DesktopAccounts,
    events::{DesktopEvents, rooms::Attempt},
};
use axlauncher_accounts::rooms::{Access, Error, Forward};
pub use axlauncher_accounts::rooms::{Recovery, SakuraNode, Selection};
pub use axlauncher_multiplayer::{Failure, Invite, Node, Probe, ProbeFailure, World};
use axlauncher_multiplayer::{RoomClient, Terracotta, join_sakura};
use axlauncher_storage::{AccountPaths, rooms::Lease};
use std::{path::PathBuf, sync::Arc, time::Duration};

#[path = "rooms/helpers.rs"]
mod helpers;
#[path = "rooms/session.rs"]
mod session;
use session::Connection;

pub const MAX_JOIN_RETRIES: u8 = 5;
const OPEN_TIMEOUT: Duration = Duration::from_secs(90);
const RETRY_DELAY: Duration = Duration::from_millis(500);

pub enum Request {
    Probe,
    Nodes,
    Recover(Recovery),
    HostSakura {
        world: World,
        source: Option<PathBuf>,
        selection: SakuraNode,
        protected: bool,
    },
    HostTerracotta {
        world: World,
        player: String,
        source: Option<PathBuf>,
        node: Option<Node>,
    },
    Join {
        invite: Invite,
        player: String,
        source: Option<PathBuf>,
    },
}

impl Request {
    fn retries(&self, error: Failure) -> bool {
        matches!(
            self,
            Self::Join {
                invite: Invite::Terracotta { .. },
                ..
            }
        ) && matches!(
            error,
            Failure::HostOffline | Failure::Timeout | Failure::Unreachable
        )
    }
}

pub fn snapshot(events: &DesktopEvents) -> Snapshot {
    events.room_snapshot()
}

pub fn stop(events: &DesktopEvents) {
    events.stop_room()
}

pub fn retry_cleanup(service: &Arc<DesktopAccounts>) {
    if service.room_cleanup_pending() {
        match start(
            service.room_events(),
            Some(service.clone()),
            Request::Recover(Recovery::Automatic),
        ) {
            Ok(()) | Err(Failure::Busy) => {}
            Err(error) => tracing::debug!(?error, "Could not start tunnel cleanup"),
        }
    }
}

pub fn start(
    events: &DesktopEvents,
    accounts: Option<Arc<DesktopAccounts>>,
    request: Request,
) -> Result<(), Failure> {
    let mut attempt = Attempt::begin(events, matches!(request, Request::Probe))?;
    let runtime = events.runtime();
    let task = move || {
        let result = runtime.drive_owner_work(attempt.run(request, accounts.as_deref()));
        attempt.finish(result);
    };
    drop(events.runtime().0.spawn_blocking(task));
    Ok(())
}

fn service(error: Error) -> Failure {
    match error {
        Error::Login => Failure::Login,
        Error::Busy => Failure::Busy,
        Error::Quota => Failure::Quota,
        Error::NoNodes => Failure::NoNodes,
        Error::Restricted => Failure::Restrictions,
        Error::Unavailable => Failure::Unreachable,
        Error::Storage => Failure::Storage,
        Error::Cleanup => Failure::Cleanup,
        Error::Changed => Failure::Ownership,
        Error::Client => Failure::Client,
        Error::Target => Failure::Closed,
    }
}

fn paths(accounts: Option<&DesktopAccounts>) -> Result<AccountPaths, Failure> {
    let data = accounts.ok_or(Failure::Storage)?.data_dir();
    AccountPaths::for_data(&data).map_err(|_| Failure::Storage)
}

async fn access(accounts: Option<&DesktopAccounts>) -> Result<Access, Failure> {
    accounts
        .ok_or(Failure::Login)?
        .room_access()
        .await
        .map_err(service)
}

impl Attempt {
    async fn run(
        &self,
        request: Request,
        accounts: Option<&DesktopAccounts>,
    ) -> Result<(), Failure> {
        if self.canceled() {
            return Ok(());
        }
        let mut stop = self.signal.clone();
        let client = tokio::select! {
            biased;
            _ = stop.changed() => return Ok(()),
            result = self.prepare_client(&request, accounts) => result?,
        };
        let publishing = matches!(request, Request::HostSakura { .. });
        let opening = self
            .connect(&request, OPEN_TIMEOUT, || {
                self.open(&request, accounts, client.as_ref())
            })
            .await;
        // A guest's invitation can contain a password. Monitoring needs only the connection.
        drop(request);
        let result = match opening {
            Ok(Some(mut connection)) => {
                let outcome = self.monitor(&mut connection).await;
                self.update(|s| s.phase = Phase::Stopping);
                connection.stop().await.and(outcome)
            }
            Ok(None) => Ok(()),
            Err(reason)
                if publishing && matches!(reason, Failure::Interrupted | Failure::Timeout) =>
            {
                self.recover(accounts, Recovery::Automatic)
                    .await
                    .and(Err(reason))
            }
            Err(reason) => Err(reason),
        };
        if let Ok(paths) = paths(accounts) {
            self.cleanup(Lease::pending(&paths).unwrap_or(true));
        }
        result
    }

    async fn connect<T, F: Future<Output = Result<T, Failure>>>(
        &self,
        request: &Request,
        limit: Duration,
        mut open: impl FnMut() -> F,
    ) -> Result<T, Failure> {
        let mut stop = self.signal.clone();
        if matches!(request, Request::Join { .. }) {
            self.update(|s| s.phase = Phase::Opening);
        }
        let mut retries = 0;
        loop {
            let result = tokio::select! {
                biased;
                _ = stop.changed() => return Err(Failure::Interrupted),
                result = tokio::time::timeout(limit, open()) => result.unwrap_or(Err(Failure::Timeout)),
            };
            match result {
                Err(e) if retries < MAX_JOIN_RETRIES && request.retries(e) => retries += 1,
                outcome => return outcome,
            }
            self.update(|s| s.phase = Phase::Retrying(retries));
            tokio::select! {
                biased;
                _ = stop.changed() => return Err(Failure::Interrupted),
                () = tokio::time::sleep(RETRY_DELAY) => {}
            }
        }
    }

    async fn open(
        &self,
        request: &Request,
        accounts: Option<&DesktopAccounts>,
        client: Option<&RoomClient>,
    ) -> Result<Option<Connection>, Failure> {
        match request {
            Request::Probe => {
                let dns = axlauncher_worker::dns_resolution();
                self.registry.probes.refresh(dns, |p| self.probed(p)).await;
            }
            Request::Nodes => {
                self.update(|s| s.nodes.clear());
                let nodes = access(accounts).await?.options().await.map_err(service)?;
                self.update(|s| s.nodes = nodes);
            }
            Request::Recover(mode) => self.recover(accounts, *mode).await?,
            Request::HostSakura {
                world,
                selection,
                protected,
                ..
            } => {
                let source = &client.ok_or(Failure::Helper)?.executable;
                let access = access(accounts).await?;
                let target = self.worlds.target(world).await?;
                self.update(|s| s.phase = Phase::Opening);
                let forward = Forward::host(access, source, selection, *protected, target)
                    .await
                    .map_err(service)?;
                return self.host_sakura(world.clone(), forward).await.map(Some);
            }
            Request::HostTerracotta {
                world,
                player,
                node,
                ..
            } => {
                let source = client.ok_or(Failure::Helper)?;
                let connection = self
                    .host_terracotta(accounts, world, player, source, *node)
                    .await?;
                return Ok(Some(connection));
            }
            Request::Join { invite, player, .. } => {
                let connection = self.join(accounts, invite, player, client).await?;
                return Ok(Some(connection));
            }
        }
        Ok(None)
    }

    async fn recover(
        &self,
        accounts: Option<&DesktopAccounts>,
        mode: Recovery,
    ) -> Result<(), Failure> {
        let paths = paths(accounts)?;
        if Lease::pending(&paths).map_err(|_| Failure::Storage)? {
            self.update(|s| s.cleanup = true);
            let session = access(accounts).await?;
            session
                .reconcile_tunnel(mode)
                .await
                .map_err(|_| Failure::Cleanup)?;
        }
        self.update(|s| s.cleanup = false);
        Ok(())
    }

    async fn host_sakura(&self, world: World, forward: Forward) -> Result<Connection, Failure> {
        if let Err(reason) = self.worlds.verify(&world) {
            forward.stop().await.map_err(service)?;
            return Err(reason);
        }
        self.activate(Active::Sakura {
            address: forward.address().to_owned(),
            invitation: forward.invitation(),
        });
        Ok(Connection::Sakura(Box::new(forward), world))
    }

    async fn host_terracotta(
        &self,
        accounts: Option<&DesktopAccounts>,
        world: &World,
        player: &str,
        source: &RoomClient,
        node: Option<Node>,
    ) -> Result<Connection, Failure> {
        self.update(|s| s.phase = Phase::Opening);
        let dns = axlauncher_worker::dns_resolution();
        let opened = Terracotta::host(
            &paths(accounts)?,
            source,
            (&self.worlds, world),
            player,
            node,
            &self.registry.probes,
            dns,
        )
        .await;
        let probes = self.registry.probes.recent(dns).unwrap_or_default();
        self.update(|s| s.probes = probes);
        let (helper, code, node) = opened?;
        if let Err(error) = self.worlds.target(world).await {
            helper.stop().await?;
            return Err(error);
        }
        self.activate(Active::Terracotta { code, node });
        Ok(Connection::Terracotta(Box::new(helper), world.clone()))
    }

    async fn join(
        &self,
        accounts: Option<&DesktopAccounts>,
        invite: &Invite,
        player: &str,
        source: Option<&RoomClient>,
    ) -> Result<Connection, Failure> {
        let dns = axlauncher_worker::dns_resolution();
        if let Invite::Sakura { .. } = invite {
            let guest = join_sakura(invite, dns).await?;
            self.activate(Active::Guest {
                address: invite.destination(),
            });
            return Ok(Connection::Direct(guest));
        }
        let source = source.ok_or(Failure::Helper)?;
        let joined = Terracotta::join(
            &paths(accounts)?,
            source,
            invite,
            player,
            &self.registry.probes,
            dns,
        )
        .await;
        let probes = self.registry.probes.recent(dns).unwrap_or_default();
        self.update(|s| s.probes = probes);
        let (helper, address, _) = joined?;
        self.activate(Active::Guest { address });
        Ok(Connection::Guest(Box::new(helper)))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/launching/rooms.rs"]
mod tests;
