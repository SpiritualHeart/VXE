//! 壁纸图层的像素几何。
//!
//! 按「cover × 缩放」排版整张图片，再叠加与缩放无关的平移。

/// 壁纸图层的像素几何（左上角相对面板）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallpaperGeometry {
    pub width: f64,
    pub height: f64,
    pub left: f64,
    pub top: f64,
}

/// `dx` / `dy` 是相对面板宽高的百分比（±50 = 半屏），与缩放比例相互独立；
/// 图片边缘真正进入面板内部时，露出的部分由主题白/黑填充。
pub fn wallpaper_geometry(
    box_width: f64,
    box_height: f64,
    image_width: f64,
    image_height: f64,
    ratio: f64,
    dx: f64,
    dy: f64,
) -> WallpaperGeometry {
    let cover = (box_width / image_width).max(box_height / image_height);
    let scale = cover * ratio;
    let width = image_width * scale;
    let height = image_height * scale;
    let left = (box_width - width) / 2.0 + (dx / 100.0) * box_width;
    let top = (box_height - height) / 2.0 + (dy / 100.0) * box_height;
    WallpaperGeometry {
        width,
        height,
        left,
        top,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(got: WallpaperGeometry, want: WallpaperGeometry) {
        let eps = 1e-9;
        assert!(
            (got.width - want.width).abs() < eps,
            "w {} != {}",
            got.width,
            want.width
        );
        assert!(
            (got.height - want.height).abs() < eps,
            "h {} != {}",
            got.height,
            want.height
        );
        assert!(
            (got.left - want.left).abs() < eps,
            "l {} != {}",
            got.left,
            want.left
        );
        assert!(
            (got.top - want.top).abs() < eps,
            "t {} != {}",
            got.top,
            want.top
        );
    }

    #[test]
    fn ratio_table() {
        // 面板 816×632、图 1000×1500：cover = max(0.816, 0.4213…) = 0.816
        let cases = [
            (1.0, 816.0, 1224.0, 0.0, -296.0),
            (2.0, 1632.0, 2448.0, -408.0, -908.0),
            (3.0, 2448.0, 3672.0, -816.0, -1520.0),
            // 0.5 缩放：图片小于面板，两侧出现主题填充
            (0.5, 408.0, 612.0, 204.0, 10.0),
        ];
        for (ratio, width, height, left, top) in cases {
            check(
                wallpaper_geometry(816.0, 632.0, 1000.0, 1500.0, ratio, 0.0, 0.0),
                WallpaperGeometry {
                    width,
                    height,
                    left,
                    top,
                },
            );
        }
    }

    #[test]
    fn offsets_are_scale_independent() {
        let base = wallpaper_geometry(816.0, 632.0, 1000.0, 1500.0, 1.0, 0.0, 0.0);
        let cases = [
            (50.0, 50.0, 408.0, 20.0),
            (-50.0, -50.0, -408.0, -612.0),
            (50.0, 0.0, 408.0, -296.0),
            (0.0, -25.0, 0.0, -454.0),
        ];
        for (dx, dy, left, top) in cases {
            let got = wallpaper_geometry(816.0, 632.0, 1000.0, 1500.0, 1.0, dx, dy);
            check(
                got,
                WallpaperGeometry {
                    width: base.width,
                    height: base.height,
                    left,
                    top,
                },
            );
        }
        // 缩放 2× 时平移量不变（仍按面板宽高算）
        let zoomed = wallpaper_geometry(816.0, 632.0, 1000.0, 1500.0, 2.0, 50.0, 50.0);
        assert!((zoomed.left - (816.0 - 1632.0) / 2.0 - 408.0).abs() < 1e-9);
    }

    #[test]
    fn cover_uses_larger_dimension() {
        // 宽图：高度撑满
        let wide = wallpaper_geometry(400.0, 300.0, 800.0, 100.0, 1.0, 0.0, 0.0);
        assert!(wide.width >= 400.0 && wide.height >= 300.0);
        assert!((wide.height - 300.0).abs() < 1e-9);
        // 竖图：宽度撑满
        let tall = wallpaper_geometry(400.0, 300.0, 100.0, 800.0, 1.0, 0.0, 0.0);
        assert!((tall.width - 400.0).abs() < 1e-9);
        // 正方形面板 + 正方形图：完全贴合
        let exact = wallpaper_geometry(300.0, 300.0, 1000.0, 1000.0, 1.0, 0.0, 0.0);
        check(
            exact,
            WallpaperGeometry {
                width: 300.0,
                height: 300.0,
                left: 0.0,
                top: 0.0,
            },
        );
    }
}
