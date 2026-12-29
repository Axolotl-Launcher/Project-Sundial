// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::{io::Write, os::windows::fs::OpenOptionsExt, time::Duration};
use tokio::{
    io::AsyncReadExt,
    net::windows::named_pipe::{NamedPipeServer, ServerOptions},
};

use windows_registry::{CURRENT_USER, Key};
use windows_sys::Win32::Foundation::ERROR_PIPE_NOT_CONNECTED;

/// Timeout for receiving account path protocol messages.
const RECEIVE_TIMEOUT: std::time::Duration = Duration::from_secs(2);

const PROG_ID: &str = "Axolotl2.OAuth";
const CAPABILITIES: &str = r"Software\Axolotl-2.0\Capabilities";
const CHOICE: &str =
    r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\axolotl\UserChoice";

pub(super) fn register() -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let exe = exe.to_str().ok_or(io::ErrorKind::InvalidData)?;
    install(CURRENT_USER, exe).map_err(io::Error::other)?;
    if needs_choice(CURRENT_USER) {
        // Windows protects explicit defaults. Ask the shell to switch them with consent.
        open::that("ms-settings:defaultapps?registeredAppUser=Axolotl-2.0")?;
    }
    Ok(())
}

fn needs_choice(user: &Key) -> bool {
    user.open(CHOICE)
        .and_then(|choice| choice.get_string("ProgId"))
        .is_ok_and(|id| !id.eq_ignore_ascii_case(PROG_ID) && !id.eq_ignore_ascii_case("axolotl"))
}

fn ensure(key: &Key, name: &str, value: &str) -> windows_registry::Result<()> {
    if key.get_string(name).as_deref() != Ok(value) {
        key.set_string(name, value)?;
    }
    Ok(())
}

fn install(user: &Key, exe: &str) -> windows_registry::Result<()> {
    let classes = user.create(r"Software\Classes")?;
    let command = format!(r#""{exe}" "%1""#);
    for scheme in [PROG_ID, "axolotl"] {
        let key = classes.create(scheme)?;
        ensure(&key, "", "URL:Axolotl-2.0")?;
        ensure(&key, "URL Protocol", "")?;
        ensure(&key.create("DefaultIcon")?, "", &format!(r#""{exe}",0"#))?;
        ensure(&key.create(r"shell\open\command")?, "", &command)?;
    }
    let capabilities = user.create(CAPABILITIES)?;
    ensure(&capabilities, "ApplicationName", "Axolotl-2.0")?;
    ensure(&capabilities, "ApplicationDescription", "Axolotl-2.0 OAuth")?;
    ensure(&capabilities.create("URLAssociations")?, "axolotl", PROG_ID)?;
    ensure(
        &user.create(r"Software\RegisteredApplications")?,
        "Axolotl-2.0",
        CAPABILITIES,
    )
}

fn path(state: Uuid) -> String {
    format!(r"\\.\pipe\{}", channel(state))
}

pub struct Inbox(NamedPipeServer);

impl Inbox {
    pub fn bind(state: Uuid) -> io::Result<Self> {
        ServerOptions::new()
            .first_pipe_instance(true)
            .reject_remote_clients(true)
            .access_outbound(false)
            .create(path(state))
            .map(Self)
    }

    pub async fn receive(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.connect().await?;
        let result = tokio::time::timeout(RECEIVE_TIMEOUT, async {
            let len = usize::from(self.0.read_u16().await?);
            let slice = buffer.get_mut(..len).ok_or(io::ErrorKind::InvalidData)?;
            self.0.read_exact(slice).await
        })
        .await;
        self.0.disconnect()?;
        Ok(result.ok().and_then(Result::ok).unwrap_or(0))
    }
}

impl Drop for Inbox {
    fn drop(&mut self) {
        // Cancelling a pending connect can keep the pipe handle alive until the next I/O poll.
        if let Err(error) = self.0.disconnect()
            && error.raw_os_error().map(i32::cast_unsigned) != Some(ERROR_PIPE_NOT_CONNECTED)
        {
            tracing::debug!(%error, "Could not disconnect the local callback pipe");
        }
    }
}

pub fn deliver(state: Uuid, link: &str) -> io::Result<()> {
    // SECURITY_IDENTIFICATION prevents a pipe server from impersonating this client.
    let mut pipe = std::fs::OpenOptions::new()
        .write(true)
        .security_qos_flags(0x10000)
        .open(path(state))?;
    let len = u16::try_from(link.len()).map_err(|_| io::ErrorKind::InvalidData)?;
    pipe.write_all(&len.to_be_bytes())?;
    pipe.write_all(link.as_bytes())
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/storage/src/account_paths/protocol/windows.rs"]
mod tests;
