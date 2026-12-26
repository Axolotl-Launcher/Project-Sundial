// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Download pipelines must cancel in flight work, release their locks, and
//! settle every visible stage instead of leaving a task running forever.

const TASK: &str = include_str!("../../../backend/core/src/downloads/task.rs");
const TRANSPORT: &str = include_str!("../../../backend/core/src/downloads/transport.rs");
const CENTER: &str = include_str!("../../../backend/core/src/downloads/center.rs");

fn function_body<'a>(source: &'a str, signature: &str) -> &'a str {
    let start = source
        .find(signature)
        .unwrap_or_else(|| panic!("{signature} must exist in the download pipeline"));
    let source = &source[start..];
    let open = source
        .find('{')
        .unwrap_or_else(|| panic!("{signature} must have a body"));
    let mut depth = 0_usize;
    for (index, byte) in source[open..].bytes().enumerate() {
        if byte == b'{' {
            depth += 1;
            continue;
        }
        if byte != b'}' {
            continue;
        }
        depth -= 1;
        if depth == 0 {
            return &source[open..=open + index];
        }
    }
    panic!("{signature} must close its body");
}

#[test]
fn every_stage_downloader_inherits_the_task_cancellation_signal() {
    for signature in [
        "fn downloader(",
        "fn room_downloader(",
        "fn pack_downloader(",
    ] {
        let body = function_body(TASK, signature);
        assert!(
            body.contains(".with_cancellation(self.task.cancellation())"),
            "{signature} must propagate the task cancellation token to its transfers"
        );
    }
}

#[test]
fn a_dropped_transfer_cannot_wait_without_a_deadline() {
    let drop = function_body(TRANSPORT, "impl Drop for TransferReply");
    assert!(
        drop.contains("self.result.close()"),
        "dropping a transfer must signal the engine receiver is gone"
    );
    assert!(
        drop.contains("let abandoned = self.gate.abandon()"),
        "dropping a transfer must coordinate abandonment with the commit gate"
    );
    assert!(
        drop.contains("self.gate.is_committing()")
            && drop.contains("self.drain_commit()")
            && drop.contains("self.drain_preparation()"),
        "a commit that already started must keep the caller until the engine drains"
    );
    let preparation = function_body(TRANSPORT, "fn drain_preparation(&mut self)");
    assert!(
        preparation.contains("self.wait.recv_timeout(DRAIN_TIMEOUT)"),
        "abandoning preparation must bound the engine drain wait"
    );
    let commit = function_body(TRANSPORT, "fn drain_commit(&mut self)");
    assert!(
        commit.contains("self.wait.recv()"),
        "a started commit must wait for the engine to drain"
    );
}

#[test]
fn finished_download_tasks_require_terminal_states_and_settled_stages() {
    let finish = function_body(CENTER, "fn finish(&mut self, outcome: TaskOutcome)");
    assert!(finish.contains("debug_assert!("));
    assert!(finish.contains("StageState::Done | StageState::Skipped | StageState::Failed"));
    let snapshot = function_body(CENTER, "fn snapshot(&self, id: TaskId) -> TaskSnapshot");
    assert!(snapshot.contains("debug_assert_eq!("));
}
