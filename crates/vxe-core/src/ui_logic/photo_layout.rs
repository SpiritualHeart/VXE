//! 实物卡片栅格几何。
//!
//! 页面设计尺寸 816×632；数字全部来自 `DESIGN.md` 的布局常量，
//! 组件里不要再各自写 401/514/424 这类魔法数。

/// 设备页卡片区可用高度：页高 632 − 底部 inset 8 − 栅格 padding-top 20。
pub const DEVICES_AVAILABLE_H: f64 = 604.0;
/// 卡片间距。
pub const PHOTO_GAP: f64 = 14.0;
/// 总览可用区域宽。
pub const OVERVIEW_WIDTH: f64 = 816.0;
/// 总览可用区域高。
pub const OVERVIEW_HEIGHT: f64 = 424.0;
/// 卡片目标宽高比（竖版海报卡）。
pub const OVERVIEW_CARD_ASPECT: f64 = 2.0 / 3.0;

/// 设备页行高：2 列一行铺满整页，3 列两行铺满整页。
#[cfg(test)]
pub fn devices_row_height(cols: usize) -> f64 {
    let rows = if cols == 3 { 2.0 } else { 1.0 };
    (DEVICES_AVAILABLE_H - PHOTO_GAP * (rows - 1.0)) / rows
}

/// 卡片图片的目标尺寸。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardImageBox {
    pub width: f64,
    pub height: f64,
}

/// 以图片「旋转后的外接框」计算卡片内尺寸：
/// 先把旋转后的图片按 contain 完整放进卡片（100%），再整体乘以 `ratio_pct`（1–100）。
///
/// 比例 ≤100% 时结果永远不会超出卡片。任意尺寸非正 / 非有限时返回 `None`。
pub fn card_image_box(
    natural_w: f64,
    natural_h: f64,
    card_w: f64,
    card_h: f64,
    rot_deg: f64,
    ratio_pct: f64,
) -> Option<CardImageBox> {
    if !(natural_w > 0.0 && natural_h > 0.0 && card_w > 0.0 && card_h > 0.0) {
        return None;
    }
    let rad = rot_deg * std::f64::consts::PI / 180.0;
    let cos = rad.cos().abs();
    let sin = rad.sin().abs();
    let rotated_w = natural_w * cos + natural_h * sin;
    let rotated_h = natural_w * sin + natural_h * cos;
    if !(rotated_w > 0.0 && rotated_h > 0.0) {
        return None;
    }

    let ratio = crate::ui_logic::geometry::clamp(ratio_pct, 1.0, 100.0) / 100.0;
    let contain = (card_w / rotated_w).min(card_h / rotated_h);
    let scale = contain * ratio;
    Some(CardImageBox {
        width: natural_w * scale,
        height: natural_h * scale,
    })
}

/// 总览自适应排版结果：整组尺寸供页面居中。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverviewFit {
    pub cols: usize,
    pub rows: usize,
    pub card_width: f64,
    pub card_height: f64,
    pub grid_width: f64,
    pub grid_height: f64,
}

/// 总览自适应排版：所有卡片塞进一屏（不滚动），设备少时放大、多时缩小；
/// 枚举列数，取能让单卡最大的方案。
pub fn overview_fit_layout(
    count: f64,
    width: f64,
    height: f64,
    gap: f64,
    aspect: f64,
) -> OverviewFit {
    let items = {
        let base = if count.is_finite() {
            count.floor()
        } else {
            1.0
        };
        base.max(1.0) as usize
    };
    let mut best: Option<(usize, usize, f64, f64)> = None; // cols, rows, card_w, card_h
    for cols in 1..=items {
        let rows = items.div_ceil(cols);
        let cell_width = (width - gap * (cols as f64 - 1.0)) / cols as f64;
        let cell_height = (height - gap * (rows as f64 - 1.0)) / rows as f64;
        // JS `!(cellWidth > 0)`：NaN 也算不可行，所以显式排除 NaN。
        if cell_width.is_nan() || cell_width <= 0.0 || cell_height.is_nan() || cell_height <= 0.0 {
            continue;
        }
        let card_width = cell_width.min(cell_height * aspect);
        let replace = match best {
            None => true,
            Some((_, best_rows, best_width, _)) => {
                card_width > best_width + 0.5
                    || ((card_width - best_width).abs() <= 0.5 && rows < best_rows)
            }
        };
        if replace {
            best = Some((cols, rows, card_width, card_width / aspect));
        }
    }
    let (cols, rows, card_width, card_height) = best.unwrap_or((1, 1, width, height));
    OverviewFit {
        cols,
        rows,
        card_width,
        card_height,
        grid_width: cols as f64 * card_width + gap * (cols as f64 - 1.0),
        grid_height: rows as f64 * card_height + gap * (rows as f64 - 1.0),
    }
}

/// 默认参数版本（816×424、gap 14、宽高比 2/3）。
pub fn overview_fit(count: f64) -> OverviewFit {
    overview_fit_layout(
        count,
        OVERVIEW_WIDTH,
        OVERVIEW_HEIGHT,
        PHOTO_GAP,
        OVERVIEW_CARD_ASPECT,
    )
}

/// 固定行列拟合：列数和行数不随区域重排，每张卡保持 `aspect`（宽/高），
/// 网格按需在可用区域内居中（调用方负责居中）。
pub fn fixed_grid_fit(
    cols: usize,
    rows: usize,
    width: f64,
    height: f64,
    gap: f64,
    aspect: f64,
) -> OverviewFit {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let cell_w = ((width - gap * (cols as f64 - 1.0)) / cols as f64).max(1.0);
    let cell_h = ((height - gap * (rows as f64 - 1.0)) / rows as f64).max(1.0);
    let card_w = cell_w.min(cell_h * aspect).max(1.0);
    let card_h = card_w / aspect;
    OverviewFit {
        cols,
        rows,
        card_width: card_w,
        card_height: card_h,
        grid_width: cols as f64 * card_w + gap * (cols as f64 - 1.0),
        grid_height: rows as f64 * card_h + gap * (rows as f64 - 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }

    fn close_box(got: CardImageBox, want_w: f64, want_h: f64) {
        close(got.width, want_w);
        close(got.height, want_h);
    }

    #[test]
    fn row_height_table() {
        // (cols, want) —— 只有 3 列走两行
        let cases = [
            (1usize, 604.0),
            (2, 604.0),
            (3, 295.0),
            (4, 604.0),
            (6, 604.0),
        ];
        for (cols, want) in cases {
            assert_eq!(devices_row_height(cols), want, "cols={cols}");
        }
    }

    #[test]
    fn image_box_rotations() {
        // 100×200 的图，卡片 300×400，ratio 80
        let base = card_image_box(100.0, 200.0, 300.0, 400.0, 0.0, 80.0).unwrap();
        close_box(base, 160.0, 320.0);

        let rot90 = card_image_box(100.0, 200.0, 300.0, 400.0, 90.0, 80.0).unwrap();
        close_box(rot90, 120.00000000000001, 240.00000000000003);

        let rot180 = card_image_box(100.0, 200.0, 300.0, 400.0, 180.0, 80.0).unwrap();
        close_box(rot180, 160.0, 320.0);

        let rot270 = card_image_box(100.0, 200.0, 300.0, 400.0, 270.0, 80.0).unwrap();
        close_box(rot270, 120.0, 240.0);

        // 旋转 -90 与 270 等价
        let rot_neg = card_image_box(100.0, 200.0, 300.0, 400.0, -90.0, 80.0).unwrap();
        close_box(rot_neg, 120.0, 240.0);
    }

    #[test]
    fn image_box_ratio_clamp() {
        let cases = [(1.0, 2.0, 4.0), (50.0, 100.0, 200.0), (80.0, 160.0, 320.0)];
        for (ratio, want_w, want_h) in cases {
            let got = card_image_box(100.0, 200.0, 300.0, 400.0, 0.0, ratio).unwrap();
            close_box(got, want_w, want_h);
        }
        // 100% 正好铺满长边；>100 与 0 都夹到 1–100
        let full = card_image_box(100.0, 200.0, 300.0, 400.0, 0.0, 100.0).unwrap();
        close_box(full, 200.0, 400.0);
        let over = card_image_box(100.0, 200.0, 300.0, 400.0, 0.0, 150.0).unwrap();
        close_box(over, 200.0, 400.0);
        let under = card_image_box(100.0, 200.0, 300.0, 400.0, 0.0, 0.0).unwrap();
        close_box(under, 2.0, 4.0);
        let negative = card_image_box(100.0, 200.0, 300.0, 400.0, 0.0, -30.0).unwrap();
        close_box(negative, 2.0, 4.0);
    }

    #[test]
    fn image_box_extreme_aspects() {
        // 超宽图 + 横卡：横向占满
        let wide = card_image_box(400.0, 100.0, 300.0, 400.0, 0.0, 80.0).unwrap();
        close_box(wide, 240.00000000000003, 60.00000000000001);
        // 超宽图旋转 90° 后变竖图，改为受卡片高度约束
        let wide_rot = card_image_box(400.0, 100.0, 300.0, 400.0, 90.0, 100.0).unwrap();
        close_box(wide_rot, 400.0, 100.0);
        // 细长竖图
        let tall = card_image_box(10.0, 4000.0, 300.0, 400.0, 0.0, 100.0).unwrap();
        close_box(tall, 1.0, 400.0);
        // 正方形图（contain 取较小边）
        let square = card_image_box(100.0, 100.0, 300.0, 400.0, 0.0, 100.0).unwrap();
        close_box(square, 300.0, 300.0);
    }

    #[test]
    fn image_box_rejects_invalid() {
        assert_eq!(card_image_box(0.0, 200.0, 300.0, 400.0, 0.0, 80.0), None);
        assert_eq!(card_image_box(100.0, 0.0, 300.0, 400.0, 0.0, 80.0), None);
        assert_eq!(card_image_box(100.0, 200.0, 0.0, 400.0, 0.0, 80.0), None);
        assert_eq!(card_image_box(100.0, 200.0, 300.0, 0.0, 0.0, 80.0), None);
        assert_eq!(card_image_box(-1.0, 200.0, 300.0, 400.0, 0.0, 80.0), None);
        assert_eq!(
            card_image_box(f64::NAN, 200.0, 300.0, 400.0, 0.0, 80.0),
            None,
            "NaN 参与比较恒假 → 拒绝"
        );
    }

    #[test]
    fn image_box_never_exceeds_card() {
        let cards = [(300.0, 400.0), (394.0, 401.0), (100.0, 50.0)];
        let naturals = [(100.0, 200.0), (4000.0, 3.0), (12.0, 12.0), (816.0, 424.0)];
        for (card_w, card_h) in cards {
            for (natural_w, natural_h) in naturals {
                for rot in [0.0, 90.0, 180.0, 270.0, 45.0, -37.0] {
                    let got =
                        card_image_box(natural_w, natural_h, card_w, card_h, rot, 100.0).unwrap();
                    // 旋转后的外接框仍在卡片内
                    let rad = rot * std::f64::consts::PI / 180.0;
                    let (sin, cos) = (rad.sin().abs(), rad.cos().abs());
                    let env_w = got.width * cos + got.height * sin;
                    let env_h = got.width * sin + got.height * cos;
                    assert!(env_w <= card_w + 1e-9, "rot {rot}: {env_w} > {card_w}");
                    assert!(env_h <= card_h + 1e-9, "rot {rot}: {env_h} > {card_h}");
                }
            }
        }
    }

    #[test]
    fn overview_fit_default_table() {
        // (count, cols, rows, card_width, card_height, grid_width)
        let cases = [
            (
                0.0,
                1,
                1,
                282.66666666666663,
                423.99999999999994,
                282.66666666666663,
            ),
            (
                1.0,
                1,
                1,
                282.66666666666663,
                423.99999999999994,
                282.66666666666663,
            ),
            (
                2.0,
                2,
                1,
                282.66666666666663,
                423.99999999999994,
                579.3333333333333,
            ),
            (3.0, 3, 1, 262.6666666666667, 394.00000000000006, 816.0),
            (4.0, 4, 1, 193.5, 290.25, 816.0),
            (5.0, 5, 1, 152.0, 228.0, 816.0),
            (6.0, 3, 2, 136.66666666666666, 205.0, 438.0),
            (7.0, 4, 2, 136.66666666666666, 205.0, 588.6666666666666),
            (8.0, 4, 2, 136.66666666666666, 205.0, 588.6666666666666),
            (9.0, 5, 2, 136.66666666666666, 205.0, 739.3333333333333),
            (12.0, 6, 2, 124.33333333333333, 186.5, 816.0),
            (16.0, 8, 2, 89.75, 134.625, 816.0),
        ];
        for (count, cols, rows, card_w, card_h, grid_w) in cases {
            let fit = overview_fit(count);
            assert_eq!((fit.cols, fit.rows), (cols, rows), "count={count}");
            close(fit.card_width, card_w);
            close(fit.card_height, card_h);
            close(fit.grid_width, grid_w);
            close(
                fit.grid_height,
                rows as f64 * card_h + PHOTO_GAP * (rows as f64 - 1.0),
            );
        }
        // 非有限 / 负数都当 1 张
        let nan = overview_fit(f64::NAN);
        assert_eq!((nan.cols, nan.rows), (1, 1));
        let negative = overview_fit(-7.0);
        assert_eq!((negative.cols, negative.rows), (1, 1));
        // 小数向下取整
        assert_eq!((overview_fit(4.9).cols, overview_fit(4.9).rows), (4, 1));
    }

    #[test]
    fn overview_fit_aspect_and_tie_break() {
        // 方形卡 + 正方形区域 + 0 间距：1×2 与 2×1 单卡同宽（150），
        // 平局规则取行数更少的 2 列方案。
        let fit = overview_fit_layout(2.0, 300.0, 300.0, 0.0, 1.0);
        assert_eq!((fit.cols, fit.rows), (2, 1));
        close(fit.card_width, 150.0);
        close(fit.card_height, 150.0);
        close(fit.grid_width, 300.0);
        close(fit.grid_height, 150.0);

        // 自定义区域：100×100、3 张、宽高比 2/3
        let small = overview_fit_layout(3.0, 100.0, 100.0, PHOTO_GAP, OVERVIEW_CARD_ASPECT);
        assert_eq!((small.cols, small.rows), (2, 2));
        close(small.card_width, 28.666666666666664);
        close(small.card_height, 43.0);

        // 零宽区域：没有可行列数 → 回退整块区域
        let zero = overview_fit_layout(4.0, 0.0, 100.0, PHOTO_GAP, OVERVIEW_CARD_ASPECT);
        assert_eq!((zero.cols, zero.rows), (1, 1));
        close(zero.card_width, 0.0);
        close(zero.card_height, 100.0);

        // 极窄但可行的区域：1 列，卡片宽受 cellHeight × aspect 限制
        let narrow = overview_fit_layout(1.0, 10.0, 10.0, 40.0, OVERVIEW_CARD_ASPECT);
        assert_eq!((narrow.cols, narrow.rows), (1, 1));
        close(narrow.card_width, 6.666666666666666);
    }

    #[test]
    fn fixed_grid_fit_keeps_columns_and_aspect() {
        // Width-limited: 3 columns, height-limited cards keep 2/3 aspect.
        let fit = fixed_grid_fit(3, 2, 816.0, 604.0, PHOTO_GAP, OVERVIEW_CARD_ASPECT);
        assert_eq!((fit.cols, fit.rows), (3, 2));
        close(fit.card_height, 295.0);
        close(fit.card_width, 295.0 * OVERVIEW_CARD_ASPECT);
        close(fit.grid_width, 3.0 * fit.card_width + 2.0 * PHOTO_GAP);
        close(fit.grid_height, 604.0);
        assert!(fit.grid_width <= 816.0);
        assert!(fit.grid_height <= 604.0);

        // Height-limited: 2 columns fill the width but keep the aspect.
        let two = fixed_grid_fit(2, 1, 816.0, 604.0, PHOTO_GAP, OVERVIEW_CARD_ASPECT);
        close(two.card_width, 401.0);
        close(two.card_height, 401.0 / OVERVIEW_CARD_ASPECT);
        assert!(two.grid_width <= 816.0);
        assert!(two.grid_height <= 604.0);

        // Extreme areas: aspect and columns never change, grid never overflows
        // when the region is at least one pixel per cell.
        for (w, h) in [(200.0, 900.0), (1600.0, 120.0), (500.0, 500.0)] {
            let got = fixed_grid_fit(4, 2, w, h, 12.0, 185.0 / 112.0);
            assert_eq!((got.cols, got.rows), (4, 2));
            close(got.card_height, got.card_width / (185.0 / 112.0));
            assert!(got.grid_width <= w + 1e-6, "{w}: {}", got.grid_width);
            assert!(got.grid_height <= h + 1e-6, "{h}: {}", got.grid_height);
        }

        // Degenerate inputs clamp to a 1 px cell instead of NaN/zero.
        let tiny = fixed_grid_fit(0, 0, f64::NAN, 0.0, PHOTO_GAP, OVERVIEW_CARD_ASPECT);
        assert_eq!((tiny.cols, tiny.rows), (1, 1));
        assert!(tiny.card_width.is_finite() && tiny.card_width >= 1.0);
        assert!(tiny.card_height.is_finite() && tiny.card_height >= 1.0);
        assert!(tiny.grid_width > 0.0 && tiny.grid_height > 0.0);
    }
}
