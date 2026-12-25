// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
struct QueuedOrigin {
    status: u16,
    gate: tokio::sync::Notify,
    calls: RefCell<Vec<(String, Instant)>>,
    first: Cell<bool>,
}

impl Network for QueuedOrigin {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.calls.borrow_mut().push((url.into(), Instant::now()));
        if url == PRIMARY && !self.first.replace(true) {
            self.gate.notified().await;
            return Err(throttle(self.status, 5));
        }
        Ok(b"ok".to_vec())
    }
}

#[test]
fn queued_requests_recheck_the_origin_after_admission() {
    for status in [429, 503] {
        check_cooldown(status);
    }
}
fn check_cooldown(status: u16) {
    paused(async {
        let root = test_tempfile::tempdir().unwrap();
        let primary = root.path().join("primary");
        let queued = root.path().join("queued");
        let other = root.path().join("other");
        let engine = DownloadEngine::new(DownloadPolicy {
            connections: NonZeroUsize::MIN,
            ..DownloadPolicy::default()
        });
        let network = QueuedOrigin {
            status,
            gate: tokio::sync::Notify::new(),
            calls: RefCell::default(),
            first: Cell::new(false),
        };
        let mut first = engine
            .download(&network, job(&primary, &[PRIMARY], 2))
            .boxed_local();
        let mut second = engine
            .download(&network, job(&queued, &[SAME_ORIGIN], 2))
            .boxed_local();
        poll_until(&mut first, || network.calls.borrow().len() == 1).await;
        poll_until(&mut second, || {
            fs::read_dir(root.path()).unwrap().count() == 2
        })
        .await;
        network.gate.notify_one();
        let independent = engine.download(&network, job(&other, &[ALTERNATE], 2));
        // Both contenders must keep polling so a notified queue head can yield its admission.
        let (first, second, independent) = tokio::time::timeout(Duration::from_secs(20), async {
            futures::join!(first, second, independent)
        })
        .await
        .expect("the queued and independent downloads should all settle");
        first.unwrap();
        second.unwrap();
        independent.unwrap();
        let calls = network.calls.into_inner();
        assert_eq!(calls.len(), 4);
        assert_eq!(calls[1].0, ALTERNATE);
        assert_eq!(calls[1].1, calls[0].1);
        assert!(
            calls[2..]
                .iter()
                .all(|(_, time)| *time >= calls[0].1 + Duration::from_secs(5))
        );
    });
}
