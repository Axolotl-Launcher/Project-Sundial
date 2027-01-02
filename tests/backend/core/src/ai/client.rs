// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use axlauncher_network::DnsResolution;

use super::*;

#[test]
fn transport_cache_reuses_client_for_same_dns_and_rebuilds_when_dns_changes() {
    let facade = DesktopAiClient::new();
    let first = facade.client_for(DnsResolution::Doh).unwrap();
    let same = facade.client_for(DnsResolution::Doh).unwrap();
    assert!(Arc::ptr_eq(&first, &same));
    let switched = facade.client_for(DnsResolution::System).unwrap();
    assert!(!Arc::ptr_eq(&first, &switched));
    let switched_again = facade.client_for(DnsResolution::System).unwrap();
    assert!(Arc::ptr_eq(&switched, &switched_again));
    let returned = facade.client_for(DnsResolution::Doh).unwrap();
    assert!(!Arc::ptr_eq(&first, &returned));
    let returned_again = facade.client_for(DnsResolution::Doh).unwrap();
    assert!(Arc::ptr_eq(&returned, &returned_again));
}
