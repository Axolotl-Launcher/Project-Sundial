// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::image_cache::{CACHE_GRACE, MAX_REVISIT_BYTES, RevisitCache};

fn page(cx: &TestAppContext, count: Arc<AtomicUsize>) -> Entity<ImageCache> {
    let fetch: ImageFetcher = Arc::new(move |_| {
        count.fetch_add(1, Ordering::Relaxed);
        Box::pin(async { Ok(animated_image()) })
    });
    cx.update(|cx| ImageCache::new(fetch, ImageUse::Page, cx))
}

fn load_page(cx: &TestAppContext, page: &Entity<ImageCache>) -> std::sync::Weak<RenderImage> {
    let key = cx.update(|cx| queue_image(page, "animation.gif", cx));
    cx.run_until_parked();
    cx.update(|cx| {
        let Some(Ok(image)) = cx.fetch_asset::<DocumentImage>(&key) else {
            panic!("missing animation");
        };
        assert_eq!(image.frame_count(), 2);
        assert_eq!(
            *key.remaining_bytes.try_lock().unwrap(),
            MAX_DECODED_BYTES - 8
        );
        Arc::downgrade(&image)
    })
}

#[test]
fn quick_returns_redecode_without_downloads_and_expire_after_the_last_departure() {
    let cx = TestAppContext::single();
    let count = Arc::new(AtomicUsize::new(0));
    let page = page(&cx, count.clone());
    for _ in 0..10 {
        let image = load_page(&cx, &page);
        cx.update(|cx| page.update(cx, ImageCache::suspend));
        cx.run_until_parked();
        assert!(image.upgrade().is_none());
        cx.executor().advance_clock(CACHE_GRACE / 2);
        cx.run_until_parked();
    }
    assert_eq!(count.load(Ordering::Relaxed), 1);
    cx.executor().advance_clock(CACHE_GRACE / 2);
    cx.run_until_parked();
    assert!(load_page(&cx, &page).upgrade().is_some());
    assert_eq!(count.load(Ordering::Relaxed), 2);
    cx.quit();
}

#[test]
fn clearing_a_suspended_collection_forgets_the_source_and_old_completions() {
    let cx = TestAppContext::single();
    let count = Arc::new(AtomicUsize::new(0));
    let page = page(&cx, count.clone());
    let image = load_page(&cx, &page);
    let old = cx.update(|cx| {
        let old = page.read(cx).revisit.clone().unwrap();
        page.update(cx, ImageCache::suspend);
        page.update(cx, |cache, cx| cache.clear(cx));
        old
    });
    old.try_lock().unwrap().keep(
        "https://example.com/animation.gif".into(),
        Ok(Box::new([0])),
    );
    assert!(image.upgrade().is_none());
    let current = load_page(&cx, &page);
    assert_eq!(count.load(Ordering::Relaxed), 2);
    cx.executor().advance_clock(CACHE_GRACE);
    cx.run_until_parked();
    assert!(current.upgrade().is_some());
    cx.quit();
}

#[test]
fn revisiting_a_rate_limited_image_waits_for_the_server_deadline() {
    let cx = TestAppContext::single();
    let starts = Arc::new(AtomicUsize::new(0));
    let requests = starts.clone();
    let fetch: ImageFetcher = Arc::new(move |_| {
        let seconds = if requests.fetch_add(1, Ordering::Relaxed) == 0 {
            5
        } else {
            9
        };
        Box::pin(async move {
            Err(ImageFetchError::retryable(
                "HTTP 429",
                Duration::from_secs(seconds),
            ))
        })
    });
    let page = cx.update(|cx| ImageCache::new(fetch, ImageUse::Cover, cx));
    for (elapsed, expected) in [(0, 1), (4, 1), (1, 2), (8, 2), (1, 3)] {
        cx.executor().advance_clock(Duration::from_secs(elapsed));
        let key = cx.update(|cx| queue_image(&page, "wait", cx));
        cx.run_until_parked();
        cx.update(|cx| {
            assert!(matches!(
                cx.fetch_asset::<DocumentImage>(&key),
                Some(Err(ImageFailure::RetryAfter { .. }))
            ));
            page.update(cx, ImageCache::suspend);
        });
        assert_eq!(starts.load(Ordering::Relaxed), expected);
    }
    cx.quit();
}

#[test]
fn the_encoded_budget_accepts_the_boundary_and_is_restored_when_used() {
    let now = std::time::Instant::now();
    let mut images = RevisitCache::default();
    let first: axlauncher_ui::SharedUri = "https://example.com/first".into();
    let second: axlauncher_ui::SharedUri = "https://example.com/second".into();
    images.keep(
        first.clone(),
        Ok(vec![0; MAX_REVISIT_BYTES].into_boxed_slice()),
    );
    images.keep(second.clone(), Ok(Box::new([1])));
    assert!(images.take(&second, now).unwrap().is_none());
    assert_eq!(
        images.take(&first, now).unwrap().unwrap().len(),
        MAX_REVISIT_BYTES
    );
    images.keep(second.clone(), Ok(Box::new([2])));
    assert_eq!(&*images.take(&second, now).unwrap().unwrap(), &[2]);
}

#[test]
fn download_art_releases_pixels_but_reuses_the_source_until_cleared() {
    let cx = TestAppContext::single();
    let count = Arc::new(AtomicUsize::new(0));
    let starts = count.clone();
    let fetch: ImageFetcher = Arc::new(move |_| {
        starts.fetch_add(1, Ordering::Relaxed);
        Box::pin(async { Ok(animated_image()) })
    });
    let page = cx.update(|cx| ImageCache::new(fetch, ImageUse::Downloads, cx));
    for _ in 0..3 {
        let image = load_page(&cx, &page);
        cx.update(|cx| page.update(cx, ImageCache::suspend));
        cx.run_until_parked();
        assert!(image.upgrade().is_none());
        cx.executor().advance_clock(CACHE_GRACE * 3);
        cx.run_until_parked();
    }
    assert_eq!(count.load(Ordering::Relaxed), 1);
    cx.update(|cx| page.update(cx, |cache, cx| cache.clear(cx)));
    assert!(load_page(&cx, &page).upgrade().is_some());
    assert_eq!(count.load(Ordering::Relaxed), 2);
    cx.quit();
}
