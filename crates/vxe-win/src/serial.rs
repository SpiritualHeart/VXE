//! USB CDC 串口电量通道（ATK N9 Pro / N9 Ultra 耳机）。
//!
//! 这类设备的接收器在系统里枚举成 COM 口设备接口，电量走 9600 8N1 的虚拟串口，
//! 不走 HID。设备本身由 USB 供电，串口通信不耗设备电池。
//!
//! 只读电量：只发一条查询帧，不改设备设置。
//!
//! 雷蛇 Kraken V3 Pro（`1532:052C`）同样走 CDC，但使用 HCI 厂商命令：
//! 发 28B `01 F3 FF 18 02 20 24` + 零，回 31B 命令完成事件；10% 档位电量在载荷第 3 字节。

use std::os::windows::ffi::OsStrExt;

use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{OPEN_EXISTING, ReadFile, WriteFile};
use windows::core::GUID;

use crate::hid::enum_interface_paths;

pub const PROFILE_ID: &str = "serial";
pub const LINK: &str = "USB 串口";
pub const LABEL: &str = "USB 串口电量";

/// `GUID_DEVINTERFACE_COMPORT` `{86E0D1E0-8089-11D0-9CE4-08003E301F73}`。
const COMPORT_INTERFACE_GUID: GUID = GUID::from_u128(0x86E0D1E0_8089_11D0_9CE4_08003E301F73);

/// 帧长；ATK 协议固定 64 字节。
const FRAME_LEN: usize = 64;

/// 查询电量：`02 <cmd=00> <sub=03>`。
///
/// sub `03` = 电量、`04` = 状态（artnway 与 battery-hub 两个来源一致）。
const QUERY_BATTERY: [u8; 3] = [0x02, 0x00, 0x03];

/// Kraken V3 Pro 的只读厂商命令：H4 事件头 + opcode `FFF3` + 目标耳机 + get battery。
const KRAKEN_QUERY: [u8; 28] = [
    0x01, 0xF3, 0xFF, 0x18, 0x02, 0x20, 0x24, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0,
];

/// Kraken 命令完成事件里的 opcode 回显，等于查询帧去掉 H4 头后的前六字节。
const KRAKEN_EVENT_PREFIX: [u8; 10] = [
    0x04, 0x0E, 0x1C, 0x01, 0xF3, 0xFF, 0x00, 0x02, 0x20, 0x24,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerialDevice {
    /// 设备接口路径，作为稳定身份键。
    pub addr: String,
    pub label: String,
    pub level: u8,
    pub charging: bool,
}

/// 已知走 USB CDC 电量协议的设备（VID, PID, 显示名）。
const KNOWN: &[(&str, &str, &str)] = &[
    ("373B", "11CB", "艾泰克 ATK N9 Pro 耳机"),
    ("373B", "11CA", "艾泰克 ATK N9 Pro 耳机（有线）"),
    ("373B", "1204", "艾泰克 ATK N9 Ultra 耳机"),
    ("373B", "1203", "艾泰克 ATK N9 Ultra 耳机（有线）"),
    ("1532", "052C", "雷蛇 Kraken V3 Pro 耳机"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SerialProtocol {
    Atk,
    Kraken,
}

impl SerialProtocol {
    fn for_ids(vid: &str, pid: &str) -> Option<Self> {
        match (vid, pid) {
            ("1532", "052C") => Some(Self::Kraken),
            ("373B", "11CB" | "11CA" | "1204" | "1203") => Some(Self::Atk),
            _ => None,
        }
    }

    fn frame_len(self) -> usize {
        match self {
            Self::Atk => FRAME_LEN,
            Self::Kraken => KRAKEN_QUERY.len(),
        }
    }

    /// Razer 的 CDC 通道要求 DTR 置位后才回应。
    fn needs_dtr(self) -> bool {
        self == Self::Kraken
    }
}

/// 从设备接口路径里取 `vid_xxxx&pid_xxxx`（大小写不敏感）。
fn ids_of(path: &str) -> Option<(String, String)> {
    let lower = path.to_ascii_lowercase();
    let vid_at = lower.find("vid_")? + 4;
    let vid = lower.get(vid_at..vid_at + 4)?.to_ascii_uppercase();
    let pid_at = lower.find("pid_")? + 4;
    let pid = lower.get(pid_at..pid_at + 4)?.to_ascii_uppercase();
    Some((vid, pid))
}

/// 应答 → (电量, 充电)。`data[1]` 低 7 位是百分比、bit7 是充电位。
///
/// 长度不够或百分比越界都返回 `None`——串口会回噪声帧，不能当成有效读数。
fn parse_level(frame: &[u8]) -> Option<(u8, bool)> {
    let byte = *frame.get(1)?;
    let level = byte & 0x7F;
    if level > 100 {
        return None;
    }
    Some((level, byte & 0x80 != 0))
}

/// Kraken 应答 → (电量, 充电)。
///
/// HCI 事件可能先到半截，因此在字节流里扫 `KRAKEN_EVENT_PREFIX`；载荷第 0 字节
/// bit 2 是充电位，第 3 字节是百分比（上游抓包为 10% 步进，但值本身已是百分数）。
fn parse_kraken_reply(stream: &[u8]) -> Option<(u8, bool)> {
    let at = stream
        .windows(KRAKEN_EVENT_PREFIX.len())
        .position(|window| window == KRAKEN_EVENT_PREFIX)?;
    let payload_at = at + KRAKEN_EVENT_PREFIX.len();
    let flags = *stream.get(payload_at)?;
    let level = *stream.get(payload_at + 3)?;
    if level > 100 {
        return None;
    }
    Some((level, flags & 0x04 != 0))
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Dcb {
    dcblength: u32,
    baudrate: u32,
    fflags: u32,
    wreserved: u16,
    xonlim: u16,
    xofflim: u16,
    bytesize: u8,
    parity: u8,
    stopbits: u8,
    xonchar: i8,
    xoffchar: i8,
    errorchar: i8,
    eofchar: i8,
    evtchar: i8,
    wreserved1: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CommTimeouts {
    read_interval_timeout: u32,
    read_total_timeout_multiplier: u32,
    read_total_timeout_constant: u32,
    write_total_timeout_multiplier: u32,
    write_total_timeout_constant: u32,
}

// `SetCommState` / `SetCommTimeouts` 不在 `windows` 0.62 的
// `Win32_Devices_SerialCommunication` 里（该模块只有 ComDB 系列），
// 所以按 kernel32 的公开 ABI 自行声明；`CreateFileW` 同理（`Win32_Security` 未启用）。
//
// SAFETY: 声明与 kernel32 的文档化 ABI 一致（`system` 调用约定，`HANDLE` 是指针大小的
// 不透明值），本模块传入的参数都在各自结构体的合法范围内。
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileW(
        lpfilename: *const u16,
        dwdesiredaccess: u32,
        dwsharemode: u32,
        lpsecurityattributes: *const core::ffi::c_void,
        dwcreationdisposition: u32,
        dwflagsandattributes: u32,
        htemplatefile: HANDLE,
    ) -> HANDLE;
    fn SetCommState(hfile: HANDLE, lpdcb: *const Dcb) -> i32;
    fn SetCommTimeouts(hfile: HANDLE, lpcommtimeouts: *const CommTimeouts) -> i32;
    fn EscapeCommFunction(hfile: HANDLE, dwfunc: u32) -> i32;
    fn CloseHandle(hobject: HANDLE) -> i32;
}

/// `EscapeCommFunction` 的 `SETDTR` 操作码。
const SET_DTR: u32 = 5;

/// 9600 8N1、无流控。
fn dcb_9600_8n1() -> Dcb {
    Dcb {
        dcblength: std::mem::size_of::<Dcb>() as u32,
        baudrate: 9600,
        // 只置 fBinary(0x1)：不要奇偶校验、不要软件流控、不要 RTS/CTS。
        fflags: 0x1,
        bytesize: 8,
        // NOPARITY = 0，ONESTOPBIT = 0。
        parity: 0,
        stopbits: 0,
        ..Default::default()
    }
}

/// 单次读最多等 1.2 秒；串口没有「设备休眠不回话」的概念，超时就当读不到。
fn timeouts() -> CommTimeouts {
    CommTimeouts {
        read_interval_timeout: 50,
        read_total_timeout_multiplier: 0,
        read_total_timeout_constant: 1200,
        write_total_timeout_multiplier: 0,
        write_total_timeout_constant: 1200,
    }
}

/// 打开一个串口设备接口并配好 9600 8N1；失败返回 `None`。
fn open_serial(path: &str) -> Option<HANDLE> {
    let wide: Vec<u16> = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `wide` 是 NUL 结尾的宽串且在整个调用期间存活；安全属性参数文档上可选（NULL）。
    // 串口必须独占（share = 0），否则别的进程占着就开不了。
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ.0 | GENERIC_WRITE.0,
            0,
            core::ptr::null(),
            OPEN_EXISTING.0,
            0,
            HANDLE(core::ptr::null_mut()),
        )
    };
    if handle.is_invalid() {
        return None;
    }
    let dcb = dcb_9600_8n1();
    let limits = timeouts();
    // SAFETY: `handle` 刚成功打开，`dcb` / `limits` 是完整的按值结构体指针。
    let configured =
        unsafe { SetCommState(handle, &dcb) != 0 && SetCommTimeouts(handle, &limits) != 0 };
    if !configured {
        // SAFETY: `handle` 有效且只在这里关闭一次。
        unsafe { CloseHandle(handle) };
        return None;
    }
    Some(handle)
}

/// 发查询帧、读一帧；`None` 表示没读到或帧不合法。
fn query(path: &str, protocol: SerialProtocol) -> Option<(u8, bool)> {
    let handle = open_serial(path)?;
    if protocol.needs_dtr() {
        // SAFETY: `handle` 已成功打开；`SET_DTR` 是文档化的 kernel32 操作码。
        if unsafe { EscapeCommFunction(handle, SET_DTR) } == 0 {
            // SAFETY: `handle` 有效且只在这里关闭一次。
            unsafe { CloseHandle(handle) };
            return None;
        }
    }
    let len = protocol.frame_len();
    let mut frame = vec![0u8; len];
    match protocol {
        SerialProtocol::Atk => frame[..QUERY_BATTERY.len()].copy_from_slice(&QUERY_BATTERY),
        SerialProtocol::Kraken => frame.copy_from_slice(&KRAKEN_QUERY),
    }

    let mut written = 0u32;
    // SAFETY: `handle` 有效，`frame` 是按协议长度分配的可读缓冲。
    let ok = unsafe { WriteFile(handle, Some(&frame[..]), Some(&mut written), None) };
    if ok.is_err() || written as usize != len {
        // SAFETY: `handle` 有效且只在这里关闭一次。
        unsafe { CloseHandle(handle) };
        return None;
    }

    // Kraken 的 HCI 事件比查询帧长，缓冲取两者最大值。
    let mut reply = [0u8; 64];
    let mut read = 0u32;
    // SAFETY: `handle` 有效，`reply` 是 64 字节可写缓冲；超时由 COMMTIMEOUTS 兜底。
    let ok = unsafe { ReadFile(handle, Some(&mut reply[..]), Some(&mut read), None) };
    // SAFETY: `handle` 有效且只在这里关闭一次。
    unsafe { CloseHandle(handle) };
    if ok.is_err() || (read as usize) < 2 {
        return None;
    }
    let reply = &reply[..read as usize];
    match protocol {
        SerialProtocol::Atk => parse_level(reply),
        SerialProtocol::Kraken => parse_kraken_reply(reply),
    }
}

/// 当前在场且读到电量的串口设备。
pub fn read_all() -> Vec<SerialDevice> {
    let mut out = Vec::new();
    for path in enum_interface_paths(&COMPORT_INTERFACE_GUID) {
        let Some((vid, pid)) = ids_of(&path) else {
            continue;
        };
        let Some((_, _, label)) = KNOWN.iter().find(|(v, p, _)| *v == vid && *p == pid) else {
            continue;
        };
        let Some(protocol) = SerialProtocol::for_ids(&vid, &pid) else {
            continue;
        };
        let Some((level, charging)) = query(&path, protocol) else {
            continue;
        };
        out.push(SerialDevice {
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
    use super::{
        KRAKEN_EVENT_PREFIX, KRAKEN_QUERY, PROFILE_ID, SerialProtocol, ids_of, parse_kraken_reply,
        parse_level,
    };

    #[test]
    fn profile_id_matches_the_core_constant_contract() {
        assert_eq!(PROFILE_ID, "serial");
    }

    #[test]
    fn ids_of_parses_usb_interface_paths() {
        assert_eq!(
            ids_of(r"\\?\usb#vid_373b&pid_11cb#5&2f3a1b#{86e0d1e0-8089-11d0-9ce4-08003e301f73}"),
            Some(("373B".to_string(), "11CB".to_string()))
        );
        // 大小写不敏感。
        assert_eq!(
            ids_of(r"\\?\USB#VID_1532&PID_052C#abc"),
            Some(("1532".to_string(), "052C".to_string()))
        );
        // 没有 vid_/pid_ 的路径（如根集线器）返回 None。
        assert_eq!(ids_of(r"\\?\pci#ven_8086&dev_1234#0"), None);
    }

    #[test]
    fn serial_protocols_select_frame_length_and_dtr() {
        assert_eq!(SerialProtocol::for_ids("373B", "11CB"), Some(SerialProtocol::Atk));
        assert_eq!(SerialProtocol::for_ids("1532", "052C"), Some(SerialProtocol::Kraken));
        assert_eq!(SerialProtocol::for_ids("1532", "0000"), None);
        assert_eq!(SerialProtocol::Atk.frame_len(), 64);
        assert_eq!(SerialProtocol::Kraken.frame_len(), 28);
        assert!(!SerialProtocol::Atk.needs_dtr());
        assert!(SerialProtocol::Kraken.needs_dtr());
    }

    #[test]
    fn kraken_read_only_query_and_reply_parse() {
        assert_eq!(KRAKEN_QUERY.len(), 28);
        assert_eq!(&KRAKEN_QUERY[..7], &[0x01, 0xF3, 0xFF, 0x18, 0x02, 0x20, 0x24]);
        assert!(KRAKEN_QUERY[7..].iter().all(|byte| *byte == 0));

        let reply = [
            0x04, 0x0E, 0x1C, 0x01, 0xF3, 0xFF, 0x00, 0x02, 0x20, 0x24, 0x01, 0x0E, 0xB6, 0x1E,
        ];
        assert_eq!(parse_kraken_reply(&reply), Some((30, false)));
        let mut charging = reply;
        charging[10] = 0x05;
        assert_eq!(parse_kraken_reply(&charging), Some((30, true)));
        // Windows 可能把 HCI 事件首字节分两次交付，扫描前缀而不是固定偏移。
        let mut split = vec![0xFF, 0x01];
        split.extend_from_slice(&reply);
        assert_eq!(parse_kraken_reply(&split), Some((30, false)));
        // 链路事件、短帧、错误 opcode 和越界档位都不算电量。
        assert_eq!(parse_kraken_reply(&[0x04, 0xFF, 0x01, 0xE8]), None);
        assert_eq!(parse_kraken_reply(&reply[..KRAKEN_EVENT_PREFIX.len() + 1]), None);
        let mut wrong = reply;
        wrong[5] = 0xF2;
        assert_eq!(parse_kraken_reply(&wrong), None);
        let mut bad_level = reply;
        bad_level[13] = 101;
        assert_eq!(parse_kraken_reply(&bad_level), None);
    }

    #[test]
    fn parse_level_splits_percent_and_charging_bit() {
        // 0x4B = 75%，未充电。
        assert_eq!(parse_level(&[0x02, 0x4B, 0x00]), Some((75, false)));
        // 0xCB = 75% + bit7 → 充电中。
        assert_eq!(parse_level(&[0x02, 0xCB, 0x00]), Some((75, true)));
        // 100% 边界。
        assert_eq!(parse_level(&[0x02, 0x64]), Some((100, false)));
        // 低 7 位超过 100（串口噪声帧）不算有效读数。
        assert_eq!(parse_level(&[0x02, 0x7F]), None);
        // 帧太短。
        assert_eq!(parse_level(&[0x02]), None);
        assert_eq!(parse_level(&[]), None);
    }
}
