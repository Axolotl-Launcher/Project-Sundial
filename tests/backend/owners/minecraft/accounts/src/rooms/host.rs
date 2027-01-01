// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Error, Protection, invitation};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

const HOST: &str = "node.natfrp.io";
const ADDRESS: &str = "node.natfrp.io:31415";

#[test]
fn a_protected_invitation_pins_the_leaf_der_of_the_current_room() {
    let cert = rcgen::generate_simple_self_signed(vec![HOST.into()])
        .unwrap()
        .cert;
    let other = rcgen::generate_simple_self_signed(vec![HOST.into()])
        .unwrap()
        .cert;
    let chain = format!("{}{}", cert.pem(), other.pem());
    let auth = Protection::from_certificate(HOST, "room".into(), chain.as_bytes()).unwrap();
    let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(cert.der().as_ref()));
    assert_eq!(expected.len(), 43);
    assert_eq!(
        invitation(ADDRESS, Some(&auth)),
        format!("{ADDRESS}#room#{expected}")
    );
    assert_eq!(invitation(ADDRESS, None), ADDRESS);
}

#[test]
fn missing_invalid_and_mismatched_certificates_cannot_authorize_an_invitation() {
    let other = rcgen::generate_simple_self_signed(vec!["other.natfrp.io".into()])
        .unwrap()
        .cert;
    for pem in [
        "",
        "-----BEGIN CERTIFICATE-----\nAQID\n-----END CERTIFICATE-----\n",
        "-----BEGIN CERTIFICATE-----\nAQID\n",
        &other.pem(),
    ] {
        assert!(matches!(
            Protection::from_certificate(HOST, "room".into(), pem.as_bytes()),
            Err(Error::Client)
        ));
    }
}
