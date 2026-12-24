// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! One room session per desktop, with private invitation and game state.
pub use super::events::rooms::{Active, Changed, Phase, Snapshot};
use super::{
    accounts::DesktopAccounts,
    events::{DesktopEvents, rooms::Attempt},
};
use axlauncher_accounts::rooms::{Access, Error, Forward};
pub use axlauncher_accounts::rooms::{Recovery, Selection};
pub use axlauncher_multiplayer::{Failure, Invite, Node, Probe, ProbeFailure, World};
use axlauncher_multiplayer::{GameStatus, Terracotta, join_sakura, local_game, public_game};
use axlauncher_storage::{AccountPaths, rooms::Lease};
use std::{num::NonZeroU16, path::PathBuf, sync::Arc, time::Duration};

pub enum Request {
    Discover {
        directory: PathBuf,
        reported: Option<NonZeroU16>,
    },
    Probe,
    Nodes,
    Recover(Recovery),
    Host {
        directory: PathBuf,
        world: World,
        source: PathBuf,
        selection: Selection,
        protected: bool,
    },
    Join {
        invite: Invite,
        player: String,
        source: Option<PathBuf>,
        node: Option<Node>,
    },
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
        let result = runtime.block_on(attempt.run(request, accounts.as_deref()));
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

fn ensure_target(world: &World, directory: &std::path::Path) -> Result<(), Failure> {
    world
        .belongs_to(directory)
        .then_some(())
        .ok_or(Failure::Ownership)
}
impl Attempt {
    async fn run(
        &self,
        request: Request,
        accounts: Option<&DesktopAccounts>,
    ) -> Result<(), Failure> {
        let mut stop = self.signal.clone();
        if self.canceled() {
            return Ok(());
        }
        let publishing = matches!(request, Request::Host { .. });
        let opening = tokio::select! {
            biased;
            _ = stop.changed() => Err(Failure::Interrupted),
            opened = tokio::time::timeout(Duration::from_secs(90), self.open(request, accounts)) => {
                opened.unwrap_or(Err(Failure::Timeout))
            }
        };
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

    async fn open(
        &self,
        request: Request,
        accounts: Option<&DesktopAccounts>,
    ) -> Result<Option<Connection>, Failure> {
        match request {
            Request::Probe => {
                let dns = axlauncher_worker::dns_resolution();
                self.registry.probes.refresh(dns, |p| self.probed(p)).await;
            }
            Request::Discover {
                directory,
                reported,
            } => {
                self.update(|s| s.world = None);
                let world = self.worlds.discover(&directory, reported).await?;
                self.update(|s| s.world = Some(world));
            }
            Request::Nodes => {
                self.update(|s| s.nodes.clear());
                let nodes = access(accounts).await?.options().await.map_err(service)?;
                self.update(|s| s.nodes = nodes);
            }
            Request::Recover(mode) => self.recover(accounts, mode).await?,
            Request::Host {
                world,
                directory,
                source,
                selection,
                protected,
            } => {
                self.update(|s| s.world = None);
                ensure_target(&world, &directory)?;
                let access = access(accounts).await?;
                let target = self.worlds.target(&world)?;
                self.update(|s| s.phase = Phase::Opening);
                let forward = Forward::host(access, &source, &selection, protected, target)
                    .await
                    .map_err(service)?;
                return self.host(world, forward).await.map(Some);
            }
            Request::Join {
                invite,
                player,
                source,
                node,
            } => {
                self.update(|s| s.phase = Phase::Opening);
                return self
                    .join(accounts, invite, player, source, node)
                    .await
                    .map(Some);
            }
        }
        Ok(None)
    }

    fn probed(&self, probe: Probe) {
        self.update(|view| view.probes.push(probe));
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

    async fn host(&self, world: World, forward: Forward) -> Result<Connection, Failure> {
        if let Err(reason) = self.worlds.verify(&world) {
            forward.stop().await.map_err(service)?;
            return Err(reason);
        }
        self.activate(Active {
            address: forward.address().to_owned(),
            invitation: Some(forward.invitation()),
            status: world.status.clone(),
            terracotta: false,
        });
        Ok(Connection::Host(Box::new(forward), world))
    }

    fn activate(&self, active: Active) {
        self.update(|s| {
            s.phase = Phase::Active;
            s.active = Some(active);
        })
    }
    async fn join(
        &self,
        accounts: Option<&DesktopAccounts>,
        invite: Invite,
        player: String,
        source: Option<PathBuf>,
        node: Option<Node>,
    ) -> Result<Connection, Failure> {
        if let Invite::Sakura { ref host, port, .. } = invite {
            let status = join_sakura(&invite).await?;
            self.activate(Active {
                address: invite.destination(),
                invitation: None,
                status,
                terracotta: false,
            });
            return Ok(Connection::Direct(host.clone(), port));
        }
        let source = source.ok_or(Failure::Helper)?;
        let dns = axlauncher_worker::dns_resolution();
        let joined = Terracotta::join(
            &paths(accounts)?,
            &source,
            &invite,
            &player,
            &self.registry.probes,
            dns,
            node,
        )
        .await;
        let probes = self.registry.probes.recent(dns).unwrap_or_default();
        self.update(|s| s.probes = probes);
        let (helper, address, status) = joined?;
        self.activate(Active {
            address,
            invitation: None,
            status,
            terracotta: true,
        });
        Ok(Connection::Guest(Box::new(helper)))
    }

    async fn poll(
        &self,
        connection: &mut Connection,
        refresh: bool,
        misses: &mut Misses,
    ) -> Result<(), Failure> {
        let healthy = match connection {
            Connection::Host(forward, world) => {
                self.worlds.verify(world)?;
                forward.live().map_err(service)?;
                true
            }
            Connection::Guest(helper) => misses.helper(helper.check().await)?,
            Connection::Direct(..) => true,
        };
        if !healthy {
            self.update(|s| refreshed(s, None));
            return Ok(());
        }
        if !refresh {
            return Ok(());
        }
        let status = connection.status().await?;
        if matches!(connection, Connection::Host(..)) {
            misses.observe(status.is_some(), Failure::Lost)?;
        }
        self.update(|s| refreshed(s, status));
        Ok(())
    }
    async fn monitor(&self, connection: &mut Connection) -> Result<(), Failure> {
        let mut stop = self.signal.clone();
        let mut tick = 0;
        let mut misses = Misses::default();
        while !self.canceled() {
            tokio::select! {
                _ = stop.changed() => break,
                () = tokio::time::sleep(Duration::from_millis(500)) => {},
            }
            tick = (tick + 1) % 16;
            let result = tokio::select! {
                _ = stop.changed() => break,
                result = self.poll(connection, tick == 0, &mut misses) => result,
            };
            result?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct Misses(u8);

impl Misses {
    fn helper(&mut self, result: Result<(), Failure>) -> Result<bool, Failure> {
        match result {
            Ok(()) => self.observe(true, Failure::Helper),
            Err(Failure::Helper) => self.observe(false, Failure::Helper),
            Err(reason) => Err(reason),
        }
    }

    fn observe(&mut self, healthy: bool, failure: Failure) -> Result<bool, Failure> {
        self.0 = if healthy { 0 } else { self.0 + 1 };
        if self.0 >= 3 {
            return Err(failure);
        }
        Ok(healthy)
    }
}

fn refreshed(s: &mut Snapshot, status: Option<GameStatus>) {
    s.phase = if status.is_some() {
        Phase::Active
    } else {
        Phase::Degraded
    };
    if let (Some(active), Some(status)) = (&mut s.active, status) {
        active.status = status;
    }
}

enum Connection {
    Host(Box<Forward>, World),
    Guest(Box<Terracotta>),
    Direct(String, NonZeroU16),
}
impl Connection {
    async fn status(&mut self) -> Result<Option<GameStatus>, Failure> {
        match self {
            Self::Host(forward, world) => match forward.check().await {
                Ok(true) => Ok(local_game(world.port().get()).await),
                Ok(false) | Err(Error::Unavailable) => Ok(None),
                Err(error) => Err(service(error)),
            },
            Self::Guest(helper) => Ok(helper.status().await),
            Self::Direct(host, port) => Ok(public_game(host, port.get()).await),
        }
    }
    async fn stop(self) -> Result<(), Failure> {
        match self {
            Self::Host(forward, _) => forward.stop().await.map_err(service),
            Self::Guest(helper) => helper.stop().await,
            Self::Direct(..) => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/launching/rooms.rs"]
mod tests;
