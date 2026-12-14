//! Wallpaper placement and cover baking.
//!
//! [`geometry`] (`wallpaperGeometry`): the image is laid out with a cover fit multiplied by
//! the zoom ratio, then panned by a percentage of the *panel* size (panning is
//! independent of zoom). Areas the image does not cover show the theme fill.
//!
//! [`render_wallpaper`] is the rayon bilinear cover resampler from
//! `rust/spikes/s3-glass`: it samples the source straight into the
//! window-sized canvas, so there is no intermediate full-size texture and no
//! crop copy. At an identity layout the fixed-point bilinear weights reduce to
//! `1:0`, which makes the result byte-exact.
//!
//! `bg_blur` / `dim` are carried here because they belong to the background
//! editor state; [`crate::glass`] consumes them.

use image::{Rgba, RgbaImage};
use rayon::prelude::*;

/// Bytes per RGBA pixel.
const CH: usize = 4;
/// Fixed-point scale for bilinear weights.
const WEIGHT_SCALE: u32 = 256;
const WEIGHT_SCALE_SQ: u32 = WEIGHT_SCALE * WEIGHT_SCALE;

/// Background editor state for the wallpaper layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallpaperParams {
    /// Zoom on top of the cover fit (`1.0` = exactly cover, `< 1.0` shows fill).
    pub ratio: f32,
    /// Horizontal pan as a percentage of the window width (`+dx` moves the
    /// image right, exposing fill on the left).
    pub dx: f32,
    /// Vertical pan as a percentage of the window height (`+dy` moves the image
    /// down, exposing fill on the top).
    pub dy: f32,
    /// Custom-wallpaper backdrop blur in design pixels (CSS `blur()` px = 2σ).
    pub bg_blur: f32,
    /// Dim overlay strength in percent (`0..=100`).
    pub dim: u8,
    /// `true` fills exposed edges with black (dark theme), `false` with white.
    pub fill_dark: bool,
}

impl Default for WallpaperParams {
    /// Custom-wallpaper defaults: cover fit, no pan, 12 px backdrop blur, no
    /// dim, dark fill.
    fn default() -> Self {
        Self {
            ratio: 1.0,
            dx: 0.0,
            dy: 0.0,
            bg_blur: 12.0,
            dim: 0,
            fill_dark: true,
        }
    }
}

impl WallpaperParams {
    /// The built-in wallpaper: cover fit without the custom backdrop filter.
    pub fn builtin() -> Self {
        Self {
            bg_blur: 0.0,
            ..Self::default()
        }
    }

    /// Project logical pixel offsets into the rasterizer's normalized coordinates.
    pub fn project_pan(mut self, (width, height): (f32, f32)) -> Self {
        let project = |offset: f32, extent: f32| {
            (f64::from(offset) * 100.0 / f64::from(extent.max(1.0)))
                .clamp(-f64::from(f32::MAX), f64::from(f32::MAX)) as f32
        };
        self.dx = project(self.dx, width);
        self.dy = project(self.dy, height);
        self
    }

    /// Explicit custom-wallpaper state.
    pub fn custom(ratio: f32, dx: f32, dy: f32, bg_blur: f32, dim: u8, fill_dark: bool) -> Self {
        Self {
            ratio,
            dx,
            dy,
            bg_blur,
            dim,
            fill_dark,
        }
    }
}

/// The color exposed when the wallpaper does not cover the window
/// (`--wallpaper-fill`: black in the dark theme, white in the light theme).
pub fn fill_color(fill_dark: bool) -> Rgba<u8> {
    if fill_dark {
        Rgba([0, 0, 0, 255])
    } else {
        Rgba([255, 255, 255, 255])
    }
}

/// Placement of the cover-fitted wallpaper inside the window box.
///
/// Returns `(width, height, left, top)` exactly like `wallpaperGeometry`:
/// fractional design/device coordinates, rounded only when rasterizing.
pub fn geometry(
    box_w: f32,
    box_h: f32,
    image_w: f32,
    image_h: f32,
    params: WallpaperParams,
) -> (f32, f32, f32, f32) {
    // Degenerate inputs cannot be laid out; keep the caller's canvas intact.
    if !(box_w > 0.0 && box_h > 0.0 && image_w > 0.0 && image_h > 0.0) {
        return (box_w.max(0.0), box_h.max(0.0), 0.0, 0.0);
    }
    // The TypeScript implementation runs on JS doubles; mirror that math and
    // narrow the result only at the boundary.
    let bw = f64::from(box_w);
    let bh = f64::from(box_h);
    let iw = f64::from(image_w);
    let ih = f64::from(image_h);
    let cover = (bw / iw).max(bh / ih);
    let scale = cover * f64::from(params.ratio);
    let width = iw * scale;
    let height = ih * scale;
    let left = (bw - width) / 2.0 + (f64::from(params.dx) / 100.0) * bw;
    let top = (bh - height) / 2.0 + (f64::from(params.dy) / 100.0) * bh;
    if !(width.is_finite() && height.is_finite() && left.is_finite() && top.is_finite()) {
        return (box_w.max(0.0), box_h.max(0.0), 0.0, 0.0);
    }
    (width as f32, height as f32, left as f32, top as f32)
}

/// Rasterize the wallpaper into a `box_w × box_h` canvas.
///
/// The source is cover-fitted and bilinearly sampled in parallel; pixels the
/// image does not reach keep the theme fill color. This never panics on empty
/// sources or degenerate boxes.
pub fn render_wallpaper(
    source: &RgbaImage,
    box_w: u32,
    box_h: u32,
    params: WallpaperParams,
) -> RgbaImage {
    render_wallpaper_from_scene(source, (box_w, box_h), (box_w, box_h), params)
}

/// Cover the output with a centered crop of a reference scene, without a second bitmap.
pub fn render_wallpaper_from_scene(
    source: &RgbaImage,
    (box_w, box_h): (u32, u32),
    (scene_w, scene_h): (u32, u32),
    params: WallpaperParams,
) -> RgbaImage {
    let fill = fill_color(params.fill_dark);
    if box_w == 0 || box_h == 0 {
        return RgbaImage::new(box_w, box_h);
    }
    let mut canvas = RgbaImage::from_pixel(box_w, box_h, fill);

    let (iw, ih) = source.dimensions();
    if iw == 0 || ih == 0 {
        return canvas;
    }

    let (sw, sh) = (scene_w.max(1) as f32, scene_h.max(1) as f32);
    let (bw, bh) = (box_w as f32, box_h as f32);
    let (fw, fh, fl, ft) = geometry(sw, sh, iw as f32, ih as f32, params);
    let cover = (bw / sw).max(bh / sh);
    let fl = (bw - sw * cover) * 0.5 + fl * cover;
    let ft = (bh - sh * cover) * 0.5 + ft * cover;
    paint_wallpaper(&mut canvas, source, (fw * cover, fh * cover, fl, ft), false);
    canvas
}

pub(crate) fn paint_contained_wallpaper(
    canvas: &mut RgbaImage,
    source: &RgbaImage,
    params: WallpaperParams,
) {
    let (w, h) = (canvas.width() as f32, canvas.height() as f32);
    let (iw, ih) = (source.width() as f32, source.height() as f32);
    if iw == 0.0 || ih == 0.0 {
        return;
    }
    let factor = (w / iw).min(h / ih) * params.ratio;
    let (fw, fh) = (iw * factor, ih * factor);
    let left = (w - fw) * 0.5 + (params.dx / 100.0) * w;
    let top = (h - fh) * 0.5 + (params.dy / 100.0) * h;
    paint_wallpaper(canvas, source, (fw, fh, left, top), true);
}

fn paint_wallpaper(
    canvas: &mut RgbaImage,
    source: &RgbaImage,
    (fw, fh, fl, ft): (f32, f32, f32, f32),
    blend_alpha: bool,
) {
    use image::Pixel as _;
    let (box_w, box_h) = canvas.dimensions();
    let (iw, ih) = source.dimensions();
    let placed_w = whole_pixels(fw);
    let placed_h = whole_pixels(fh);
    if placed_w == 0 || placed_h == 0 {
        return;
    }

    let left = whole_offset(fl);
    let top = whole_offset(ft);
    let right = left.saturating_add(i64::from(placed_w));
    let bottom = top.saturating_add(i64::from(placed_h));

    let dst_x0 = left.max(0).min(i64::from(box_w)) as u32;
    let dst_x1 = right.clamp(0, i64::from(box_w)) as u32;
    let dst_y0 = top.max(0).min(i64::from(box_h)) as u32;
    let dst_y1 = bottom.clamp(0, i64::from(box_h)) as u32;
    if dst_x0 >= dst_x1 || dst_y0 >= dst_y1 {
        return;
    }

    let xtaps = axis_map(dst_x0, dst_x1, placed_w, left, iw);
    let ytaps = axis_map(dst_y0, dst_y1, placed_h, top, ih);
    let raw = source.as_raw();
    let row_bytes = box_w as usize * CH;

    let canvas_raw: &mut [u8] = canvas.as_mut();
    canvas_raw
        .par_chunks_mut(row_bytes)
        .enumerate()
        .for_each(|(y, row)| {
            let y = y as u32;
            if y < dst_y0 || y >= dst_y1 {
                return;
            }
            let ty = ytaps[(y - dst_y0) as usize];
            let mut offset = dst_x0 as usize * CH;
            for tx in &xtaps {
                let pixel = mix_bilinear(raw, iw, *tx, ty);
                let dst = &mut row[offset..offset + CH];
                if blend_alpha && pixel[3] < 255 {
                    let mut base = Rgba([dst[0], dst[1], dst[2], dst[3]]);
                    base.blend(&Rgba(pixel));
                    dst.copy_from_slice(&base.0);
                } else {
                    dst.copy_from_slice(&pixel);
                }
                offset += CH;
            }
        });
}

/// Round a placed dimension to whole device pixels (`0` when there is nothing
/// to draw, e.g. a zero ratio).
fn whole_pixels(value: f32) -> u32 {
    if value.is_finite() && value > 0.0 {
        value.round().clamp(1.0, u32::MAX as f32) as u32
    } else {
        0
    }
}

/// Round a placement offset, saturating instead of wrapping for absurd zooms.
fn whole_offset(value: f32) -> i64 {
    if value.is_finite() {
        value.round().clamp(i64::MIN as f32, i64::MAX as f32) as i64
    } else {
        0
    }
}

/// One axis of a bilinear tap: `i0`/`i1` are clamped source indices and `w1` is
/// the 0..=256 fixed-point weight of `i1` (`i0` gets `256 - w1`).
#[derive(Clone, Copy, Debug)]
struct Tap {
    i0: u32,
    i1: u32,
    w1: u32,
}

#[inline]
fn axis_tap(f: f32, len: u32) -> Tap {
    let last = len.saturating_sub(1);
    let max = last as f32;
    let f = f.clamp(0.0, max);
    let i0 = f.floor() as u32;
    let frac = f - i0 as f32;
    let i1 = (i0 + 1).min(last);
    let w1 = ((frac * WEIGHT_SCALE as f32).round() as u32).min(WEIGHT_SCALE);
    Tap { i0, i1, w1 }
}

/// Per-column (or per-row) taps for the visible window range.
///
/// `dst` coordinates are window coordinates; `origin` is the placement of the
/// resized wallpaper (`left`/`top`); `dst_len` is the resized wallpaper size and
/// `src_len` the source size. Source coordinates come from output pixel centers:
/// `src = (dst - origin + 0.5) * src_len / dst_len - 0.5`.
fn axis_map(dst_start: u32, dst_end: u32, dst_len: u32, origin: i64, src_len: u32) -> Vec<Tap> {
    let scale = src_len as f32 / dst_len as f32;
    (dst_start..dst_end)
        .map(|dst| {
            let u = i64::from(dst) - origin;
            let f = (u as f32 + 0.5) * scale - 0.5;
            axis_tap(f, src_len)
        })
        .collect()
}

/// Blend the 2x2 neighbourhood selected by `tx`/`ty` (integer math, alpha included).
#[inline]
fn mix_bilinear(src: &[u8], sw: u32, tx: Tap, ty: Tap) -> [u8; CH] {
    let stride = sw as usize * CH;
    let r0 = ty.i0 as usize * stride;
    let r1 = ty.i1 as usize * stride;
    let i0 = tx.i0 as usize * CH;
    let i1 = tx.i1 as usize * CH;
    let wx0 = WEIGHT_SCALE - tx.w1;
    let wy0 = WEIGHT_SCALE - ty.w1;
    let mut out = [0u8; CH];
    let mut k = 0;
    while k < CH {
        let top = src[r0 + i0 + k] as u32 * wx0 + src[r0 + i1 + k] as u32 * tx.w1;
        let bottom = src[r1 + i0 + k] as u32 * wx0 + src[r1 + i1 + k] as u32 * tx.w1;
        out[k] = ((top * wy0 + bottom * ty.w1 + WEIGHT_SCALE_SQ / 2) >> 16) as u8;
        k += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use vxe_core::ui_logic::wallpaper_layout::wallpaper_geometry;

    fn solid(w: u32, h: u32, color: [u8; 4]) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba(color))
    }

    fn pattern(w: u32, h: u32) -> RgbaImage {
        let mut image = RgbaImage::new(w, h);
        for (x, y, p) in image.enumerate_pixels_mut() {
            *p = Rgba([
                (x.wrapping_mul(7) % 251) as u8,
                (y.wrapping_mul(13) % 241) as u8,
                ((x * 3 + y * 5) % 239) as u8,
                255,
            ]);
        }
        image
    }

    fn assert_geometry(got: (f32, f32, f32, f32), want: (f64, f64, f64, f64)) {
        let e = 1e-3;
        assert!(
            (f64::from(got.0) - want.0).abs() <= e
                && (f64::from(got.1) - want.1).abs() <= e
                && (f64::from(got.2) - want.2).abs() <= e
                && (f64::from(got.3) - want.3).abs() <= e,
            "got {got:?}, want {want:?}"
        );
    }

    #[test]
    fn default_params_match_the_editor_defaults() {
        let params = WallpaperParams::default();
        assert_eq!(params.ratio, 1.0);
        assert_eq!(params.bg_blur, 12.0);
        assert_eq!(params.dim, 0);
        assert!(params.fill_dark);
        assert_eq!(WallpaperParams::builtin().bg_blur, 0.0);
        assert_eq!(WallpaperParams::builtin().ratio, 1.0);
    }

    #[test]
    fn geometry_matches_the_core_ts_port() {
        // Cases: panel 816×632, image 1000×1500.
        for (ratio, width, height, left, top) in [
            (1.0, 816.0, 1224.0, 0.0, -296.0),
            (2.0, 1632.0, 2448.0, -408.0, -908.0),
            (3.0, 2448.0, 3672.0, -816.0, -1520.0),
            (0.5, 408.0, 612.0, 204.0, 10.0),
        ] {
            let params = WallpaperParams {
                ratio,
                ..WallpaperParams::default()
            };
            let got = geometry(816.0, 632.0, 1000.0, 1500.0, params);
            assert_geometry(got, (width, height, left, top));
            let want = wallpaper_geometry(816.0, 632.0, 1000.0, 1500.0, ratio as f64, 0.0, 0.0);
            assert_geometry(got, (want.width, want.height, want.left, want.top));
        }

        // Pan is a percentage of the panel and independent of the zoom.
        for (dx, dy, left, top) in [
            (50.0, 50.0, 408.0, 20.0),
            (-50.0, -50.0, -408.0, -612.0),
            (50.0, 0.0, 408.0, -296.0),
            (0.0, -25.0, 0.0, -454.0),
        ] {
            let params = WallpaperParams {
                ratio: 1.0,
                dx,
                dy,
                ..WallpaperParams::default()
            };
            let got = geometry(816.0, 632.0, 1000.0, 1500.0, params);
            assert_geometry(got, (816.0, 1224.0, left, top));
            let want = wallpaper_geometry(816.0, 632.0, 1000.0, 1500.0, 1.0, dx as f64, dy as f64);
            assert_geometry(got, (want.width, want.height, want.left, want.top));
        }
    }

    #[test]
    fn logical_pan_projects_to_dpi_and_thumbnail_without_a_zoom_multiplier() {
        let base = WallpaperParams::custom(2.0, 120.0, -80.0, 0.0, 0, false);
        let pan = base.project_pan((800.0, 600.0));
        let (_, _, x, y) = geometry(1600.0, 1200.0, 800.0, 600.0, pan);
        assert_eq!((x, y), (-560.0, -760.0));
        let (_, _, x, y) = geometry(200.0, 150.0, 800.0, 600.0, pan);
        assert_eq!((x, y), (-70.0, -95.0));
        let outside = WallpaperParams {
            dx: -1700.0,
            ..base
        }
        .project_pan((800.0, 600.0));
        let result = render_wallpaper(&solid(8, 6, [20, 30, 40, 255]), 200, 150, outside);
        assert!(result.pixels().all(|pixel| pixel.0 == [255, 255, 255, 255]));
    }

    #[test]
    fn geometry_cover_default_layout() {
        let got = geometry(832.0, 576.0, 2560.0, 1440.0, WallpaperParams::default());
        assert_geometry(got, (1024.0, 576.0, -96.0, 0.0));
    }

    #[test]
    fn cover_uses_the_larger_dimension() {
        // Wide image: height fills the box.
        let wide = render_wallpaper(
            &solid(800, 100, [40, 80, 120, 255]),
            400,
            300,
            WallpaperParams::default(),
        );
        assert_eq!(wide.dimensions(), (400, 300));
        assert!(wide.pixels().all(|p| p.0 == [40, 80, 120, 255]));

        // Tall image: width fills the box.
        let tall = render_wallpaper(
            &solid(100, 800, [10, 20, 30, 255]),
            400,
            300,
            WallpaperParams::default(),
        );
        assert_eq!(tall.dimensions(), (400, 300));
        assert!(tall.pixels().all(|p| p.0 == [10, 20, 30, 255]));
    }

    #[test]
    fn narrow_wallpaper_keeps_the_main_scene_center_instead_of_refitting() {
        let source = pattern(80, 40);
        let params =
            WallpaperParams::custom(1.0, 10.0, 0.0, 0.0, 0, true).project_pan((80.0, 40.0));
        let main = render_wallpaper(&source, 80, 40, params);
        let hover = render_wallpaper_from_scene(&source, (20, 40), (80, 40), params);
        assert_eq!(hover.dimensions(), (20, 40));
        for (x, y, pixel) in hover.enumerate_pixels() {
            assert_eq!(pixel, main.get_pixel(x + 30, y));
        }
    }

    #[test]
    fn wide_scene_crop_uses_a_uniform_scale_and_preserves_existing_fill() {
        let source = RgbaImage::from_fn(80, 40, |_, y| {
            Rgba(if y < 20 {
                [40, 80, 120, 255]
            } else {
                [160, 100, 60, 255]
            })
        });
        let params =
            WallpaperParams::custom(1.0, 10.0, 0.0, 0.0, 0, false).project_pan((80.0, 40.0));
        let out = render_wallpaper_from_scene(&source, (160, 40), (80, 40), params);
        assert_eq!(out.get_pixel(19, 10).0, [255, 255, 255, 255]);
        assert_eq!(out.get_pixel(20, 10).0, [40, 80, 120, 255]);
        assert_eq!(out.get_pixel(159, 30).0, [160, 100, 60, 255]);
    }

    #[test]
    fn identity_size_is_byte_exact() {
        let src = pattern(64, 40);
        let out = render_wallpaper(&src, 64, 40, WallpaperParams::default());
        assert_eq!(out.dimensions(), (64, 40));
        assert_eq!(out.as_raw(), src.as_raw());
    }

    #[test]
    fn center_crop_is_one_to_one() {
        let src = pattern(64, 80);
        let out = render_wallpaper(&src, 64, 40, WallpaperParams::default());
        let row = 64 * CH;
        for y in 0..40usize {
            assert_eq!(
                &out.as_raw()[y * row..(y + 1) * row],
                &src.as_raw()[(y + 20) * row..(y + 21) * row]
            );
        }
    }

    #[test]
    fn pan_directions_expose_fill_on_the_opposite_edge() {
        let image = solid(100, 100, [10, 20, 30, 255]);
        let black = [0, 0, 0, 255];

        // Positive dx shifts the cover right: fill on the left edge.
        let right = render_wallpaper(
            &image,
            200,
            200,
            WallpaperParams {
                dx: 50.0,
                ..WallpaperParams::default()
            },
        );
        assert_eq!(right.get_pixel(0, 100).0, black);
        assert_eq!(right.get_pixel(100, 100).0, [10, 20, 30, 255]);

        // Negative dx shifts it left: fill on the right edge.
        let left = render_wallpaper(
            &image,
            200,
            200,
            WallpaperParams {
                dx: -50.0,
                ..WallpaperParams::default()
            },
        );
        assert_eq!(left.get_pixel(199, 100).0, black);
        assert_eq!(left.get_pixel(99, 100).0, [10, 20, 30, 255]);

        // Positive dy shifts it down: fill on the top edge.
        let down = render_wallpaper(
            &image,
            200,
            200,
            WallpaperParams {
                dy: 50.0,
                ..WallpaperParams::default()
            },
        );
        assert_eq!(down.get_pixel(100, 0).0, black);
        assert_eq!(down.get_pixel(100, 100).0, [10, 20, 30, 255]);

        // Negative dy shifts it up: fill on the bottom edge.
        let up = render_wallpaper(
            &image,
            200,
            200,
            WallpaperParams {
                dy: -50.0,
                ..WallpaperParams::default()
            },
        );
        assert_eq!(up.get_pixel(100, 199).0, black);
        assert_eq!(up.get_pixel(100, 99).0, [10, 20, 30, 255]);
    }

    #[test]
    fn light_fill_is_used_on_exposed_edges() {
        let image = solid(100, 100, [10, 20, 30, 255]);
        let rendered = render_wallpaper(
            &image,
            200,
            200,
            WallpaperParams {
                dx: 50.0,
                fill_dark: false,
                ..WallpaperParams::default()
            },
        );
        assert_eq!(rendered.get_pixel(0, 0).0, [255, 255, 255, 255]);
    }

    #[test]
    fn ratio_below_one_centers_the_image_and_fills_the_rest() {
        let image = solid(100, 100, [10, 20, 30, 255]);
        let out = render_wallpaper(
            &image,
            400,
            400,
            WallpaperParams {
                ratio: 0.25,
                ..WallpaperParams::default()
            },
        );
        // cover 4 × 0.25 → a 100×100 image centered at (150, 150).
        assert_eq!(out.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(out.get_pixel(150, 150).0, [10, 20, 30, 255]);
        assert_eq!(out.get_pixel(249, 249).0, [10, 20, 30, 255]);
        assert_eq!(out.get_pixel(250, 250).0, [0, 0, 0, 255]);
    }

    #[test]
    fn extreme_ratios_stay_within_the_canvas() {
        let image = solid(100, 100, [10, 20, 30, 255]);
        for ratio in [0.25, 8.0, 64.0] {
            let out = render_wallpaper(
                &image,
                320,
                180,
                WallpaperParams {
                    ratio,
                    ..WallpaperParams::default()
                },
            );
            assert_eq!(out.dimensions(), (320, 180));
        }
        // A zero ratio draws nothing: the canvas is pure fill.
        let empty = render_wallpaper(
            &image,
            32,
            32,
            WallpaperParams {
                ratio: 0.0,
                ..WallpaperParams::default()
            },
        );
        assert!(empty.pixels().all(|p| p.0 == [0, 0, 0, 255]));
    }

    #[test]
    fn empty_source_and_one_pixel_inputs_do_not_panic() {
        let empty = RgbaImage::new(0, 0);
        let out = render_wallpaper(&empty, 8, 8, WallpaperParams::default());
        assert!(out.pixels().all(|p| p.0 == [0, 0, 0, 255]));

        let tiny = solid(1, 1, [12, 34, 56, 255]);
        let out = render_wallpaper(&tiny, 1, 1, WallpaperParams::default());
        assert_eq!(out.get_pixel(0, 0).0, [12, 34, 56, 255]);

        let zoomed = render_wallpaper(
            &tiny,
            32,
            32,
            WallpaperParams {
                ratio: 2.0,
                ..WallpaperParams::default()
            },
        );
        assert!(zoomed.pixels().all(|p| p.0 == [12, 34, 56, 255]));
    }
}
