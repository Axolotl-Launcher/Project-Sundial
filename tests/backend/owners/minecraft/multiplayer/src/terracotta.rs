// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_guest_never_sends_builtins_twice() {
    let args = parameters(Some("U/XXXX"), "one & two", &Node::CATALOG);
    assert_eq!(args.len(), 3);
    assert_eq!(args[2], ("public_nodes", "tcp://et-node.chinokou.cn:11010"));
}

#[test]
fn a_reachable_invitation_hint_selects_its_catalog_entry_and_never_changes_the_code() {
    let probes = Node::CATALOG.map(|node| crate::Probe {
        node,
        latency: Ok(Duration::from_millis(20)),
        checked: Instant::now(),
        last_success: None,
    });
    let standard = "U/YNZE-U61D-2206-HXRG";
    let extra = Node::lookup("chino").unwrap();
    for (prefix, expected) in [
        ("et1#", Node::lookup("et1").unwrap()),
        ("chino#", extra),
        ("unknown#", extra),
        ("", extra),
    ] {
        let invite = Invite::parse(&format!("{prefix}{standard}"), "").unwrap();
        let Invite::Terracotta {
            code, suggestion, ..
        } = invite
        else {
            panic!("expected a Terracotta invitation");
        };
        let selected = guest_nodes(&probes, suggestion);
        assert_eq!(selected, [expected]);
        let args = parameters(Some(&code), "player", &selected);
        assert_eq!(args[0], ("room", standard));
        assert_eq!(
            args.get(2).copied(),
            (!expected.builtin).then_some(("public_nodes", extra.endpoint))
        );
    }
}

#[test]
fn hosting_requests_a_new_code_and_sends_the_shared_node_first() {
    let mut results = Node::CATALOG.map(|node| Probe {
        node,
        latency: Ok(Duration::from_millis(10)),
        checked: Instant::now(),
        last_success: None,
    });
    let builtin = results[2].node;
    let extra = results[4].node;
    results[2].latency = Ok(Duration::from_millis(1));
    let automatic = host_nodes(&results, None).unwrap();
    assert_eq!(automatic, [builtin, extra]);
    assert_eq!(
        parameters(None, "Host", &automatic),
        [
            ("player", "Host"),
            ("public_nodes", builtin.endpoint),
            ("public_nodes", extra.endpoint),
        ]
    );
    for selected in [builtin, extra] {
        let manual = host_nodes(&results, Some(selected)).unwrap();
        assert_eq!(
            parameters(None, "Host", &manual),
            [("player", "Host"), ("public_nodes", selected.endpoint)]
        );
    }
    assert_eq!(host_nodes(&[], None), Ok(Vec::new()));
    assert_eq!(host_nodes(&[], Some(builtin)), Err(Failure::Node));
}

async fn serve_port(server: &mut Option<tokio::net::TcpListener>, actual: u16, release: bool) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (mut stream, _) = server.as_ref().unwrap().accept().await.unwrap();
    let mut request = [0; 18];
    stream.read_exact(&mut request).await.unwrap();
    assert_eq!(&request, b"\x0dc:server_port\0\0\0\0");
    if release {
        drop(server.take());
    }
    stream.write_all(&[0, 0, 0, 0, 2]).await.unwrap();
    stream.write_u16(actual).await.unwrap();
}

#[tokio::test]
async fn only_the_owned_scaffolding_listener_can_confirm_the_intended_port() {
    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let scaffolding = server.local_addr().unwrap().port();
    let metadata = format!(r#"{{"version":"0.4.2","yggdrasil_port":{scaffolding}}}"#);
    let port = serde_json::from_str::<Info>(&metadata)
        .unwrap()
        .yggdrasil_port;
    let expected = NonZeroU16::new(25565).unwrap();
    assert_eq!(
        verify_port(0, port, expected).await,
        Err(Failure::Ownership)
    );
    let mut server = Some(server);
    for (actual, release, outcome) in [
        (25565u16, false, Ok(())),
        (25566, false, Err(Failure::Binding)),
        (25565, true, Err(Failure::Ownership)),
    ] {
        let serve = serve_port(&mut server, actual, release);
        let check = verify_port(std::process::id(), port, expected);
        let bounded = tokio::time::timeout(Duration::from_secs(4), serve);
        let (result, served) = tokio::join!(check, bounded);
        served.unwrap();
        assert_eq!(result, outcome);
    }
}

#[test]
fn metadata_requires_an_integer_scaffolding_port() {
    for invalid in [
        r#"{"version":"0.4.2"}"#,
        r#"{"version":"0.4.2","yggdrasil_port":0}"#,
        r#"{"version":"0.4.2","yggdrasil_port":"13448"}"#,
        r#"{"version":"0.4.2","yggdrasil_port":65536}"#,
    ] {
        assert!(serde_json::from_str::<Info>(invalid).is_err());
    }
}
