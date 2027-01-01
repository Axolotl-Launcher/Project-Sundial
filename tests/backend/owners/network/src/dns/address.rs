// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::net::IpAddr;

const CASES: &[(&str, bool)] = &[
    ("0.0.0.0", false),
    ("0.255.255.255", false),
    ("1.1.1.1", true),
    ("10.0.0.1", false),
    ("100.63.255.255", true),
    ("100.64.0.0", false),
    ("100.127.255.255", false),
    ("100.128.0.0", true),
    ("127.0.0.1", false),
    ("169.254.169.254", false),
    ("172.16.0.1", false),
    ("192.0.0.255", false),
    ("192.0.1.0", true),
    ("192.0.2.1", false),
    ("192.88.98.255", true),
    ("192.88.99.0", false),
    ("192.88.100.0", true),
    ("192.168.1.1", false),
    ("198.17.255.255", true),
    ("198.18.1.128", false),
    ("198.19.255.255", false),
    ("198.20.0.0", true),
    ("198.51.100.1", false),
    ("203.0.113.1", false),
    ("223.255.255.255", true),
    ("224.0.0.1", false),
    ("255.255.255.255", false),
    ("::", false),
    ("::1", false),
    ("1fff::1", false),
    ("2000::1", true),
    ("2001::1", false),
    ("2001:1ff::1", false),
    ("2001:200::1", true),
    ("2001:db8::1", false),
    ("2002:7f00:1::", false),
    ("2606:4700:4700::1111", true),
    ("3ffe::1", true),
    ("3fff::1", false),
    ("4000::1", false),
    ("fc00::1", false),
    ("fdfe:dcba:9876::17f", false),
    ("fe80::1", false),
];

#[test]
fn public_destinations_include_mapped_ipv4_only_when_the_ipv4_is_allowed() {
    for &(address, expected) in CASES {
        let ip = address.parse().unwrap();
        assert_eq!(super::is_public(ip), expected, "{address}");
        if let IpAddr::V4(v4) = ip {
            let mapped = IpAddr::V6(v4.to_ipv6_mapped());
            assert_eq!(super::is_public(mapped), expected, "{mapped}");
        }
    }
}
