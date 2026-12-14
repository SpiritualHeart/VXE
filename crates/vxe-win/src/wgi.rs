//! Windows.Gaming.Input 手柄电量（精确百分比）。
//!
//! XInput 的 `XInputGetBatteryInformation` 只有 4 档；`RawGameController` 的
//! `BatteryReport` 给的是 mWh 容量，能算出真实百分比和充电态。
//!
//! 只读：不订阅事件，不改控制器状态。

use windows::Devices::Power::BatteryReport;
use windows::Gaming::Input::RawGameController;
use windows::System::Power::BatteryStatus;

pub const PROFILE_ID: &str = "wgi";
pub const LINK: &str = "手柄";
pub const LABEL: &str = "Windows 手柄电量";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PadDevice {
    pub index: u32,
    pub label: String,
    pub level: u8,
    pub charging: bool,
}

/// Windows 对「读不到容量」的设备会合成一份 `rem == full == 1000` 的假满报告，
/// 状态是 Discharging。真设备在放电时不会满电，所以这份必须丢弃，否则永远显示 100%。
fn is_synthetic_full(status: BatteryStatus, remaining: i32, full: i32) -> bool {
    status == BatteryStatus::Discharging && remaining == full && full == 1000
}

/// 容量 → 百分比；读不到容量或遇到合成假满报告时返回 `None`。
fn level_from(status: BatteryStatus, remaining: i32, full: i32) -> Option<u8> {
    if full <= 0 || remaining < 0 {
        return None;
    }
    if is_synthetic_full(status, remaining, full) {
        return None;
    }
    Some(((i64::from(remaining) * 100) / i64::from(full)).clamp(0, 100) as u8)
}

fn level_of(report: &BatteryReport) -> Option<u8> {
    let remaining = report
        .RemainingCapacityInMilliwattHours()
        .ok()?
        .Value()
        .ok()?;
    let full = report
        .FullChargeCapacityInMilliwattHours()
        .ok()?
        .Value()
        .ok()?;
    level_from(report.Status().ok()?, remaining, full)
}

fn charging_of(report: &BatteryReport) -> bool {
    report.Status().ok() == Some(BatteryStatus::Charging)
}

/// 当前在线且能读到容量百分比的手柄。
pub fn read_all() -> Vec<PadDevice> {
    let mut out = Vec::new();
    let Ok(controllers) = RawGameController::RawGameControllers() else {
        return out;
    };
    for (index, controller) in controllers.into_iter().enumerate() {
        let Ok(report) = controller.TryGetBatteryReport() else {
            continue;
        };
        let Some(level) = level_of(&report) else {
            continue;
        };
        out.push(PadDevice {
            index: index as u32,
            label: format!("手柄 {}", index + 1),
            level,
            charging: charging_of(&report),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{PROFILE_ID, is_synthetic_full, level_from};
    use windows::System::Power::BatteryStatus;

    #[test]
    fn profile_id_matches_the_core_constant_contract() {
        assert_eq!(PROFILE_ID, "wgi");
    }

    #[test]
    fn synthetic_full_report_is_rejected() {
        assert!(is_synthetic_full(BatteryStatus::Discharging, 1000, 1000));
        // 真满电（充电中）不算合成报告。
        assert!(!is_synthetic_full(BatteryStatus::Charging, 1000, 1000));
        // 放电中但不是 1000/1000：真读数，保留。
        assert!(!is_synthetic_full(BatteryStatus::Discharging, 800, 1000));
        // 满电但容量不是 1000：真设备，保留。
        assert!(!is_synthetic_full(BatteryStatus::Discharging, 5000, 5000));
    }

    #[test]
    fn level_from_capacity_ratio() {
        assert_eq!(level_from(BatteryStatus::Discharging, 800, 1000), Some(80));
        assert_eq!(level_from(BatteryStatus::Charging, 1000, 1000), Some(100));
        // 合成假满报告：不给百分比。
        assert_eq!(level_from(BatteryStatus::Discharging, 1000, 1000), None);
        // 容量读不到或非法。
        assert_eq!(level_from(BatteryStatus::Discharging, 0, 0), None);
        assert_eq!(level_from(BatteryStatus::Discharging, -1, 1000), None);
        // 超出满容量时夹到 100。
        assert_eq!(level_from(BatteryStatus::Charging, 1200, 1000), Some(100));
    }
}
