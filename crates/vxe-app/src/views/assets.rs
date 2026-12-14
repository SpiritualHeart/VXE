//! Original brand icons, rasterized at the display's physical pixel size.

use std::cell::RefCell;
use std::sync::Arc;

use gpui::RenderImage;
use image::{Frame, ImageFormat, RgbaImage};
use vxe_core::events::ThemeId;

type Raster = (usize, u32, Arc<RenderImage>);

thread_local! {
    static RASTERS: RefCell<Vec<Raster>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn release_rasters() {
    RASTERS.with_borrow_mut(Vec::clear);
}

const LIGHT_PNG: &[u8] = include_bytes!("../../../../src/assets/app-icon-light.png");
const DARK_PNG: &[u8] = include_bytes!("../../../../src/assets/app-icon-dark.png");
const TRAY_PNG: &[u8] = include_bytes!("../../../../src/assets/card/app-icon-tray.png");

/// Icon variant: the sidebar brand uses the tray artwork; the tray menu uses
/// the theme-specific app icon.
pub fn app_icon_at(
    theme: ThemeId,
    photo: bool,
    logical_px: f32,
    scale: f32,
) -> Option<Arc<RenderImage>> {
    let (variant, png) = if photo {
        (0, TRAY_PNG)
    } else if theme == ThemeId::Dark {
        (1, DARK_PNG)
    } else {
        (2, LIGHT_PNG)
    };
    let side = (logical_px * scale).round().clamp(1.0, 512.0) as u32;
    RASTERS.with_borrow_mut(|rasters| {
        if let Some(index) = rasters
            .iter()
            .position(|(v, size, _)| (*v, *size) == (variant, side))
        {
            let cached = rasters.remove(index);
            let image = Arc::clone(&cached.2);
            rasters.push(cached);
            return Some(image);
        }
        let source = image::load_from_memory_with_format(png, ImageFormat::Png)
            .ok()?
            .into_rgba8();
        let image = render_image(resize_coverage(source, side));
        if rasters.len() == 8 {
            rasters.remove(0);
        }
        rasters.push((variant, side, image.clone()));
        Some(image)
    })
}

pub(crate) fn window_icon_rgba(theme: ThemeId, side: u32) -> Option<Vec<u8>> {
    let png = match theme {
        ThemeId::Light => LIGHT_PNG,
        ThemeId::Dark => DARK_PNG,
    };
    let source = image::load_from_memory_with_format(png, ImageFormat::Png)
        .ok()?
        .into_rgba8();
    Some(resize_coverage(source, side).into_raw())
}

fn resize_coverage(source: RgbaImage, side: u32) -> RgbaImage {
    // Filter RGB weighted by coverage, then return straight alpha for GPUI.
    let premultiplied = image::ImageBuffer::from_fn(source.width(), source.height(), |x, y| {
        let [r, g, b, a] = source
            .get_pixel(x, y)
            .0
            .map(|value| f32::from(value) / 255.0);
        image::Rgba([r * a, g * a, b * a, a])
    });
    let scaled = image::imageops::resize(
        &premultiplied,
        side,
        side,
        image::imageops::FilterType::Lanczos3,
    );
    RgbaImage::from_fn(side, side, |x, y| {
        let [r, g, b, a] = scaled.get_pixel(x, y).0;
        let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        let alpha = byte(a);
        if alpha == 0 {
            image::Rgba([0, 0, 0, 0])
        } else {
            image::Rgba([byte(r / a), byte(g / a), byte(b / a), alpha])
        }
    })
}

/// `RenderImage` frames are BGRA; swap R and B exactly like the glass bake.
fn render_image(rgba: RgbaImage) -> Arc<RenderImage> {
    let (width, height) = rgba.dimensions();
    let mut raw = rgba.into_raw();
    for pixel in raw.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let bgra = RgbaImage::from_raw(width, height, raw)
        .expect("the BGRA swap keeps the buffer length unchanged");
    Arc::new(RenderImage::new(vec![Frame::new(bgra)]))
}

#[cfg(test)]
mod tests {
    use super::app_icon_at;
    use vxe_core::events::ThemeId;

    #[test]
    fn sidebar_texture_matches_the_physical_target_and_keeps_coverage() {
        let icon = super::app_icon_at(ThemeId::Light, true, 43.2, 1.25).unwrap();
        let bgra = icon.as_bytes(0).unwrap();
        assert_eq!(bgra.len(), 54 * 54 * 4);
        assert!(
            bgra.chunks_exact(4)
                .any(|pixel| (0..255).contains(&pixel[3]) && pixel[3] > 0)
        );
    }

    #[test]
    fn brand_artwork_renders_from_embedded_originals() {
        let light = include_bytes!("../../../../src/assets/app-icon-light.png").as_slice();
        let dark = include_bytes!("../../../../src/assets/app-icon-dark.png").as_slice();
        let photo = include_bytes!("../../../../src/assets/card/app-icon-tray.png").as_slice();
        for (theme, photo_style, original) in [
            (ThemeId::Light, false, light),
            (ThemeId::Dark, false, dark),
            (ThemeId::Light, true, photo),
            (ThemeId::Dark, true, photo),
        ] {
            let icon = app_icon_at(theme, photo_style, 43.2, 1.0)
                .expect("original brand artwork must be available without the source tree");
            let expected = super::resize_coverage(
                image::load_from_memory_with_format(original, image::ImageFormat::Png)
                    .unwrap()
                    .into_rgba8(),
                43,
            );
            let bgra = icon.as_bytes(0).expect("brand icon has a rendered frame");
            assert_eq!(bgra.len(), expected.as_raw().len());
            assert!(
                bgra.chunks_exact(4)
                    .zip(expected.pixels())
                    .all(|(pixel, rgba)| pixel == [rgba[2], rgba[1], rgba[0], rgba[3]]),
                "wrong brand artwork for {theme:?}, photo={photo_style}",
            );
        }
    }
}
