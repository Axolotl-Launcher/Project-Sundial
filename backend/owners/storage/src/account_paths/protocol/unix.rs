// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::{os::unix::net::UnixDatagram, path::PathBuf};

fn path(state: Uuid) -> PathBuf {
    std::env::temp_dir().join(channel(state))
}

pub struct Inbox {
    socket: tokio::net::UnixDatagram,
    path: PathBuf,
}

impl Inbox {
    pub fn bind(state: Uuid) -> io::Result<Self> {
        let path = path(state);
        let socket = tokio::net::UnixDatagram::bind(&path)?;
        Ok(Self { socket, path })
    }

    pub async fn receive(&self, buffer: &mut [u8]) -> io::Result<usize> {
        self.socket.recv(buffer).await
    }
}

impl Drop for Inbox {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_file(&self.path)
            && error.kind() != io::ErrorKind::NotFound
        {
            tracing::debug!("Could not remove the local callback socket");
        }
    }
}

pub fn deliver(state: Uuid, link: &str) -> io::Result<()> {
    let socket = UnixDatagram::unbound()?;
    socket.set_nonblocking(true)?;
    socket.send_to(link.as_bytes(), path(state))?;
    Ok(())
}
