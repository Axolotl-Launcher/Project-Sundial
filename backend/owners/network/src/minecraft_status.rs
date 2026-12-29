// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Java Edition's status request for a saved multiplayer destination.
pub mod lan;
pub mod rooms;
use std::{io, net::SocketAddr, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

/// Timeout for Minecraft status pings.
const STATUS_TIMEOUT: std::time::Duration = Duration::from_secs(4);

pub async fn status(host: &str, port: u16) -> io::Result<Vec<u8>> {
    tokio::time::timeout(STATUS_TIMEOUT, request(host, port, None))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

async fn request(host: &str, port: u16, pinned: Option<SocketAddr>) -> io::Result<Vec<u8>> {
    if host.is_empty() || host.len() > 255 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut socket = match pinned {
        Some(addr) => TcpStream::connect(addr).await?,
        None => TcpStream::connect((host, port)).await?,
    };
    // Packet ID, protocol -1 (status only), host, big-endian port and next state.
    let mut handshake = vec![0, 255, 255, 255, 255, 15];
    varint(host.len(), &mut handshake);
    handshake.extend_from_slice(host.as_bytes());
    handshake.extend_from_slice(&port.to_be_bytes());
    handshake.push(1);
    let mut packet = Vec::new();
    varint(handshake.len(), &mut packet);
    packet.extend(handshake);
    packet.extend([1, 0]);
    socket.write_all(&packet).await?;
    let size = length(&mut socket).await?;
    let mut response = socket.take(size as u64);
    if response.read_u8().await? != 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let bytes = length(&mut response).await?;
    if bytes as u64 != response.limit() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; bytes];
    response.read_exact(&mut body).await?;
    Ok(body)
}

fn varint(mut number: usize, output: &mut Vec<u8>) {
    while number >= 128 {
        output.push((number as u8 & 127) | 128);
        number >>= 7;
    }
    output.push(number as u8);
}

async fn length(input: &mut (impl AsyncRead + Unpin)) -> io::Result<usize> {
    let mut value = 0;
    for shift in [0, 7, 14] {
        let byte = input.read_u8().await?;
        value |= usize::from(byte & 127) << shift;
        if byte < 128 && value <= 131072 {
            return Ok(value);
        }
    }
    Err(io::ErrorKind::InvalidData.into())
}
