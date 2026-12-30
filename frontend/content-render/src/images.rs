// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Loads and decodes document images through the supplied transport.

use std::hash::{Hash, Hasher};
use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

use async_lock::Semaphore;
use axlauncher_ui::{ActiveTheme, App, Asset, RenderImage, Rgba, Window, bounce, ease_in_out};
use image::codecs::{gif::GifDecoder, webp::WebPDecoder};
use image::error::{DecodingError, LimitError, LimitErrorKind};
use image::{
    AnimationDecoder, Delay, DynamicImage, Frame, GenericImageView, ImageDecoder, ImageError,
    ImageFormat, ImageReader, Limits, RgbaImage, imageops,
};
use url::Url;

/// Concurrent backdrop image requests.
const BACKDROP_CONCURRENCY: usize = 1;

mod svg;

const MAX_IMAGE_EDGE: u32 = 4096;
const MAX_ANIMATION_FRAMES: usize = 1024;
pub(super) const MAX_DECODED_BYTES: usize = 128 * 1024 * 1024;
pub(super) const SKELETON_WIDTH: u32 = 160;
pub(super) const SKELETON_HEIGHT: u32 = 90;
const SKELETON_CYCLE_MS: u32 = 2_000;
const SKELETON_FRAME_MS: u32 = 50;

/// A document image can be unavailable because of a missing URL, decode limit or load error.
pub enum ImageState {
    Loading,
    Ready(Arc<RenderImage>),
    Unavailable,
}

pub(super) fn skeleton(window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
    let color = Rgba::from(cx.theme().skeleton).into();
    window.use_asset::<InlineSkeleton>(&color, cx)
}

// TextView accepts image frames, which GPUI plays while the image request is pending.
struct InlineSkeleton;

impl Asset for InlineSkeleton {
    type Source = u32;
    type Output = Arc<RenderImage>;

    fn load(color: u32, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        make_skeleton(color)
    }
}

async fn make_skeleton(color: u32) -> Arc<RenderImage> {
    let [red, green, blue, alpha] = color.to_be_bytes();
    // Match GPUI Kit's Skeleton curve and opacity range without changing the image layout.
    let ease = bounce(ease_in_out);
    let delay =
        Delay::from_saturating_duration(Duration::from_millis(u64::from(SKELETON_FRAME_MS)));
    let frames = (0..SKELETON_CYCLE_MS)
        .step_by(SKELETON_FRAME_MS as usize)
        .map(|elapsed| {
            let progress = elapsed as f32 / SKELETON_CYCLE_MS as f32;
            let opacity = 1.0 - ease(progress) * 0.5;
            let fill = image::Rgba([blue, green, red, (f32::from(alpha) * opacity).round() as u8]);
            let pixels = skeleton_pixels(fill);
            Frame::from_parts(pixels, 0, 0, delay)
        });
    Arc::new(RenderImage::new(frames.collect::<Vec<_>>()))
}

fn skeleton_pixels(fill: image::Rgba<u8>) -> RgbaImage {
    RgbaImage::from_fn(SKELETON_WIDTH, SKELETON_HEIGHT, |x, y| {
        // Windows linearly samples atlas tiles without padding. Leave a transparent texel
        // around the fill to keep adjacent animation frames from showing through at its edge.
        if x == 0 || x == SKELETON_WIDTH - 1 || y == 0 || y == SKELETON_HEIGHT - 1 {
            image::Rgba([0; 4])
        } else {
            fill
        }
    })
}

pub(super) fn report_failure(uri: &str, stage: &str, error: impl std::fmt::Display) {
    if cfg!(debug_assertions) {
        eprintln!(
            "[content-render] Image {stage} failed for {}: {error}",
            log_target(uri)
        );
    }
}

fn log_target(uri: &str) -> String {
    let Ok(mut url) = Url::parse(uri) else {
        return "<invalid URL>".to_owned();
    };
    if !matches!(url.scheme(), "http" | "https") {
        return format!("<{} URL>", url.scheme());
    }
    url.set_query(None);
    url.set_fragment(None);
    let _ = url.set_password(None);
    let _ = url.set_username("");
    url.into()
}

pub(super) fn decode(
    bytes: &[u8],
    document_bytes: &mut usize,
) -> image::ImageResult<Arc<RenderImage>> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_EDGE);
    limits.max_image_height = Some(MAX_IMAGE_EDGE);
    // Commit the budget only after the complete image has decoded successfully.
    let mut remaining = *document_bytes;
    let frames = match reader.format() {
        Some(ImageFormat::Gif) => {
            let mut decoder = GifDecoder::new(Cursor::new(bytes))?;
            decoder.set_limits(limits)?;
            decode_animation(decoder, ImageFormat::Gif, &mut remaining)?
        }
        Some(ImageFormat::WebP) => {
            let mut decoder = WebPDecoder::new(Cursor::new(bytes))?;
            if decoder.has_animation() {
                decoder.set_limits(limits)?;
                decode_animation(decoder, ImageFormat::WebP, &mut remaining)?
            } else {
                vec![decode_static(decoder, limits, &mut remaining)?]
            }
        }
        None if let Some(source) = svg::xml_source(bytes) => {
            vec![svg::decode(source, &limits, &mut remaining)?]
        }
        _ => {
            reader.limits(limits.clone());
            vec![decode_static(
                reader.into_decoder()?,
                limits,
                &mut remaining,
            )?]
        }
    };
    *document_bytes = remaining;
    Ok(Arc::new(RenderImage::new(frames)))
}

fn decode_static(
    mut decoder: impl ImageDecoder,
    mut limits: Limits,
    remaining: &mut usize,
) -> image::ImageResult<Frame> {
    let (width, height) = decoder.dimensions();
    limits.check_dimensions(width, height)?;
    reserve_bytes(remaining, width as usize * height as usize * 4)?;
    limits.reserve(decoder.total_bytes())?;
    decoder.set_limits(limits)?;
    let pixels = DynamicImage::from_decoder(decoder)?.into_rgba8();
    Ok(bgra_frame(Frame::new(pixels)))
}

fn decode_animation<'a>(
    decoder: impl AnimationDecoder<'a>,
    format: ImageFormat,
    remaining: &mut usize,
) -> image::ImageResult<Vec<Frame>> {
    let mut frames = Vec::new();
    for frame in decoder.into_frames() {
        let frame = frame?;
        if frames.len() == MAX_ANIMATION_FRAMES {
            return Err(decoded_limit());
        }
        reserve_bytes(remaining, frame.buffer().len())?;
        frames.push(bgra_frame(frame));
    }
    if frames.is_empty() {
        return Err(ImageError::Decoding(DecodingError::new(
            format.into(),
            "Image contains no frames",
        )));
    }
    Ok(frames)
}

fn reserve_bytes(remaining: &mut usize, bytes: usize) -> image::ImageResult<()> {
    *remaining = remaining.checked_sub(bytes).ok_or_else(decoded_limit)?;
    Ok(())
}

fn decoded_limit() -> ImageError {
    ImageError::Limits(LimitError::from_kind(LimitErrorKind::InsufficientMemory))
}

fn bgra_frame(mut frame: Frame) -> Frame {
    for pixel in frame.buffer_mut().as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    frame
}

/// Small raster for a blurred fallback cover. Magnification at the card size
/// turns this into a soft wash of the icon's colors without blurring full size images.
const BACKDROP_WIDTH: u32 = 96;
const BACKDROP_HEIGHT: u32 = 64;
/// GPUI's DirectX texture atlas samples linearly with wrap addressing and no
/// padding between tiles. Duplicate edge pixels into a hidden gutter so a
/// neighbouring atlas tile cannot bleed a bright fringe into the visible cover.
const BACKDROP_GUTTER: u32 = 4;
/// Style multipliers that map the padded raster's visible interior onto its well.
/// The outer gutter sits outside the clipped parent.
pub const BLURRED_BACKDROP_OFFSET_X: f32 = -(BACKDROP_GUTTER as f32) / BACKDROP_WIDTH as f32;
pub const BLURRED_BACKDROP_OFFSET_Y: f32 = -(BACKDROP_GUTTER as f32) / BACKDROP_HEIGHT as f32;
pub const BLURRED_BACKDROP_SCALE_X: f32 =
    (BACKDROP_WIDTH + 2 * BACKDROP_GUTTER) as f32 / BACKDROP_WIDTH as f32;
pub const BLURRED_BACKDROP_SCALE_Y: f32 =
    (BACKDROP_HEIGHT + 2 * BACKDROP_GUTTER) as f32 / BACKDROP_HEIGHT as f32;
/// Gaussian sigma in the small raster's pixels.
const BACKDROP_BLUR_SIGMA: f32 = 6.0;
/// Slight dimming keeps the foreground icon prominent over bright artwork.
const BACKDROP_BRIGHTNESS: f32 = 0.75;
/// Pale highlights fade faster than saturated colors. Blurring the enlarged
/// icon's white or cream outlines otherwise leaves a faint white rim next to
/// the foreground icon. Whiteness is the smallest RGB channel, so only light,
/// low-chroma pixels are affected while dark and saturated artwork keeps its tone.
const BACKDROP_HIGHLIGHT_START: f32 = 40.0;
const BACKDROP_HIGHLIGHT_END: f32 = 150.0;
const BACKDROP_HIGHLIGHT_REDUCTION: f32 = 0.48;
// Leave background workers available for downloads and real covers during a grid refresh.
static BACKDROP_JOBS: Semaphore = Semaphore::new(BACKDROP_CONCURRENCY);

#[derive(Clone)]
pub(super) struct BackdropRequest {
    pub(super) image: Arc<RenderImage>,
    pub(super) background: [u8; 3],
}

impl Hash for BackdropRequest {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.image.id.hash(state);
        self.background.hash(state);
    }
}

impl BackdropRequest {
    async fn render(self) -> Option<Arc<RenderImage>> {
        let _permit = BACKDROP_JOBS.acquire().await;
        blur_icon_backdrop(&self.image, self.background)
    }

    /// Drops a rendered backdrop from the atlas and asset cache on document release.
    pub(super) fn release(&self, cx: &mut App) {
        if let Some(Some(image)) = cx.fetch_asset::<IconBackdrop>(self) {
            cx.drop_image(image, None);
        }
        cx.remove_asset::<IconBackdrop>(self);
    }
}

/// An icon-derived, dimmed Gaussian backdrop cached by the window's asset cache.
pub(super) struct IconBackdrop;

impl Asset for IconBackdrop {
    type Source = BackdropRequest;
    type Output = Option<Arc<RenderImage>>;

    fn load(
        request: BackdropRequest,
        _: &mut App,
    ) -> impl Future<Output = Self::Output> + Send + 'static {
        request.render()
    }
}

/// Brightness multiplier for one blurred RGB pixel. Dark and saturated colors
/// only receive the base dimming; near-white highlights receive extra rolloff.
fn backdrop_gain(red: u8, green: u8, blue: u8) -> f32 {
    let whiteness = f32::from(red.min(green).min(blue));
    let rolloff = ((whiteness - BACKDROP_HIGHLIGHT_START)
        / (BACKDROP_HIGHLIGHT_END - BACKDROP_HIGHLIGHT_START))
        .clamp(0.0, 1.0);
    let smooth = rolloff * rolloff * (3.0 - 2.0 * rolloff);
    BACKDROP_BRIGHTNESS * (1.0 - BACKDROP_HIGHLIGHT_REDUCTION * smooth)
}

/// Composite straight-alpha BGRA pixels as the resampler reads them. This avoids
/// copying the full frame and keeps invisible RGB out of the filtered result.
struct IconPixels<'a> {
    pixels: &'a [[u8; 4]],
    width: u32,
    height: u32,
    background: [u8; 3],
}

impl GenericImageView for IconPixels<'_> {
    type Pixel = image::Rgba<u8>;

    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn get_pixel(&self, x: u32, y: u32) -> Self::Pixel {
        let [blue, green, red, alpha] = self.pixels[(y * self.width + x) as usize];
        let alpha = u32::from(alpha);
        let over = |channel: u8, base: u8| -> u8 {
            ((u32::from(channel) * alpha + u32::from(base) * (255 - alpha) + 127) / 255) as u8
        };
        image::Rgba([
            over(red, self.background[0]),
            over(green, self.background[1]),
            over(blue, self.background[2]),
            255,
        ])
    }
}

fn backdrop_raster(image: &RenderImage, background: [u8; 3]) -> Option<RgbaImage> {
    let bytes = image.as_bytes(0).unwrap_or_default();
    let size = image.size(0);
    let (width, height) = (size.width.0, size.height.0);
    let valid = 1..=MAX_IMAGE_EDGE as i32;
    if !valid.contains(&width)
        || !valid.contains(&height)
        || bytes.len() != (width * height * 4) as usize
    {
        if cfg!(debug_assertions) {
            eprintln!(
                "[content-render] Invalid backdrop frame: {width}x{height}, {} bytes",
                bytes.len()
            );
        }
        return None;
    }
    let (width, height) = (width as u32, height as u32);
    let source = IconPixels {
        pixels: bytes.as_chunks().0,
        width,
        height,
        background,
    };
    // Crop the borrowed view first. Scaling a tall strip to fill before cropping
    // would allocate a raster many times larger than either the input or output.
    let w = width.min((height * BACKDROP_WIDTH + BACKDROP_HEIGHT / 2) / BACKDROP_HEIGHT);
    let h = height.min((width * BACKDROP_HEIGHT + BACKDROP_WIDTH / 2) / BACKDROP_WIDTH);
    let crop = source.view((width - w) / 2, (height - h) / 2, w, h);
    Some(if w >= BACKDROP_WIDTH && h >= BACKDROP_HEIGHT {
        imageops::thumbnail(&*crop, BACKDROP_WIDTH, BACKDROP_HEIGHT)
    } else {
        imageops::resize(
            &*crop,
            BACKDROP_WIDTH,
            BACKDROP_HEIGHT,
            imageops::FilterType::Triangle,
        )
    })
}

fn blur_icon_backdrop(image: &RenderImage, background: [u8; 3]) -> Option<Arc<RenderImage>> {
    let resized = backdrop_raster(image, background)?;
    let mut blurred = imageops::blur(&resized, BACKDROP_BLUR_SIGMA);
    for pixel in blurred.pixels_mut() {
        let gain = backdrop_gain(pixel.0[0], pixel.0[1], pixel.0[2]);
        for channel in &mut pixel.0[..3] {
            *channel = (f32::from(*channel) * gain).round() as u8;
        }
    }
    let padded_width = BACKDROP_WIDTH + 2 * BACKDROP_GUTTER;
    let padded_height = BACKDROP_HEIGHT + 2 * BACKDROP_GUTTER;
    let mut padded = RgbaImage::new(padded_width, padded_height);
    for y in 0..padded_height {
        let source_y = y.saturating_sub(BACKDROP_GUTTER).min(BACKDROP_HEIGHT - 1);
        for x in 0..padded_width {
            let source_x = x.saturating_sub(BACKDROP_GUTTER).min(BACKDROP_WIDTH - 1);
            padded.put_pixel(x, y, *blurred.get_pixel(source_x, source_y));
        }
    }
    for pixel in padded.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![Frame::new(padded)])))
}

#[cfg(test)]
#[path = "../../../tests/frontend/content-render/src/images.rs"]
mod tests;
