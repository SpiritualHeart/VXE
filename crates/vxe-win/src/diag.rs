//! 默认关闭的设备诊断采集器：只在触发测试的采集线程上生效，记录实际 HID
//! 请求/回包、打开失败与解析拒绝原因，并负责日志默认脱敏。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IoStatus {
    Progress,
    Ok,
    Error(u32),
    TimedOut,
    Cancelled,
}

impl IoStatus {
    pub fn text(&self) -> String {
        match self {
            IoStatus::Progress => "进行中".to_string(),
            IoStatus::Ok => "成功".to_string(),
            IoStatus::Error(code) => format!("失败（错误 0x{code:08X}）"),
            IoStatus::TimedOut => "超时".to_string(),
            IoStatus::Cancelled => "已取消".to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum DiagEvent {
    Open {
        path: String,
        access: &'static str,
        overlapped: bool,
        ok: bool,
        error: Option<u32>,
    },
    Write {
        path: String,
        bytes: Vec<u8>,
        transferred: usize,
        expected: usize,
        status: IoStatus,
    },
    Read {
        path: String,
        bytes: Vec<u8>,
        transferred: usize,
        expected: usize,
        status: IoStatus,
    },
    OutputReportWrite {
        path: String,
        bytes: Vec<u8>,
        ok: bool,
        error: Option<u32>,
    },
    FeatureWrite {
        path: String,
        bytes: Vec<u8>,
        ok: bool,
        error: Option<u32>,
    },
    FeatureRead {
        path: String,
        report_id: u8,
        bytes: Vec<u8>,
        ok: bool,
        error: Option<u32>,
        requested: usize,
    },
    InputReportRead {
        path: String,
        report_id: u8,
        bytes: Vec<u8>,
        ok: bool,
        error: Option<u32>,
        requested: usize,
    },
    ParseReject {
        profile: String,
        reason: String,
    },
}

pub type Sink = Rc<dyn Fn(DiagEvent)>;

/// 系统通道单次只读查询结果；不伪造收发帧。
#[derive(Clone, Debug)]
pub enum TargetProbe {
    /// 通道枚举不到目标（离线/仅配置记录/缓存未命中）。
    Offline { detail: String },
    /// 目标在场，通道 API 返回成功值、无有效读数或错误说明。
    Present {
        result: Result<Option<(u8, bool)>, String>,
        detail: String,
    },
}

impl TargetProbe {
    pub fn offline(detail: impl Into<String>) -> Self {
        Self::Offline {
            detail: detail.into(),
        }
    }

    pub fn present(
        result: Result<Option<(u8, bool)>, String>,
        detail: impl Into<String>,
    ) -> Self {
        Self::Present {
            result,
            detail: detail.into(),
        }
    }
}

struct State {
    sink: Sink,
    allowed: Vec<String>,
    handles: HashMap<isize, String>,
    deadline: Instant,
    cancel: Arc<AtomicBool>,
}

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static QUIET: Cell<u32> = const { Cell::new(0) };
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn recording() -> bool {
    ACTIVE.with(Cell::get) && QUIET.with(|quiet| quiet.get() == 0)
}

pub fn enabled() -> bool {
    recording()
}

pub struct DiagGuard;

impl Drop for DiagGuard {
    fn drop(&mut self) {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            if let Some(mut state) = state.take() {
                state.handles.clear();
            }
        });
        QUIET.with(|quiet| quiet.set(0));
        ACTIVE.with(|active| active.set(false));
    }
}

/// 只在当前线程启用采集；不触发测试时所有钩子直接走空路径。
pub fn activate(
    sink: Sink,
    allowed_paths: Vec<String>,
    deadline: Instant,
    cancel: Arc<AtomicBool>,
) -> DiagGuard {
    STATE.with(|state| {
        *state.borrow_mut() = Some(State {
            sink,
            allowed: allowed_paths,
            handles: HashMap::new(),
            deadline,
            cancel,
        });
    });
    QUIET.with(|quiet| quiet.set(0));
    ACTIVE.with(|active| active.set(true));
    DiagGuard
}

pub struct QuietGuard(u32);

impl Drop for QuietGuard {
    fn drop(&mut self) {
        if self.0 != u32::MAX {
            QUIET.with(|quiet| quiet.set(self.0));
        }
    }
}

/// 枚举接口时静默（读描述符/字符串不算一次诊断收发）。
pub(crate) fn quiet() -> QuietGuard {
    if !ACTIVE.with(Cell::get) {
        return QuietGuard(u32::MAX);
    }
    let previous = QUIET.with(|quiet| {
        let previous = quiet.get();
        quiet.set(previous.saturating_add(1));
        previous
    });
    QuietGuard(previous)
}

pub fn should_abort() -> bool {
    if !ACTIVE.with(Cell::get) {
        return false;
    }
    STATE.with(|state| {
        let state = state.borrow();
        let Some(state) = state.as_ref() else {
            return false;
        };
        state.cancel.load(Ordering::Relaxed) || Instant::now() >= state.deadline
    })
}

pub fn cancelled() -> bool {
    if !ACTIVE.with(Cell::get) {
        return false;
    }
    STATE.with(|state| {
        state
            .borrow()
            .as_ref()
            .is_some_and(|state| state.cancel.load(Ordering::Relaxed))
    })
}

/// 当前线程诊断预算的剩余毫秒（未启用 = `None`，已到期 = `Some(0)`）。
pub fn remaining_ms() -> Option<u32> {
    if !ACTIVE.with(Cell::get) {
        return None;
    }
    STATE.with(|state| {
        let state = state.borrow();
        let state = state.as_ref()?;
        if state.cancel.load(Ordering::Relaxed) {
            return Some(0);
        }
        let remaining = state.deadline.saturating_duration_since(Instant::now());
        Some(remaining.as_millis().min(u128::from(u32::MAX)) as u32)
    })
}

/// 调整当前诊断线程的局部截止时刻（用于单轮/单次探测预算）。
pub fn set_deadline(deadline: Instant) {
    if !ACTIVE.with(Cell::get) {
        return;
    }
    STATE.with(|state| {
        if let Some(state) = state.borrow_mut().as_mut() {
            state.deadline = deadline;
        }
    });
}

fn emit(event: DiagEvent) {
    let sink = STATE.with(|state| state.borrow().as_ref().map(|state| state.sink.clone()));
    if let Some(sink) = sink {
        sink(event);
    }
}

fn handle_path(handle: isize) -> Option<String> {
    STATE.with(|state| {
        state
            .borrow()
            .as_ref()
            .and_then(|state| state.handles.get(&handle).cloned())
    })
}

fn allowed(path: &str) -> bool {
    STATE.with(|state| {
        state.borrow().as_ref().is_some_and(|state| {
            state
                .allowed
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(path))
        })
    })
}

/// `CreateFileW` 结果钩子。
pub fn opened(path: &str, handle: isize, ok: bool, access: &'static str, overlapped: bool, error: Option<u32>) {
    if !recording() {
        return;
    }
    if !allowed(path) {
        return;
    }
    if ok {
        STATE.with(|state| {
            if let Some(state) = state.borrow_mut().as_mut() {
                state.handles.insert(handle, path.to_string());
            }
        });
    }
    emit(DiagEvent::Open {
        path: mask_path(path),
        access,
        overlapped,
        ok,
        error,
    });
}

pub fn handle_closed(handle: isize) {
    if !ACTIVE.with(Cell::get) {
        return;
    }
    STATE.with(|state| {
        if let Some(state) = state.borrow_mut().as_mut() {
            state.handles.remove(&handle);
        }
    });
}

/// `io_once` 的写结果钩子；非目标句柄直接忽略。
pub fn record_write(handle: isize, bytes: &[u8], transferred: usize, expected: usize, status: &IoStatus) {
    if !recording() {
        return;
    }
    let Some(path) = handle_path(handle) else {
        return;
    };
    emit(DiagEvent::Write {
        path: mask_path(&path),
        bytes: bytes.to_vec(),
        transferred,
        expected,
        status: status.clone(),
    });
}

/// `io_once` 的读结果钩子；回包（含被拒帧）都原样记录。
pub fn record_read(handle: isize, bytes: &[u8], transferred: usize, expected: usize, status: &IoStatus) {
    if !recording() {
        return;
    }
    let Some(path) = handle_path(handle) else {
        return;
    };
    emit(DiagEvent::Read {
        path: mask_path(&path),
        bytes: bytes.to_vec(),
        transferred,
        expected,
        status: status.clone(),
    });
}

pub(crate) fn record_output_report(handle: isize, bytes: &[u8], ok: bool, error: Option<u32>) {
    if !recording() {
        return;
    }
    let Some(path) = handle_path(handle) else {
        return;
    };
    emit(DiagEvent::OutputReportWrite {
        path: mask_path(&path),
        bytes: bytes.to_vec(),
        ok,
        error,
    });
}

pub(crate) fn record_feature_write(handle: isize, bytes: &[u8], ok: bool, error: Option<u32>) {
    if !recording() {
        return;
    }
    let Some(path) = handle_path(handle) else {
        return;
    };
    emit(DiagEvent::FeatureWrite {
        path: mask_path(&path),
        bytes: bytes.to_vec(),
        ok,
        error,
    });
}

pub(crate) fn record_feature_read(
    handle: isize,
    report_id: u8,
    requested: usize,
    bytes: &[u8],
    ok: bool,
    error: Option<u32>,
) {
    if !recording() {
        return;
    }
    let Some(path) = handle_path(handle) else {
        return;
    };
    emit(DiagEvent::FeatureRead {
        path: mask_path(&path),
        report_id,
        bytes: bytes.to_vec(),
        ok,
        error,
        requested,
    });
}

pub(crate) fn record_input_report_read(
    handle: isize,
    report_id: u8,
    requested: usize,
    bytes: &[u8],
    ok: bool,
    error: Option<u32>,
) {
    if !recording() {
        return;
    }
    let Some(path) = handle_path(handle) else {
        return;
    };
    emit(DiagEvent::InputReportRead {
        path: mask_path(&path),
        report_id,
        bytes: bytes.to_vec(),
        ok,
        error,
        requested,
    });
}

pub(crate) fn parse_reject(profile: &str, reason: &str) {
    if !recording() {
        return;
    }
    emit(DiagEvent::ParseReject {
        profile: profile.to_string(),
        reason: reason.to_string(),
    });
}

// ---------------------------------------------------------------------------
// Default redaction
// ---------------------------------------------------------------------------

fn mask_token(token: &str) -> String {
    if token.chars().count() <= 2 {
        return "**".to_string();
    }
    let head: String = token.chars().take(2).collect();
    format!("{head}****")
}

/// 实例标识掩码：`7&2f1a9b3c&0&0000` → `7&2f1a****&0&0000`。
pub fn mask_instance(instance: &str) -> String {
    let trimmed = instance.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let parts: Vec<&str> = trimmed.split('&').collect();
    if parts.len() >= 2 && parts[0].chars().all(|c| c.is_ascii_hexdigit()) {
        let second = parts[1];
        let head: String = second.chars().take(4).collect();
        let masked_second = if second.chars().count() > 4 {
            format!("{head}****")
        } else {
            "****".to_string()
        };
        let mut out = format!("{}&{}", parts[0], masked_second);
        for part in &parts[2..] {
            out.push('&');
            out.push_str(part);
        }
        return out;
    }
    if trimmed.contains(':') || trimmed.contains('-') {
        return mask_colon_addr(trimmed);
    }
    if trimmed.len() > 4 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        let head = &trimmed[..4];
        let tail = &trimmed[trimmed.len() - 2..];
        return format!("{head}****{tail}");
    }
    mask_token(trimmed)
}

fn mask_colon_addr(addr: &str) -> String {
    let sep = if addr.contains('-') { '-' } else { ':' };
    let parts: Vec<&str> = addr.split(sep).filter(|p| !p.is_empty()).collect();
    match parts.len() {
        0 => "****".to_string(),
        1 => mask_token(parts[0]),
        2 => format!("{}****", parts[0]),
        3..=5 => {
            let mut out = Vec::with_capacity(parts.len());
            out.push(parts[0].to_string());
            out.push("****".to_string());
            out.push(parts[parts.len() - 1].to_string());
            out.join(&sep.to_string())
        }
        _ => {
            let mut out = Vec::with_capacity(parts.len());
            out.push(parts[0].to_string());
            out.push(parts[1].to_string());
            for _ in 2..parts.len() - 1 {
                out.push("**".to_string());
            }
            out.push(parts[parts.len() - 1].to_string());
            out.join(&sep.to_string())
        }
    }
}

/// 蓝牙地址默认脱敏，不写原地址。
pub fn mask_bt_addr(addr: &str) -> String {
    let trimmed = addr.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.contains(':') || trimmed.contains('-') {
        return mask_colon_addr(trimmed);
    }
    if trimmed.len() > 6 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        let head = &trimmed[..4];
        let tail = &trimmed[trimmed.len() - 2..];
        return format!("{head}****{tail}");
    }
    mask_token(trimmed)
}

/// HID/串口接口路径脱敏：只保留 VID/PID/接口/集合与掩码实例，去掉完整路径和 GUID。
pub fn mask_path(path: &str) -> String {
    let trimmed = path.trim().trim_start_matches(r"\\?\");
    let mut parts = trimmed.split('#');
    let bus = parts.next().unwrap_or("").trim();
    let Some(branch) = parts.next() else {
        return mask_token(trimmed);
    };
    let instance = parts.next().unwrap_or("");
    let bus_label = {
        let lower = bus.to_ascii_lowercase();
        if lower.starts_with("hid") {
            "HID".to_string()
        } else if lower.starts_with("usb") {
            "USB".to_string()
        } else if lower.starts_with("pci") {
            "PCI".to_string()
        } else if lower.starts_with("acpi") {
            "ACPI".to_string()
        } else if lower.starts_with("bthenum") || lower.starts_with("bth") {
            "BTH".to_string()
        } else if bus.is_empty() {
            "DEV".to_string()
        } else {
            bus.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("DEV").to_ascii_uppercase()
        }
    };
    let mut tokens: Vec<String> = Vec::new();
    for part in branch.split('&') {
        let lower = part.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("vid_") {
            if let Some(value) = rest.get(..4) {
                tokens.push(format!("VID_{}", value.to_ascii_uppercase()));
            }
        } else if let Some(rest) = lower.strip_prefix("pid_") {
            if let Some(value) = rest.get(..4) {
                tokens.push(format!("PID_{}", value.to_ascii_uppercase()));
            }
        } else if let Some(rest) = lower.strip_prefix("mi_") {
            tokens.push(format!("MI_{}", rest.to_ascii_uppercase()));
        } else if let Some(rest) = lower.strip_prefix("col") {
            tokens.push(format!("COL{}", rest.to_ascii_uppercase()));
        }
    }
    let branch_text = if tokens.is_empty() {
        mask_colon_addr(branch)
    } else {
        tokens.join("&")
    };
    let instance_text = if instance.is_empty() {
        mask_colon_addr(branch)
    } else {
        mask_instance(instance)
    };
    format!("{bus_label}\\{branch_text}\\{instance_text}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn masks_instances_and_paths_without_leaking_serials() {
        assert_eq!(mask_instance("7&2f1a9b3c&0&0000"), "7&2f1a****&0&0000");
        assert_eq!(mask_instance("7&2f1a&0&0000"), "7&****&0&0000");
        assert_eq!(mask_bt_addr("AA:BB:CC:DD:EE:FF"), "AA:BB:**:**:**:FF");
        assert_eq!(mask_bt_addr("aabbccddeeff"), "aabb****ff");
        let path = r"\\?\hid#vid_5253&pid_1021&mi_01&col02#7&2f1a9b3c&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let masked = mask_path(path);
        assert_eq!(masked, r"HID\VID_5253&PID_1021&MI_01&COL02\7&2f1a****&0&0000");
        assert!(!masked.contains("4d1e55b2"));
        assert!(!masked.contains("9b3c"));
    }

    #[test]
    fn collector_is_inactive_by_default_and_filters_paths() {
        assert!(!enabled());
        assert!(remaining_ms().is_none());
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink_seen = seen.clone();
        let guard = activate(
            Rc::new(move |event| sink_seen.borrow_mut().push(event)),
            vec!["target-path".to_string()],
            Instant::now() + Duration::from_secs(1),
            Arc::new(AtomicBool::new(false)),
        );
        opened("other-path", 1, true, "读写", true, None);
        opened("target-path", 2, true, "读写", true, None);
        record_write(1, &[1, 2], 2, 2, &IoStatus::Ok);
        record_write(2, &[3, 4], 2, 2, &IoStatus::Ok);
        {
            let _quiet = quiet();
            opened("target-path", 3, false, "只读", false, Some(5));
            record_read(2, &[9], 1, 1, &IoStatus::Ok);
        }
        let events = seen.borrow();
        assert_eq!(events.len(), 2, "{events:?}");
        assert!(matches!(&events[0], DiagEvent::Open { ok: true, .. }));
        assert!(matches!(&events[1], DiagEvent::Write { bytes, .. } if bytes == &[3, 4]));
        drop(guard);
        assert!(!enabled());
    }
}
