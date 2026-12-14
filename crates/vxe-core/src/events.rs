//! 后台线程 → UI 线程的事件类型（仅类型定义，无运行时/通道实现）。
//!
//! 旧 Tauri 事件名保持语义等价：
//! `devices-updated`、`refresh-started/done`、`config-changed`、`theme-changed`、
//! `background-preview/changed`、`card-image-changed`、`popup-open/close`、
//! `tooltip-open/close`、`tray-overlay-mode`、`alert-show/preview/position-*`、
//! 托盘点击/悬停/闪烁、热键、第二实例、GPU 挂起与退出。
//!
//! 事件由后台线程通过 `async_channel` 发送；本模块只保证 `Send + Sync + Clone`
//! 与可调试性。

use std::sync::Arc;

use serde_json::Value;

use crate::battery::DeviceStatus;

pub use crate::theme_schedule::{ThemeId, ThemeSource};

/// 后台线程发给 GPUI 前台线程的全部事件。
#[derive(Debug, Clone)]
pub enum AppEvent {
    /// 一轮采集完成（旧 `devices-updated`）。
    DevicesUpdated(Arc<Vec<DeviceStatus>>),
    /// 手动/定时刷新开始（旧 `refresh-started`）。
    RefreshStarted,
    /// 刷新结束；`error` 非空表示本轮读取失败（旧 `refresh-done`）。
    RefreshDone { error: Option<String> },
    /// 配置变更后的只读快照（旧 `config-changed`）。
    ConfigChanged(Arc<Value>),
    /// 主题变化及来源（旧 `theme-changed`）。
    ThemeChanged { theme: ThemeId, source: ThemeSource },
    /// 背景编辑器的临时预览（旧 `background-preview`）。
    BackgroundPreview(Value),
    /// 背景预览已落盘（旧 `background-changed`）。
    BackgroundCommitted,
    /// 设备卡片图片更新（旧 `card-image-changed`），值为图片缓存/路径标识。
    CardImageChanged(String),
    /// 预览小窗/悬停卡状态（旧 `popup-*` / `tooltip-*` / `tray-overlay-mode`）。
    Overlay(OverlayEvent),
    /// 提醒窗状态（旧 `alert-*`）。
    Alert(AlertEvent),
    /// 托盘交互（左/右点击、悬停、闪烁计时）。
    Tray(TrayEvent),
    /// 全局热键按下。
    HotkeyPressed,
    /// 第二实例启动，携带其命令行参数。
    SecondInstance(Vec<String>),
    /// 最后一个窗口销毁后 5 s，GPU 无头挂起计时到点。
    GpuDetachElapsed,
    /// 用户请求退出（托盘菜单/系统菜单）。
    QuitRequested,
}

/// 预览小窗与悬停卡共用一个物理窗口的事件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverlayEvent {
    /// 打开（`popup-open` / `tooltip-open`）。
    Open,
    /// 关闭（`popup-close` / `tooltip-close`）。
    Close,
    /// 物理窗口模式切换；`popup == true` 为预览，`false` 为悬停。
    ModeChanged { popup: bool },
    /// 按住预览状态；`popup` 区分窗口，`hold` 为按住/松开。
    Hold { popup: bool, hold: bool },
    /// 悬停卡离场动画结束（`tooltip-close`）。
    TooltipClose,
}

/// 提醒窗事件。
#[derive(Debug, Clone, PartialEq)]
pub enum AlertEvent {
    /// 展示一条提醒（载荷形状同 [`crate::refresh_policy::AlertPayload`]）。
    Show(Value),
    /// 设置页预览（`alert-preview`）。
    Preview(Value),
    /// 进入拖拽定位模式（`alert-position-start`）。
    PositionStart,
    /// 保存当前位置（`alert-position-save`）。
    Save,
    /// 恢复默认位置（`alert-position-reset`）。
    Reset,
    /// 当前提醒展示完毕，取队列下一条。
    QueueNext,
    /// 提醒被用户关闭/收起（`alert-dismissed`）。
    Dismissed,
}

/// 托盘事件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    LeftClick,
    RightClick,
    HoverStart,
    HoverEnd,
    /// 托盘图标闪烁的一个节拍（`tray_blink_seconds` 定时器）。
    BlinkTick,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn assert_send_sync_clone<T: Send + Sync + Clone>() {}

    fn sample_events() -> Vec<(AppEvent, &'static str)> {
        vec![
            (
                AppEvent::DevicesUpdated(Arc::new(Vec::new())),
                "DevicesUpdated",
            ),
            (AppEvent::RefreshStarted, "RefreshStarted"),
            (
                AppEvent::RefreshDone {
                    error: Some("hid busy".into()),
                },
                "RefreshDone",
            ),
            (
                AppEvent::ConfigChanged(Arc::new(json!({"ui_theme": "dark"}))),
                "ConfigChanged",
            ),
            (
                AppEvent::ThemeChanged {
                    theme: ThemeId::Light,
                    source: ThemeSource::Schedule,
                },
                "ThemeChanged",
            ),
            (
                AppEvent::BackgroundPreview(json!({"draft": true})),
                "BackgroundPreview",
            ),
            (AppEvent::BackgroundCommitted, "BackgroundCommitted"),
            (
                AppEvent::CardImageChanged("gen-7".into()),
                "CardImageChanged",
            ),
            (AppEvent::Overlay(OverlayEvent::Open), "Overlay"),
            (
                AppEvent::Alert(AlertEvent::Show(json!({"device": "VX01", "battery": 15}))),
                "Alert",
            ),
            (AppEvent::Tray(TrayEvent::LeftClick), "Tray"),
            (AppEvent::HotkeyPressed, "HotkeyPressed"),
            (
                AppEvent::SecondInstance(vec!["--tray".into()]),
                "SecondInstance",
            ),
            (AppEvent::GpuDetachElapsed, "GpuDetachElapsed"),
            (AppEvent::QuitRequested, "QuitRequested"),
        ]
    }

    #[test]
    fn app_event_is_send_sync_clone() {
        assert_send_sync_clone::<AppEvent>();
        assert_send_sync_clone::<OverlayEvent>();
        assert_send_sync_clone::<AlertEvent>();
        assert_send_sync_clone::<TrayEvent>();
        assert_send_sync_clone::<ThemeId>();
        assert_send_sync_clone::<ThemeSource>();
    }

    #[test]
    fn app_event_variants_debug_and_clone() {
        let events = sample_events();
        assert_eq!(events.len(), 15, "AppEvent 的 15 个变体都要覆盖");
        for (event, name) in events {
            let debug = format!("{event:?}");
            assert!(debug.contains(name), "Debug 缺少 {name}: {debug}");
            let cloned = event.clone();
            assert_eq!(format!("{cloned:?}"), debug, "Clone 后 Debug 应一致");
        }
    }

    #[test]
    fn overlay_alert_tray_variant_coverage() {
        let overlays = [
            OverlayEvent::Open,
            OverlayEvent::Close,
            OverlayEvent::ModeChanged { popup: true },
            OverlayEvent::ModeChanged { popup: false },
            OverlayEvent::Hold {
                popup: true,
                hold: false,
            },
            OverlayEvent::Hold {
                popup: false,
                hold: true,
            },
            OverlayEvent::TooltipClose,
        ];
        for event in overlays {
            assert!(!format!("{event:?}").is_empty());
        }

        let alerts = [
            AlertEvent::Show(json!({"device": "A", "battery": 19, "color": "red"})),
            AlertEvent::Preview(json!({"device": "示例设备", "battery": 15})),
            AlertEvent::PositionStart,
            AlertEvent::Save,
            AlertEvent::Reset,
            AlertEvent::QueueNext,
            AlertEvent::Dismissed,
        ];
        assert_eq!(alerts.len(), 7, "AlertEvent 的 7 个变体都要覆盖");
        for event in alerts {
            assert!(!format!("{event:?}").is_empty());
        }

        let trays = [
            TrayEvent::LeftClick,
            TrayEvent::RightClick,
            TrayEvent::HoverStart,
            TrayEvent::HoverEnd,
            TrayEvent::BlinkTick,
        ];
        assert_eq!(trays.len(), 5, "TrayEvent 的 5 个变体都要覆盖");
        for event in trays {
            assert!(!format!("{event:?}").is_empty());
        }

        // ThemeId / ThemeSource 由 theme_schedule 提供，事件层复用同一类型
        assert_eq!(ThemeId::Light, crate::theme_schedule::ThemeId::Light);
        assert_eq!(
            ThemeSource::Manual,
            crate::theme_schedule::ThemeSource::Manual
        );
    }
}
