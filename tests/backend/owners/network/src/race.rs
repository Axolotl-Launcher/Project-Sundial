// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::cell::Cell;
#[tokio::test]
async fn only_an_accepted_response_cancels_its_peer() {
    check(false).await;
    check(true).await;
}
async fn check(reject: bool) {
    let lost = Cell::new(false);
    let result = stagger(
        "official",
        Some("mirror"),
        Duration::from_millis(1),
        false,
        async |url, sent| {
            sent.store(true, Ordering::Relaxed);
            if url == "official" {
                sleep(Duration::from_millis(40)).await;
                Ok(1)
            } else if reject {
                Err(())
            } else {
                Ok(2)
            }
        },
        |url| {
            assert_eq!(url, "official");
            lost.set(true)
        },
    )
    .await;
    assert_eq!(result, Ok(if reject { 1 } else { 2 }));
    assert_eq!(lost.get(), !reject);
}
#[tokio::test]
async fn immediate_success_never_dispatches_a_backup() {
    let result = stagger(
        "official",
        Some("mirror"),
        Duration::ZERO,
        true,
        async |url, sent| {
            sent.store(true, Ordering::Relaxed);
            assert_eq!(url, "official");
            Ok::<_, ()>(())
        },
        |_| unreachable!(),
    )
    .await;
    assert!(result.is_ok());
}

async fn queued(url: &str, sent: &AtomicBool) -> Result<(), ()> {
    if url == "queued" {
        return std::future::pending().await;
    }
    sent.store(true, Ordering::Relaxed);
    sleep(Duration::from_millis(20)).await;
    Ok::<_, ()>(())
}
#[tokio::test]
async fn backup_waiting_for_quota_has_no_performance_sample() {
    let result = stagger(
        "first",
        Some("queued"),
        Duration::ZERO,
        false,
        queued,
        |_| unreachable!(),
    )
    .await;
    assert!(result.is_ok());
}
