// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn decode(text: &str) -> State {
    serde_json::from_str(text).unwrap()
}

#[test]
fn stale_state_and_ignored_transitions_do_not_confirm_a_join() {
    let mut index = 9;
    let mut opening = Opening::Guest("X");
    for state in [
        r#"{"index":9,"state":"waiting"}"#,
        r#"{"index":8,"state":"guest-ok","profile_index":0,"url":"127.0.0.1"}"#,
    ] {
        assert!(
            opening
                .advance(&mut index, decode(state))
                .unwrap()
                .is_none()
        );
    }
    let state = decode(r#"{"index":10,"state":"guest-ok","profile_index":0,"url":"127.0.0.1"}"#);
    let room = opening.advance(&mut index, state).unwrap().unwrap();
    assert_eq!(room.port.get(), 25565);
    let update = decode(r#"{"index":11,"profile_index":1,"state":"guest-ok","url":"127.0.0.1"}"#);
    assert_eq!(room.verify(&update), Ok(()));
    for state in [
        r#"{"index":13,"state":"guest-ok","profile_index":0,"url":"127.0.0.1"}"#,
        r#"{"index":10,"state":"guest-ok","profile_index":0,"room":"Y","url":"127.0.0.1"}"#,
        r#"{"index":10,"state":"guest-ok","profile_index":0,"url":"127.0.0.1:25566"}"#,
    ] {
        assert_eq!(room.verify(&decode(state)), Err(Failure::Lost));
    }
    for bad in [
        "0.0.0.0",
        "localhost",
        "127.0.0.1:0",
        "127.0.0.1:+4",
        "127.0.0.1:65536",
        "127.0.0.1:123/",
    ] {
        assert!(address(Some(bad)).is_err())
    }
}
#[test]
fn helper_failures_keep_their_distinct_causes() {
    for (index, why) in [
        Failure::HostOffline,
        Failure::Lost,
        Failure::GuestProxy,
        Failure::HostProxy,
        Failure::Closed,
        Failure::Protocol,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(exception(Some(index as u8)), why)
    }
}

#[test]
fn hosting_requires_a_single_canonical_code_and_a_stable_session() {
    let mut opening = Opening::Host {
        port: NonZeroU16::new(25565).unwrap(),
        code: None,
    };
    let mut index = 0;
    for raw in [
        r#"{"index":1,"state":"host-scanning"}"#,
        r#"{"index":2,"state":"host-starting","room":"U/YNZE-U61D-2206-HXRG"}"#,
    ] {
        assert!(opening.advance(&mut index, decode(raw)).unwrap().is_none());
    }
    let ready =
        decode(r#"{"index":3,"state":"host-ok","profile_index":0,"room":"U/YNZE-U61D-2206-HXRG"}"#);
    let room = opening.advance(&mut index, ready).unwrap().unwrap();
    assert_eq!(room.code, "U/YNZE-U61D-2206-HXRG");
    let update =
        decode(r#"{"index":4,"profile_index":1,"state":"host-ok","room":"U/YNZE-U61D-2206-HXRG"}"#);
    assert_eq!(room.verify(&update), Ok(()));
    for raw in [
        r#"{"index":3,"state":"host-ok","profile_index":0,"room":"U/0000-0000-0000-0000"}"#,
        r#"{"index":6,"state":"host-ok","profile_index":0,"room":"U/YNZE-U61D-2206-HXRG"}"#,
        r#"{"index":3,"state":"host-ok","profile_index":0}"#,
        r#"{"index":3,"state":"guest-ok","profile_index":0,"room":"U/YNZE-U61D-2206-HXRG"}"#,
    ] {
        assert_eq!(room.verify(&decode(raw)), Err(Failure::Lost));
    }
    let closed = decode(r#"{"index":7,"state":"exception","type":4}"#);
    assert_eq!(room.verify(&closed), Err(Failure::Closed));
}

#[test]
fn malformed_or_replaced_host_codes_never_become_invitations() {
    for raw in [
        r#"{"index":3,"state":"host-ok","profile_index":0,"room":"U/YNZE-U61D-2206-HXRA"}"#,
        r#"{"index":3,"state":"host-ok","profile_index":0,"room":"chino#U/YNZE-U61D-2206-HXRG"}"#,
        r#"{"index":3,"state":"host-ok","profile_index":0,"room":"U/0000-0000-0000-0000"}"#,
        r#"{"index":3,"state":"host-ok","profile_index":0,"room":"host.natfrp.io:1234"}"#,
        r#"{"index":3,"state":"host-ok","room":"U/YNZE-U61D-2206-HXRG"}"#,
        r#"{"index":3,"state":"host-ok","profile_index":4,"room":"U/YNZE-U61D-2206-HXRG"}"#,
    ] {
        let mut opening = Opening::Host {
            port: NonZeroU16::new(25565).unwrap(),
            code: Some("U/YNZE-U61D-2206-HXRG".to_owned()),
        };
        let mut index = 2;
        assert!(opening.advance(&mut index, decode(raw)).is_err());
    }
}

#[test]
fn host_polling_can_skip_startup_and_observe_several_membership_changes() {
    let mut opening = Opening::Host {
        port: NonZeroU16::new(54321).unwrap(),
        code: None,
    };
    let mut index = 0;
    let joined = decode(
        r#"{"index":4,"state":"host-ok","profile_index":1,"room":"U/YNZE-U61D-2206-HXRG","profiles":[{},{}]}"#,
    );
    let room = opening.advance(&mut index, joined).unwrap().unwrap();
    let left = decode(
        r#"{"index":6,"state":"host-ok","profile_index":3,"room":"U/YNZE-U61D-2206-HXRG","profiles":[{}]}"#,
    );
    assert_eq!(room.verify(&left), Ok(()));
    let restarted = decode(
        r#"{"index":9,"state":"host-ok","profile_index":0,"room":"U/YNZE-U61D-2206-HXRG","profiles":[{}]}"#,
    );
    assert_eq!(room.verify(&restarted), Err(Failure::Lost));
}
