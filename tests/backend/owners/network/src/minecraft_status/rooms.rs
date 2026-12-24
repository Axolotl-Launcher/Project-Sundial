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
async fn guest_rejects_an_unrelated_destination_before_resolution() {
    assert!(matches!(
        guest("natfrp.io.invalid", 1234, Some("secret")).await,
        Err(Gate::Untrusted)
    ));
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
