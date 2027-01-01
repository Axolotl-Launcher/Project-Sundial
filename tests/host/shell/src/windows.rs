// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn callback_rejects_null_and_misaligned_contexts() {
    assert_eq!(collect(std::ptr::null_mut(), 0), 0);
    assert_eq!(collect(std::ptr::null_mut(), 1), 0);
}

#[test]
fn visible_windows_accepts_an_empty_process_set() {
    assert!(visible_windows(&[]).unwrap().is_empty());
}

#[test]
fn job_buffer_lengths_are_checked() {
    assert!(byte_len(0).is_ok());
    assert!(byte_len(1).is_ok());
    assert_eq!(
        byte_len(usize::MAX).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    let wrapping_length = (1usize << (usize::BITS - 3)) + 1;
    assert_eq!(
        byte_len(wrapping_length).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
}

#[test]
fn job_process_ids_are_converted_without_truncation() {
    assert_eq!(process_id(0).unwrap(), 0);
    assert_eq!(process_id(u32::MAX as usize).unwrap(), u32::MAX);
    if let Ok(value) = usize::try_from(u64::from(u32::MAX) + 1) {
        assert_eq!(
            process_id(value).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}

#[test]
fn job_capacity_growth_checks_overflow() {
    assert_eq!(grow_capacity(64).unwrap(), 128);
    assert_eq!(
        grow_capacity(usize::MAX).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
}
