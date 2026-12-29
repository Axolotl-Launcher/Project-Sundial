// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Attempt, Error, Failure, Forward, Terracotta, World, service};
use axlauncher_multiplayer::{GameStatus, SakuraGuest, local_game};
use std::time::Duration;

/// Polling interval of the room session monitor.
const MONITOR_TICK: std::time::Duration = Duration::from_millis(500);

impl Attempt {
    async fn poll(
        &self,
        connection: &mut Connection,
        refresh: bool,
        misses: &mut Misses,
    ) -> Result<(), Failure> {
        let healthy = match connection {
            Connection::Sakura(forward, world) => {
                self.worlds.verify(world)?;
                forward.live().map_err(service)?;
                true
            }
            Connection::Terracotta(helper, world) => {
                self.worlds.verify(world)?;
                misses.helper(helper.check().await)?
            }
            Connection::Guest(helper) => misses.helper(helper.check().await)?,
            Connection::Direct(..) => true,
        };
        if !healthy {
            self.update(|s| s.refresh_status(false));
            return Ok(());
        }
        if !refresh {
            return Ok(());
        }
        let status = connection.status().await?;
        if matches!(
            connection,
            Connection::Sakura(..) | Connection::Terracotta(..)
        ) {
            misses.observe(status.is_some(), Failure::Lost)?;
        }
        self.update(|s| s.refresh_status(status.is_some()));
        Ok(())
    }
    pub(super) async fn monitor(&self, connection: &mut Connection) -> Result<(), Failure> {
        let mut stop = self.signal.clone();
        let mut tick = 0;
        let mut misses = Misses::default();
        while !self.canceled() {
            tokio::select! {
                _ = stop.changed() => break,
                () = tokio::time::sleep(MONITOR_TICK) => {},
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
pub(super) struct Misses {
    helper: u8,
    status: u8,
}

impl Misses {
    pub(super) fn helper(&mut self, result: Result<(), Failure>) -> Result<bool, Failure> {
        match result {
            Ok(()) => self.observe(true, Failure::Helper),
            Err(Failure::Helper) => self.observe(false, Failure::Helper),
            Err(reason) => Err(reason),
        }
    }

    pub(super) fn observe(&mut self, healthy: bool, failure: Failure) -> Result<bool, Failure> {
        let count = if failure == Failure::Helper {
            &mut self.helper
        } else {
            &mut self.status
        };
        *count = if healthy { 0 } else { *count + 1 };
        if *count >= 3 {
            return Err(failure);
        }
        Ok(healthy)
    }
}

pub(super) enum Connection {
    Sakura(Box<Forward>, World),
    Terracotta(Box<Terracotta>, World),
    Guest(Box<Terracotta>),
    Direct(SakuraGuest),
}
impl Connection {
    async fn status(&mut self) -> Result<Option<GameStatus>, Failure> {
        match self {
            Self::Sakura(forward, world) => match forward.check().await {
                Ok(true) => Ok(local_game(world.port().get()).await),
                Ok(false) | Err(Error::Unavailable) => Ok(None),
                Err(error) => Err(service(error)),
            },
            Self::Terracotta(helper, _) | Self::Guest(helper) => Ok(helper.status().await),
            Self::Direct(guest) => Ok(guest.status().await),
        }
    }
    pub(super) async fn stop(self) -> Result<(), Failure> {
        match self {
            Self::Sakura(forward, _) => forward.stop().await.map_err(service),
            Self::Terracotta(helper, _) | Self::Guest(helper) => helper.stop().await,
            Self::Direct(..) => Ok(()),
        }
    }
}
