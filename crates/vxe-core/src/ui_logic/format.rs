//! 页头日期行与百分比文本。
//!
//! 不依赖 chrono：日期只用「年/月/日」三个整数，星期由
//! Howard Hinnant 的 civil-from-days 算法推出来（与 `Date#getDay` 同值）。

const WEEKDAYS: [&str; 7] = ["日", "一", "二", "三", "四", "五", "六"];

/// JS `Math.round`：`.5` 向 `+∞`，`-0.5` 得 `-0`。
///
/// 按 ECMAScript 的 `floor(x)` + 余数判定实现（而不是 `floor(x + 0.5)`）：
/// 后者会把 `0.49999999999999994` 这类「加 0.5 后进位」的值算成 1，V8 给的是 0。
#[inline]
pub fn js_round(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let floor = value.floor();
    if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// 自 1970-01-01 起的天数（Hinnant 算法，`month` 1–12）。
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// 星期序号，0 = 星期日（与 `Date#getDay` 一致）。
pub fn weekday_from_ymd(year: i64, month: u32, day: u32) -> u32 {
    let days = days_from_civil(year, month, day);
    (days + 4).rem_euclid(7) as u32
}

/// `M月D日 星期X`（页头副标题格式）。
pub fn date_line(month: u32, day: u32, weekday: u32) -> String {
    format!(
        "{}月{}日 星期{}",
        month,
        day,
        WEEKDAYS[(weekday % 7) as usize]
    )
}

/// 由公历年月日直接得出日期行（GPUI 端调用的主入口）。
pub fn date_line_ymd(year: i64, month: u32, day: u32) -> String {
    date_line(month, day, weekday_from_ymd(year, month, day))
}

/// 百分数文本，如 `85%`；没读数 / 非有限值为 `--`。
pub fn percent(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() => format!("{}%", js_round(v) as i64),
        _ => "--".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_round_matches_math_round() {
        let cases = [
            (84.5, 85.0),
            (84.4, 84.0),
            (85.5, 86.0),
            (20.5, 21.0),
            (2.5, 3.0),
            (-2.5, -2.0),
            (-0.5, 0.0),
            (-0.4, 0.0),
            (0.49999999999999994, 0.0),
            (100.0, 100.0),
        ];
        for (input, want) in cases {
            assert_eq!(js_round(input) as i64, want as i64, "Math.round({input})");
        }
        assert!(js_round(f64::NAN).is_nan());
        assert_eq!(js_round(f64::INFINITY), f64::INFINITY);
    }

    #[test]
    fn weekday_and_date_line_table() {
        // 期望值来自 JS `new Date(Date.UTC(y, m-1, d)).getUTCDay()`。
        let cases: [(i64, u32, u32, u32, &str); 8] = [
            (2026, 11, 30, 1, "11月30日 星期一"),
            (2024, 2, 29, 4, "2月29日 星期四"),
            (2000, 1, 1, 6, "1月1日 星期六"),
            (1970, 1, 1, 4, "1月1日 星期四"),
            (2023, 1, 1, 0, "1月1日 星期日"),
            (1999, 12, 31, 5, "12月31日 星期五"),
            (2026, 12, 25, 5, "12月25日 星期五"),
            (2026, 1, 1, 4, "1月1日 星期四"),
        ];
        for (y, m, d, wd, line) in cases {
            assert_eq!(weekday_from_ymd(y, m, d), wd, "{y}-{m}-{d} 星期");
            assert_eq!(date_line_ymd(y, m, d), line);
        }
    }

    #[test]
    fn date_line_wraps_weekday_index() {
        assert_eq!(date_line(3, 8, 7), "3月8日 星期日");
        assert_eq!(date_line(3, 8, 8), "3月8日 星期一");
    }

    #[test]
    fn percent_table() {
        let cases = [
            (Some(85.4), "85%"),
            (Some(85.5), "86%"),
            (Some(0.0), "0%"),
            (Some(-0.4), "0%"),
            (Some(-0.5), "0%"),
            (Some(-0.6), "-1%"),
            (Some(100.0), "100%"),
            (Some(80.5), "81%"),
            (None, "--"),
            (Some(f64::NAN), "--"),
            (Some(f64::INFINITY), "--"),
            (Some(f64::NEG_INFINITY), "--"),
        ];
        for (value, want) in cases {
            assert_eq!(percent(value), want, "percent({value:?})");
        }
    }
}
