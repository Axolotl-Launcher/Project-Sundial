// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::Destination;

#[test]
fn private_rooms_supply_only_the_game_argument() {
    let endpoint = "tunnel.natfrp.io:24567";
    let room = Destination::room(endpoint).unwrap();
    assert_eq!(room.arguments(), ["--quickPlayMultiplayer", endpoint]);
    assert_eq!(room.address(), None);
    assert_eq!(room.folder(), None);
    assert!(!format!("{room:?}").contains(endpoint));
    assert!(Destination::room("tunnel.natfrp.io:24567#pw").is_none());
    assert_eq!(
        Destination::server(endpoint).unwrap().address(),
        Some(endpoint)
    );
}
