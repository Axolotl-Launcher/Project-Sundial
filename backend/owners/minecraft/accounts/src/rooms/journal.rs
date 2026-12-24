// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Access, Error, Lease, Recovery, Resource, Tunnel};
use axlauncher_network_spi::auth::AuthNetwork;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[derive(Deserialize, Serialize, PartialEq, Eq, Clone, Copy)]
enum Phase {
    Creating,
    Created,
    Forwarding,
    Deleting,
    KickFailed,
}
#[derive(Deserialize, Serialize)]
pub(super) struct Intent {
    pub user: String,
    attempt: Uuid,
    marker: Uuid,
    node: u32,
    port: u16,
    protected: bool,
    phase: Phase,
    id: Option<u64>,
    created: u64,
    absent_since: Option<u64>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Intent {
    pub(super) fn read(lease: &Lease) -> Result<Option<Self>, Error> {
        let data = lease.read().map_err(|_| Error::Storage)?;
        data.map(|b| serde_json::from_slice(&b).map_err(|_| Error::Storage))
            .transpose()
    }
    pub(super) fn new(user: String, node: u32, port: u16, protected: bool) -> Self {
        Self {
            user,
            node,
            port,
            protected,
            attempt: Uuid::new_v4(),
            marker: Uuid::new_v4(),
            phase: Phase::Creating,
            id: None,
            created: now(),
            absent_since: None,
        }
    }
    fn transition(&mut self, phase: Phase, id: Option<u64>) {
        self.phase = phase;
        self.reset_absence();
        self.id = id.or(self.id);
    }
    fn reset_absence(&mut self) {
        self.absent_since = None;
    }
    fn confirmed_absent(&mut self, mode: Recovery) -> bool {
        if !matches!(self.phase, Phase::Creating | Phase::KickFailed) {
            return true;
        }
        // A late create or delayed kick can outlive the first successful list.
        let current = now();
        let first = self.absent_since.get_or_insert(current);
        *first = (*first).min(current);
        mode == Recovery::Retry && current.saturating_sub(*first) >= 30
    }
    fn name(&self) -> String {
        format!("axl{}", &self.attempt.simple().to_string()[..12])
    }
    fn note(&self) -> String {
        format!("axolotl-{}", self.marker.simple())
    }
    fn matches(&self, t: &Tunnel) -> bool {
        t.name == self.name()
            && t.note.as_deref() == Some(&self.note())
            && t.node == self.node
            && t.kind == "tcp"
            && t.local_ip.as_deref() == Some("127.0.0.1")
            && t.local_port == Some(self.port)
            && self.id.is_none_or(|id| t.id == id)
            && t.id != 0
    }
    fn find<'a>(&self, list: &'a [Tunnel]) -> Result<Option<&'a Tunnel>, Error> {
        let mut possible = list.iter().filter(|t| {
            t.name == self.name()
                || t.note.as_deref() == Some(&self.note())
                || self.id == Some(t.id)
        });
        let Some(first) = possible.next() else {
            return Ok(None);
        };
        if possible.next().is_some() || !self.matches(first) {
            return Err(Error::Changed);
        }
        Ok(Some(first))
    }
    pub(super) fn exact<'a>(&self, list: &'a [Tunnel], extra: &str) -> Result<&'a Tunnel, Error> {
        self.find(list)?
            .filter(|t| {
                t.status == 0
                    && t.extra
                        .as_deref()
                        .is_some_and(|actual| actual.trim_end() == extra)
            })
            .ok_or(Error::Changed)
    }
}

#[derive(Deserialize)]
struct Created {
    id: u64,
    name: String,
}
#[derive(Deserialize)]
struct Deleted {
    deleted: Vec<u64>,
    failed: Vec<u64>,
}

impl<N: AuthNetwork> Access<N> {
    pub(super) fn pending(&self) -> Result<Option<Intent>, Error> {
        Intent::read(&self.lease)
    }
    fn persist(&self, intent: &Intent) -> Result<(), Error> {
        let data = serde_json::to_vec(intent).map_err(|_| Error::Storage)?;
        self.lease.save(&data).map_err(|_| Error::Storage)
    }
    pub(super) fn forwarding(&self, intent: &mut Intent) -> Result<(), Error> {
        intent.transition(Phase::Forwarding, None);
        self.persist(intent)
    }
    pub(super) async fn create(
        &self,
        intent: &mut Intent,
        extra: &str,
        verify: impl FnOnce() -> Result<(), Error>,
    ) -> Result<u64, Error> {
        if self.pending()?.is_some() || intent.find(&self.tunnels().await?)?.is_some() {
            return Err(Error::Cleanup);
        }
        verify()?;
        self.persist(intent)?;
        let body = json!({
            "type": "tcp",
            "node": intent.node,
            "name": intent.name(),
            "note": intent.note(),
            "local_ip": "127.0.0.1",
            "local_port": intent.port,
            "extra": extra,
        });
        let created: Created = self.send(Resource::Create, Some(body), 201).await?;
        if created.id == 0 || created.name != intent.name() {
            return Err(Error::Changed);
        }
        intent.transition(Phase::Created, Some(created.id));
        self.persist(intent)?;
        Ok(created.id)
    }
    fn absent(&self, mut intent: Intent, mode: Recovery) -> Result<(), Error> {
        if !intent.confirmed_absent(mode) {
            self.persist(&intent)?;
            return Err(Error::Cleanup);
        }
        self.lease.clear().map_err(|_| Error::Storage)
    }
    pub(super) async fn remove(&self, mut intent: Intent, mode: Recovery) -> Result<(), Error> {
        let list = self.tunnels().await?;
        let tunnel = match intent.find(&list) {
            Ok(Some(tunnel)) => tunnel,
            Ok(None) => return self.absent(intent, mode),
            Err(error) => {
                intent.reset_absence();
                self.persist(&intent)?;
                return Err(error);
            }
        };
        let id = tunnel.id;
        intent.transition(Phase::Deleting, Some(id));
        self.persist(&intent)?;
        let result: Deleted = self
            .send(Resource::Delete, Some(json!({"ids":id.to_string()})), 200)
            .await?;
        if !result.failed.is_empty() {
            intent.transition(Phase::KickFailed, None);
            self.persist(&intent)?;
            return Err(Error::Cleanup);
        }
        if result.deleted != [id] || intent.find(&self.tunnels().await?)?.is_some() {
            return Err(Error::Cleanup);
        }
        self.lease.clear().map_err(|_| Error::Storage)
    }
}
