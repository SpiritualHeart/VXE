//! Image persistence for the card inspector and the background editor (Step 7B).
//!
//! The old Tauri commands (`commands.rs:801-1017`) stored every picture next to
//! `config.json` as a `data:image/...;base64,...` text file:
//!
//! * card pictures: `card-images/<id>.dat`, long edge capped at 1024 px, PNG or
//!   JPEG payload;
//! * the custom wallpaper: `background.dat`, long edge capped at 3840 px, PNG
//!   or JPEG payload.
//!
//! This module keeps that on-disk contract (so a config folder produced by the
//! original app still loads and a downgrade still sees the files) and moves the
//! pixel work here instead of WebView canvas / FileReader:
//!
//! * [`prepare_image`] validates the magic bytes, decodes, downscales to the
//!   long-edge limit and re-encodes to PNG (alpha) or JPEG (photos);
//! * [`write_card_image`] / [`write_background`] write the data URL atomically
//!   (`*.tmp` + rename) and [`read_card_picture`] / [`read_background_preview`]
//!   accept both the data URL form and raw encoded bytes;
//!
//! All geometry/limit helpers are pure so they are unit-tested without a
//! window or a file dialog.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{ImageFormat, RgbaImage};

/// Long-edge cap for a card picture (old `shrink_card_image`).
pub const CARD_MAX_SIDE: u32 = 1024;
/// Long-edge cap for the custom wallpaper (old `MAX_SIDE`).
pub const BACKGROUND_MAX_SIDE: u32 = 3840;
/// Input file size cap for card pictures (`set_device_card_image_from_path`).
pub const CARD_MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;
/// Input file size cap for wallpapers (old `BG_MAX_BYTES`).
pub const BACKGROUND_MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;
/// Files larger than this are rejected before decoding (guards against bombs).
pub const MAX_DECODE_BYTES: usize = 64 * 1024 * 1024;
/// PNG re-encode ceiling before falling back to JPEG (old `5 MB`).
const PNG_SIZE_CEILING: usize = 5 * 1024 * 1024;
/// JPEG quality used when re-encoding (old `88`, background canvas used `0.92`).
const JPEG_QUALITY: u8 = 90;
/// Preview decode cap keeps one wall paper under ~6 MiB of resident RGBA.
pub const PREVIEW_MAX_SIDE: u32 = 1600;

/// One encoded picture ready to be stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedImage {
    /// Encoded PNG or JPEG bytes.
    pub bytes: Vec<u8>,
    /// `image/png` or `image/jpeg`.
    pub mime: &'static str,
    /// Pixel width after downscaling.
    pub width: u32,
    /// Pixel height after downscaling.
    pub height: u32,
}

impl PreparedImage {
    /// `data:<mime>;base64,<payload>` (the on-disk `.dat` text).
    pub fn data_url(&self) -> String {
        format!("data:{};base64,{}", self.mime, base64_encode(&self.bytes))
    }
}

// ---------------------------------------------------------------------------
// Paths and names
// ---------------------------------------------------------------------------

/// Sanitized card image stem (`id` is a slug, but never trust path separators).
pub fn card_image_name(id: &str) -> String {
    let clean: String = id
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
        .collect();
    if clean.is_empty() {
        "device".to_owned()
    } else {
        clean
    }
}

/// `{app_dir}/card-images/<id>.dat`.
pub fn card_image_path(id: &str) -> PathBuf {
    vxe_core::config::app_dir()
        .join("card-images")
        .join(format!("{}.dat", card_image_name(id)))
}

/// `{app_dir}/background.dat`.
pub fn background_path() -> PathBuf {
    vxe_core::config::app_dir().join("background.dat")
}

/// Whether a stored custom background exists and is non-empty.
pub fn background_exists() -> bool {
    std::fs::metadata(background_path())
        .map(|meta| meta.is_file() && meta.len() > 0)
        .unwrap_or(false)
}

/// Whether a stored card picture exists and is non-empty.
pub fn card_image_exists(id: &str) -> bool {
    std::fs::metadata(card_image_path(id))
        .map(|meta| meta.is_file() && meta.len() > 0)
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Limits and mime
// ---------------------------------------------------------------------------

/// Long edge → scaled `(width, height)` (never upscales, keeps aspect).
pub fn resize_dimensions(width: u32, height: u32, max_side: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= max_side || longest == 0 {
        return (width.max(1), height.max(1));
    }
    let scale = f64::from(max_side) / f64::from(longest);
    let scaled_w = (f64::from(width) * scale).round().max(1.0) as u32;
    let scaled_h = (f64::from(height) * scale).round().max(1.0) as u32;
    (scaled_w, scaled_h)
}

/// Rotate a card picture by an arbitrary angle (`0/90/180/270` use the fast
/// lossless paths). The result is a new canvas covering the rotated bounding
/// box with transparent corners, so `cardImageBox(rotated, 0°)` fits exactly
/// like the original `rotate(deg)` + contain layout.
pub fn rotate_arbitrary(source: &RgbaImage, degrees: f32) -> RgbaImage {
    let degrees = if degrees.is_finite() { degrees } else { 0.0 };
    let rounded = degrees.round();
    if (degrees - rounded).abs() < 1e-3 {
        match (rounded as i64).rem_euclid(360) {
            0 => return source.clone(),
            90 => return image::imageops::rotate90(source),
            180 => return image::imageops::rotate180(source),
            270 => return image::imageops::rotate270(source),
            _ => {}
        }
    }
    let (width, height) = source.dimensions();
    if width == 0 || height == 0 {
        return source.clone();
    }
    let (sin_r, cos_r) = f64::from(degrees).to_radians().sin_cos();
    let (sin, cos) = (sin_r.abs(), cos_r.abs());
    let out_w = ((f64::from(width) * cos + f64::from(height) * sin).ceil() as u32).max(1);
    let out_h = ((f64::from(width) * sin + f64::from(height) * cos).ceil() as u32).max(1);
    let mut out = RgbaImage::new(out_w, out_h);
    let (cx, cy) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
    let (ocx, ocy) = (f64::from(out_w) / 2.0, f64::from(out_h) / 2.0);
    // Inverse of the clockwise CSS rotation in screen coordinates (y down).
    for y in 0..out_h {
        let dy = f64::from(y) + 0.5 - ocy;
        let mut sx = cos_r * (0.5 - ocx) + sin_r * dy + cx - 0.5;
        let mut sy = -sin_r * (0.5 - ocx) + cos_r * dy + cy - 0.5;
        for x in 0..out_w {
            if sx > -1.0 && sy > -1.0 && sx < f64::from(width) && sy < f64::from(height) {
                let pixel = sample_bilinear(source, sx, sy);
                if pixel[3] > 0 {
                    out.put_pixel(x, y, pixel);
                }
            }
            sx += cos_r;
            sy -= sin_r;
        }
    }
    out
}

/// Isolate the photo's texels from adjacent images in GPUI's shared atlas.
pub(crate) fn card_atlas_tile(source: &RgbaImage) -> RgbaImage {
    let mut tile = RgbaImage::new(source.width() + 2, source.height() + 2);
    image::imageops::replace(&mut tile, source, 1, 1);
    tile
}

/// CSS drop-shadow on the photo alpha, not on the enclosing rectangle.
/// `pixels_per_design_px` keeps the CSS sigma and offset independent of photo size.
pub(crate) fn card_shadow(
    source: &RgbaImage,
    pixels_per_design_px: f32,
    offset_angle: f32,
    color: [u8; 4],
) -> (RgbaImage, u32) {
    use image::{GrayImage, Luma, Rgba, imageops};

    let sigma = 12.0 * pixels_per_design_px;
    let distance = 10.0 * pixels_per_design_px;
    let (sin, cos) = offset_angle.to_radians().sin_cos();
    let dx = (-distance * sin).round() as i32;
    let dy = (distance * cos).round() as i32;
    let padding = (3.0 * sigma + distance).ceil() as u32 + 1;
    let w = source.width() + 2 * padding;
    let h = source.height() + 2 * padding;
    let mut alpha = GrayImage::new(w, h);
    for (x, y, pixel) in source.enumerate_pixels() {
        alpha.put_pixel(
            x + padding.saturating_add_signed(dx),
            y + padding.saturating_add_signed(dy),
            Luma([pixel[3]]),
        );
    }
    let blurred = if sigma >= 0.5 {
        imageops::fast_blur(&alpha, sigma)
    } else {
        alpha
    };
    let [r, g, b, opacity] = color;
    let shadow = RgbaImage::from_fn(w, h, |x, y| {
        let a = u16::from(blurred.get_pixel(x, y)[0]) * u16::from(opacity);
        Rgba([r, g, b, ((a + 127) / 255) as u8])
    });
    (shadow, padding)
}

/// Bilinear sample with premultiplied-alpha weighting (transparent outside).
fn sample_bilinear(source: &RgbaImage, x: f64, y: f64) -> image::Rgba<u8> {
    let width = i64::from(source.width());
    let height = i64::from(source.height());
    let x0 = x.floor() as i64;
    let y0 = y.floor() as i64;
    let fx = x - x0 as f64;
    let fy = y - y0 as f64;
    let mut acc = [0.0f64; 4];
    let mut alpha = 0.0f64;
    for (ox, oy, weight) in [
        (0i64, 0i64, (1.0 - fx) * (1.0 - fy)),
        (1, 0, fx * (1.0 - fy)),
        (0, 1, (1.0 - fx) * fy),
        (1, 1, fx * fy),
    ] {
        if weight <= 0.0 {
            continue;
        }
        let px = x0 + ox;
        let py = y0 + oy;
        if px < 0 || py < 0 || px >= width || py >= height {
            continue;
        }
        let pixel = source.get_pixel(px as u32, py as u32).0;
        let a = f64::from(pixel[3]) * weight;
        acc[0] += f64::from(pixel[0]) * a;
        acc[1] += f64::from(pixel[1]) * a;
        acc[2] += f64::from(pixel[2]) * a;
        alpha += a;
    }
    if alpha <= 0.0 {
        return image::Rgba([0, 0, 0, 0]);
    }
    image::Rgba([
        (acc[0] / alpha).round().clamp(0.0, 255.0) as u8,
        (acc[1] / alpha).round().clamp(0.0, 255.0) as u8,
        (acc[2] / alpha).round().clamp(0.0, 255.0) as u8,
        alpha.round().clamp(0.0, 255.0) as u8,
    ])
}

/// Whether an input of `len` bytes is too large for `limit`.
pub fn input_too_large(len: usize, limit: usize) -> bool {
    len > limit
}

/// Identify PNG / JPEG / WebP / GIF / BMP from the magic bytes.
pub fn detect_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.starts_with(b"BM") {
        return Some("image/bmp");
    }
    None
}

// ---------------------------------------------------------------------------
// Decode / downscale / encode
// ---------------------------------------------------------------------------

fn lanczos_weights(src: u32, dst: u32, output: u32, weights: &mut Vec<f32>) -> usize {
    let ratio = src as f32 / dst as f32;
    let scale = ratio.max(1.0);
    let center = (output as f32 + 0.5) * ratio;
    let first = ((center - 3.0 * scale).floor() as u32).min(src - 1);
    let end = ((center + 3.0 * scale).ceil() as u32).clamp(first + 1, src);
    let sinc = |x: f32| {
        let radians = x * std::f32::consts::PI;
        if x == 0.0 {
            1.0
        } else {
            radians.sin() / radians
        }
    };
    weights.clear();
    let mut sum = 0.0;
    for index in first..end {
        let x = (index as f32 - (center - 0.5)) / scale;
        let weight = if x.abs() < 3.0 {
            sinc(x) * sinc(x / 3.0)
        } else {
            0.0
        };
        weights.push(weight);
        sum += weight;
    }
    for weight in weights {
        *weight /= sum;
    }
    first as usize
}

#[inline(always)]
fn resize_lanczos_pixels<const N: usize>(
    source: &[u8],
    (src_w, src_h): (u32, u32),
    (width, height): (u32, u32),
) -> Vec<u8> {
    let stride = src_w as usize * N;
    // Keep one vertically filtered row instead of a full float image.
    let mut row = vec![[0.0f32; N]; src_w as usize];
    let mut taps = Vec::new();
    let mut columns = Vec::with_capacity(width as usize);
    for x in 0..width {
        let mut weights = Vec::new();
        let start = lanczos_weights(src_w, width, x, &mut weights);
        columns.push((start, weights));
    }
    let mut output = Vec::with_capacity(width as usize * height as usize * N);
    for y in 0..height {
        row.fill([0.0; N]);
        let start = lanczos_weights(src_h, height, y, &mut taps);
        for (offset, weight) in taps.iter().enumerate() {
            let base = (start + offset) * stride;
            let (channels, _) = source[base..base + stride].as_chunks::<N>();
            for (pixel, channels) in row.iter_mut().zip(channels) {
                for (value, channel) in pixel.iter_mut().zip(channels) {
                    *value += f32::from(*channel) * weight;
                }
            }
        }
        for (start, weights) in &columns {
            let mut pixel = [0.0f32; N];
            for (sample, weight) in row[*start..*start + weights.len()].iter().zip(weights) {
                for (value, channel) in pixel.iter_mut().zip(sample) {
                    *value += channel * weight;
                }
            }
            output.extend(pixel.map(|channel| channel.round() as u8));
        }
    }
    output
}

// Preserve size-specific specialization in size-optimized builds.
#[inline(always)]
fn resize_lanczos_streamed(
    image: &image::DynamicImage,
    width: u32,
    height: u32,
) -> image::DynamicImage {
    use image::DynamicImage::{ImageRgb8, ImageRgba8};
    let source_size = (image.width(), image.height());
    const MAX_STREAM_WIDTH: u32 = 32_768;
    if source_size.0 == 0 || source_size.1 == 0 || source_size.0 > MAX_STREAM_WIDTH {
        return image.resize(width, height, image::imageops::FilterType::Lanczos3);
    }
    // Match DynamicImage::resize's fit within the rounded long-edge dimensions.
    let ratio = (f64::from(width) / f64::from(source_size.0))
        .min(f64::from(height) / f64::from(source_size.1));
    let width = (f64::from(source_size.0) * ratio).round().max(1.0) as u32;
    let height = (f64::from(source_size.1) * ratio).round().max(1.0) as u32;
    let target = (width, height);
    let mut output = match image {
        ImageRgb8(source) => ImageRgb8(
            image::RgbImage::from_raw(
                width,
                height,
                resize_lanczos_pixels::<3>(source.as_raw(), source_size, target),
            )
            .expect("resized RGB buffer matches its dimensions"),
        ),
        ImageRgba8(source) => ImageRgba8(
            RgbaImage::from_raw(
                width,
                height,
                resize_lanczos_pixels::<4>(source.as_raw(), source_size, target),
            )
            .expect("resized RGBA buffer matches its dimensions"),
        ),
        _ => return image.resize_exact(width, height, image::imageops::FilterType::Lanczos3),
    };
    if output.set_color_space(image.color_space()).is_err() {
        return image.resize_exact(width, height, image::imageops::FilterType::Lanczos3);
    }
    output
}

/// Decode + downscale + re-encode one input picture.
///
/// PNG/JPEG inputs that are already inside `max_side` pass through untouched;
/// everything else is decoded (`image` crate), resized with Lanczos3 (never up)
/// and encoded as PNG when the source may carry alpha, JPEG otherwise. PNG
/// output that stays above [`PNG_SIZE_CEILING`] falls back to JPEG.
pub fn prepare_image(
    source: &[u8],
    max_side: u32,
    input_limit: usize,
) -> Result<PreparedImage, String> {
    if source.is_empty() {
        return Err("文件是空的".to_owned());
    }
    if input_too_large(source.len(), input_limit) {
        return Err(format!(
            "图片过大（{} MB），请换一张不超过 {} MB 的",
            source.len() / (1024 * 1024),
            input_limit / (1024 * 1024)
        ));
    }
    if source.len() > MAX_DECODE_BYTES {
        return Err("图片尺寸异常，无法解码".to_owned());
    }
    let mime = detect_mime(source)
        .ok_or_else(|| "不是支持的图片格式（png / jpg / webp / gif / bmp）".to_owned())?;
    let decoded = image::load_from_memory(source).map_err(|err| format!("图片解码失败：{err}"))?;
    let (target_w, target_h) = resize_dimensions(decoded.width(), decoded.height(), max_side);
    let resized = (target_w, target_h) != (decoded.width(), decoded.height());
    if !resized && matches!(mime, "image/png" | "image/jpeg") {
        return Ok(PreparedImage {
            bytes: source.to_vec(),
            mime,
            width: decoded.width(),
            height: decoded.height(),
        });
    }

    let image = if resized && max_side == CARD_MAX_SIDE {
        resize_lanczos_streamed(&decoded, target_w, target_h)
    } else if resized {
        decoded.resize(target_w, target_h, image::imageops::FilterType::Lanczos3)
    } else {
        decoded
    };
    let alpha = mime == "image/png" || image.color().has_alpha();
    if alpha {
        let mut out = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .map_err(|err| format!("图片编码失败：{err}"))?;
        if out.len() <= PNG_SIZE_CEILING {
            return Ok(PreparedImage {
                bytes: out,
                mime: "image/png",
                width: target_w,
                height: target_h,
            });
        }
    }
    let rgb = image.to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
        .encode_image(&rgb)
        .map_err(|err| format!("图片编码失败：{err}"))?;
    Ok(PreparedImage {
        bytes: out,
        mime: "image/jpeg",
        width: target_w,
        height: target_h,
    })
}

/// Card picture from a picked file (long edge 1024).
pub fn prepare_card_image(source: &[u8]) -> Result<PreparedImage, String> {
    prepare_image(source, CARD_MAX_SIDE, CARD_MAX_INPUT_BYTES)
}

/// Wallpaper from a picked file (long edge 3840).
pub fn prepare_background_image(source: &[u8]) -> Result<PreparedImage, String> {
    prepare_image(source, BACKGROUND_MAX_SIDE, BACKGROUND_MAX_INPUT_BYTES)
}

/// Read + prepare a card picture from disk.
pub fn prepare_card_image_from_path(path: &Path) -> Result<PreparedImage, String> {
    use std::io::Read as _;

    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| {
            file.take((CARD_MAX_INPUT_BYTES + 1) as u64)
                .read_to_end(&mut bytes)
        })
        .map_err(|err| format!("读取图片失败：{err}"))?;
    prepare_card_image(&bytes)
}

/// Read + prepare a wallpaper from disk.
pub fn prepare_background_image_from_path(path: &Path) -> Result<PreparedImage, String> {
    let bytes = std::fs::read(path).map_err(|err| format!("读取图片失败：{err}"))?;
    prepare_background_image(&bytes)
}

/// Decode a stored picture for the preview panel, capped to [`PREVIEW_MAX_SIDE`].
pub fn decode_preview(image: &PreparedImage) -> Option<RgbaImage> {
    image::load_from_memory(&image.bytes).ok().map(preview_rgba)
}

fn preview_rgba(decoded: image::DynamicImage) -> RgbaImage {
    let (width, height) = resize_dimensions(decoded.width(), decoded.height(), PREVIEW_MAX_SIDE);
    let decoded = if (width, height) != (decoded.width(), decoded.height()) {
        resize_lanczos_streamed(&decoded, width, height)
    } else {
        decoded
    };
    decoded.into_rgba8()
}

// ---------------------------------------------------------------------------
// Store / load
// ---------------------------------------------------------------------------

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| format!("创建目录失败：{err}"))?;
    }
    let tmp = path.with_extension("dat.tmp");
    std::fs::write(&tmp, bytes).map_err(|err| format!("写入图片失败：{err}"))?;
    std::fs::rename(&tmp, path).map_err(|err| {
        let _ = std::fs::remove_file(&tmp);
        format!("保存图片失败：{err}")
    })
}

/// Persist a card picture as `card-images/<id>.dat` (data URL text).
pub fn write_card_image(id: &str, image: &PreparedImage) -> Result<PathBuf, String> {
    let path = card_image_path(id);
    write_atomic(&path, image.data_url().as_bytes())?;
    Ok(path)
}

/// Remove a card picture; returns whether a file was deleted.
pub fn clear_card_image(id: &str) -> Result<bool, String> {
    match std::fs::remove_file(card_image_path(id)) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(format!("清除图片失败：{err}")),
    }
}

/// Persist (or remove with `None`) the custom wallpaper.
pub fn write_background(image: Option<&PreparedImage>) -> Result<(), String> {
    let path = background_path();
    match image {
        Some(image) => write_atomic(&path, image.data_url().as_bytes()),
        None => match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("清除壁纸失败：{err}")),
        },
    }
}

fn stored_bytes(path: &Path) -> Option<Vec<u8>> {
    let raw = std::fs::read(path).ok()?;
    if raw.starts_with(b"data:image/") {
        let text = String::from_utf8_lossy(&raw);
        let (_, payload) = text.split_once(',')?;
        base64_decode(payload.trim())
    } else {
        Some(raw)
    }
}

pub fn read_card_picture(id: &str) -> Option<RgbaImage> {
    let bytes = stored_bytes(&card_image_path(id))?;
    let image = image::load_from_memory(&bytes).ok()?;
    let (w, h) = resize_dimensions(image.width(), image.height(), CARD_MAX_SIDE);
    if (w, h) == (image.width(), image.height()) {
        Some(image.into_rgba8())
    } else {
        Some(
            image
                .resize_exact(w, h, image::imageops::FilterType::Lanczos3)
                .into_rgba8(),
        )
    }
}

/// Load the stored wallpaper as RGBA, capped to [`PREVIEW_MAX_SIDE`].
pub fn read_background_preview() -> Option<RgbaImage> {
    read_background_preview_from_path(&background_path())
}

fn read_background_preview_from_path(path: &Path) -> Option<RgbaImage> {
    let bytes = stored_bytes(path)?;
    detect_mime(&bytes)?;
    let decoded = image::load_from_memory(&bytes).ok()?;
    drop(bytes); // Release the encoded payload before resizing the decoded pixels.
    Some(preview_rgba(decoded))
}

// ---------------------------------------------------------------------------
// Base64 (no extra dependency for one on-disk format)
// ---------------------------------------------------------------------------

const BASE64_TABLE: [u8; 64] = *b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64, `=` padded (old `base64_encode`).
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = chunk.get(1).copied().unwrap_or(0) as usize;
        let b2 = chunk.get(2).copied().unwrap_or(0) as usize;
        out.push(BASE64_TABLE[b0 >> 2] as char);
        out.push(BASE64_TABLE[((b0 & 0x03) << 4) | (b1 >> 4)] as char);
        out.push(if chunk.len() > 1 {
            BASE64_TABLE[((b1 & 0x0F) << 2) | (b2 >> 6)] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            BASE64_TABLE[b2 & 0x3F] as char
        } else {
            '='
        });
    }
    out
}

/// Lenient standard-base64 decode (ignores whitespace), `None` on bad input.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        let image = RgbaImage::from_fn(width, height, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 64, 255])
        });
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn card_names_are_slugged_and_never_empty() {
        assert_eq!(card_image_name("abcd-1234"), "abcd-1234");
        assert_eq!(card_image_name("a/b c"), "abc");
        assert_eq!(card_image_name("../.."), "device");
        assert_eq!(card_image_name(""), "device");
        assert_eq!(card_image_name("设备"), "device");
        let path = card_image_path("x/y");
        assert_eq!(path.file_name().unwrap(), "xy.dat");
        assert!(path.parent().unwrap().ends_with("card-images"));
        assert_eq!(background_path().file_name().unwrap(), "background.dat");
    }

    #[test]
    fn long_edge_limits_scale_symmetrically() {
        assert_eq!(resize_dimensions(4096, 2048, CARD_MAX_SIDE), (1024, 512));
        assert_eq!(resize_dimensions(800, 600, CARD_MAX_SIDE), (800, 600));
        assert_eq!(
            resize_dimensions(4000, 100, BACKGROUND_MAX_SIDE),
            (3840, 96)
        );
        assert_eq!(resize_dimensions(0, 0, 10), (1, 1));
        assert!(input_too_large(9, 8));
        assert!(!input_too_large(8, 8));
    }

    #[test]
    fn mime_detection_uses_magic_bytes_only() {
        assert_eq!(detect_mime(&png_bytes(2, 2)), Some("image/png"));
        assert_eq!(detect_mime(&[0xFF, 0xD8, 0xFF, 0x00]), Some("image/jpeg"));
        assert_eq!(detect_mime(b"RIFF1234WEBPxx"), Some("image/webp"));
        assert_eq!(detect_mime(b"GIF89a...."), Some("image/gif"));
        assert_eq!(detect_mime(b"BMabcd"), Some("image/bmp"));
        assert_eq!(detect_mime(b"not an image"), None);
    }

    #[test]
    #[ignore = "run alone in a fresh process with VXE_QA_IMPORT_PNG pointing to a 4096×3072 RGBA PNG"]
    fn card_import_peak_stays_within_budget() {
        use windows::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
        };
        use windows::Win32::System::Threading::GetCurrentProcess;

        fn process_memory() -> PROCESS_MEMORY_COUNTERS_EX {
            let mut info = PROCESS_MEMORY_COUNTERS_EX {
                cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                ..Default::default()
            };
            let ptr = std::ptr::from_mut(&mut info).cast::<PROCESS_MEMORY_COUNTERS>();
            // SAFETY: The extended counter buffer is writable and cb matches its size.
            unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), ptr, info.cb) }.unwrap();
            info
        }

        let input = std::env::var_os("VXE_QA_IMPORT_PNG").expect("set the PNG fixture path");
        let baseline = process_memory().PrivateUsage;
        let start = std::time::Instant::now();
        let result = prepare_card_image_from_path(Path::new(&input)).expect("import valid PNG");
        let memory = process_memory();
        let peak = memory.PeakPagefileUsage.saturating_sub(baseline);
        println!(
            "import peak delta={:.2} MiB; private after import={:.2} MiB; elapsed={:.0} ms",
            peak as f64 / 1048576.0,
            memory.PrivateUsage as f64 / 1048576.0,
            start.elapsed().as_secs_f64() * 1000.0
        );
        assert_eq!((result.width, result.height), (1024, 768));
        assert!(
            peak <= 78 * 1024 * 1024,
            "4K import peaked at {peak} additional bytes"
        );
    }

    #[test]
    fn card_import_preserves_lanczos_pixels_and_transparency() {
        for (width, height) in [(1251, 63), (63, 1251), (2048, 1), (1, 2048)] {
            let source = RgbaImage::from_fn(width, height, |x, y| {
                image::Rgba([
                    (x * 31) as u8,
                    (y * 27) as u8,
                    ((x ^ y) * 19) as u8,
                    ((x + y) * 29) as u8,
                ])
            });
            let mut png = Vec::new();
            image::DynamicImage::ImageRgba8(source.clone())
                .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
                .unwrap();
            let prepared = prepare_card_image(&png).unwrap();
            let (w, h) = resize_dimensions(width, height, CARD_MAX_SIDE);
            let expected = image::DynamicImage::ImageRgba8(source).resize(
                w,
                h,
                image::imageops::FilterType::Lanczos3,
            );
            let actual = image::load_from_memory(&prepared.bytes).unwrap();
            assert_eq!(actual.to_rgba8(), expected.to_rgba8(), "{width}×{height}");
        }
    }

    #[test]
    fn card_resize_preserves_rgb_and_degenerate_canvas_behavior() {
        let cases = [
            image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(1251, 64, |x, y| {
                image::Rgb([(x * 31) as u8, (y * 27) as u8, ((x ^ y) * 19) as u8])
            })),
            image::DynamicImage::ImageRgba8(RgbaImage::new(1024, 0)),
            image::DynamicImage::ImageRgba8(RgbaImage::new(32769, 1)),
        ];
        for source in cases {
            let (w, h) = resize_dimensions(source.width(), source.height(), CARD_MAX_SIDE);
            let expected = source.resize(w, h, image::imageops::FilterType::Lanczos3);
            assert_eq!(resize_lanczos_streamed(&source, w, h), expected);
        }
    }

    #[test]
    fn background_preview_preserves_lanczos_pixels_and_transparency() {
        for (width, height, alpha) in [
            (2017, 1207, false),
            (1080, 2339, true),
            (1601, 1, true),
            (1, 1601, true),
            (320, 200, true),
        ] {
            let source = if alpha {
                image::DynamicImage::ImageRgba8(RgbaImage::from_fn(width, height, |x, y| {
                    image::Rgba([
                        (x * 31) as u8,
                        (y * 27) as u8,
                        ((x ^ y) * 19) as u8,
                        if (x + y) % 11 < 3 { 0 } else { ((x + y) * 29) as u8 },
                    ])
                }))
            } else {
                image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(width, height, |x, y| {
                    image::Rgb([(x * 31) as u8, (y * 27) as u8, ((x ^ y) * 19) as u8])
                }))
            };
            let (w, h) = resize_dimensions(width, height, PREVIEW_MAX_SIDE);
            let expected = if (w, h) == (width, height) {
                source.clone()
            } else {
                source.resize(w, h, image::imageops::FilterType::Lanczos3)
            };
            assert_eq!(preview_rgba(source), expected.into_rgba8(), "{width}×{height}, alpha={alpha}");
        }
    }

    #[test]
    fn background_preview_preserves_grayscale_and_sixteen_bit_fallbacks() {
        let sources = [
            image::DynamicImage::ImageLuma8(image::GrayImage::from_fn(1703, 13, |x, y| {
                image::Luma([((x + y) * 31) as u8])
            })),
            image::DynamicImage::ImageLuma16(image::ImageBuffer::from_fn(1, 2001, |x, y| {
                image::Luma([((x + y) * 31) as u16])
            })),
            image::DynamicImage::ImageRgb16(image::ImageBuffer::from_fn(2001, 7, |x, y| {
                image::Rgb([(x * 31) as u16, (y * 27) as u16, ((x ^ y) * 19) as u16])
            })),
        ];
        for source in sources {
            let (w, h) = resize_dimensions(source.width(), source.height(), PREVIEW_MAX_SIDE);
            let expected = source.resize(w, h, image::imageops::FilterType::Lanczos3).into_rgba8();
            assert_eq!(preview_rgba(source), expected);
        }
    }

    #[test]
    fn card_images_downscale_and_stay_png_or_jpeg() {
        let source = png_bytes(1600, 800);
        let image = prepare_card_image(&source).unwrap();
        assert_eq!((image.width, image.height), (1024, 512));
        assert!(matches!(image.mime, "image/png" | "image/jpeg"));
        assert!(!image.bytes.is_empty());
        assert!(image::load_from_memory(&image.bytes).is_ok());

        let small = png_bytes(320, 200);
        let passthrough = prepare_card_image(&small).unwrap();
        assert_eq!(passthrough.bytes, small, "already small PNG is untouched");
        assert_eq!(passthrough.mime, "image/png");
    }

    #[test]
    fn background_images_cap_the_long_edge_at_3840() {
        let image = prepare_background_image(&png_bytes(4000, 100)).unwrap();
        assert_eq!(image.width, 3840);
        assert_eq!(image.height, 96);
        assert!(matches!(image.mime, "image/png" | "image/jpeg"));
        assert!(image::load_from_memory(&image.bytes).is_ok());
    }

    #[test]
    fn invalid_and_oversized_inputs_are_rejected() {
        assert!(prepare_card_image(b"").is_err());
        assert!(prepare_card_image(b"plain text").is_err());
        let mut huge = vec![0u8; CARD_MAX_INPUT_BYTES + 1];
        huge[0] = 0x89;
        assert!(prepare_card_image(&huge).is_err());
    }

    #[test]
    fn data_url_base64_round_trips() {
        let image = prepare_card_image(&png_bytes(24, 12)).unwrap();
        let url = image.data_url();
        assert!(url.starts_with("data:image/png;base64,"));
        let payload = url.split_once(',').unwrap().1;
        assert_eq!(base64_decode(payload).unwrap(), image.bytes);
        assert_eq!(
            base64_encode(b"any carnal pleasure."),
            "YW55IGNhcm5hbCBwbGVhc3VyZS4="
        );
        assert_eq!(
            base64_decode("YW55IGNhcm5hbCBwbGVhc3VyZS4=").unwrap().len(),
            20
        );
        assert!(base64_decode("!!!!").is_none());
    }

    #[test]
    fn card_shadow_uses_alpha_and_leaves_the_photo_in_place() {
        let mut source = RgbaImage::new(120, 60);
        for y in 10..50 {
            for x in 55..65 {
                source.put_pixel(x, y, image::Rgba([200, 80, 40, 255]));
            }
        }
        let (mut with_shadow, padding) = card_shadow(&source, 1.0, 0.0, [30, 35, 50, 38]);
        image::imageops::overlay(
            &mut with_shadow,
            &source,
            i64::from(padding),
            i64::from(padding),
        );
        let p = padding;
        assert_eq!(
            *with_shadow.get_pixel(p + 60, p + 30),
            *source.get_pixel(60, 30)
        );
        assert_eq!(with_shadow.get_pixel(p + 5, p + 35)[3], 0);
        assert!(with_shadow.get_pixel(p + 60, p + 57)[3] > 6);
        assert!(with_shadow.get_pixel(p + 60, p + 57)[3] > with_shadow.get_pixel(p + 60, p + 3)[3]);
        assert_eq!(&with_shadow.get_pixel(p + 60, p + 57).0[..3], &[30, 35, 50]);
    }

    #[test]
    fn arbitrary_rotation_covers_the_bounding_box() {
        let source = RgbaImage::from_pixel(4, 2, image::Rgba([10, 20, 30, 255]));
        assert_eq!(rotate_arbitrary(&source, 0.0), source);
        let right = rotate_arbitrary(&source, 90.0);
        assert_eq!(right.dimensions(), (2, 4));
        assert_eq!(right, image::imageops::rotate90(&source));
        assert_eq!(rotate_arbitrary(&source, 180.0).dimensions(), (4, 2));

        let quarter = rotate_arbitrary(&source, 45.0);
        assert_eq!(quarter.dimensions(), (5, 5));
        assert_eq!(quarter.get_pixel(0, 0)[3], 0, "corners stay transparent");
        assert_eq!(quarter.get_pixel(2, 2).0, [10, 20, 30, 255]);

        let thirty = rotate_arbitrary(&source, 30.0);
        assert_eq!(thirty.dimensions(), (5, 4));
        // NaN never panics and behaves like 0°.
        assert_eq!(rotate_arbitrary(&source, f32::NAN), source);
    }

    #[test]
    fn stored_background_previews_preserve_legacy_pixels() {
        let dir = std::env::temp_dir().join(format!(
            "vxe-images-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("background.dat");
        assert!(read_background_preview_from_path(&path).is_none());

        let png = image::DynamicImage::ImageRgba8(RgbaImage::from_fn(2048, 12, |x, y| {
            image::Rgba([(x * 31) as u8, (y * 27) as u8, 64, ((x + y) * 29) as u8])
        }));
        let jpeg = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(40, 20, |x, y| {
            image::Rgb([(x * 31) as u8, (y * 27) as u8, 64])
        }));
        for (source, format, mime) in [
            (png, ImageFormat::Png, "image/png"),
            (jpeg, ImageFormat::Jpeg, "image/jpeg"),
        ] {
            let mut bytes = Vec::new();
            source
                .write_to(&mut Cursor::new(&mut bytes), format)
                .unwrap();
            let decoded = image::load_from_memory(&bytes).unwrap();
            let expected = if format == ImageFormat::Png {
                // The old preview fit within the rounded bounds, not an exact stretch.
                decoded
                    .resize(1600, 9, image::imageops::FilterType::Lanczos3)
                    .to_rgba8()
            } else {
                decoded.to_rgba8()
            };
            let image = PreparedImage {
                bytes,
                mime,
                width: decoded.width(),
                height: decoded.height(),
            };
            assert_eq!(decode_preview(&image).unwrap(), expected, "prepared {mime}");
            let data_url = image.data_url();
            for (storage, stored) in [
                ("raw", image.bytes.as_slice()),
                ("data URL", data_url.as_bytes()),
            ] {
                std::fs::write(&path, stored).unwrap();
                let preview = read_background_preview_from_path(&path)
                    .unwrap_or_else(|| panic!("{storage} {mime} should load"));
                assert_eq!(preview, expected, "{storage} {mime}");
            }
        }

        std::fs::write(&path, b"data:image/png;base64,bm90IGFuIGltYWdl").unwrap();
        assert!(read_background_preview_from_path(&path).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
