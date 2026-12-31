// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn service_errors_do_not_retain_the_worker_payload() {
    let error = QueryError::from(InvalidSlice::Engine("sensitive input".into()));
    assert_eq!(error.kind(), "worker_unavailable");
    assert_eq!(
        QueryError::from(InvalidSlice::Coordinates),
        QueryError::InvalidInput
    );
}
