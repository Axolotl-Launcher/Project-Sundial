// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{future::pending, time::Duration};

use crate::images::{IconBackdrop, ImageUse};
use async_lock::Semaphore;
use axlauncher_ui::{App, Entity, RenderImage};
use gpui::TestAppContext;
use image::codecs::gif::GifEncoder;
use image::{Frame, Rgba, RgbaImage};

use super::{
    BackdropRequest, DocumentImage, ImageCache, ImageFailure, ImageFetchError, ImageFetcher,
    ImageRequest, MAX_DECODED_BYTES, MAX_ENCODED_IMAGE_BYTES,
};

#[test]
fn distinct_images_in_a_document_start_before_either_download_finishes() {
    let cx = TestAppContext::single();
    let started = Arc::new(AtomicUsize::new(0));
    let finish = Arc::new(Semaphore::new(0));
    let fetch_started = started.clone();
    let fetch_finish = finish.clone();
    let fetch: ImageFetcher = Arc::new(move |_| {
        let started = fetch_started.clone();
        let finish = fetch_finish.clone();
        Box::pin(async move {
            started.fetch_add(1, Ordering::Relaxed);
            let _permission = finish.acquire().await;
            Ok(animated_image())
        })
    });
    let (document, requests) = cx.update(|cx| {
        let document = ImageCache::new(fetch, ImageUse::Document, cx);
        let requests = ["one.gif", "two.gif"].map(|path| queue_image(&document, path, cx));
        queue_image(&document, "one.gif", cx);
        (document, requests)
    });
    cx.run_until_parked();
    assert_eq!(started.load(Ordering::Relaxed), 2);
    finish.add_permits(2);
    cx.run_until_parked();
    cx.update(|cx| {
        for request in &requests {
            assert!(matches!(
                cx.fetch_asset::<DocumentImage>(request),
                Some(Ok(_))
            ));
        }
        assert_eq!(
            *document.read(cx).remaining_bytes.try_lock().unwrap(),
            MAX_DECODED_BYTES - 16,
        );
    });
    cx.quit();
}

#[test]
fn oversized_custom_response_is_rejected_before_decode() {
    let cx = TestAppContext::single();
    let fetch: ImageFetcher = Arc::new(|_| {
        Box::pin(async {
            let mut bytes = animated_image();
            bytes.resize(MAX_ENCODED_IMAGE_BYTES + 1, 0);
            Ok(bytes)
        })
    });
    let (document, request) = cx.update(|cx| {
        let document = ImageCache::new(fetch, ImageUse::Document, cx);
        let request = queue_image(&document, "oversized.gif", cx);
        (document, request)
    });
    cx.run_until_parked();
    cx.update(|cx| {
        assert!(matches!(
            cx.fetch_asset::<DocumentImage>(&request),
            Some(Err(ImageFailure::EncodedLimit))
        ));
        assert!(!document.update(cx, |cache, cx| cache.retry(cx)));
        assert_eq!(
            *document.read(cx).remaining_bytes.try_lock().unwrap(),
            MAX_DECODED_BYTES
        );
    });
    drop(document);
    cx.quit();
}

#[test]
fn releasing_one_document_evicts_only_its_image_assets() {
    let cx = TestAppContext::single();
    let fetch: ImageFetcher = Arc::new(|_| Box::pin(async { Ok(animated_image()) }));
    let (document, other, request, other_request) = cx.update(|cx| {
        cx.set_reduce_motion(true);
        let document = ImageCache::new(fetch.clone(), ImageUse::Cover, cx);
        let other = ImageCache::new(fetch, ImageUse::Document, cx);
        let request = queue_image(&document, "picture.gif", cx);
        let other_request = queue_image(&other, "picture.gif", cx);
        (document, other, request, other_request)
    });
    cx.run_until_parked();
    cx.update(|cx| {
        for (key, count) in [(&request, 1), (&other_request, 2)] {
            assert!(matches!(
                cx.fetch_asset::<DocumentImage>(key), Some(Ok(image)) if image.frame_count() == count
            ));
        }
        for cache in [&document, &other] {
            assert_eq!(
                *cache.read(cx).remaining_bytes.try_lock().unwrap(),
                MAX_DECODED_BYTES - 8,
            );
        }
    });
    drop(document);
    cx.update(|_| {});
    cx.update(|cx| {
        assert!(!cx.has_asset::<DocumentImage>(&request));
        assert!(cx.has_asset::<DocumentImage>(&other_request));
    });
    drop(other);
    cx.quit();
}

#[test]
fn releasing_a_document_evicts_only_its_generated_icon_backdrops() {
    let cx = TestAppContext::single();
    let fetch: ImageFetcher = Arc::new(|_| Box::pin(async { Ok(Vec::new()) }));
    let (document, other, request, other_request) = cx.update(|cx| {
        let document = ImageCache::new(fetch.clone(), ImageUse::Document, cx);
        let other = ImageCache::new(fetch, ImageUse::Document, cx);
        let icon = Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::from_pixel(
            8,
            8,
            Rgba([200, 100, 50, 255]),
        ))]));
        let other_icon = Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::from_pixel(
            8,
            8,
            Rgba([100, 50, 200, 255]),
        ))]));
        let request = BackdropRequest {
            image: icon,
            background: [1, 2, 3],
        };
        let other_request = BackdropRequest {
            image: other_icon,
            background: [1, 2, 3],
        };
        document.update(cx, |cache, _| cache.track_backdrop(request.clone()));
        other.update(cx, |cache, _| {
            cache.track_backdrop(other_request.clone());
        });
        assert!(cx.fetch_asset::<IconBackdrop>(&request).is_none());
        assert!(cx.fetch_asset::<IconBackdrop>(&other_request).is_none());
        (document, other, request, other_request)
    });
    cx.run_until_parked();
    cx.update(|cx| {
        assert!(matches!(
            cx.fetch_asset::<IconBackdrop>(&request),
            Some(Some(_))
        ));
        assert!(matches!(
            cx.fetch_asset::<IconBackdrop>(&other_request),
            Some(Some(_))
        ));
    });
    drop(document);
    cx.update(|_| {});
    cx.update(|cx| {
        assert!(!cx.has_asset::<IconBackdrop>(&request));
        assert!(cx.has_asset::<IconBackdrop>(&other_request));
        other.update(cx, |cache, cx| cache.clear(cx));
        assert!(!cx.has_asset::<IconBackdrop>(&other_request));
    });
    drop(other);
    cx.quit();
}

#[test]
fn releasing_a_document_cancels_a_pending_image_asset() {
    let cx = TestAppContext::single();
    let loading = Arc::new(Semaphore::new(1));
    let fetch_loading = loading.clone();
    let fetch: ImageFetcher = Arc::new(move |_| Box::pin(hold_image(fetch_loading.clone())));
    let (document, request) = cx.update(|cx| {
        let document = ImageCache::new(fetch, ImageUse::Document, cx);
        let request = document.update(cx, |cache, cx| {
            cache
                .admit("https://example.com/pending.gif".into(), cx)
                .unwrap()
        });
        assert!(cx.fetch_asset::<DocumentImage>(&request).is_none());
        (document, request)
    });
    cx.run_until_parked();
    assert!(loading.try_acquire().is_none());
    drop(document);
    cx.update(|_| {});
    cx.run_until_parked();
    cx.update(|cx| assert!(!cx.has_asset::<DocumentImage>(&request)));
    assert!(loading.try_acquire().is_some());
    cx.quit();
}

#[test]
fn suspending_a_cover_cancels_the_pending_load_and_resets_its_budget_before_reentry() {
    let cx = TestAppContext::single();
    let loading = Arc::new(Semaphore::new(1));
    let active = loading.clone();
    let starts = AtomicUsize::new(0);
    let fetch: ImageFetcher = Arc::new(move |_| {
        if starts.fetch_add(1, Ordering::Relaxed) == 0 {
            return Box::pin(hold_image(active.clone()));
        }
        Box::pin(async { Ok(animated_image()) })
    });
    let (cache, old) = cx.update(|cx| {
        cx.set_reduce_motion(true);
        let cache = ImageCache::new(fetch, ImageUse::Cover, cx);
        let request = queue_image(&cache, "cover.gif", cx);
        (cache, request)
    });
    cx.run_until_parked();
    assert!(loading.try_acquire().is_none());
    let current = cx.update(|cx| {
        cache.update(cx, ImageCache::suspend);
        assert!(!cx.has_asset::<DocumentImage>(&old));
        queue_image(&cache, "cover.gif", cx)
    });
    cx.run_until_parked();
    assert!(loading.try_acquire().is_some());
    assert_eq!(*old.remaining_bytes.try_lock().unwrap(), MAX_DECODED_BYTES);
    assert_eq!(
        *current.remaining_bytes.try_lock().unwrap(),
        MAX_DECODED_BYTES - 8
    );
    cx.update(|cx| {
        let Some(Ok(cover)) = cx.fetch_asset::<DocumentImage>(&current) else {
            panic!("expected a freshly loaded cover");
        };
        assert_eq!(cover.frame_count(), 1);
        let weak = Arc::downgrade(&cover);
        drop(cover);
        cache.update(cx, |cache, cx| cache.clear(cx));
        assert!(weak.upgrade().is_none());
    });
    drop(cache);
    cx.quit();
}

async fn hold_image(loading: Arc<Semaphore>) -> Result<Vec<u8>, ImageFetchError> {
    let _permit = loading.acquire().await;
    pending().await
}

#[test]
fn preview_reuse_requires_the_current_cover_motion_preference() {
    for reduced in [false, true] {
        let app = TestAppContext::single();
        let fetch: ImageFetcher = Arc::new(|_| Box::pin(async { Ok(animated_image()) }));
        let (preview, request) = app.update(|cx| {
            cx.set_reduce_motion(reduced);
            let preview = ImageCache::new(fetch, ImageUse::Cover, cx);
            let request = queue_image(&preview, "cover.gif", cx);
            (preview, request)
        });
        app.run_until_parked();
        app.update(|cx| {
            let image = ImageCache::loaded(&preview, request.uri.clone(), cx).unwrap();
            assert_eq!(image.frame_count(), if reduced { 1 } else { 2 });
            cx.set_reduce_motion(!reduced);
            assert!(ImageCache::loaded(&preview, request.uri, cx).is_none());
        });
        app.quit();
    }
}

#[test]
fn cover_retry_observes_server_delay_and_cache_clear_cancels_the_wait() {
    for clear in [false, true] {
        let app = TestAppContext::single();
        let count = Arc::new(AtomicUsize::new(0));
        let calls = count.clone();
        let fetch: ImageFetcher = Arc::new(move |url| {
            calls.fetch_add(1, Ordering::Relaxed);
            Box::pin(retry_fixture(url))
        });
        let cache = app.update(|cx| ImageCache::new(fetch, ImageUse::Cover, cx));
        let request = app.update(|cx| queue_image(&cache, "wait", cx));
        app.run_until_parked();
        app.update(|cx| {
            assert!(cache.update(cx, |cache, cx| cache.retry_cover(&request.uri, cx)));
            let retry = cache.read(cx).requests.get(&request.uri).unwrap().clone();
            assert!(cx.fetch_asset::<DocumentImage>(&retry).is_none());
        });
        app.run_until_parked();
        app.executor().advance_clock(Duration::from_secs(4));
        app.run_until_parked();
        assert_eq!(count.load(Ordering::Relaxed), 1);
        if clear {
            app.update(|cx| cache.update(cx, |cache, cx| cache.clear(cx)));
        }
        app.executor().advance_clock(Duration::from_secs(1));
        app.run_until_parked();
        assert_eq!(count.load(Ordering::Relaxed), if clear { 1 } else { 2 });
        app.quit();
    }
}

#[test]
fn retry_respects_server_delay_and_keeps_other_image_results() {
    let cx = TestAppContext::single();
    let fetch: ImageFetcher = Arc::new(|url| Box::pin(retry_fixture(url)));
    let (document, requests) = cx.update(|cx| {
        let document = ImageCache::new(fetch, ImageUse::Document, cx);
        let requests = ["wait", "offline", "rejected", "invalid", "ready", "pending"]
            .map(|path| queue_image(&document, path, cx));
        (document, requests)
    });
    cx.run_until_parked();
    let [delayed, offline, rejected, invalid, ready, loading] = requests;
    cx.update(|cx| {
        assert!(matches!(
            cx.fetch_asset::<DocumentImage>(&invalid),
            Some(Err(ImageFailure::Decode))
        ));
        assert!(document.update(cx, |cache, cx| cache.retry(cx)));
        assert!(!cx.has_asset::<DocumentImage>(&offline));
        assert!(cx.has_asset::<DocumentImage>(&delayed));
        assert!(!document.update(cx, |cache, cx| cache.retry(cx)));
    });
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.update(|cx| {
        assert!(document.update(cx, |cache, cx| cache.retry(cx)));
        assert!(!cx.has_asset::<DocumentImage>(&delayed));
        for request in [rejected, invalid, ready, loading] {
            assert!(cx.has_asset::<DocumentImage>(&request));
        }
    });
    drop(document);
    cx.quit();
}

fn queue_image(document: &Entity<ImageCache>, path: &str, cx: &mut App) -> ImageRequest {
    let uri = format!("https://example.com/{path}").into();
    let request = document.update(cx, |cache, cx| cache.admit(uri, cx).unwrap());
    assert!(cx.fetch_asset::<DocumentImage>(&request).is_none());
    request
}

async fn retry_fixture(url: String) -> Result<Vec<u8>, ImageFetchError> {
    match url.rsplit('/').next().unwrap() {
        "wait" => Err(ImageFetchError::retryable(
            "HTTP 429",
            Duration::from_secs(5),
        )),
        "offline" => Err(ImageFetchError::retryable("offline", Duration::ZERO)),
        "rejected" => Err(ImageFetchError::permanent("HTTP 404")),
        "invalid" => Ok(Vec::new()),
        "ready" => Ok(animated_image()),
        "pending" => pending().await,
        path => panic!("unexpected path {path}"),
    }
}

fn animated_image() -> Vec<u8> {
    let mut bytes = Vec::new();
    let frames = [
        Frame::new(RgbaImage::new(1, 1)),
        Frame::new(RgbaImage::new(1, 1)),
    ];
    GifEncoder::new(&mut bytes).encode_frames(frames).unwrap();
    bytes
}

#[path = "image_cache/revisit.rs"]
mod revisit;
