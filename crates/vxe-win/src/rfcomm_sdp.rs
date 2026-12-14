//! SDP 通道发现：查出设备实际开放的 RFCOMM 通道号。
//!
//! Windows 不给「SPP 落在哪个通道」的现成答案，通道号必须查 SDP。做法是
//! `WSALookupServiceBeginW` + `NS_BTH` + SPP 服务类 UUID，再从每条结果的
//! `CSADDR_INFO::RemoteAddr` 里读 `SOCKADDR_BTH` 的 `btAddr` 与 `port`。
//!
//! 查不到就不连——写死通道 1 在多服务设备上会连到别的协议上去。

use windows::Win32::Devices::Bluetooth::{AF_BTH, NS_BTH, SOCKADDR_BTH};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Networking::WinSock::{
    LUP_FLUSHCACHE, LUP_RETURN_ADDR, LUP_RETURN_NAME, WSA_E_NO_MORE, WSAEFAULT, WSAGetLastError,
    WSALookupServiceBeginW, WSALookupServiceEnd, WSALookupServiceNextW, WSAQUERYSETW,
};
use windows::core::{GUID, PWSTR};

use super::rfcomm_socket::{SPP_SERVICE_UUID, ensure_winsock};

/// 结果缓冲的起步字节数；`WSAEFAULT` 说明不够，翻倍重试。
const BUFFER_START: usize = 4096;
/// 缓冲翻倍次数上限。
const BUFFER_ATTEMPTS: usize = 5;
/// 单次查询最多收多少条结果，防止异常设备把循环拖成无限。
const MAX_RESULTS: usize = 64;

/// SDP 查到的服务类型；同一设备可以同时开放多种服务。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceKind {
    Spp,
    Nothing,
    SonyV1,
    SonyV2,
}

/// 一个开放了 RFCOMM 的通道。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdpChannel {
    /// 蓝牙地址（小端数值形式）。
    pub bt_addr: u64,
    /// RFCOMM 通道号（1–30）。
    pub port: u32,
    /// SDP 记录里的服务实例名；常是设备名，也可能是别的。
    pub name: String,
    /// 查到该通道的服务类型。
    pub kind: ServiceKind,
}

/// 查所有已配对设备上开放 SPP 的通道。
///
/// 只收 `port != 0` 的记录：通道 0 是「让系统自己去查」的占位值，不是真实通道。
pub fn find_channels(service_class: GUID, kind: ServiceKind) -> Vec<SdpChannel> {
    ensure_winsock();

    let mut service = service_class;
    let query = WSAQUERYSETW {
        dwSize: std::mem::size_of::<WSAQUERYSETW>() as u32,
        lpServiceClassId: &mut service,
        dwNameSpace: NS_BTH,
        ..Default::default()
    };
    // `LUP_FLUSHCACHE` 强制重新查 SDP：缓存里的通道号可能已经过期。
    let flags = LUP_RETURN_ADDR | LUP_RETURN_NAME | LUP_FLUSHCACHE;

    let mut lookup = HANDLE::default();
    // SAFETY: `query` 与 `service` 在调用期间存活，`lookup` 是可写输出参数。
    let rc = unsafe { WSALookupServiceBeginW(&query, flags, &mut lookup) };
    if rc != 0 {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut cap = BUFFER_START;
    let mut growth = 0;
    while out.len() < MAX_RESULTS {
        // 结果缓冲要按指针宽度对齐，用 u64 数组比 u8 数组稳。
        let mut buffer = vec![0u64; cap / 8];
        let mut length = (buffer.len() * 8) as u32;
        let result = buffer.as_mut_ptr().cast::<WSAQUERYSETW>();
        // SAFETY: `buffer` 是 `length` 字节的可写且对齐的缓冲，`result` 指向其首地址。
        let rc = unsafe { WSALookupServiceNextW(lookup, flags, &mut length, Some(result)) };
        if rc != 0 {
            // SAFETY: `WSAGetLastError` 无前置条件。
            let error = unsafe { WSAGetLastError() };
            if error == WSAEFAULT && growth < BUFFER_ATTEMPTS {
                cap *= 2;
                growth += 1;
                continue;
            }
            // `WSA_E_NO_MORE` 是正常收尾，其他错误同样没有可读的结果。
            debug_assert!(error == WSA_E_NO_MORE || error.0 != 0);
            break;
        }
        // SAFETY: `result` 指向 API 已填好的 `WSAQUERYSETW`，其内部指针在 `buffer`
        // 生命周期内有效，且 `buffer` 在本轮循环结束前不会被释放。
        out.extend(unsafe { channels_of(&*result, kind) });
    }

    // SAFETY: `lookup` 由 `WSALookupServiceBeginW` 成功创建，只在这里结束一次。
    unsafe { WSALookupServiceEnd(lookup) };
    out
}

/// 查所有已配对设备上开放标准 SPP 的通道。
pub fn find_spp_channels() -> Vec<SdpChannel> {
    find_channels(SPP_SERVICE_UUID, ServiceKind::Spp)
}

/// 从一条查询结果里取出所有 RFCOMM 通道。
///
/// # Safety
///
/// `query` 必须指向 `WSALookupServiceNextW` 刚填好的结果，且它引用的缓冲仍然存活。
unsafe fn channels_of(query: &WSAQUERYSETW, kind: ServiceKind) -> Vec<SdpChannel> {
    let count = query.dwNumberOfCsAddrs as usize;
    if count == 0 || query.lpcsaBuffer.is_null() {
        return Vec::new();
    }
    let name = unsafe { wide_text(query.lpszServiceInstanceName) };
    // SAFETY: `lpcsaBuffer` 非空且 API 保证有 `count` 项可读。
    let infos = unsafe { std::slice::from_raw_parts(query.lpcsaBuffer, count) };

    let mut out = Vec::new();
    for info in infos {
        let addr = info.RemoteAddr;
        if addr.lpSockaddr.is_null() {
            continue;
        }
        if (addr.iSockaddrLength as usize) < std::mem::size_of::<SOCKADDR_BTH>() {
            continue;
        }
        // SAFETY: 长度已确认足够；`SOCKADDR_BTH` 是 packed 结构，按未对齐读。
        let sockaddr = unsafe { std::ptr::read_unaligned(addr.lpSockaddr.cast::<SOCKADDR_BTH>()) };
        // 拷到局部变量再比，packed 结构不能直接取引用。
        let family = sockaddr.addressFamily;
        let bt_addr = sockaddr.btAddr;
        let port = sockaddr.port;
        if family != AF_BTH || port == 0 {
            continue;
        }
        out.push(SdpChannel {
            bt_addr,
            port,
            name: name.clone(),
            kind,
        });
    }
    out
}

/// 读 NUL 结尾的宽字符串；空指针返回空串。
///
/// # Safety
///
/// `text` 必须为空或指向 NUL 结尾的有效宽字符串。
unsafe fn wide_text(text: PWSTR) -> String {
    if text.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    // SAFETY: 调用方保证字符串以 NUL 结尾。
    while unsafe { *text.0.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: `len` 个码元都在同一个字符串内。
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text.0, len) })
}

/// 每个蓝牙地址只留通道号最小的那条。
///
/// 一台设备可能同时公布多个 SPP 记录；重复去连同一台设备既慢又没必要。
pub fn pick_channels(channels: &[SdpChannel]) -> Vec<SdpChannel> {
    let mut out: Vec<SdpChannel> = Vec::new();
    for channel in channels {
        match out
            .iter_mut()
            .find(|known| known.bt_addr == channel.bt_addr && known.kind == channel.kind)
        {
            Some(known) => {
                if channel.port < known.port {
                    known.port = channel.port;
                }
            }
            None => out.push(channel.clone()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{SdpChannel, ServiceKind, pick_channels};

    fn channel(bt_addr: u64, port: u32, name: &str) -> SdpChannel {
        channel_for(bt_addr, port, name, ServiceKind::Spp)
    }

    fn channel_for(bt_addr: u64, port: u32, name: &str, kind: ServiceKind) -> SdpChannel {
        SdpChannel {
            bt_addr,
            port,
            name: name.to_string(),
            kind,
        }
    }

    #[test]
    fn keeps_one_channel_per_address() {
        let picked = pick_channels(&[
            channel(0xAABBCCDDEEFF, 3, "Buds"),
            channel(0x112233445566, 1, "Other"),
            channel(0xAABBCCDDEEFF, 2, "Buds"),
        ]);
        assert_eq!(picked.len(), 2);
        // 同一地址取通道号最小的那个。
        let buds = picked
            .iter()
            .find(|item| item.bt_addr == 0xAABBCCDDEEFF)
            .expect("应保留 Buds");
        assert_eq!(buds.port, 2);
        assert_eq!(buds.name, "Buds");
    }

    #[test]
    fn keeps_distinct_services_on_the_same_address() {
        let picked = pick_channels(&[
            channel_for(1, 3, "earbuds", ServiceKind::Spp),
            channel_for(1, 15, "Nothing", ServiceKind::Nothing),
            channel_for(1, 9, "Sony", ServiceKind::SonyV1),
        ]);
        let kinds: Vec<ServiceKind> = picked.iter().map(|item| item.kind).collect();
        assert_eq!(
            kinds,
            vec![ServiceKind::Spp, ServiceKind::Nothing, ServiceKind::SonyV1]
        );
    }

    #[test]
    fn keeps_input_order_across_addresses() {
        let picked = pick_channels(&[channel(2, 5, "b"), channel(1, 9, "a"), channel(2, 1, "b")]);
        let order: Vec<u64> = picked.iter().map(|item| item.bt_addr).collect();
        assert_eq!(order, vec![2, 1]);
        assert_eq!(picked[0].port, 1);
    }

    #[test]
    fn empty_input_gives_empty_output() {
        assert!(pick_channels(&[]).is_empty());
    }
}
