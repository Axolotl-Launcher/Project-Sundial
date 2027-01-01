// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::Destination;

#[test]
fn only_servers_supply_an_address_for_history() {
    let address = "server.example:24567";
    let server = Destination::server(address).unwrap();
    let world = Destination::world("My world").unwrap();
    assert_eq!(server.address(), Some(address));
    assert_eq!(world.address(), None);
    assert!(!format!("{server:?}").contains(address));
    assert!(!format!("{world:?}").contains("My world"));
}
