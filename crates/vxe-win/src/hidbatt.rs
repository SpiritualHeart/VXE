//! HID Battery IOCTL 电量通道（QCY H3 Pro 等以 HidBatt 上报的设备）。
//!
//! 这类设备没有厂商私有通道，而是把自己注册成电池类设备，由标准
//! `IOCTL_BATTERY_QUERY_*` 提供容量。设备本身由 USB 供电。
//!
//! 只读：只发查询 IOCTL，不改电池状态。
//!
//! **必须按 VID/PID 过滤**：`GUID_DEVICE_BATTERY` 也会枚举到笔记本电池，
//! 不过滤会把系统电池当外设报出来。过滤依据是设备接口路径里的 `vid_xxxx&pid_xxxx`；
//! 路径里不带 VID/PID 的电池节点一律跳过，宁可不报也不错报。

use std::os::windows::ffi::OsStrExt;

use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Power::{
    BATTERY_INFORMATION, BATTERY_POWER_ON_LINE, BATTERY_QUERY_INFORMATION, BATTERY_STATUS,
    BATTERY_TAG_INVALID, BATTERY_WAIT_STATUS, BatteryInformation, IOCTL_BATTERY_QUERY_INFORMATION,
    IOCTL_BATTERY_QUERY_STATUS, IOCTL_BATTERY_QUERY_TAG,
};
use windows::core::{GUID, PCWSTR};

use crate::hid::enum_interface_paths;

pub const PROFILE_ID: &str = "hidbatt";
pub const LINK: &str = "USB 电池";
pub const LABEL: &str = "HID 电池电量";

/// `GUID_DEVICE_BATTERY` `{72631E54-78A4-11D0-BC7C-00AA006BB1E8}`。
const BATTERY_INTERFACE_GUID: GUID = GUID::from_u128(0x72631E54_78A4_11D0_BC7C_00AA006BB1E8);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidBattDevice {
    /// 设备接口路径，作为稳定身份键。
    pub addr: String,
    pub label: String,
    pub level: u8,
    pub charging: bool,
}

/// 已知以 HidBatt 上报电量的外设（VID, PID, 显示名）。
const KNOWN: &[(&str, &str, &str)] = &[("3654", "4A55", "QCY H3 Pro 耳机")];

/// 从设备接口路径里取 `vid_xxxx&pid_xxxx`（大小写不敏感）。
fn ids_of(path: &str) -> Option<(String, String)> {
    let lower = path.to_ascii_lowercase();
    let vid_at = lower.find("vid_")? + 4;
    let vid = lower.get(vid_at..vid_at + 4)?.to_ascii_uppercase();
    let pid_at = lower.find("pid_")? + 4;
    let pid = lower.get(pid_at..pid_at + 4)?.to_ascii_uppercase();
    Some((vid, pid))
}

/// 容量 → 百分比；满容量为 0 时返回 `None`（除零且无意义）。
fn level_from(capacity: u32, full: u32) -> Option<u8> {
    if full == 0 {
        return None;
    }
    Some(((u64::from(capacity) * 100) / u64::from(full)).min(100) as u8)
}

/// 打开电池设备接口；失败返回 `None`。
fn open_battery(path: &str) -> Option<HANDLE> {
    let wide: Vec<u16> = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `wide` 是 NUL 结尾的宽串且在整个调用期间存活；安全属性参数文档上可选（NULL）。
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    };
    handle.ok().filter(|handle| !handle.is_invalid())
}

/// 一次 `DeviceIoControl` 查询；`None` 表示失败或返回字节数不对。
fn ioctl<T: Default>(
    handle: HANDLE,
    code: u32,
    input: Option<&[u8]>,
    expected: usize,
) -> Option<T> {
    let mut out = T::default();
    let mut returned = 0u32;
    let (input_ptr, input_len) = match input {
        Some(bytes) => (bytes.as_ptr().cast(), bytes.len() as u32),
        None => (core::ptr::null(), 0),
    };
    // SAFETY: `handle` 有效；`out` 是 `expected` 字节的可写缓冲；`input_ptr` 要么为空、
    // 要么指向调用方存活的 `input_len` 字节缓冲。
    let ok = unsafe {
        DeviceIoControl(
            handle,
            code,
            Some(input_ptr),
            input_len,
            Some((&mut out as *mut T).cast()),
            expected as u32,
            Some(&mut returned),
            None,
        )
    };
    (ok.is_ok() && returned as usize >= expected).then_some(out)
}

/// 读一块电池的 (电量, 充电)；`None` 表示 tag 无效或任一步失败。
fn query(handle: HANDLE) -> Option<(u8, bool)> {
    let tag: u32 = ioctl(handle, IOCTL_BATTERY_QUERY_TAG, None, size_of::<u32>())?;
    if tag == BATTERY_TAG_INVALID {
        return None;
    }

    let info_query = BATTERY_QUERY_INFORMATION {
        BatteryTag: tag,
        InformationLevel: BatteryInformation,
        AtRate: 0,
    };
    let info: BATTERY_INFORMATION = ioctl(
        handle,
        IOCTL_BATTERY_QUERY_INFORMATION,
        Some(unsafe {
            core::slice::from_raw_parts(
                (&info_query as *const BATTERY_QUERY_INFORMATION).cast(),
                size_of::<BATTERY_QUERY_INFORMATION>(),
            )
        }),
        size_of::<BATTERY_INFORMATION>(),
    )?;

    let wait = BATTERY_WAIT_STATUS {
        BatteryTag: tag,
        Timeout: 0,
        ..Default::default()
    };
    let status: BATTERY_STATUS = ioctl(
        handle,
        IOCTL_BATTERY_QUERY_STATUS,
        Some(unsafe {
            core::slice::from_raw_parts(
                (&wait as *const BATTERY_WAIT_STATUS).cast(),
                size_of::<BATTERY_WAIT_STATUS>(),
            )
        }),
        size_of::<BATTERY_STATUS>(),
    )?;

    let level = level_from(status.Capacity, info.FullChargedCapacity)?;
    Some((level, status.PowerState & BATTERY_POWER_ON_LINE != 0))
}

/// 当前在场且读到电量的 HidBatt 外设。
pub fn read_all() -> Vec<HidBattDevice> {
    let mut out = Vec::new();
    for path in enum_interface_paths(&BATTERY_INTERFACE_GUID) {
        let Some((vid, pid)) = ids_of(&path) else {
            continue;
        };
        let Some((_, _, label)) = KNOWN.iter().find(|(v, p, _)| *v == vid && *p == pid) else {
            continue;
        };
        let Some(handle) = open_battery(&path) else {
            continue;
        };
        let reading = query(handle);
        // SAFETY: `handle` 由 `open_battery` 成功打开且只在这里关闭一次。
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(handle) };
        let Some((level, charging)) = reading else {
            continue;
        };
        out.push(HidBattDevice {
            addr: path,
            label: (*label).to_string(),
            level,
            charging,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{PROFILE_ID, ids_of, level_from};

    #[test]
    fn profile_id_matches_the_core_constant_contract() {
        assert_eq!(PROFILE_ID, "hidbatt");
    }

    #[test]
    fn ids_of_parses_battery_interface_paths() {
        assert_eq!(
            ids_of(
                r"\\?\hid#vid_3654&pid_4a55&mi_03&col02#7&1b2c3d#{72631e54-78a4-11d0-bc7c-00aa006bb1e8}"
            ),
            Some(("3654".to_string(), "4A55".to_string()))
        );
        // 不带 VID/PID 的电池节点（系统电池）返回 None——这正是我们必须跳过的情况。
        assert_eq!(
            ids_of(r"\\?\acpi#pnp0c0a#0#{72631e54-78a4-11d0-bc7c-00aa006bb1e8}"),
            None
        );
    }

    #[test]
    fn level_from_capacity_ratio() {
        assert_eq!(level_from(800, 1000), Some(80));
        assert_eq!(level_from(1000, 1000), Some(100));
        // 满容量为 0：不给百分比，避免除零。
        assert_eq!(level_from(0, 0), None);
        // 读数超过满容量时夹到 100。
        assert_eq!(level_from(1200, 1000), Some(100));
    }
}
