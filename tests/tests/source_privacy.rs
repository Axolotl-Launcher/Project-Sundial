// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_network_spi::FetchError;
#[tokio::test]
async fn desktop_source_status_never_exposes_a_download_url() {
    use axlauncher_core::desktop::downloads::{
        SourceName, SourceState, SourceStatus, source_status,
    };
    use axlauncher_network_spi::{Phase, TransportFailure};

    let network = axlauncher_network::ReqwestNetwork::desktop().unwrap();
    let url = "https://unlisted.invalid/private.jar?signature=secret";
    let result = network
        .open_tracked::<Option<_>>(url, None, async {
            Err(FetchError::Transport {
                kind: TransportFailure::Timeout(Phase::Connect),
                detail: url.into(),
            })
        })
        .await;
    assert!(result.is_err());
    let rows = source_status();
    let [row] = rows.as_slice() else {
        panic!("expected one isolated sample")
    };
    assert_eq!(row.name, SourceName::Other);
    let samples = axlauncher_network::health::recent_sources();
    assert_eq!(samples.len(), 1);
    assert_eq!(samples[0].name, SourceName::Other);
    let SourceStatus {
        name,
        state,
        latency,
        bytes_per_second,
    } = *row;
    let _: (
        SourceName,
        SourceState,
        Option<std::time::Duration>,
        Option<u64>,
    ) = (name, state, latency, bytes_per_second);
    let display = format!("{rows:?}");
    for part in ["https:", "unlisted", "private.jar", "secret"] {
        assert!(!display.contains(part));
    }
}
