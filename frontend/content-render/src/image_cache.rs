// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_lock::{Mutex, Semaphore};
use axlauncher_ui::{
    App, AppContext as _, Asset, BackgroundExecutor, Entity, EntityId, ImageSource, RenderImage,
    SharedUri, Task, Window,
};

use super::image_placeholder;
use super::images::{
    BackdropRequest, Frames, ImageState, ImageUse, MAX_DECODED_BYTES, decode, report_failure,
    skeleton,
};

mod revisit;

use revisit::RevisitCache;

const CACHE_GRACE: Duration = Duration::from_secs(30);
const MAX_REVISIT_BYTES: usize = 2 * 1024 * 1024;
const MAX_IMAGES: usize = 128;
const COVER_RETRY_LIMIT: usize = 1;
const COVER_RETRY_BACKOFF: Duration = Duration::from_millis(500);
const MAX_COVER_RETRY_WAIT: Duration = Duration::from_secs(15);
const MAX_ENCODED_IMAGE_BYTES: usize = 8 * 1024 * 1024;
const MAX_IMAGE_LOADS: usize = 8;
const MAX_IMAGE_DECODES: usize = 2;
static IMAGE_LOADS: Semaphore = Semaphore::new(MAX_IMAGE_LOADS);
static IMAGE_DECODES: Semaphore = Semaphore::new(MAX_IMAGE_DECODES);

type ImageDownload = Pin<Box<dyn Future<Output = Result<Vec<u8>, ImageFetchError>> + Send>>;
pub(super) type ImageFetcher = Arc<dyn Fn(String) -> ImageDownload + Send + Sync>;

#[derive(Debug)]
pub struct ImageFetchError {
    detail: String,
    retry_delay: Option<Duration>,
}

impl ImageFetchError {
    pub fn retryable(detail: impl Into<String>, delay: Duration) -> Self {
        Self {
            detail: detail.into(),
            retry_delay: Some(delay),
        }
    }

    pub fn permanent(detail: impl Into<String>) -> Self {
        Self {
            detail: detail.into(),
            retry_delay: None,
        }
    }
}

#[derive(Clone, Debug)]
enum ImageFailure {
    RetryAfter { failed_at: Instant, delay: Duration },
    DownloadRejected,
    EncodedLimit,
    Decode,
    DecodeLimit,
}

pub(super) fn source(uri: Option<SharedUri>, cache: Entity<ImageCache>) -> ImageSource {
    ImageSource::Custom(Arc::new(move |window, cx| {
        let state = uri.clone().map_or(ImageState::Unavailable, |uri| {
            ImageCache::state(&cache, uri, window, cx)
        });
        match state {
            ImageState::Loading => skeleton(window, cx),
            ImageState::Ready(image) => Some(image),
            ImageState::Unavailable => image_placeholder::inline(window, cx),
        }
        .map(Ok)
    }))
}

pub(super) struct ImageCache {
    expiry: Option<Task<()>>,
    document: EntityId,
    usage: ImageUse,
    frames: Frames,
    fetch: ImageFetcher,
    requests: HashMap<SharedUri, ImageRequest>,
    backdrops: Vec<BackdropRequest>,
    remaining_bytes: Arc<Mutex<usize>>,
    revisit: Option<Arc<Mutex<RevisitCache>>>,
}

impl ImageCache {
    pub(super) fn new(fetch: ImageFetcher, usage: ImageUse, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            cx.on_release(Self::release).detach();
            Self {
                expiry: None,
                revisit: RevisitCache::for_usage(usage),
                document: cx.entity_id(),
                usage,
                frames: usage.frames(cx),
                fetch,
                requests: HashMap::new(),
                backdrops: Vec::new(),
                remaining_bytes: Arc::new(Mutex::new(MAX_DECODED_BYTES)),
            }
        })
    }

    pub(super) fn state(
        cache: &Entity<Self>,
        uri: SharedUri,
        window: &mut Window,
        cx: &mut App,
    ) -> ImageState {
        let request = cache.update(cx, |cache, cx| cache.admit(uri, cx));
        let Some(request) = request else {
            return ImageState::Unavailable;
        };
        match window.use_asset::<DocumentImage>(&request, cx) {
            None => ImageState::Loading,
            Some(Ok(image)) => ImageState::Ready(image),
            Some(Err(_)) => ImageState::Unavailable,
        }
    }

    pub(super) fn retry_cover(&mut self, uri: &SharedUri, cx: &mut App) -> bool {
        let Some(request) = self.requests.get_mut(uri) else {
            return false;
        };
        if request.retries >= COVER_RETRY_LIMIT {
            return false;
        }
        let Some(Err(ImageFailure::RetryAfter { failed_at, delay })) =
            cx.fetch_asset::<DocumentImage>(request)
        else {
            return false;
        };
        let elapsed = cx
            .background_executor()
            .now()
            .saturating_duration_since(failed_at);
        let wait = delay.max(COVER_RETRY_BACKOFF).saturating_sub(elapsed);
        if wait > MAX_COVER_RETRY_WAIT {
            return false;
        }
        cx.remove_asset::<DocumentImage>(request);
        request.retries += 1;
        request.wait = wait;
        true
    }

    pub(super) fn loaded(
        cache: &Entity<Self>,
        uri: SharedUri,
        cx: &mut App,
    ) -> Option<Arc<RenderImage>> {
        let cache = cache.read(cx);
        let request = cache.requests.get(&uri)?;
        if request.frames != cache.usage.frames(cx) {
            return None;
        }
        let request = request.clone();
        cx.fetch_asset::<DocumentImage>(&request)?.ok()
    }

    pub(super) fn retry(&mut self, cx: &mut App) -> bool {
        let now = cx.background_executor().now();
        let previous_count = self.requests.len();
        self.requests
            .retain(|_, request| !request.evict_for_retry(now, cx));
        self.requests.len() != previous_count
    }

    fn admit(
        &mut self,
        uri: SharedUri,
        cx: &mut axlauncher_ui::Context<'_, Self>,
    ) -> Option<ImageRequest> {
        let frames = self.usage.frames(cx);
        if self.frames != frames {
            self.suspend(cx);
            self.frames = frames;
        }
        self.expiry = None;
        if let Some(request) = self.requests.get(&uri) {
            return Some(request.clone());
        }
        if self.requests.len() == MAX_IMAGES {
            return None;
        }
        let request = ImageRequest {
            document: self.document,
            frames: self.frames,
            retries: 0,
            wait: Duration::ZERO,
            uri: uri.clone(),
            fetch: self.fetch.clone(),
            remaining_bytes: self.remaining_bytes.clone(),
            revisit: self.revisit.clone(),
        };
        self.requests.insert(uri, request.clone());
        Some(request)
    }

    pub(super) fn track_backdrop(&mut self, request: BackdropRequest) {
        let already_tracked = self.backdrops.iter().any(|tracked| {
            tracked.image.id == request.image.id && tracked.background == request.background
        });
        if !already_tracked {
            self.backdrops.push(request);
        }
    }

    pub(super) fn suspend(&mut self, cx: &mut axlauncher_ui::Context<'_, Self>) {
        if self.requests.is_empty() && self.backdrops.is_empty() {
            return;
        }
        let saved = self
            .revisit
            .as_ref()
            .and_then(|images| images.try_lock()?.drain());
        self.clear(cx);
        let Some(saved) = saved else {
            return;
        };
        let images = Arc::new(Mutex::new(saved));
        self.revisit = Some(images.clone());
        if matches!(self.usage, ImageUse::Downloads) {
            return;
        }
        let timer = cx.background_executor().timer(CACHE_GRACE);
        self.expiry = Some(cx.background_spawn(async move {
            timer.await;
            *images.lock().await = RevisitCache::default();
        }));
    }

    pub(super) fn clear(&mut self, cx: &mut App) {
        self.expiry = None;
        self.revisit = RevisitCache::for_usage(self.usage);
        self.release(cx);
        self.remaining_bytes = Arc::new(Mutex::new(MAX_DECODED_BYTES));
    }

    fn release(&mut self, cx: &mut App) {
        for (_, request) in self.requests.drain() {
            request.release(cx);
        }
        for request in &self.backdrops {
            request.release(cx);
        }
        self.backdrops.clear();
    }
}

#[derive(Clone)]
struct ImageRequest {
    document: EntityId,
    frames: Frames,
    retries: usize,
    wait: Duration,
    uri: SharedUri,
    fetch: ImageFetcher,
    remaining_bytes: Arc<Mutex<usize>>,
    revisit: Option<Arc<Mutex<RevisitCache>>>,
}

impl ImageFailure {
    fn retry_due(&self, now: Instant) -> bool {
        match self {
            Self::RetryAfter { failed_at, delay } => {
                now.saturating_duration_since(*failed_at) >= *delay
            }
            _ => false,
        }
    }
}

impl ImageRequest {
    fn evict_for_retry(&self, now: Instant, cx: &mut App) -> bool {
        let Some(Err(failure)) = cx.fetch_asset::<DocumentImage>(self) else {
            return false;
        };
        if !failure.retry_due(now) {
            return false;
        }
        cx.remove_asset::<DocumentImage>(self);
        true
    }

    fn release(&self, cx: &mut App) {
        if let Some(Ok(image)) = cx.fetch_asset::<DocumentImage>(self) {
            cx.drop_image(image, None);
        }
        cx.remove_asset::<DocumentImage>(self);
    }
}

impl Hash for ImageRequest {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.document.hash(state);
        self.uri.hash(state);
    }
}

struct DocumentImage;

impl Asset for DocumentImage {
    type Source = ImageRequest;
    type Output = Result<Arc<RenderImage>, ImageFailure>;

    fn load(
        request: ImageRequest,
        cx: &mut App,
    ) -> impl Future<Output = Self::Output> + Send + 'static {
        load(request, cx.background_executor().clone())
    }
}

async fn load(
    request: ImageRequest,
    executor: BackgroundExecutor,
) -> Result<Arc<RenderImage>, ImageFailure> {
    let uri = request.uri.as_ref();
    if !request.wait.is_zero() {
        executor.timer(request.wait).await;
    }
    let _loading = IMAGE_LOADS.acquire().await;
    let bytes = request.bytes(&executor).await?;
    if bytes.len() > MAX_ENCODED_IMAGE_BYTES {
        report_failure(
            uri,
            "download (limit)",
            format_args!("image response exceeds {MAX_ENCODED_IMAGE_BYTES} bytes"),
        );
        return Err(ImageFailure::EncodedLimit);
    }
    let image = {
        let mut remaining = request.remaining_bytes.lock().await;
        let _decoding = IMAGE_DECODES.acquire().await;
        decode(&bytes, request.frames, &mut remaining)
            .map_err(|error| decode_failure(uri, &error))?
    };
    if let Some(images) = request.revisit {
        images
            .lock()
            .await
            .keep(request.uri, Ok(bytes.into_boxed_slice()));
    }
    Ok(image)
}

fn download_failure(uri: &str, error: ImageFetchError, failed_at: Instant) -> ImageFailure {
    match error.retry_delay {
        Some(delay) => {
            report_failure(uri, "download (retryable)", error.detail);
            ImageFailure::RetryAfter { failed_at, delay }
        }
        None => {
            report_failure(uri, "download (permanent)", error.detail);
            ImageFailure::DownloadRejected
        }
    }
}

fn decode_failure(uri: &str, error: &image::ImageError) -> ImageFailure {
    if matches!(error, image::ImageError::Limits(_)) {
        report_failure(uri, "decode (limit)", error);
        return ImageFailure::DecodeLimit;
    }
    report_failure(uri, "decode", error);
    ImageFailure::Decode
}

#[cfg(test)]
#[path = "../../../tests/frontend/content-render/src/image_cache.rs"]
mod tests;
