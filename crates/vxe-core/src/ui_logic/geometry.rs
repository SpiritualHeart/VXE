//! 数值夹取。
//!
//! JS 的 `Math.max` / `Math.min` 与 Rust `f64::max` / `min` 在 `NaN` 上不同：
//! JS 传播 `NaN`，Rust 忽略 `NaN`。这里显式实现 JS 语义，`clamp` 才与前端一致。

/// JS `Math.max(a, b)`：任一为 `NaN` 得 `NaN`；两侧都是 0 时取 `+0`。
#[inline]
pub fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if a > b {
        a
    } else if b > a {
        b
    } else if a == 0.0 {
        0.0
    } else {
        a
    }
}

/// JS `Math.min(a, b)`：任一为 `NaN` 得 `NaN`；两侧都是 0 时取 `-0`（若有）。
#[inline]
pub fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if a < b {
        a
    } else if b < a {
        b
    } else if a == 0.0 {
        if a.is_sign_negative() || b.is_sign_negative() {
            -0.0
        } else {
            0.0
        }
    } else {
        a
    }
}

/// 数值夹取到 `[min, max]`（逐字对应 `Math.max(min, Math.min(max, value))`）。
///
/// 与 `f64::clamp` 的差异：`NaN` 输入得 `NaN`（而不是 panic），
/// `min > max` 时返回 `min`（JS 同样让最小值优先）；`min`/`max` 为 `NaN` 也传染。
#[inline]
pub fn clamp(value: f64, min: f64, max: f64) -> f64 {
    js_max(min, js_min(max, value))
}

/// JS `Number.isFinite(v) ? v : fallback`。
#[inline]
pub fn finite_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() { value } else { fallback }
}

/// `Option<f64>` 版本：`None`、`NaN`、`±Infinity` 都回落到 `fallback`
/// （对应 TS 里 `Number.isFinite(device.card_ratio)` 对 `undefined` 为假）。
#[inline]
#[cfg(test)]
pub fn finite_or_none(value: Option<f64>, fallback: f64) -> f64 {
    match value {
        Some(v) if v.is_finite() => v,
        _ => fallback,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_table() {
        let cases = [
            (5.0, 0.0, 10.0, 5.0),
            (-1.0, 0.0, 10.0, 0.0),
            (0.0, 0.0, 10.0, 0.0),
            (11.0, 0.0, 10.0, 10.0),
            (1e9, 0.0, 10.0, 10.0),
            (f64::INFINITY, 0.0, 10.0, 10.0),
            (f64::NEG_INFINITY, 0.0, 10.0, 0.0),
            (0.25, 0.5, 2.0, 0.5),
            (3.0, 0.5, 2.0, 2.0),
            // JS: Math.max(10, Math.min(2, 5)) === 10（最小值优先）
            (5.0, 10.0, 2.0, 10.0),
            (1.0, 10.0, 2.0, 10.0),
            (15.0, 10.0, 2.0, 10.0),
        ];
        for (value, min, max, want) in cases {
            assert_eq!(clamp(value, min, max), want, "clamp({value}, {min}, {max})");
        }
    }

    #[test]
    fn clamp_propagates_nan_like_js() {
        assert!(clamp(f64::NAN, 0.0, 10.0).is_nan());
        assert!(clamp(5.0, f64::NAN, 10.0).is_nan());
        assert!(clamp(5.0, 0.0, f64::NAN).is_nan());
    }

    #[test]
    fn clamp_zero_signs() {
        // Math.max(-0, 0) === 0；Math.min(0, -0) === -0
        assert!(clamp(0.0, -0.0, 0.0).is_sign_positive());
        assert!(js_min(0.0, -0.0).is_sign_negative());
        assert!(js_max(-0.0, 0.0).is_sign_positive());
    }

    #[test]
    fn finite_or_table() {
        assert_eq!(finite_or(1.5, 9.0), 1.5);
        assert_eq!(finite_or(f64::NAN, 9.0), 9.0);
        assert_eq!(finite_or(f64::INFINITY, 9.0), 9.0);
        assert_eq!(finite_or(f64::NEG_INFINITY, 9.0), 9.0);
        assert_eq!(finite_or_none(None, 80.0), 80.0);
        assert_eq!(finite_or_none(Some(55.0), 80.0), 55.0);
        assert_eq!(finite_or_none(Some(f64::NAN), 80.0), 80.0);
        assert_eq!(finite_or_none(Some(0.0), 80.0), 0.0);
    }
}
