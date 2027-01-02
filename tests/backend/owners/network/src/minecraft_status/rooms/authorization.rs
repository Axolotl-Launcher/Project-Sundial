// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::certificate_pin;
use super::*;
use rustls::{ServerConfig, crypto::aws_lc_rs, pki_types::PrivatePkcs8KeyDer};
use std::io;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_rustls::{TlsAcceptor, server::TlsStream};

const HOST: &str = "frp-act.com";
const FORM: &str = r#"<title>SakuraFrp</title><form method="post" action="/">
<input name="pw"><input name="persist_auth"><input name="csrf" value="abc">
<input name="ip" value="visitor"></form>"#;

struct Panel {
    listener: TcpListener,
    tls: TlsAcceptor,
    pin: [u8; 32],
}

impl Panel {
    async fn new() -> Self {
        let pair = rcgen::generate_simple_self_signed(vec![HOST.to_owned()]).unwrap();
        let key = PrivatePkcs8KeyDer::from(pair.signing_key.serialize_der());
        let leaf = pair.cert.der().clone();
        let pin = certificate_pin(HOST, leaf.as_ref()).unwrap();
        let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![leaf], key.into())
            .unwrap();
        Self {
            listener: TcpListener::bind("127.0.0.1:0").await.unwrap(),
            tls: TlsAcceptor::from(Arc::new(config)),
            pin,
        }
    }

    fn address(&self) -> SocketAddr {
        self.listener.local_addr().unwrap()
    }

    async fn accept(&self) -> io::Result<TlsStream<TcpStream>> {
        let (socket, _) = self.listener.accept().await?;
        self.tls.accept(socket).await
    }

    async fn http(&self, method: &str, status: &str, response: &str) {
        let mut stream = self.accept().await.unwrap();
        let mut header = Vec::new();
        while !header.ends_with(b"\r\n\r\n") {
            assert!(header.len() < 4096);
            header.push(stream.read_u8().await.unwrap());
        }
        let header = std::str::from_utf8(&header).unwrap();
        assert!(header.starts_with(&format!("{method} / HTTP/1.1\r\n")));
        if method == "POST" {
            let expected = b"csrf=abc&ip=visitor&pw=guest%26";
            let mut body = vec![0; expected.len()];
            stream.read_exact(&mut body).await.unwrap();
            assert_eq!(&body, expected);
        }
        let reply = format!(
            "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{response}",
            response.len()
        );
        stream.write_all(reply.as_bytes()).await.unwrap();
        stream.shutdown().await.unwrap();
    }

    async fn game(&self) {
        let (mut socket, _) = self.listener.accept().await.unwrap();
        let mut packet = vec![0; usize::from(socket.read_u8().await.unwrap()) + 2];
        socket.read_exact(&mut packet).await.unwrap();
        assert!(packet.ends_with(&[1, 1, 0]));
        let body = br#"{"version":{"name":"test","protocol":767},"description":"ok"}"#;
        let mut reply = vec![body.len() as u8 + 2, 0, body.len() as u8];
        reply.extend(body);
        socket.write_all(&reply).await.unwrap();
    }
}

#[tokio::test]
async fn a_room_certificate_allows_only_the_original_gate_then_checks_the_game() {
    let panel = Panel::new().await;
    let serve = async {
        panel.http("GET", "200 OK", FORM).await;
        panel
            .http("POST", "303 See Other\r\nLocation: /not-the-game", "")
            .await;
        panel.game().await;
    };
    let guest = authorize(HOST, panel.address(), "guest&", Some(panel.pin));
    let (result, served) = tokio::join!(guest, timeout(LIMIT, serve));
    served.unwrap();
    assert!(matches!(result, Ok(status) if status.protocol == 767));
}

#[tokio::test]
async fn no_http_request_for_a_mismatched_name_changed_leaf_or_unpinned_self_signed_gate() {
    let panel = Panel::new().await;
    for (host, pin) in [
        ("frp-way.com", Some(panel.pin)),
        (HOST, Some([0; 32])),
        (HOST, None),
    ] {
        let guest = authorize(host, panel.address(), "guest&", pin);
        let (result, received) = tokio::join!(guest, timeout(LIMIT, panel.accept()));
        assert!(matches!(result, Err(Gate::Manual)));
        assert!(received.unwrap().is_err());
    }
}

#[tokio::test]
async fn an_http_success_can_still_mean_password_rejection() {
    let panel = Panel::new().await;
    let serve = async {
        panel.http("GET", "200 OK", FORM).await;
        panel
            .http(
                "POST",
                "200 OK",
                r#"<title>SakuraFrp</title><div class="notice">密码错误</div>"#,
            )
            .await;
    };
    let guest = authorize(HOST, panel.address(), "guest&", Some(panel.pin));
    let (result, served) = tokio::join!(guest, timeout(LIMIT, serve));
    served.unwrap();
    assert!(matches!(result, Err(Gate::Rejected)));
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
            guest(
                host,
                1234,
                Some("secret"),
                Some([0; 32]),
                DnsResolution::System
            )
            .await,
            Err(Gate::Untrusted)
        ));
    }
}
