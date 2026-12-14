//! 主题调度：手动 / 跟随系统 / 定时（纯计算，注册表读取留在 `vxe-win`）。
//!
//! 定时按「整数小时/分钟」解析（接受全角冒号与首尾空格）；
//! 系统亮暗判定读 `AppsUseLightTheme != 0`。
//!
//! 固定 5 s 轮询与 `theme-changed` 事件由外壳层负责。

pub use crate::config::ThemeMode;

/// 一天分钟数；`now_minutes` 超出时按 24 h 取模。
pub const MINUTES_PER_DAY: u32 = 24 * 60;
/// 未配置 `theme_light_at` 时的默认变亮时刻（07:00）。
pub const DEFAULT_LIGHT_AT_MINUTES: u32 = 7 * 60;
/// 未配置 `theme_dark_at` 时的默认变暗时刻（19:00）。
pub const DEFAULT_DARK_AT_MINUTES: u32 = 19 * 60;

/// 解析后的主题（`ui_theme`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ThemeId {
    /// 旧默认 `ui_theme = "dark"`。
    #[default]
    Dark,
    Light,
}

impl ThemeId {
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeId::Dark => "dark",
            ThemeId::Light => "light",
        }
    }

    /// 宽松解析；未知值回到 `None`。
    #[allow(clippy::should_implement_trait)] // 返回 Option 的宽松解析，不是 FromStr
    pub fn from_str(value: &str) -> Option<Self> {
        match value {
            "dark" => Some(ThemeId::Dark),
            "light" => Some(ThemeId::Light),
            _ => None,
        }
    }

    pub fn is_light(self) -> bool {
        self == ThemeId::Light
    }
}

impl std::fmt::Display for ThemeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 主题变化的来源（`theme-changed` 事件里说明「为什么变」）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ThemeSource {
    #[default]
    Manual,
    System,
    Schedule,
}

impl ThemeSource {
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeSource::Manual => "manual",
            ThemeSource::System => "system",
            ThemeSource::Schedule => "schedule",
        }
    }
}

impl From<ThemeMode> for ThemeSource {
    fn from(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Manual => ThemeSource::Manual,
            ThemeMode::System => ThemeSource::System,
            ThemeMode::Schedule => ThemeSource::Schedule,
        }
    }
}

/// `"07:00"` → 420。接受全角冒号与首尾空格；小时 0–23、分钟 0–59，越界 `None`。
pub fn parse_minutes(raw: &str) -> Option<u32> {
    let text = raw.trim().replace('：', ":");
    let (hour, minute) = text.split_once(':')?;
    let hour = hour.parse::<i32>().ok()?;
    let minute = minute.parse::<i32>().ok()?;
    ((0..24).contains(&hour) && (0..60).contains(&minute)).then(|| (hour * 60 + minute) as u32)
}

/// 求当前应显示的主题。
///
/// - `Manual`：用户选定的 [`ThemeId`]；
/// - `System`：`system_is_light`（注册表 `AppsUseLightTheme != 0`）；
/// - `Schedule`：`[light, dark)` 窗口为亮色，`light > dark` 时跨午夜；
///   两者相等时从 `light` 起亮一整天（旧 `now >= light`）；
///   未配置的时刻回落 07:00 / 19:00。
pub fn resolve_theme(
    mode: ThemeMode,
    manual: ThemeId,
    system_is_light: bool,
    schedule_start: Option<u32>,
    schedule_end: Option<u32>,
    now_minutes: u32,
) -> ThemeId {
    match mode {
        ThemeMode::Manual => manual,
        ThemeMode::System => {
            if system_is_light {
                ThemeId::Light
            } else {
                ThemeId::Dark
            }
        }
        ThemeMode::Schedule => {
            let light = schedule_start.unwrap_or(DEFAULT_LIGHT_AT_MINUTES);
            let dark = schedule_end.unwrap_or(DEFAULT_DARK_AT_MINUTES);
            let now = now_minutes % MINUTES_PER_DAY;
            if light == dark {
                if now >= light {
                    ThemeId::Light
                } else {
                    ThemeId::Dark
                }
            } else if light < dark {
                if light <= now && now < dark {
                    ThemeId::Light
                } else {
                    ThemeId::Dark
                }
            } else if now >= light || now < dark {
                ThemeId::Light
            } else {
                ThemeId::Dark
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_minutes_valid() {
        let cases = [
            ("07:00", 420),
            ("00:00", 0),
            ("23:59", 1439),
            ("7:05", 425),
            (" 08：30 ", 510),
            ("0:00", 0),
            ("12:34", 754),
        ];
        for (raw, want) in cases {
            assert_eq!(parse_minutes(raw), Some(want), "{raw:?}");
        }
    }

    #[test]
    fn parse_minutes_invalid() {
        for raw in [
            "", " ", "7", "07", "24:00", "07:60", "07:00:00", "ab:cd", "07:xx", "-1:00", "07:-1",
            " : ",
        ] {
            assert_eq!(parse_minutes(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn schedule_day_window_boundaries() {
        let (light, dark) = (Some(420), Some(1140)); // 07:00 – 19:00
        let cases = [
            (0, ThemeId::Dark),
            (419, ThemeId::Dark),
            (420, ThemeId::Light), // 左闭
            (600, ThemeId::Light),
            (1139, ThemeId::Light),
            (1140, ThemeId::Dark), // 右开
            (1200, ThemeId::Dark),
            (1439, ThemeId::Dark),
        ];
        for (now, want) in cases {
            assert_eq!(
                resolve_theme(ThemeMode::Schedule, ThemeId::Dark, false, light, dark, now),
                want,
                "now={now}"
            );
        }
    }

    #[test]
    fn schedule_wrap_around_midnight() {
        // 19:00 – 07:00 跨午夜
        let (light, dark) = (Some(1140), Some(420));
        let cases = [
            (1139, ThemeId::Dark),
            (1140, ThemeId::Light),
            (1200, ThemeId::Light),
            (1439, ThemeId::Light),
            (0, ThemeId::Light),
            (419, ThemeId::Light),
            (420, ThemeId::Dark),
            (600, ThemeId::Dark),
            (1139, ThemeId::Dark),
        ];
        for (now, want) in cases {
            assert_eq!(
                resolve_theme(ThemeMode::Schedule, ThemeId::Dark, false, light, dark, now),
                want,
                "now={now}"
            );
        }
    }

    #[test]
    fn schedule_equal_and_default_windows() {
        // light == dark：从该分钟起亮一整天（旧 `now >= light`）
        let equal = Some(420);
        assert_eq!(
            resolve_theme(ThemeMode::Schedule, ThemeId::Dark, false, equal, equal, 419),
            ThemeId::Dark
        );
        assert_eq!(
            resolve_theme(ThemeMode::Schedule, ThemeId::Dark, false, equal, equal, 420),
            ThemeId::Light
        );
        assert_eq!(
            resolve_theme(
                ThemeMode::Schedule,
                ThemeId::Dark,
                false,
                equal,
                equal,
                1439
            ),
            ThemeId::Light
        );

        // 未配置 → 07:00 / 19:00
        assert_eq!(
            resolve_theme(
                ThemeMode::Schedule,
                ThemeId::Dark,
                false,
                None,
                None,
                6 * 60
            ),
            ThemeId::Dark
        );
        assert_eq!(
            resolve_theme(
                ThemeMode::Schedule,
                ThemeId::Dark,
                false,
                None,
                None,
                7 * 60
            ),
            ThemeId::Light
        );
        assert_eq!(
            resolve_theme(
                ThemeMode::Schedule,
                ThemeId::Dark,
                false,
                None,
                None,
                18 * 60 + 59
            ),
            ThemeId::Light
        );
        assert_eq!(
            resolve_theme(
                ThemeMode::Schedule,
                ThemeId::Dark,
                false,
                None,
                None,
                19 * 60
            ),
            ThemeId::Dark
        );

        // 超出一天的分钟数按 24 h 取模：1440 = 00:00
        assert_eq!(
            resolve_theme(
                ThemeMode::Schedule,
                ThemeId::Dark,
                false,
                Some(420),
                Some(1140),
                1440
            ),
            ThemeId::Dark
        );
    }

    #[test]
    fn manual_and_system_modes() {
        assert_eq!(
            resolve_theme(ThemeMode::Manual, ThemeId::Dark, true, None, None, 700),
            ThemeId::Dark
        );
        assert_eq!(
            resolve_theme(ThemeMode::Manual, ThemeId::Light, false, None, None, 100),
            ThemeId::Light
        );
        assert_eq!(
            resolve_theme(ThemeMode::System, ThemeId::Dark, true, None, None, 100),
            ThemeId::Light
        );
        assert_eq!(
            resolve_theme(ThemeMode::System, ThemeId::Light, false, None, None, 100),
            ThemeId::Dark
        );
        // 手动/system 模式都忽略定时窗口
        assert_eq!(
            resolve_theme(
                ThemeMode::System,
                ThemeId::Light,
                true,
                Some(0),
                Some(1),
                720
            ),
            ThemeId::Light
        );

        assert_eq!(ThemeSource::from(ThemeMode::Manual), ThemeSource::Manual);
        assert_eq!(ThemeSource::from(ThemeMode::System), ThemeSource::System);
        assert_eq!(
            ThemeSource::from(ThemeMode::Schedule),
            ThemeSource::Schedule
        );
        assert_eq!(ThemeId::from_str("light"), Some(ThemeId::Light));
        assert_eq!(ThemeId::from_str("dark"), Some(ThemeId::Dark));
        assert_eq!(ThemeId::from_str("auto"), None);
        assert_eq!(ThemeId::Light.to_string(), "light");
        assert_eq!(ThemeSource::System.as_str(), "system");
        assert_eq!(ThemeId::default(), ThemeId::Dark);
    }
}
