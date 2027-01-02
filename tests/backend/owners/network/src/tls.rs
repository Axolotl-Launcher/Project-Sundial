// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use reqwest::Client;
use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use std::net::SocketAddr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::{TlsAcceptor, TlsConnector};

struct Server {
    address: SocketAddr,
    cert: CertificateDer<'static>,
}

impl Server {
    async fn start() -> Self {
        let pair = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
        let key = PrivateKeyDer::try_from(pair.signing_key.serialize_der()).unwrap();
        let cert = pair.cert.der().clone();
        let tls = ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::aws_lc_rs::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert.clone()], key)
        .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let acceptor = TlsAcceptor::from(Arc::new(tls));
        tokio::spawn(serve_one(listener, acceptor));
        Self { address, cert }
    }
}

async fn serve_one(listener: TcpListener, acceptor: TlsAcceptor) {
    let Ok((socket, _)) = listener.accept().await else {
        return;
    };
    let Ok(mut stream) = acceptor.accept(socket).await else {
        return;
    };
    let mut buffer = [0_u8; 512];
    let _ = stream.read(&mut buffer).await;
    let _ = stream
        .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok")
        .await;
    let _ = stream.shutdown().await;
}

#[tokio::test]
async fn supplied_roots_establish_https_without_platform_chain_checks() {
    let server = Server::start().await;
    let cert = Certificate::from_der(server.cert.as_ref()).unwrap();
    let builder = Client::builder().http1_only();
    let client = with_certificates(builder, &[cert]).build().unwrap();
    let response = client
        .get(format!("https://localhost:{}/", server.address.port()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.bytes().await.unwrap().as_ref(), b"ok");
}

#[tokio::test]
async fn handshake_config_verifies_with_supplied_roots() {
    let server = Server::start().await;
    let mut roots = RootCertStore::empty();
    roots.add(server.cert.clone()).unwrap();
    let tls = handshake_config_with_roots(roots).unwrap();
    let connector = TlsConnector::from(Arc::new(tls));

    let socket = tokio::net::TcpStream::connect(server.address)
        .await
        .unwrap();
    let mut stream = connector
        .connect(
            ServerName::try_from("localhost".to_owned()).unwrap(),
            socket,
        )
        .await
        .unwrap();
    stream.write_all(b"GET / HTTP/1.0\r\n\r\n").await.unwrap();
    let mut reply = Vec::new();
    stream.read_to_end(&mut reply).await.unwrap();
    assert!(reply.ends_with(b"ok"), "{reply:?}");
}
