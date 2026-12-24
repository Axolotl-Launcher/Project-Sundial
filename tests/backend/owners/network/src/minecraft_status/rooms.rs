// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn status_requires_a_game_protocol_but_counts_are_optional() {
    assert!(decode(br#"{"players":{"online":1,"max":2}}"#).is_none());
    let reply=decode(br#"{"version":{"name":"1.21","protocol":767},"description":"World","players":{"online":false}}"#).unwrap();
    assert_eq!(reply.protocol, 767);
    assert!(reply.players.is_none());
}
#[test]
fn local_and_special_destinations_are_never_public() {
    for address in [
        "0.0.0.0",
        "127.0.0.1",
        "10.0.0.1",
        "100.64.0.1",
        "169.254.169.254",
        "198.18.1.128",
        "fdfe:dcba:9876::17f",
        "224.0.0.1",
        "::1",
        "::ffff:127.0.0.1",
        "fe80::1",
        "2001:db8::1",
        "fc00::1",
    ] {
        assert!(!public(address.parse().unwrap()));
    }
    assert!(public("1.1.1.1".parse().unwrap()));
    assert!(!gate_page("<form name=\"pw\">"));
}

#[tokio::test]
async fn node_resolution_uses_the_selected_resolver_and_pins_all_public_answers() {
    let v4 = "1.1.1.1:0".parse().unwrap();
    let v6 = "[2606:4700:4700::1111]:0".parse().unwrap();
    let url = node_url("tcp://relay.invalid:11010").unwrap();
    let prober = NodeProber::new(DnsResolution::Doh).unwrap();
    prober.0.cache_answer("relay.invalid", vec![v4, v6]);
    assert_eq!(public_nodes([], 11010), Err(ProbeFailure::Dns));
    assert_eq!(
        prober.addresses(&url).await.unwrap(),
        [
            "1.1.1.1:11010".parse::<SocketAddr>().unwrap(),
            "[2606:4700:4700::1111]:11010".parse().unwrap(),
        ],
    );
    for ip in ["198.18.1.128", "fdfe:dcba:9876::17f", "192.168.0.1"] {
        let blocked = SocketAddr::new(ip.parse().unwrap(), 0);
        prober.0.cache_answer("relay.invalid", vec![v4, blocked]);
        assert_eq!(prober.addresses(&url).await, Err(ProbeFailure::NonPublic));
    }
}

#[tokio::test]
async fn the_tcp_check_can_reach_an_alternate_address() {
    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let closed = "127.0.0.1:0".parse().unwrap();
    assert_eq!(connect(vec![closed]).await, Err(ProbeFailure::Connection));
    connect(vec![closed, server.local_addr().unwrap()])
        .await
        .unwrap();
}

#[tokio::test]
async fn a_node_list_requires_a_safe_nonempty_downstream() {
    let prober = NodeProber::new(DnsResolution::System).unwrap();
    assert_eq!(prober.candidates(b"  \n ").await, Err(ProbeFailure::Empty));
    for entry in [
        "https://example.com",
        "wss://user@example.com/",
        "wss://example.com/#fragment",
    ] {
        assert_eq!(
            prober.candidates(entry.as_bytes()).await,
            Err(ProbeFailure::Invalid)
        );
    }
    assert_eq!(
        prober.candidates(b"wss://[::1]/").await,
        Err(ProbeFailure::NonPublic)
    );
    assert_eq!(
        prober.probe("tcp://198.18.1.128:11010").await,
        Err(ProbeFailure::NonPublic)
    );
}

#[test]
fn automatic_authentication_requires_a_verified_sakura_domain() {
    for host in [
        "node.natfrp.io",
        "frp-act.com",
        "frp-oil.com",
        "frp-way.com",
    ] {
        assert!(
            matches!(sakura_host(host), Some(SakuraHost::Verified)),
            "{host}"
        );
    }
    for host in ["frp-xyz.com", "frp-aid.com"] {
        assert!(
            matches!(sakura_host(host), Some(SakuraHost::Manual)),
            "{host}"
        );
    }
}

#[tokio::test]
async fn guest_rejects_an_unrelated_destination_before_resolution() {
    for host in [
        "natfrp.io",
        "natfrp.io.invalid",
        "node..natfrp.io",
        "-node.natfrp.io",
        "frp-act.com.invalid",
        "sub.frp-act.com",
        "other-frp-act.com",
        "frp-act.com.",
        "frp-a1t.com",
        "frp-ACT.com",
        "frp-ac.com",
        "frp-acts.com",
        "frp-act.net",
    ] {
        assert!(sakura_host(host).is_none(), "{host}");
        assert!(matches!(
            guest(host, 1234, Some("secret")).await,
            Err(Gate::Untrusted)
        ));
    }
}

#[tokio::test]
async fn local_game_validates_an_independent_java_status_exchange() {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = server.local_addr().unwrap().port();
    let game = tokio::spawn(async move {
        let (mut stream, _) = server.accept().await.unwrap();
        let mut packet = vec![0; super::super::length(&mut stream).await.unwrap() + 2];
        stream.read_exact(&mut packet).await.unwrap();
        assert!(packet.ends_with(&[1, 1, 0]));
        let reply=br#"{"version":{"name":"Java","protocol":767},"description":"world","players":{"online":2,"max":8}}"#;
        let mut wire = vec![(reply.len() + 2) as u8, 0, reply.len() as u8];
        wire.extend(reply);
        stream.write_all(&wire).await.unwrap();
    });
    let status = local_game(port).await.unwrap();
    assert_eq!(status.players, Some((2, 8)));
    game.await.unwrap();
}

#[tokio::test]
async fn an_owned_helper_must_not_redirect_room_invites() {
    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = server.local_addr().unwrap().port();
    let helper_server = tokio::spawn(redirect(server));
    let result = helper(
        port,
        "state/guesting",
        &[
            ("room", "U/CODE"),
            ("player", "a & b"),
            ("public_nodes", "a"),
            ("public_nodes", "b"),
        ],
    )
    .await;
    assert!(result.is_err());
    helper_server.await.unwrap();
}

async fn redirect(server: tokio::net::TcpListener) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (mut stream, _) = server.accept().await.unwrap();
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") && request.len() < 4096 {
        request.push(stream.read_u8().await.unwrap());
    }
    let line = std::str::from_utf8(&request)
        .unwrap()
        .lines()
        .next()
        .unwrap();
    assert_eq!(
        line,
        "GET /state/guesting?room=U%2FCODE&player=a+%26+b&public_nodes=a&public_nodes=b HTTP/1.1"
    );
    stream
        .write_all(b"HTTP/1.1 302 Found\r\nLocation: /other\r\nContent-Length: 0\r\n\r\n")
        .await
        .unwrap();
}

async fn scaffolding_reply(response: &[u8]) -> io::Result<NonZeroU16> {
    let server = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let port = NonZeroU16::new(server.local_addr().unwrap().port()).unwrap();
    let serve = async {
        let (mut socket, peer) = server.accept().await.unwrap();
        assert_eq!(peer.ip(), Ipv4Addr::LOCALHOST);
        assert_eq!(socket.read_u8().await.unwrap(), 13);
        let mut kind = [0; 13];
        socket.read_exact(&mut kind).await.unwrap();
        assert_eq!(&kind, b"c:server_port");
        assert_eq!(socket.read_u32().await.unwrap(), 0);
        socket.write_all(response).await.unwrap();
    };
    let (reply, ()) = tokio::join!(terracotta_server_port(port), serve);
    reply
}

#[tokio::test]
async fn terracotta_queries_the_host_game_port_in_network_byte_order() {
    let port = scaffolding_reply(&[0, 0, 0, 0, 2, 0x63, 0xdd])
        .await
        .unwrap();
    assert_eq!(port.get(), 25565);
}

#[tokio::test]
async fn terracotta_rejects_failed_malformed_or_incomplete_port_replies() {
    for reply in [
        [32, 0, 0, 0, 2, 1, 2],
        [0, 0, 0, 0, 1, 1, 2],
        [0, 255, 255, 255, 255, 1, 2],
        [0, 0, 0, 0, 2, 0, 0],
    ] {
        assert_eq!(
            scaffolding_reply(&reply).await.unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
    assert_eq!(
        scaffolding_reply(&[0, 0, 0, 0, 2, 1])
            .await
            .unwrap_err()
            .kind(),
        io::ErrorKind::UnexpectedEof
    );
}
