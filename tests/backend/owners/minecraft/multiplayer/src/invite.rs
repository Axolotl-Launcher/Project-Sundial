// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn provider_and_password_are_unambiguous() {
    let code = "U/YNZE-U61D-2206-HXRG";
    let invite = Invite::parse("etc#u/ynze-u6id-22o6-hxrg", "").unwrap();
    assert_eq!(invite.destination(), code);
    assert!(matches!(invite, Invite::Terracotta { unknown: true, .. }));
    let address = "node.natfrp.io:31415";
    let full = format!("{address}#{code}");
    assert_eq!(Invite::parse(&full, "").unwrap().destination(), address);
    assert!(Invite::parse(&full, "secret").is_err());
    assert!(Invite::parse(address, "secret").is_ok());
}

#[test]
fn malformed_or_ambiguous_invites_are_rejected_locally() {
    for bad in [
        "U/YNZE-U61D-2206-HXRH",
        "U/0000-0000-0000-0000#pw",
        "xx#other#code",
        "a.b:0",
        "a.b:65536",
        "a.b:+5",
        "https://host:45",
        "a@host:345",
        "host:445#pw",
        "a.b:42\n",
        "a.b:3#",
        "127.0.0.1:3",
        "a.b:44/path",
    ] {
        assert!(Invite::parse(bad, "").is_err(), "{bad}");
    }
}
