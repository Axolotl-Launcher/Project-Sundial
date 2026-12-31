// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::time::Duration;

use reqwest::dns::Resolve;
use url::Url;

use super::{
    DnsResolution, DohConfig, DohResolver, ImageKind, MAX_IMAGE_BYTES, PackResolver,
    ProjectImageError, allows_image, allows_pack_image, download, image_client, pack_addresses,
};

#[tokio::test]
async fn automatic_pack_images_require_the_provider_cdns() {
    for url in [
        "https://cdn.modrinth.com/data/project/icon.png",
        "https://media.forgecdn.net/attachments/546/809/6.gif",
        "https://mediafilez.forgecdn.net/avatars/1/2/3.png",
        "https://edge.forgecdn.net/attachments/1/2/3.png",
    ] {
        assert!(allows_pack_image(&Url::parse(url).unwrap()), "{url}");
    }
    for url in [
        "http://cdn.modrinth.com/image",
        "https://cdn.modrinth.com:8443/image",
        "https://user@cdn.modrinth.com/image",
        "https://cdn.modrinth.com.example.org/image",
        "https://127.0.0.1/image",
        "https://10.0.0.1/image",
        "https://[::1]/image",
    ] {
        assert_eq!(
            ImageKind::Pack(DnsResolution::Doh).download(url).await,
            Err(ProjectImageError::InvalidUrl),
            "{url}"
        );
    }
}

#[test]
fn pack_connections_reject_empty_and_non_public_answers() {
    let private = "[::ffff:192.168.1.1]:443".parse().unwrap();
    for rejected in [vec![], vec![private]] {
        let Err(error) = pack_addresses(rejected.into_iter()) else {
            panic!("accepted an answer without any public addresses");
        };
        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
    }
}

#[test]
fn pack_connections_keep_only_public_addresses_in_resolver_order() {
    let public = "1.1.1.1:443".parse().unwrap();
    let private = "[::ffff:192.168.1.1]:443".parse().unwrap();
    let mapped = "[::ffff:1.1.1.1]:443".parse().unwrap();
    let v6 = "[2606:4700:4700::1111]:443".parse().unwrap();
    let answers = [public, private, mapped, v6];
    let allowed = pack_addresses(answers.into_iter())
        .unwrap()
        .collect::<Vec<_>>();
    assert_eq!(allowed, [public, mapped, v6]);
}

#[tokio::test]
async fn artwork_uses_public_doh_answers_and_filters_fake_addresses_before_connecting() {
    let host = "media.forgecdn.net";
    let resolver = PackResolver(DohResolver::new(DohConfig::default()).unwrap());
    let fake = [
        "198.18.0.7:0".parse().unwrap(),
        "[fdfe:dcba:9876::7]:0".parse().unwrap(),
    ];
    let public = "1.1.1.1:0".parse().unwrap();
    resolver
        .0
        .cache_answer(host, fake.into_iter().chain([public]).collect());
    let answers = resolver.resolve(host.parse().unwrap()).await.unwrap();
    assert_eq!(answers.collect::<Vec<_>>(), [public]);
    resolver.0.cache_answer(host, fake.to_vec());
    assert!(resolver.resolve(host.parse().unwrap()).await.is_err());
}

#[tokio::test]
async fn automatic_pack_images_reject_private_redirects() {
    let headers =
        "HTTP/1.1 302 Found\r\nLocation: https://192.168.1.1/image\r\nContent-Length: 0\r\n\r\n";
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/image", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || serve_response(listener, headers, 0));
    let client = image_client(ImageKind::Pack(DnsResolution::System), allows_pack_image).unwrap();
    assert!(matches!(
        download(&client, &url).await,
        Err(ProjectImageError::Redirect(_))
    ));
    server.join().unwrap();
}

#[test]
fn accepts_web_images_without_an_origin_allowlist() {
    for url in [
        "https://cdn.modrinth.com/data/project/images/comparison.png",
        "https://cdn.modrinth.com/data/cached_images/badge.webp",
        "https://media.forgecdn.net/attachments/546/809/6.gif",
        "https://github.com/user-attachments/assets/8a2dcbad-57dd-4184-ac4b-a6df311ec3be",
        "https://github-production-user-asset-6210df.s3.amazonaws.com/123/image.png?signature=value",
        "https://images.example.org/illustration.png",
        "http://images.example.org:8080/illustration.png",
    ] {
        assert!(allows_image(&Url::parse(url).expect("valid URL")), "{url}");
    }
}

#[test]
fn rejects_non_web_urls_and_embedded_credentials() {
    for url in [
        "https://user@images.example.org/illustration.png",
        "https://user:password@images.example.org/illustration.png",
        "file:///data/image.png",
        "ftp://images.example.org/illustration.png",
    ] {
        assert!(!allows_image(&Url::parse(url).expect("valid URL")), "{url}");
    }
}

#[tokio::test]
async fn reports_rejected_addresses_and_redirects_separately() {
    assert_eq!(
        ImageKind::Description.download("file:///image.png").await,
        Err(ProjectImageError::InvalidUrl)
    );
    let response = "HTTP/1.1 302 Found\r\nLocation: http://user@127.0.0.1:1/image\r\nContent-Length: 0\r\n\r\n";
    assert!(matches!(
        fetch_response(response, 0).await,
        Err(ProjectImageError::Redirect(_))
    ));
}

#[tokio::test]
async fn preserves_http_status_and_retry_delay() {
    let busy = "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 12\r\nContent-Length: 0\r\n\r\n";
    assert_eq!(
        fetch_response(busy, 0).await,
        Err(ProjectImageError::TemporaryHttp {
            status: 429,
            retry_after: Some(Duration::from_secs(12)),
        })
    );
    let absent = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n";
    assert_eq!(
        fetch_response(absent, 0).await,
        Err(ProjectImageError::HttpRejected(404))
    );
}

#[tokio::test]
async fn bounds_declared_and_streamed_image_sizes() {
    let oversize = MAX_IMAGE_BYTES + 1;
    let declared = format!("HTTP/1.1 200 OK\r\nContent-Length: {oversize}\r\n\r\n");
    assert_eq!(
        fetch_response(&declared, 0).await,
        Err(ProjectImageError::TooLarge)
    );
    let streamed = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n";
    assert_eq!(
        fetch_response(streamed, oversize).await,
        Err(ProjectImageError::TooLarge)
    );
}

async fn fetch_response(headers: &str, body_bytes: usize) -> Result<Vec<u8>, ProjectImageError> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/image", listener.local_addr().unwrap());
    let headers = headers.to_owned();
    let server = std::thread::spawn(move || serve_response(listener, &headers, body_bytes));
    let result = tokio::time::timeout(
        Duration::from_secs(5),
        ImageKind::Description.download(&url),
    )
    .await;
    let result = result.expect("local image request completes");
    server.join().unwrap();
    result
}

fn serve_response(listener: TcpListener, headers: &str, mut body_bytes: usize) {
    let (mut stream, _) = listener.accept().unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    assert!(
        BufReader::new(&stream)
            .lines()
            .any(|line| line.unwrap().is_empty())
    );
    stream.write_all(headers.as_bytes()).unwrap();
    let chunk = [0; 16 * 1024];
    while body_bytes > 0 {
        let length = body_bytes.min(chunk.len());
        if stream.write_all(&chunk[..length]).is_err() {
            break;
        }
        body_bytes -= length;
    }
}
