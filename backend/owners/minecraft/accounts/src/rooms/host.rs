// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Access, Error, Intent, Selection, Tunnel};
use axlauncher_launch::{contained::ContainedChild, listener::GamePort};
use axlauncher_storage::rooms::HelperFiles;
use std::{
    num::NonZeroU16,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};
use uuid::Uuid;

pub struct Forward {
    child: ContainedChild,
    _files: HelperFiles,
    access: Access,
    intent: Intent,
    target: GamePort,
    password: Option<String>,
    address: String,
    remote: NonZeroU16,
}

fn directives(password: Option<&str>) -> String {
    let detection = "minecraft_detect = disabled";
    match password {
        Some(password) => format!(
            "{detection}\nauth_pass = {password}\nauth_mode = standalone\nauth_time = 2h\nauth_bypass_intranet = false"
        ),
        None => detection.into(),
    }
}

fn remote(tunnel: &Tunnel) -> Result<NonZeroU16, Error> {
    let value = tunnel.remote.as_deref().ok_or(Error::Changed)?;
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::Changed);
    }
    value.parse().map_err(|_| Error::Changed)
}

impl Forward {
    pub async fn host(
        access: Access,
        source: &Path,
        selection: &Selection,
        protect: bool,
        target: GamePort,
    ) -> Result<Forward, Error> {
        if !cfg!(all(windows, target_arch = "x86_64")) {
            return Err(Error::Client);
        }
        if selection.generation != access.generation || !protect && selection.node.required() {
            return Err(Error::Restricted);
        }
        let files = access.stage(source)?;
        if !access
            .options()
            .await?
            .iter()
            .any(|s| s.node == selection.node)
        {
            return Err(Error::Changed);
        }
        let local = target.live().ok_or(Error::Target)?;
        let password = protect.then(|| Uuid::new_v4().simple().to_string());
        let extra = directives(password.as_deref());
        let node = &selection.node;
        let mut intent = Intent::new(access.user.clone(), node.id, local.get(), protect);
        let result = access.start(&files, &mut intent, &extra, &target).await;
        let (child, remote) = match result {
            Ok(started) => started,
            Err(error) => return Err(access.reconcile(error).await),
        };
        let mut forward = Forward {
            child,
            _files: files,
            access,
            intent,
            target,
            password,
            address: format!("{}:{remote}", node.host),
            remote,
        };
        if let Err(error) = forward.ready().await {
            forward.stop().await?;
            return Err(error);
        }
        Ok(forward)
    }
}
impl Access {
    /// frpc_windows_amd64 0.51.0-sakura-15.1 from the official v4 client catalog.
    pub const FRPC_SHA256: &str =
        "64234a5178af28df1a91d416d5cd26012447eb74d0856d06febfb1c8606b0b5f";

    fn stage(&self, source: &Path) -> Result<HelperFiles, Error> {
        self.lease
            .stage(source, Self::FRPC_SHA256)
            .map_err(|_| Error::Client)
    }
    async fn reconcile(&self, error: Error) -> Error {
        if self.recover().await.is_err() {
            Error::Cleanup
        } else {
            error
        }
    }
    async fn start(
        &self,
        files: &HelperFiles,
        intent: &mut Intent,
        extra: &str,
        target: &GamePort,
    ) -> Result<(ContainedChild, NonZeroU16), Error> {
        let id = self
            .create(intent, extra, || {
                target.live().map(|_| ()).ok_or(Error::Target)
            })
            .await?;
        let list = self.tunnels().await?;
        let tunnel = intent.exact(&list, extra)?;
        let port = remote(tunnel)?;
        if tunnel.online {
            return Err(Error::Changed);
        }
        axlauncher_network::minecraft_status::rooms::local_game(
            target.live().ok_or(Error::Target)?.get(),
        )
        .await
        .ok_or(Error::Target)?;
        self.forwarding(intent)?;
        let mut command = Command::new(files.executable());
        command
            .env_clear()
            .current_dir(files.directory())
            .env("TMP", files.directory())
            .env("TEMP", files.directory())
            .env("NATFRP_TARGET", id.to_string())
            .env("NATFRP_TOKEN", self.key.expose_secret())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(system) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", system);
        }
        target.live().ok_or(Error::Target)?;
        let child = ContainedChild::spawn(command).map_err(|_| Error::Client)?;
        Ok((child, port))
    }
}

impl Forward {
    pub fn address(&self) -> &str {
        &self.address
    }
    pub fn invitation(&self) -> String {
        match &self.password {
            Some(pw) => format!("{}#{pw}", self.address),
            None => self.address.clone(),
        }
    }
    pub fn live(&mut self) -> Result<(), Error> {
        check_process(&self.target, &mut self.child)
    }
    pub async fn check(&mut self) -> Result<bool, Error> {
        self.live()?;
        let list = self.checked_tunnels().await?;
        let tunnel = self
            .intent
            .exact(&list, &directives(self.password.as_deref()))?;
        if remote(tunnel)? != self.remote {
            return Err(Error::Changed);
        }
        self.live()?;
        Ok(tunnel.online)
    }
    async fn checked_tunnels(&mut self) -> Result<Vec<Tunnel>, Error> {
        let query = self.access.tunnels();
        tokio::pin!(query);
        loop {
            tokio::select! {
                result = &mut query => return result,
                () = tokio::time::sleep(Duration::from_millis(500)) => check_process(&self.target,&mut self.child)?,
            }
        }
    }
    async fn ready(&mut self) -> Result<(), Error> {
        let mut polls = 0;
        while polls < 8 && !self.check().await? {
            tokio::time::sleep(Duration::from_millis(750)).await;
            polls += 1;
        }
        if polls == 8 {
            return Err(Error::Client);
        }
        Ok(())
    }
    pub async fn stop(mut self) -> Result<(), Error> {
        self.child.stop_tree().map_err(|_| Error::Cleanup)?;
        self.access.recover().await.map_err(|_| Error::Cleanup)
    }
}

fn check_process(target: &GamePort, child: &mut ContainedChild) -> Result<(), Error> {
    target.live().ok_or(Error::Target)?;
    if child.try_wait().map_err(|_| Error::Client)?.is_some() {
        return Err(Error::Client);
    }
    Ok(())
}
