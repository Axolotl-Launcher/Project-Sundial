// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn stale_state_and_ignored_transitions_do_not_confirm_a_join() {
    let mut index = 9;
    let decode = |text| serde_json::from_str::<State>(text).unwrap();
    for state in [
        r#"{"index":9,"state":"waiting"}"#,
        r#"{"index":8,"state":"guest-ok","url":"127.0.0.1"}"#,
    ] {
        assert_eq!(advance(&mut index, decode(state), "X"), Ok(None));
    }
    let state = decode(r#"{"index":10,"state":"guest-ok","url":"127.0.0.1"}"#);
    assert_eq!(
        advance(&mut index, state, "X").unwrap().unwrap().get(),
        25565
    );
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
fn a_manual_builtin_is_never_sent_twice() {
    let args = parameters("U/XXXX", "one & two", &Node::CATALOG);
    assert_eq!(args.len(), 3);
    assert_eq!(args[2], ("public_nodes", "tcp://et-node.chinokou.cn:11010"));
    assert_eq!(candidates(&[], Some(Node::CATALOG[0])), Err(Failure::Node));
}
