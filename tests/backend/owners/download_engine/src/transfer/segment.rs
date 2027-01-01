// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_request_freezes_its_end_on_first_use() {
    let segment = SegmentActivity::new(ByteRange { start: 10, end: 50 }, false);
    assert_eq!(segment.split(40), Some(ByteRange { start: 40, end: 50 }));
    assert_eq!(segment.request(), ByteRange { start: 10, end: 40 });
    assert!(!segment.reached(40));
    assert_eq!(segment.split(30), Some(ByteRange { start: 30, end: 40 }));
    assert_eq!(segment.request(), ByteRange { start: 10, end: 40 });
    assert_eq!(segment.reserve(10, 30), Some(20));
    assert_eq!(segment.reserve(30, 1), None);
    assert_eq!(segment.split(25), None);
    assert!(segment.exceeds_request(10, 31));
    assert!(segment.reached(30));
    assert_eq!(segment.finish(Ok(())).limit, 30);
}

#[test]
fn a_backup_covers_a_pending_write_even_in_the_last_buffer() {
    let end = 512 * 1024;
    let segment = SegmentActivity::new(ByteRange { start: 0, end }, true);
    let saved = end - 48 * 1024;
    segment.record_written_for_test(saved);
    assert_eq!(segment.reserve(saved, 256), Some(256));
    assert_eq!(
        segment.backup_range(),
        Some(ByteRange { start: saved, end })
    );
    segment.written.store(saved + 256, Relaxed);
    assert_eq!(segment.backup_range(), Some(segment.remaining()));
    assert_eq!(
        segment.reserve(saved + 256, 48 * 1024),
        Some(48 * 1024 - 256)
    );
    assert_eq!(segment.backup_range(), None);
}
