// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! RUSTSEC-2026-0724 regression coverage for the zbus 5 dependency chain.
#![cfg(target_os = "linux")]

use zbus::message::{Flags, Header, Type};
use zbus::zvariant::{LE, Value, serialized::Context, to_bytes};

fn decode(flags: u8, field: u8) -> zbus::zvariant::Result<(u8, String)> {
    let fields = vec![(field, Value::from(42_u32)), (3_u8, Value::from("Read"))];
    let wire = (
        b'l',
        Type::MethodCall as u8,
        flags,
        1_u8,
        0_u32,
        1_u32,
        fields,
    );
    let bytes = to_bytes(Context::new_dbus(LE, 0), &wire)?;
    let (header, _) = bytes.deserialize::<Header<'_>>()?;
    Ok((
        header.primary().flags().bits(),
        header.member().unwrap().to_string(),
    ))
}

#[test]
fn unknown_field_does_not_hide_the_following_member() {
    let (_, member) = decode(0, 0xfe).unwrap();
    assert_eq!(member, "Read");
}

#[test]
fn unknown_flag_preserves_known_flags() {
    let known = Flags::NoAutoStart as u8;
    let (flags, _) = decode(known | 0x80, 5).unwrap(); // Reply serial is a known u32 field.
    assert_eq!(flags, known);
}

#[test]
fn reserved_field_zero_and_invalid_known_fields_still_fail() {
    assert!(decode(0, 0).is_err());
    assert!(decode(0, 3).is_err()); // Member names must be strings.
}
