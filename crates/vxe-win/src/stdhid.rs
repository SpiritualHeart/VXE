//! 标准 HID 电池字段电量通道。
//!
//! 只读设备在 HID 报告描述符里声明的标准电池字段，不发送任何厂商命令：
//! * Generic Device Controls（`0x06`）Battery Strength（`0x20`）；
//! * Battery System（`0x85`）State of Charge（`0x64` / `0x65`）。
//!
//! 值按描述符的 LogicalMin..LogicalMax 折算为 0..100。Feature 报告优先，
//! 读不到再试 Input 报告（`HidD_GetInputReport`，只读当前快照）。
//! 跳过蓝牙 HID（Windows 蓝牙电量通道已覆盖）与电源/数位板集合。

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;

use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS, HidD_FreePreparsedData, HidD_GetFeature,
    HidD_GetInputReport, HidD_GetPreparsedData, HidD_GetProductString, HidP_Feature,
    HidP_GetCaps, HidP_GetUsageValue, HidP_GetValueCaps, HidP_Input, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::core::PCWSTR;

use crate::hid;

pub const PROFILE_ID: &str = "stdhid";
pub const LINK: &str = "标准 HID";
pub const LABEL: &str = "标准 HID 电池";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StdHidDevice {
    /// 设备接口路径，作为稳定身份键。
    pub addr: String,
    pub vid: String,
    pub pid: String,
    pub label: String,
    pub icon: String,
    pub level: u8,
}

/// 是否是支持的电池百分比类 usage。
fn battery_usage(page: u16, usage: u16) -> Option<u16> {
    match (page, usage) {
        (0x06, 0x20) => Some(usage),
        (0x85, 0x64 | 0x65) => Some(usage),
        _ => None,
    }
}

fn usage_in_cap(cap: &HIDP_VALUE_CAPS) -> Vec<u16> {
    if cap.IsRange {
        let range = unsafe { cap.Anonymous.Range };
        (range.UsageMin..=range.UsageMax).collect()
    } else {
        vec![unsafe { cap.Anonymous.NotRange.Usage }]
    }
}

/// 原始字段值 → 0..100。`apple_quirk` 对应 Apple 设备声明 0..255 却直接报百分比。
fn scale_battery_value(
    value: u32,
    logical_min: i32,
    logical_max: i32,
    apple_quirk: bool,
) -> Option<u8> {
    if logical_min < 0 || logical_max <= logical_min {
        return None;
    }
    let raw = i64::from(value);
    let low = i64::from(logical_min);
    let high = i64::from(logical_max);
    if raw < low || raw > high {
        return None;
    }
    if apple_quirk && value <= 100 {
        return Some(value as u8);
    }
    let range = high - low;
    if range <= 0 {
        return None;
    }
    let percent = ((raw - low) * 100 + range / 2) / range;
    Some(percent.clamp(0, 100) as u8)
}

fn open_zero_access(path: &str) -> Option<HANDLE> {
    let wide: Vec<u16> = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    };
    handle.ok().filter(|handle| !handle.is_invalid())
}

fn product_string(handle: HANDLE) -> String {
    let mut buffer = [0u16; 128];
    let ok = unsafe {
        HidD_GetProductString(
            handle,
            buffer.as_mut_ptr().cast::<c_void>(),
            (buffer.len() * 2) as u32,
        )
    };
    if !ok {
        return String::new();
    }
    let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end]).trim().to_string()
}

fn icon_for(page: u16, usage: u16, label: &str) -> String {
    if page == 0x01 {
        match usage {
            0x02 => return "mouse".to_string(),
            0x06 => return "keyboard".to_string(),
            0x05 => return "gamepad".to_string(),
            _ => {}
        }
    }
    let low = label.to_lowercase();
    if low.contains("keyboard") || low.contains("键盘") {
        return "keyboard".to_string();
    }
    if low.contains("headset") || low.contains("耳机") || low.contains("bud") {
        return "headset".to_string();
    }
    if low.contains("gamepad") || low.contains("controller") || low.contains("手柄") {
        return "gamepad".to_string();
    }
    "mouse".to_string()
}

fn value_caps(
    preparsed: PHIDP_PREPARSED_DATA,
    kind: windows::Win32::Devices::HumanInterfaceDevice::HIDP_REPORT_TYPE,
    count: u16,
) -> Vec<HIDP_VALUE_CAPS> {
    if count == 0 {
        return Vec::new();
    }
    let mut caps = vec![HIDP_VALUE_CAPS::default(); usize::from(count)];
    let mut length = count;
    let status = unsafe { HidP_GetValueCaps(kind, caps.as_mut_ptr(), &mut length, preparsed) };
    if status != HIDP_STATUS_SUCCESS {
        return Vec::new();
    }
    caps.truncate(usize::from(length).min(caps.len()));
    caps
}

fn read_battery_from(
    handle: HANDLE,
    preparsed: PHIDP_PREPARSED_DATA,
    kind: windows::Win32::Devices::HumanInterfaceDevice::HIDP_REPORT_TYPE,
    caps: &[HIDP_VALUE_CAPS],
    report_len: u16,
    apple: bool,
) -> Option<u8> {
    if report_len == 0 || report_len > 4096 {
        return None;
    }
    for cap in caps {
        if cap.BitSize > 32 || cap.ReportCount < 1 {
            continue;
        }
        let Some(usage) = usage_in_cap(cap).into_iter().find(|usage| battery_usage(cap.UsagePage, *usage).is_some()) else {
            continue;
        };
        let mut buffer = vec![0u8; usize::from(report_len)];
        buffer[0] = cap.ReportID;
        let ok = unsafe {
            if kind == HidP_Feature {
                HidD_GetFeature(handle, buffer.as_mut_ptr().cast::<c_void>(), u32::from(report_len))
            } else {
                HidD_GetInputReport(handle, buffer.as_mut_ptr().cast::<c_void>(), u32::from(report_len))
            }
        };
        if !ok {
            continue;
        }
        // 全零报告没有可采信的数据（空描述符或未初始化的副本）。
        if buffer.len() > 1 && buffer[1..].iter().all(|byte| *byte == 0) {
            continue;
        }
        let mut value = 0u32;
        let status = unsafe {
            HidP_GetUsageValue(
                kind,
                cap.UsagePage,
                Some(cap.LinkCollection),
                usage,
                &mut value,
                preparsed,
                &buffer,
            )
        };
        if status != HIDP_STATUS_SUCCESS {
            continue;
        }
        if let Some(level) = scale_battery_value(value, cap.LogicalMin, cap.LogicalMax, apple) {
            return Some(level);
        }
    }
    None
}

fn read_path(path: &str) -> Option<(String, String, String, String, u8)> {
    let (vid, pid, is_bluetooth) = hid::parse_ids(path);
    if vid.is_empty() || pid.is_empty() || is_bluetooth {
        return None;
    }
    let handle = open_zero_access(path)?;
    let mut preparsed = PHIDP_PREPARSED_DATA::default();
    let got = unsafe { HidD_GetPreparsedData(handle, &mut preparsed) };
    if !got {
        unsafe {
            let _ = CloseHandle(handle);
        }
        return None;
    }
    let mut caps = windows::Win32::Devices::HumanInterfaceDevice::HIDP_CAPS::default();
    let status = unsafe { HidP_GetCaps(preparsed, &mut caps) };
    let mut reading = None;
    if status == HIDP_STATUS_SUCCESS && caps.UsagePage != 0x84 && caps.UsagePage != 0x85 && caps.UsagePage != 0x0D {
        let apple = vid.eq_ignore_ascii_case("05AC");
        let feature = value_caps(preparsed, HidP_Feature, caps.NumberFeatureValueCaps);
        if let Some(level) = read_battery_from(
            handle,
            preparsed,
            HidP_Feature,
            &feature,
            caps.FeatureReportByteLength,
            apple,
        ) {
            reading = Some(level);
        } else {
            let input = value_caps(preparsed, HidP_Input, caps.NumberInputValueCaps);
            if let Some(level) = read_battery_from(
                handle,
                preparsed,
                HidP_Input,
                &input,
                caps.InputReportByteLength,
                apple,
            ) {
                reading = Some(level);
            }
        }
        if let Some(level) = reading {
            let label = product_string(handle);
            let icon = icon_for(caps.UsagePage, caps.Usage, &label);
            unsafe {
                let _ = HidD_FreePreparsedData(preparsed);
                let _ = CloseHandle(handle);
            }
            return Some((vid, pid, label, icon, level));
        }
    }
    unsafe {
        let _ = HidD_FreePreparsedData(preparsed);
        let _ = CloseHandle(handle);
    }
    None
}

/// 当前在场且能从标准 HID 电池字段读到电量的设备。
pub fn read_all() -> Vec<StdHidDevice> {
    let mut out = Vec::new();
    for path in hid::enum_interface_paths(&hid::HID_INTERFACE_GUID) {
        if crate::discover::scan_should_abort() {
            break;
        }
        let Some((vid, pid, label, icon, level)) = read_path(&path) else {
            continue;
        };
        out.push(StdHidDevice {
            addr: path,
            vid,
            pid,
            label,
            icon,
            level,
        });
    }
    out
}

/// 诊断用：只读查询目标路径的标准 HID 电池字段（Feature 优先，Input 兜底）。
pub fn diagnose_target(addr: &str) -> crate::diag::TargetProbe {
    use crate::diag::TargetProbe;
    let trimmed = addr.trim();
    if trimmed.is_empty() {
        return TargetProbe::offline("配置缺少 HID 设备接口路径（instance）");
    }
    let present = hid::enum_interface_paths(&hid::HID_INTERFACE_GUID)
        .into_iter()
        .any(|path| path.eq_ignore_ascii_case(trimmed));
    if !present {
        return TargetProbe::offline(
            "当前未枚举到配置的 HID 接口路径（设备离线/换口/实例变化；保守不测其他 HID）",
        );
    }
    let (vid, pid, is_bluetooth) = hid::parse_ids(trimmed);
    if is_bluetooth {
        return TargetProbe::present(
            Err("蓝牙 HID 接口不走标准 HID 电池通道（由系统蓝牙通道覆盖）".to_string()),
            "接口在场，但该通道跳过蓝牙设备",
        );
    }
    let Some(handle) = open_zero_access(trimmed) else {
        return TargetProbe::present(
            Err("零权限打开 HID 接口失败（CreateFileW 失败/被占用）".to_string()),
            "接口在场，但打开失败",
        );
    };
    // SAFETY: handle 由 open_zero_access 成功打开且只在这里关闭一次。
    unsafe {
        let _ = CloseHandle(handle);
    }
    match read_path(trimmed) {
        Some((_vid, _pid, label, _icon, level)) => TargetProbe::present(
            Ok(Some((level, false))),
            format!(
                "标准 HID 电池字段 API 读取成功：{label}（{vid}:{pid}）电量 {level}%"
            ),
        ),
        None => TargetProbe::present(
            Err("标准 HID 电池字段读取失败（Feature/Input 报告均无有效 0x06:0x20 或 0x85:0x64/0x65 字段，或电量越界）".to_string()),
            "接口在场，但标准 HID 电量字段未读到有效值",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::{PROFILE_ID, battery_usage, scale_battery_value};

    #[test]
    fn profile_id_matches_the_core_constant_contract() {
        assert_eq!(PROFILE_ID, "stdhid");
    }

    #[test]
    fn battery_usages_are_limited_to_standard_pages() {
        assert_eq!(battery_usage(0x06, 0x20), Some(0x20));
        assert_eq!(battery_usage(0x85, 0x65), Some(0x65));
        assert_eq!(battery_usage(0x85, 0x64), Some(0x64));
        assert_eq!(battery_usage(0x85, 0x2A), None);
        assert_eq!(battery_usage(0x06, 0x21), None);
        assert_eq!(battery_usage(0xFF02, 0x20), None);
    }

    #[test]
    fn strength_scales_from_logical_range() {
        // Battery Strength 0..255：128 → 50%，255 → 100%，0 → 0%。
        assert_eq!(scale_battery_value(128, 0, 255, false), Some(50));
        assert_eq!(scale_battery_value(255, 0, 255, false), Some(100));
        assert_eq!(scale_battery_value(0, 0, 255, false), Some(0));
        // 0..100 描述符原样返回。
        assert_eq!(scale_battery_value(73, 0, 100, false), Some(73));
        // 0..10 枚举 → 百分比。
        assert_eq!(scale_battery_value(7, 0, 10, false), Some(70));
        // 超界与非法范围拒绝。
        assert_eq!(scale_battery_value(101, 0, 100, false), None);
        assert_eq!(scale_battery_value(50, 0, 0, false), None);
        assert_eq!(scale_battery_value(50, 10, 5, false), None);
        assert_eq!(scale_battery_value(50, -1, 100, false), None);
        // Apple 设备声明 0..255 却直接报百分比。
        assert_eq!(scale_battery_value(64, 0, 255, true), Some(64));
        assert_eq!(scale_battery_value(200, 0, 255, true), Some(78));
    }
}
