// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::listener;
use std::net::{Ipv4Addr, TcpListener};

#[test]
fn only_a_live_loopback_listener_identifies_its_process() {
    let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = socket.local_addr().unwrap().port().try_into().unwrap();
    assert_eq!(listener(port), Some(std::process::id()));
    drop(socket);
    assert_ne!(listener(port), Some(std::process::id()));
}
