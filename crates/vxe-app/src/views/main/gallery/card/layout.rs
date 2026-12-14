//! Center the visible photo while reserving space for the model and battery.

use super::super::{render_texture, rotate};
use super::{H, W, logic::DeviceIcon};
use image::{RgbaImage, imageops};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, Weak},
};

pub(in super::super) struct Artwork {
    pub image: Arc<gpui::RenderImage>,
    pub size: (f32, f32),
    pub degrees: f32,
}

struct Entry {
    source: Weak<RgbaImage>,
    icon: DeviceIcon,
    density: f32,
    art: Option<Arc<Artwork>>,
}

// Shared across threads so the background theme pre-bake warms the same cache
// the live render reads; entries are keyed by the source picture's `Arc`.
static CACHE: Mutex<VecDeque<Entry>> = Mutex::new(VecDeque::new());

pub(crate) fn clear() {
    CACHE.lock().unwrap_or_else(|p| p.into_inner()).clear();
}

pub(super) fn prepare(
    source: &Arc<RgbaImage>,
    icon: DeviceIcon,
    density: f32,
) -> Option<Arc<Artwork>> {
    let source_id = Arc::downgrade(source);
    let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    cache.retain(|entry| entry.source.strong_count() != 0);
    let hit = cache.iter().position(|entry| {
        entry.source.ptr_eq(&source_id) && entry.icon == icon && entry.density == density
    });
    if let Some(entry) = hit.and_then(|i| cache.remove(i)) {
        let art = entry.art.clone();
        cache.push_front(entry);
        return art;
    }
    let art = fit(source, icon, density).map(Arc::new);
    cache.push_front(Entry {
        source: source_id,
        icon,
        density,
        art: art.clone(),
    });
    let mut budget = 8 * 1024 * 1024_usize;
    cache.truncate(24);
    cache.retain(|entry| {
        let bytes = entry
            .art
            .as_ref()
            .and_then(|a| a.image.as_bytes(0))
            .map_or(0, |b| b.len());
        if bytes > budget {
            return false;
        }
        budget -= bytes;
        true
    });
    art
}

pub(super) fn bounds(image: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    if image.is_empty() {
        return None;
    }
    let (mut left, mut top) = image.dimensions();
    let (mut right, mut bottom) = (0, 0);
    for (y, mut row) in image.rows().enumerate() {
        let Some(start) = row.clone().position(|p| p[3] != 0) else {
            continue;
        };
        let end = row.rposition(|p| p[3] != 0).unwrap_or(start);
        left = left.min(start as u32);
        right = right.max(end as u32);
        top = top.min(y as u32);
        bottom = y as u32;
    }
    (left <= right && top <= bottom).then(|| (left, top, right - left + 1, bottom - top + 1))
}

fn angles(icon: DeviceIcon, w: u32, h: u32) -> &'static [f32] {
    match icon {
        DeviceIcon::Keyboard if h > w => &[73., 78., 83.],
        DeviceIcon::Keyboard => &[-17., -12., -7.],
        DeviceIcon::Mouse if h > w => &[26., 32., 38., 44.],
        DeviceIcon::Mouse => &[-12., -18., -26.],
        DeviceIcon::Earbuds => &[-15., -10.],
        DeviceIcon::Headset if h > w => &[10., 16.],
        DeviceIcon::Headset | DeviceIcon::Gamepad => &[0.],
    }
}

// Each opaque row is a segment. Clip it to the space above the battery baseline.
fn clears_readout((x, y): (f32, f32), (u, v): (f32, f32), scale: f32) -> bool {
    let limit = (82. - H / 2.) / scale;
    if y.min(v) >= limit {
        return true;
    }
    let left = if y.max(v) <= limit {
        x.min(u)
    } else {
        let cut = x + (u - x) * (limit - y) / (v - y);
        cut.min(if y < limit { x } else { u })
    };
    left * scale + W / 2. >= 84.
}

fn placement(crop: &RgbaImage, icon: DeviceIcon) -> (f32, f32) {
    let (w, h) = crop.dimensions();
    let (cx, cy) = (w as f32 / 2., h as f32 / 2.);
    let rows: Vec<_> = crop
        .rows()
        .enumerate()
        .filter_map(|(j, mut row)| {
            let l = row.clone().position(|p| p[3] != 0)?;
            let r = row.rposition(|p| p[3] != 0)?;
            Some((l as f32 - cx, (r + 1) as f32 - cx, j as f32 - cy))
        })
        .collect();
    let mut best = (0., 0.);
    for &degrees in angles(icon, w, h) {
        let (s, c) = degrees.to_radians().sin_cos();
        let rotate = |x: f32, y: f32| (c * x - s * y, s * x + c * y);
        let mut scale = f32::MAX;
        let mut spans = Vec::with_capacity(rows.len() * 2);
        for &(left, right, top) in &rows {
            for y in [top, top + 1.] {
                let a = rotate(left, y);
                let b = rotate(right, y);
                scale = scale
                    .min((W / 2. - 6.) / a.0.abs().max(b.0.abs()))
                    .min((H / 2. - 60.) / a.1.abs().max(b.1.abs()));
                spans.push((a, b));
            }
        }
        while scale > best.0 && !spans.iter().all(|&(a, b)| clears_readout(a, b, scale)) {
            scale *= 0.99;
        }
        // Keep the preferred lean unless a different angle recovers useful detail.
        if scale > best.0 * 1.04 {
            best = (scale, degrees);
        }
    }
    best
}

fn fit(source: &RgbaImage, icon: DeviceIcon, density: f32) -> Option<Artwork> {
    let (left, top, w, h) = bounds(source)?;
    let mut crop = imageops::crop_imm(source, left, top, w, h).to_image();
    let (scale, degrees) = placement(&crop, icon);
    let size = (w as f32 * scale, h as f32 * scale);
    let factor = (scale * density * 1.12).min(1.);
    let pixels = |n: u32| (n as f32 * factor).round().max(1.) as u32;
    let (tw, th) = (pixels(w), pixels(h));
    rotate::prepare(&mut crop);
    let filtered = if (tw, th) == (w, h) {
        crop
    } else {
        imageops::resize(&crop, tw, th, imageops::FilterType::Lanczos3)
    };
    // Sample the transparent border instead of clipping the outer texels on rotation.
    let mut tile = RgbaImage::new(tw + 4, th + 4);
    imageops::replace(&mut tile, &filtered, 2, 2);
    let size = (
        size.0 * (tw + 4) as f32 / tw as f32,
        size.1 * (th + 4) as f32 / th as f32,
    );
    Some(Artwork {
        image: render_texture(tile),
        size,
        degrees,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn empty_and_extreme_aspect_ratios_are_safe() {
        for (w, h) in [(0, 0), (0, 10), (1, 0)] {
            assert!(bounds(&RgbaImage::new(w, h)).is_none());
        }
        for (w, h) in [
            (1, 1),
            (1, 512),
            (512, 1),
            (12, 24),
            (600, 240),
            (1016, 363),
            (100, 200),
        ] {
            let source = RgbaImage::from_pixel(w, h, Rgba([255; 4]));
            for icon in [DeviceIcon::Mouse, DeviceIcon::Keyboard] {
                let (scale, angle) = placement(&source, icon);
                assert!(scale > 0. && scale.is_finite());
                let (s, c) = angle.to_radians().sin_cos();
                for (i, j, _) in source.enumerate_pixels() {
                    let x = (i as f32 + 0.5 - w as f32 / 2.) * scale;
                    let y = (j as f32 + 0.5 - h as f32 / 2.) * scale;
                    let (x, y) = (81. + c * x - s * y, 121.5 + s * x + c * y);
                    assert!((5.99..156.01).contains(&x) && (59.99..183.01).contains(&y));
                    assert!(x >= 83.99 || y >= 81.99, "{icon:?} {w}x{h}: {x} {y}");
                }
            }
        }
    }

    #[test]
    fn keyboard_is_prefiltered_once_in_source_orientation() {
        let source = RgbaImage::from_pixel(1016, 363, Rgba([255; 4]));
        let art = fit(&source, DeviceIcon::Keyboard, 1.25).unwrap();
        assert_eq!(art.degrees, -17.);
        let size = art.image.size(0);
        assert!((size.width.0 - 4) as f32 / (size.height.0 - 4) as f32 > 2.7);
        assert!(art.size.0 > 140.);
        let high = fit(&source, DeviceIcon::Keyboard, 2.5).unwrap();
        assert!(high.image.size(0).width.0 > size.width.0);
        assert_eq!(high.degrees, art.degrees);
    }

    #[test]
    fn closing_gallery_releases_art_even_if_devices_keep_the_photo() {
        let source = Arc::new(RgbaImage::from_pixel(48, 150, Rgba([255; 4])));
        let gallery = super::super::super::Gallery::default();
        let image = prepare(&source, DeviceIcon::Keyboard, 1.).unwrap();
        let weak = Arc::downgrade(&image);
        drop(image);
        drop(gallery);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn portrait_keyboard_is_reoriented_and_cache_tracks_the_source() {
        let source = Arc::new(RgbaImage::from_pixel(48, 150, Rgba([255; 4])));
        let first = prepare(&source, DeviceIcon::Keyboard, 1.).unwrap();
        assert_eq!(first.degrees, 73.);
        let again = prepare(&source, DeviceIcon::Keyboard, 1.).unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        let mouse = prepare(&source, DeviceIcon::Mouse, 1.).unwrap();
        assert!(mouse.degrees > 0. && mouse.degrees < 45.);
        let blank = Arc::new(RgbaImage::new(48, 150));
        assert!(prepare(&blank, DeviceIcon::Keyboard, 1.).is_none());
    }
}
