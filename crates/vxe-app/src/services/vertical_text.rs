//! GDI text rasteriser for the vertical photo-card watermark.
//!
//! GPUI has no text rotation, and per-character divs cannot reproduce the original
//! `writing-mode: vertical-rl` run (rotated Latin glyphs, one measured font
//! size). Render the horizontal run with GDI at a measured size, derive alpha
//! from the antialiased white glyphs, then rotate it 90° clockwise.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use gpui::RenderImage;
use image::RgbaImage;
use windows::Win32::Foundation::{COLORREF, SIZE};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetTextExtentPoint32W, HGDIOBJ, OUT_DEFAULT_PRECIS,
    SelectObject, SetBkMode, SetTextCharacterExtra, SetTextColor, TRANSPARENT, TextOutW,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

struct TextDc {
    dc: windows::Win32::Graphics::Gdi::HDC,
    font: HGDIOBJ,
    previous: HGDIOBJ,
}

impl TextDc {
    fn new(font_px: u32) -> Option<Self> {
        let dc = unsafe { CreateCompatibleDC(None) };
        if dc.0.is_null() {
            return None;
        }
        let face = wide("Microsoft YaHei");
        let font = unsafe {
            CreateFontW(
                -(font_px.max(1) as i32),
                0,
                0,
                0,
                800,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                DEFAULT_PITCH.0 as u32,
                windows::core::PCWSTR(face.as_ptr()),
            )
        };
        if font.0.is_null() {
            let _ = unsafe { DeleteDC(dc) };
            return None;
        }
        let previous = unsafe { SelectObject(dc, font.into()) };
        unsafe {
            // The watermark uses letter-spacing: -0.02em.
            SetTextCharacterExtra(dc, -((font_px.max(1) as f32 * 0.02).round() as i32));
        }
        Some(Self {
            dc,
            font: font.into(),
            previous,
        })
    }

    fn measure(&self, text: &str) -> Option<(i32, i32)> {
        let wide = wide(text);
        let mut size = SIZE::default();
        let ok = unsafe { GetTextExtentPoint32W(self.dc, &wide[..wide.len() - 1], &mut size) };
        ok.as_bool().then_some((size.cx, size.cy))
    }
}

impl Drop for TextDc {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.font);
            let _ = DeleteDC(self.dc);
        }
    }
}

static RUN_RATIO: OnceLock<Mutex<HashMap<String, f32>>> = OnceLock::new();

/// Run length / font size measured at 100 px (the `fitWm` measurement).
pub fn run_ratio(text: &str) -> f32 {
    if text.trim().is_empty() {
        return 0.86;
    }
    let cache = RUN_RATIO.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock()
        && let Some(value) = map.get(text)
    {
        return *value;
    }
    let ratio = TextDc::new(100)
        .and_then(|dc| dc.measure(text))
        .filter(|(width, _)| *width > 0)
        .map(|(width, _)| width as f32 / 100.0)
        .unwrap_or_else(|| text.chars().count() as f32 * 0.62);
    if let Ok(mut map) = cache.lock() {
        map.insert(text.to_owned(), ratio);
    }
    ratio
}

type TextureKey = (String, u32, u32);
type TextureCache = HashMap<TextureKey, (Arc<RenderImage>, u32, u32)>;

static TEXTURES: OnceLock<Mutex<TextureCache>> = OnceLock::new();

pub(crate) fn release_caches() {
    if let Some(cache) = TEXTURES.get()
        && let Ok(mut cache) = cache.lock()
    {
        *cache = HashMap::new();
    }
    if let Some(cache) = RUN_RATIO.get()
        && let Ok(mut cache) = cache.lock()
    {
        *cache = HashMap::new();
    }
}

fn color_key(color: gpui::Hsla) -> u32 {
    let rgba: gpui::Rgba = color.into();
    (u32::from((rgba.r * 255.0).round() as u8) << 24)
        | (u32::from((rgba.g * 255.0).round() as u8) << 16)
        | (u32::from((rgba.b * 255.0).round() as u8) << 8)
        | u32::from((rgba.a * 255.0).round() as u8)
}

/// Rotated RGBA texture + logical `(width, height)` in the font-pixel space.
pub fn texture(
    text: &str,
    font_px: u32,
    color: gpui::Hsla,
) -> Option<(Arc<RenderImage>, u32, u32)> {
    let font_px = font_px.clamp(6, 400);
    let key = (text.to_owned(), font_px, color_key(color));
    let cache = TEXTURES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock()
        && let Some((image, width, height)) = map.get(&key)
    {
        return Some((image.clone(), *width, *height));
    }

    let rgba: gpui::Rgba = color.into();
    let (rgb_r, rgb_g, rgb_b) = (
        (rgba.r * 255.0).round() as u8,
        (rgba.g * 255.0).round() as u8,
        (rgba.b * 255.0).round() as u8,
    );
    let alpha = (rgba.a * 255.0).round() as u8;
    let dc = TextDc::new(font_px)?;
    let (run_w, run_h) = dc.measure(text)?;
    if run_w <= 0 || run_h <= 0 {
        return None;
    }
    let width = (run_w + 4).max(1) as u32;
    let height = (run_h + 4).max(1) as u32;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let bitmap =
        unsafe { CreateDIBSection(Some(dc.dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
    if bits.is_null() {
        let _ = unsafe { DeleteObject(HGDIOBJ(bitmap.0)) };
        return None;
    }
    let previous_bitmap = unsafe { SelectObject(dc.dc, HGDIOBJ(bitmap.0)) };
    unsafe {
        SetBkMode(dc.dc, TRANSPARENT);
        SetTextColor(dc.dc, COLORREF(0x00FF_FFFF));
        let wide = wide(text);
        let _ = TextOutW(dc.dc, 2, 2, &wide[..wide.len() - 1]);
    }
    let raw = unsafe {
        std::slice::from_raw_parts(bits.cast::<u8>(), (width * height * 4) as usize).to_vec()
    };
    unsafe {
        SelectObject(dc.dc, previous_bitmap);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
    }
    drop(dc);

    let mut rgba_image = RgbaImage::new(width, height);
    for (index, pixel) in raw.as_chunks::<4>().0.iter().enumerate() {
        let b = pixel[0];
        let g = pixel[1];
        let r = pixel[2];
        let glyph = r.max(g).max(b);
        if glyph == 0 {
            continue;
        }
        let x = (index as u32) % width;
        let y = (index as u32) / width;
        let a = (u16::from(glyph) * u16::from(alpha) / 255) as u8;
        rgba_image.put_pixel(x, y, image::Rgba([rgb_r, rgb_g, rgb_b, a]));
    }
    // writing-mode: vertical-rl reads top-to-bottom with clockwise glyphs.
    let rotated = image::imageops::rotate90(&rgba_image);
    let (out_w, out_h) = rotated.dimensions();
    let mut bytes = rotated.into_raw();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let bgra = RgbaImage::from_raw(out_w, out_h, bytes)?;
    let image = Arc::new(RenderImage::new(vec![image::Frame::new(bgra)]));
    if let Ok(mut map) = cache.lock() {
        if map.len() >= 256 {
            map.clear();
        }
        map.insert(key, (image.clone(), out_w, out_h));
    }
    Some((image, out_w, out_h))
}


