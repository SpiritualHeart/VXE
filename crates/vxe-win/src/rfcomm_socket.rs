/// RFCOMM socket 层：`AF_BTH` + `SOCK_STREAM` + `BTHPROTO_RFCOMM`。
///
/// `windows` 0.62 的 `Win32::Networking::WinSock` 只暴露了名字解析类函数，
/// 没有 `socket` / `connect` / `send` / `recv` / `closesocket`，所以按 ws2_32 的
/// 公开 ABI 自行声明；`SOCKADDR_BTH`、`AF_BTH`、`BTHPROTO_RFCOMM` 用 crate 提供的。
///
/// 通道号由 [`super::rfcomm_sdp`] 查出来再传进来，不能写死 1。
use std::time::Duration;

use windows::Win32::Devices::Bluetooth::{AF_BTH, BTHPROTO_RFCOMM, SOCKADDR_BTH};
use windows::core::GUID;

/// SPP 服务 UUID `00001101-0000-1000-8000-00805F9B34FB`。
pub const SPP_SERVICE_UUID: GUID = GUID::from_u128(0x00001101_0000_1000_8000_00805F9B34FB);

/// `SOCKET` 在 WinSock 里是 `UINT_PTR`。
type Socket = usize;
const INVALID_SOCKET: Socket = usize::MAX;
/// `SOL_SOCKET`
const SOL_SOCKET: i32 = 0xFFFF;
/// `SO_RCVTIMEO`
const SO_RCVTIMEO: i32 = 0x1006;
/// `SO_SNDTIMEO`
const SO_SNDTIMEO: i32 = 0x1005;
/// `SOCK_STREAM`
const SOCK_STREAM: i32 = 1;
/// `WSAStartup` 需要的版本 2.2。
const WINSOCK_VERSION: u16 = 0x0202;

// SAFETY: 声明与 ws2_32 的文档化 ABI 一致（`system` 调用约定、`SOCKET` 是
// `UINT_PTR`、所有指针参数都指向调用方存活的缓冲）。
#[link(name = "ws2_32")]
unsafe extern "system" {
    fn WSAStartup(version: u16, data: *mut u8) -> i32;
    fn socket(af: i32, ty: i32, protocol: i32) -> Socket;
    fn connect(s: Socket, name: *const u8, namelen: i32) -> i32;
    fn send(s: Socket, buf: *const u8, len: i32, flags: i32) -> i32;
    fn recv(s: Socket, buf: *mut u8, len: i32, flags: i32) -> i32;
    fn setsockopt(s: Socket, level: i32, optname: i32, optval: *const u8, optlen: i32) -> i32;
    fn closesocket(s: Socket) -> i32;
}

/// 已连上的 RFCOMM 连接；Drop 时关掉 socket。
pub struct RfcommSocket {
    socket: Socket,
}

impl Drop for RfcommSocket {
    fn drop(&mut self) {
        // SAFETY: `self.socket` 由 `connect_rfcomm` 成功创建且只在这里关闭一次。
        unsafe { closesocket(self.socket) };
    }
}

/// Winsock 只需初始化一次；重复调用是幂等的。
pub(crate) fn ensure_winsock() {
    static STARTED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    STARTED.get_or_init(|| {
        // `WSADATA` 在 x64 上是 408 字节；给足余量，避免手写它的字段布局。
        let mut data = [0u8; 512];
        // SAFETY: `data` 是 512 字节可写缓冲，足够容纳 `WSADATA`。
        unsafe { WSAStartup(WINSOCK_VERSION, data.as_mut_ptr()) };
    });
}

/// 构造 `SOCKADDR_BTH`。
///
/// `port` 传 `0` 表示「让系统用 `serviceClassId` 去 SDP 查通道」，
/// 这是 WinSock 的既有行为——但 Windows 上的实际支持不一致，
/// 稳妥做法仍是先自己查到通道号再传具体值。
fn sockaddr_bth(bt_addr: u64, port: u32) -> SOCKADDR_BTH {
    SOCKADDR_BTH {
        addressFamily: AF_BTH,
        btAddr: bt_addr,
        serviceClassId: SPP_SERVICE_UUID,
        port,
    }
}

/// 连到设备的 RFCOMM 通道；失败返回 `None`。
///
/// `port` 必须是 SDP 查到的通道号。
pub fn connect_rfcomm(bt_addr: u64, port: u32, timeout: Duration) -> Option<RfcommSocket> {
    ensure_winsock();
    // SAFETY: 参数是文档化的常量组合；返回值按 `INVALID_SOCKET` 判失败。
    let socket = unsafe { socket(i32::from(AF_BTH), SOCK_STREAM, BTHPROTO_RFCOMM as i32) };
    if socket == INVALID_SOCKET {
        return None;
    }

    // 收发都设超时：RFCOMM 没有「设备休眠不回话」的概念，超时就当读不到。
    let millis = timeout.as_millis().min(i32::MAX as u128) as i32;
    // SAFETY: `millis` 是有效的 `i32` 值，`setsockopt` 按 `int` 长度读取。
    unsafe {
        setsockopt(
            socket,
            SOL_SOCKET,
            SO_RCVTIMEO,
            (&millis as *const i32).cast(),
            std::mem::size_of::<i32>() as i32,
        );
        setsockopt(
            socket,
            SOL_SOCKET,
            SO_SNDTIMEO,
            (&millis as *const i32).cast(),
            std::mem::size_of::<i32>() as i32,
        );
    }

    let addr = sockaddr_bth(bt_addr, port);
    // SAFETY: `addr` 是完整的 `SOCKADDR_BTH`，长度按其大小传入。
    let rc = unsafe {
        connect(
            socket,
            (&addr as *const SOCKADDR_BTH).cast(),
            std::mem::size_of::<SOCKADDR_BTH>() as i32,
        )
    };
    if rc != 0 {
        // SAFETY: `socket` 有效且只在这里关闭一次。
        unsafe { closesocket(socket) };
        return None;
    }
    Some(RfcommSocket { socket })
}

/// RFCOMM 读写接口；连接流程通过它测试，不依赖真实蓝牙适配器。
pub(crate) trait RfcommIo {
    fn send_frame(&self, frame: &[u8]) -> Option<()>;
    fn recv_frame(&self, buffer: &mut [u8]) -> Option<usize>;
}

impl RfcommIo for RfcommSocket {
    fn send_frame(&self, frame: &[u8]) -> Option<()> {
        RfcommSocket::send_frame(self, frame)
    }

    fn recv_frame(&self, buffer: &mut [u8]) -> Option<usize> {
        RfcommSocket::recv_frame(self, buffer)
    }
}

impl RfcommSocket {
    /// 发一帧；`None` 表示发送失败或没发完。
    pub fn send_frame(&self, frame: &[u8]) -> Option<()> {
        // SAFETY: `frame` 是调用方存活的只读缓冲，长度按 `frame.len()` 传入。
        let sent = unsafe { send(self.socket, frame.as_ptr(), frame.len() as i32, 0) };
        (sent >= 0 && sent as usize == frame.len()).then_some(())
    }

    /// 读一帧到 `buffer`；返回实际读到的字节数，`None` 表示超时或出错。
    pub fn recv_frame(&self, buffer: &mut [u8]) -> Option<usize> {
        // SAFETY: `buffer` 是调用方存活的可写缓冲，长度按 `buffer.len()` 传入。
        let got = unsafe { recv(self.socket, buffer.as_mut_ptr(), buffer.len() as i32, 0) };
        if got <= 0 {
            return None;
        }
        Some(got as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::{AF_BTH, SPP_SERVICE_UUID, sockaddr_bth};

    #[test]
    fn sockaddr_bth_carries_address_family_and_spp_uuid() {
        let addr = sockaddr_bth(0xAABBCCDDEEFF, 7);
        // SOCKADDR_BTH 是 packed 结构，不能直接取字段引用，先拷到局部变量。
        let family = addr.addressFamily;
        let bt_addr = addr.btAddr;
        let port = addr.port;
        let service_guid = addr.serviceClassId;
        let service = service_guid.to_u128();
        assert_eq!(family, AF_BTH);
        assert_eq!(bt_addr, 0xAABBCCDDEEFF);
        assert_eq!(port, 7);
        // SPP 标准 UUID 00001101-0000-1000-8000-00805F9B34FB。
        assert_eq!(
            SPP_SERVICE_UUID.to_u128(),
            0x00001101_0000_1000_8000_00805F9B34FB
        );
        assert_eq!(service, SPP_SERVICE_UUID.to_u128());
    }

    #[test]
    fn af_bth_is_the_documented_value() {
        // AF_BTH = 32，RFCOMM 协议号 = 3。
        assert_eq!(AF_BTH, 32);
        assert_eq!(windows::Win32::Devices::Bluetooth::BTHPROTO_RFCOMM, 3);
    }
}
