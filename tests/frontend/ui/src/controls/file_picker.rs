// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_cancelled_file_picker_is_distinct_from_a_failed_request() {
    type Selection = Result<Result<Option<PathBuf>, &'static str>, &'static str>;
    let path = PathBuf::from("design.json");
    let chosen: Selection = Ok(Ok(Some(path.clone())));
    let cancelled: Selection = Ok(Ok(None));
    let failed: Selection = Ok(Err("picker failed"));
    let disconnected: Selection = Err("channel closed");
    assert_eq!(selection_result(chosen), Ok(Some(path)));
    assert_eq!(selection_result(cancelled), Ok(None));
    assert_eq!(selection_result(failed), Err("picker failed".to_string()));
    assert_eq!(
        selection_result(disconnected),
        Err("channel closed".to_string())
    );
}
