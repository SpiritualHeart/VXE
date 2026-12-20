//! Add-device surface (Step 6B window, Step 7B real pipeline): 459 × 586.5.
//!
//! Step 6B shipped the static add-device view; Step 7B
//! replaces the scan / test-read / save stubs with the real services:
//!
//! * 重新扫描 / the empty-state CTA start [`discover::scan_batch`] on a background
//!   thread ([`refresh::profile_dirs`], known devices from [`AppState`]) and
//!   fill a local scan list and choices from one fresh protocol/model snapshot,
//!   never the old demo lists;
//! * 试读 runs [`discover::detect`] for the selected row + drafted protocol;
//! * 自动探测 uses the batch's unknown vendor HID interfaces
//!   and runs [`discover::probe_unknown`] for each one, appending the devices it
//!   recognizes;
//! * 保存 / 更新 dedupes against the configured devices by hardware identity,
//!   writes through [`AppState::save_device`] (Store normalization), starts a
//!   refresh and hides the window.
//!
//! All hardware work happens on worker threads and is delivered through `mpsc`
//! channels polled by a 50 ms GPUI task, so the foreground thread never blocks.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    AnyElement, BoxShadow, Context, Entity, FontWeight, Hsla, IntoElement, SharedString,
    Subscription, Window, div, px, solid_background,
};
use serde_json::{Map, Value, json};
use vxe_core::battery::DeviceSpec;
use vxe_core::battery::models::ModelChoice;
use vxe_core::battery::{BatteryState, DeviceStatus};
use vxe_core::surface::SurfaceId;
use vxe_core::ui_logic::{COLOR_KEYS, ColorKey};
use vxe_ui::Theme;
use vxe_ui::Tokens;
use vxe_ui::icons::{DeviceIconName, LineIconName, device_icon, line_icon, menu_icon};
use vxe_ui::metrics::Metrics;
use vxe_ui::primitives::PressExt;
use vxe_ui::primitives::{
    ButtonSize, ControlStyle, PillButtonVariant, ScrollViewState, TextField, icon_button,
    pill_button, scroll_delta_px, scroll_view, text_field,
};
use vxe_ui::text::{FONT_BODY, TextSpec};
use vxe_win::discover::{
    self, DetectResult, DiscoveredDevice, ProbeResult, ProfileChoice, ScanBatch as ScanOutcome,
    UnknownHid,
};

use crate::services::refresh;
use crate::state::{AppAction, AppState};
use crate::views::{AuxiliaryBackdrop, window_motion};

// ---------------------------------------------------------------------------
// Design geometry (459 × 586.5)
// ---------------------------------------------------------------------------

/// Design width.
#[cfg(test)]
pub const ADD_WIDTH: f32 = 459.0;
/// Design height.
pub const ADD_HEIGHT: f32 = 586.5;
/// Horizontal page padding.
pub const ADD_PAD_X: f32 = 22.1;
/// One device row.
pub const ADD_ROW_HEIGHT: f32 = 45.9;
/// Gap between rows.
pub const ADD_ROW_GAP: f32 = 5.1;
/// Rows per page (`PER = 4`).
pub const ADD_ROWS_PER_PAGE: usize = 4;
/// Device list top offset.
#[cfg(test)]
pub const ADD_LIST_TOP: f32 = 91.8;
/// Device list height: 4 × 45.9 + 3 × 5.1.
pub const ADD_LIST_HEIGHT: f32 = 198.9;
/// Footer row top offset.
pub const ADD_FOOTER_TOP: f32 = 515.0;
/// Footer control height.
pub const ADD_FOOTER_HEIGHT: f32 = 34.0;
/// Window corner radius.
pub const ADD_RADIUS: f32 = 15.3;
/// Popover anchor: selector card top minus the 5.1 px gap.
const PICKER_BOTTOM: f32 = 316.0 - 5.1;
/// Choice popover max height.
const PICKER_HEIGHT: f32 = 219.3;
/// Search row height.
const PICKER_SEARCH_H: f32 = 32.3;
/// One choice row height.
const PICKER_ROW_H: f32 = 30.6;
/// Visible choice rows (scroll viewport estimate).
const PICKER_VISIBLE_ROWS: usize = 5;

// ---------------------------------------------------------------------------
// Pure state
// ---------------------------------------------------------------------------

/// Add vs edit: already-configured rows switch the form into update mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AddMode {
    /// New device: `保存`.
    #[default]
    Add,
    /// Existing device matched by hardware: `更新`.
    Edit,
}

impl AddMode {
    /// Window header (always `添加设备`).
    pub fn header(self) -> &'static str {
        "添加设备"
    }

    /// Header subtitle.
    pub fn subtitle(self) -> &'static str {
        "扫描本机 HID 与蓝牙设备，匹配电量协议（可手动试读）"
    }

    /// Footer primary action label.
    pub fn save_label(self) -> &'static str {
        match self {
            AddMode::Add => "保存",
            AddMode::Edit => "更新",
        }
    }

    /// Footer hint on the left of the actions.
    pub fn footer_hint(self) -> &'static str {
        match self {
            AddMode::Add => "新增设备",
            AddMode::Edit => "已在列表 · 保存将更新该设备",
        }
    }
}

/// Which list a popover selector shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PickerKind {
    /// 电量协议 (`discover::profile_choices`).
    Protocol,
    /// 设备型号 (`discover::model_choices` / the row candidates).
    Model,
}

impl PickerKind {
    /// Label of the selector axis (`showModelPicker`).
    pub fn selector_label(self) -> &'static str {
        match self {
            PickerKind::Protocol => "电量协议",
            PickerKind::Model => "设备型号",
        }
    }
}

/// One normalized selector row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// Value written to `profile` / `model` (`""` = 不指定 / 自动).
    pub id: String,
    /// Visible label.
    pub label: String,
    /// Vendor / hint shown on the right.
    pub detail: String,
    /// Search aliases (`keywords`, model nicknames).
    pub keywords: String,
}

/// Build protocol rows from the core catalog (the first entry is 不指定).
pub fn protocol_choices(profiles: &[ProfileChoice]) -> Vec<Choice> {
    if profiles.is_empty() {
        return vec![Choice {
            id: String::new(),
            label: "不指定".to_owned(),
            detail: "自动".to_owned(),
            keywords: String::new(),
        }];
    }
    let mut rows: Vec<Choice> = profiles
        .iter()
        .map(|choice| Choice {
            id: choice.id.clone(),
            label: choice.label.clone(),
            detail: choice.vendor.clone(),
            keywords: choice.keywords.clone(),
        })
        .collect();
    if !rows.iter().any(|row| row.id.is_empty()) {
        rows.insert(
            0,
            Choice {
                id: String::new(),
                label: "不指定".to_owned(),
                detail: "自动".to_owned(),
                keywords: String::new(),
            },
        );
    }
    rows
}

/// Build model rows for one scanned device from its candidates (or a catalog).
pub fn model_choices(candidates: &[ModelChoice], model_id: &str, label: &str) -> Vec<Choice> {
    let mut rows = vec![Choice {
        id: String::new(),
        label: "请选择型号".to_owned(),
        detail: "型号".to_owned(),
        keywords: String::new(),
    }];
    for choice in candidates {
        rows.push(Choice {
            id: choice.id.clone(),
            label: choice.label.clone(),
            detail: choice.vendor.clone(),
            keywords: choice.keywords.clone(),
        });
    }
    if !model_id.is_empty() && !rows.iter().any(|row| row.id == model_id) {
        rows.insert(
            1,
            Choice {
                id: model_id.to_owned(),
                label: if label.is_empty() {
                    model_id.to_owned()
                } else {
                    label.to_owned()
                },
                detail: "当前设备".to_owned(),
                keywords: String::new(),
            },
        );
    }
    rows
}

/// Index of `id` in `choices`, `None` when absent.
#[cfg(test)]
pub fn choice_index(choices: &[Choice], id: &str) -> Option<usize> {
    choices.iter().position(|choice| choice.id == id)
}

/// Protocol a picked model implies (row candidates first, then the catalog).
#[cfg(test)]
pub fn model_profile_for(
    candidates: &[ModelChoice],
    catalog: &[ModelChoice],
    id: &str,
) -> Option<String> {
    if id.is_empty() {
        return None;
    }
    candidates
        .iter()
        .chain(catalog.iter())
        .find(|model| model.id == id)
        .map(|model| model.profile.clone())
        .filter(|profile| !profile.is_empty())
}

/// Display label for the current selection.
pub fn choice_label<'a>(choices: &'a [Choice], id: &str, fallback: &'a str) -> &'a str {
    choices
        .iter()
        .find(|choice| choice.id == id)
        .map(|choice| choice.label.as_str())
        .unwrap_or(fallback)
}

/// One vendor group in the protocol/model popover.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceGroup {
    /// Vendor heading (`其他` last).
    pub vendor: String,
    /// Matching choices in catalog order.
    pub items: Vec<Choice>,
}

/// Split choices into vendor groups; a query filters label / vendor / keywords.
pub fn choice_groups(choices: &[Choice], query: &str) -> Vec<ChoiceGroup> {
    let query = query.trim().to_lowercase();
    let mut groups: Vec<ChoiceGroup> = Vec::new();
    for choice in choices.iter().filter(|choice| !choice.id.is_empty()) {
        if !query.is_empty() {
            let haystack =
                format!("{} {} {}", choice.label, choice.detail, choice.keywords).to_lowercase();
            if !haystack.contains(&query) {
                continue;
            }
        }
        let vendor = if choice.detail.is_empty() {
            "其他".to_owned()
        } else {
            choice.detail.clone()
        };
        match groups.iter_mut().find(|group| group.vendor == vendor) {
            Some(group) => group.items.push(choice.clone()),
            None => groups.push(ChoiceGroup {
                vendor,
                items: vec![choice.clone()],
            }),
        }
    }
    groups.sort_by_key(|group| group.vendor == "其他");
    groups
}

/// Strip a link suffix (`"示例键盘 (2.4G)"` → `"示例键盘"`).
pub fn profile_model_name(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut depth = 0usize;
    for ch in label.chars() {
        match ch {
            '（' | '(' => depth += 1,
            '）' | ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_owned()
}

/// Old configs may store a neutral `VID:PID 2.4G 键盘` label as the name.
pub fn neutral_label(label: &str, device: &DiscoveredDevice) -> bool {
    let prefix = format!("{}:{}", device.vid, device.pid).to_lowercase();
    let trimmed = label.trim().to_lowercase();
    if prefix.len() <= 3 || !trimmed.starts_with(&prefix) {
        return false;
    }
    let rest = trimmed[prefix.len()..].trim();
    rest.is_empty()
        || [
            "2.4g", "蓝牙", "有线", "usb", "hid", "键盘", "鼠标", "耳机", "手柄",
        ]
        .iter()
        .any(|word| rest.starts_with(word))
}

/// Existing custom name wins; a legacy neutral name is replaced by the scan result.
pub fn preferred_name(existing: Option<&Value>, device: &DiscoveredDevice) -> String {
    let current = existing
        .and_then(|entry| entry.get("label"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned();
    let scanned = device.label.trim();
    if current.is_empty() {
        return scanned.to_owned();
    }
    if neutral_label(&current, device) && !scanned.is_empty() && !neutral_label(scanned, device) {
        return scanned.to_owned();
    }
    current
}

fn recognized_label_updates(
    configured: &[Value],
    scan: &[DiscoveredDevice],
) -> Vec<(String, Map<String, Value>)> {
    scan.iter()
        .filter_map(|device| {
            let existing = configured
                .iter()
                .find(|entry| same_hardware(entry, device))?;
            let id = existing.get("id")?.as_str()?;
            let current = existing
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let scanned = device.label.trim();
            if current.trim().is_empty()
                || scanned.is_empty()
                || !neutral_label(current, device)
                || neutral_label(scanned, device)
            {
                return None;
            }
            let mut fields = Map::from_iter([("label".to_owned(), Value::from(scanned))]);
            if !device.profile.is_empty() {
                fields.insert("profile".to_owned(), Value::from(device.profile.clone()));
            }
            Some((id.to_owned(), fields))
        })
        .collect()
}

/// Devices in the order they were checked.
pub fn checked_devices<'a>(
    scan: &'a [DiscoveredDevice],
    checked: &[String],
) -> Vec<&'a DiscoveredDevice> {
    checked
        .iter()
        .filter_map(|id| scan.iter().find(|device| device.id == *id))
        .collect()
}

/// Checked devices that are not configured yet (batch add candidates).
pub fn fresh_checked<'a>(
    scan: &'a [DiscoveredDevice],
    checked: &[String],
    config: &[Value],
) -> Vec<&'a DiscoveredDevice> {
    checked_devices(scan, checked)
        .into_iter()
        .filter(|device| !config.iter().any(|entry| same_hardware(entry, device)))
        .collect()
}

/// 共用 VID:PID 且候选协议不同时不自动套第一个候选，等用户点选型号。
pub fn auto_model_choice(device: &DiscoveredDevice) -> Option<&ModelChoice> {
    if device.shared_conflict {
        None
    } else {
        device.model_candidates.first()
    }
}

/// Fresh checked devices that still need a model pick before batch saving.
///
/// The highlighted row blocks while its form sits on the placeholder; other
/// checked rows block only when their model candidates use different wire
/// protocols and no pick was remembered.
pub fn unresolved_checked<'a>(
    scan: &'a [DiscoveredDevice],
    checked: &[String],
    config: &[Value],
    selected: Option<&str>,
    selected_needs_pick: bool,
    model_picks: &HashMap<String, String>,
) -> Vec<&'a DiscoveredDevice> {
    fresh_checked(scan, checked, config)
        .into_iter()
        .filter(|device| {
            if Some(device.id.as_str()) == selected {
                selected_needs_pick
            } else {
                device.shared_conflict && !model_picks.contains_key(&device.id)
            }
        })
        .collect()
}

/// Free palette slot (`theme.pick_device_color`): first unused, else by count.
pub fn pick_color(config: &[Value]) -> ColorKey {
    let used: Vec<&str> = config
        .iter()
        .filter_map(|device| device.get("color").and_then(Value::as_str))
        .collect();
    COLOR_KEYS
        .iter()
        .copied()
        .find(|key| !used.contains(&key.as_str()))
        .unwrap_or_else(|| COLOR_KEYS[used.len() % COLOR_KEYS.len()])
}

/// One summarized scan / configured row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddRow {
    /// Scan id (`to_device_value` id).
    pub id: String,
    /// Display label.
    pub label: String,
    /// `VID:PID` line (or BT address).
    pub ident: String,
    /// Link chip (`2.4G` / `蓝牙` / `HID`).
    pub link: String,
    /// Right-hand state (`92%` / `已添加` / `未添加`).
    pub state: String,
    /// Device icon key.
    pub icon: &'static str,
    /// Configured protocol id.
    pub profile: String,
    /// Configured / detected model id.
    pub model: String,
    /// Accent palette key.
    pub color: String,
    /// Whether the hardware is already in `config.devices[]`.
    pub added: bool,
}

/// Map a config icon key to the primitive enum (unknown → mouse).
pub fn ui_device_icon(icon: &str) -> DeviceIconName {
    match icon {
        "keyboard" => DeviceIconName::Keyboard,
        "headset" => DeviceIconName::Headset,
        "earbuds" => DeviceIconName::Earbuds,
        "gamepad" => DeviceIconName::Gamepad,
        _ => DeviceIconName::Mouse,
    }
}

/// Whether the string is one of the five device icon keys.
pub fn is_device_icon_key(icon: &str) -> bool {
    matches!(
        icon,
        "mouse" | "keyboard" | "headset" | "earbuds" | "gamepad"
    )
}

/// Successful probe text for a scanned level (`hitText`).
fn hit_text(device: &DiscoveredDevice) -> String {
    match device.level {
        Some(level) if device.charging => {
            format!("读取成功 · 电量 {level}%（充电中）")
        }
        Some(level) => format!("读取成功 · 电量 {level}%"),
        None => "读取成功".to_owned(),
    }
}

fn row_state(added: bool, level: Option<u8>, status: Option<&DeviceStatus>) -> String {
    if let Some(status) = status
        && let Some(level) = status.level.or(status.last)
    {
        return format!("{level}%");
    }
    if let Some(level) = level {
        return format!("{level}%");
    }
    if added {
        return "已添加".to_owned();
    }
    match status.map(|status| status.state) {
        Some(BatteryState::Sleep) => "休眠".to_owned(),
        Some(BatteryState::Absent) => "未连接".to_owned(),
        Some(BatteryState::Error) => "读取失败".to_owned(),
        _ => "未添加".to_owned(),
    }
}

/// Summarize scan results; `existing` marks already-configured hardware.
pub fn scan_rows(
    devices: &[DiscoveredDevice],
    statuses: &[DeviceStatus],
    config: &[Value],
) -> Vec<AddRow> {
    devices
        .iter()
        .map(|device| {
            let existing = config.iter().find(|entry| same_hardware(entry, device));
            let status = existing.and_then(|entry| {
                let id = entry.get("id").and_then(Value::as_str)?;
                statuses.iter().find(|status| status.id == id)
            });
            AddRow {
                id: device.id.clone(),
                label: if device.label.trim().is_empty() {
                    format!("{}:{}", device.vid, device.pid)
                } else {
                    device.label.clone()
                },
                ident: if device.bt_addr.is_empty() {
                    format!("{}:{}", device.vid, device.pid)
                } else {
                    device.bt_addr.to_uppercase()
                },
                link: if device.link.is_empty() {
                    "HID".to_owned()
                } else {
                    device.link.clone()
                },
                state: row_state(existing.is_some(), device.level, status),
                icon: {
                    let icon = ui_device_icon(&device.icon);
                    known_icon(icon)
                },
                profile: device.profile.clone(),
                model: device.model.clone(),
                color: device.color.clone(),
                added: existing.is_some(),
            }
        })
        .collect()
}

fn known_icon(icon: DeviceIconName) -> &'static str {
    match icon {
        DeviceIconName::Mouse => "mouse",
        DeviceIconName::Keyboard => "keyboard",
        DeviceIconName::Headset => "headset",
        DeviceIconName::Earbuds => "earbuds",
        DeviceIconName::Gamepad => "gamepad",
    }
}

/// Summarize the configured devices (pre-scan list, `PER = 4`).
pub fn configured_rows(devices: &[Value], statuses: &[DeviceStatus]) -> Vec<AddRow> {
    devices
        .iter()
        .map(|device| {
            let text = |key: &str| {
                device
                    .get(key)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            let id = text("id");
            let status = statuses.iter().find(|status| status.id == id);
            let icon = known_icon(ui_device_icon(&text("icon")));
            let vid = text("vid");
            let pid = text("pid");
            AddRow {
                label: {
                    let label = text("label");
                    if label.is_empty() { id.clone() } else { label }
                },
                ident: if vid.is_empty() || pid.is_empty() {
                    let addr = text("bt_addr");
                    if addr.is_empty() {
                        id.clone()
                    } else {
                        addr.to_uppercase()
                    }
                } else {
                    format!("{vid}:{pid}")
                },
                link: {
                    let link = text("link");
                    if link.is_empty() {
                        "HID".to_owned()
                    } else {
                        link
                    }
                },
                state: row_state(true, None, status),
                icon,
                profile: text("profile"),
                model: text("model"),
                color: text("color"),
                added: true,
                id,
            }
        })
        .collect()
}

/// Device identity (`isSameDevice`): BT address first, then
/// receiver instance + model, then VID + wireless/wired PID, then id/key.
pub fn same_hardware(existing: &Value, candidate: &DiscoveredDevice) -> bool {
    let norm = |value: Option<&Value>| {
        value
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_lowercase()
    };
    let text = |key: &str| norm(existing.get(key));
    let addr = candidate.bt_addr.trim().to_lowercase();
    if !addr.is_empty() {
        return text("bt_addr") == addr;
    }
    let instance = candidate.instance.trim().to_lowercase();
    let model = candidate.model.trim().to_lowercase();
    let existing_instance = text("instance");
    let existing_model = text("model");
    if !instance.is_empty() && !existing_instance.is_empty() {
        if instance != existing_instance {
            return false;
        }
        if !model.is_empty() && !existing_model.is_empty() && model != existing_model {
            return false;
        }
        return true;
    }
    if !model.is_empty() && !existing_model.is_empty() && model != existing_model {
        return false;
    }
    let vid = candidate.vid.trim().to_lowercase();
    let pids: Vec<String> = [candidate.pid.trim(), candidate.wired_pid.trim()]
        .into_iter()
        .filter(|pid| !pid.is_empty())
        .map(str::to_lowercase)
        .collect();
    if !vid.is_empty() && !pids.is_empty() {
        if text("vid") != vid {
            return false;
        }
        let existing_pids: Vec<String> = ["pid", "wired_pid"]
            .into_iter()
            .map(text)
            .filter(|pid| !pid.is_empty())
            .collect();
        return pids.iter().any(|pid| existing_pids.contains(pid));
    }
    let id = candidate.id.trim().to_lowercase();
    !id.is_empty() && (text("id") == id || text("key") == id)
}

/// Draft values written by the footer form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddForm {
    /// Name field (blank = keep the detected label).
    pub name: String,
    /// Protocol id (`""` = 不指定).
    pub protocol: String,
    /// Model id (`""` = 自动).
    pub model: String,
    /// Link override (`""` = keep the detected link).
    pub link: String,
    /// Accent palette key.
    pub color: String,
    /// Device icon key.
    pub icon: String,
}

impl Default for AddForm {
    fn default() -> Self {
        Self {
            name: String::new(),
            protocol: String::new(),
            model: String::new(),
            link: String::new(),
            color: "blue".to_owned(),
            icon: "mouse".to_owned(),
        }
    }
}

/// Validate the add form before it reaches the store.
pub fn validate_form(device: &DiscoveredDevice, form: &AddForm) -> Result<(), String> {
    if device.vid.trim().is_empty()
        && device.pid.trim().is_empty()
        && device.bt_addr.trim().is_empty()
    {
        return Err("设备没有可用的硬件标识".to_owned());
    }
    if device.model_candidates.len() > 1 && form.model.trim().is_empty() {
        return Err("请先为共用接收器的设备选择型号".to_owned());
    }
    if form.name.chars().count() > 64 {
        return Err("设备名称太长（最多 64 字）".to_owned());
    }
    Ok(())
}

/// Full JSON written for a new device (same shape as `to_device_value` plus form).
pub fn build_device_value(device: &DiscoveredDevice, form: &AddForm) -> Value {
    let label = if form.name.trim().is_empty() {
        device.label.clone()
    } else {
        form.name.trim().to_owned()
    };
    json!({
        "id": device.id.clone(),
        "key": device.id.clone(),
        "label": label,
        "vid": device.vid.clone(),
        "pid": device.pid.clone(),
        "wired_pid": device.wired_pid.clone(),
        "profile": form.protocol.clone(),
        "link": if form.link.trim().is_empty() {
            device.link.clone()
        } else {
            form.link.clone()
        },
        "bt_addr": device.bt_addr.clone(),
        "icon": form.icon.clone(),
        "color": form.color.clone(),
        "colors": {},
        "model": form.model.clone(),
        "instance": device.instance.clone(),
    })
}

/// Fields merged into an already-configured device (`更新`).
pub fn update_fields(device: &DiscoveredDevice, form: &AddForm) -> Map<String, Value> {
    let mut fields = Map::new();
    let label = if form.name.trim().is_empty() {
        device.label.clone()
    } else {
        form.name.trim().to_owned()
    };
    for (key, value) in [
        ("label", Value::from(label)),
        ("profile", Value::from(form.protocol.clone())),
        ("model", Value::from(form.model.clone())),
        ("instance", Value::from(device.instance.clone())),
        ("color", Value::from(form.color.clone())),
        ("icon", Value::from(form.icon.clone())),
        (
            "link",
            Value::from(if form.link.trim().is_empty() {
                device.link.clone()
            } else {
                form.link.clone()
            }),
        ),
        ("wired_pid", Value::from(device.wired_pid.clone())),
    ] {
        fields.insert(key.to_owned(), value);
    }
    fields
}

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

/// 自动探测工作线程回传的事件：进度与单接口结果。
enum ProbeEvent {
    Progress {
        index: usize,
        done: usize,
        total: usize,
    },
    Finished {
        unknown: UnknownHid,
        result: Result<ProbeResult, String>,
    },
}

/// The add-device root view.
pub struct AddView {
    state: Entity<AppState>,
    mode: AddMode,
    scanning: bool,
    detecting: bool,
    probing_unknown: bool,
    /// A scan pass has completed (even with zero rows) → list shows scan results.
    scan_ready: bool,
    /// First scan finished: reset selection/check to none (no auto-check).
    auto_check_pending: bool,
    scan: Vec<DiscoveredDevice>,
    unknowns: Vec<UnknownHid>,
    profiles: Vec<ProfileChoice>,
    models: Vec<ModelChoice>,
    unknown_report: Option<String>,
    selected: Option<String>,
    /// Devices checked for batch add, in check order (`checkedIds`).
    checked: Vec<String>,
    /// Per-device picked model id (device id → model id), so a batch add keeps
    /// each device's own choice after the highlight moves on.
    model_picks: HashMap<String, String>,
    protocol_editing: bool,
    picker_search: String,
    picker_expanded: Vec<String>,
    offset: usize,
    protocol: String,
    model: String,
    link: String,
    color: ColorKey,
    icon: DeviceIconName,
    draft_name: String,
    probe: Option<(bool, String)>,
    status: Option<String>,
    picker: Option<PickerKind>,
    picker_scroll: ScrollViewState,
    /// Menu-toggle Lottie (hamburger ↔ X) for the protocol/model trigger.
    menu_play: vxe_ui::motion::LottiePlay,
    /// A 16 ms repaint loop is driving `menu_play`.
    menu_ticker: bool,
    scan_rx: Option<Receiver<ScanOutcome>>,
    detect_rx: Option<Receiver<DetectResult>>,
    probe_rx: Option<Receiver<ProbeEvent>>,
    /// 取消自动探测：置位后各接口线程不再派发新模板。
    probe_cancel: Option<Arc<AtomicBool>>,
    probe_workers: usize,
    probe_finished: usize,
    /// 每个未知接口的 (已完成组数, 总组数)。
    probe_progress: Vec<Option<(usize, usize)>>,
    probe_results: Vec<(UnknownHid, Result<ProbeResult, String>)>,
    name_field: Entity<TextField>,
    picker_search_field: Entity<TextField>,
    backdrop: AuxiliaryBackdrop,
    resize_gate: crate::views::ResizeBakeGate,
    _state_observation: Subscription,
}

impl AddView {
    /// Build the view bound to the shared state.
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let observation = cx.observe(&state, |_view, _state, cx| cx.notify());
        let theme = Theme::from_id(state.read(cx).theme);
        let style = ControlStyle::new(theme, Metrics::default());
        let weak = cx.weak_entity();
        let name_field = cx.new(|cx| {
            text_field(
                window,
                cx,
                "设备名称",
                move |text, _, cx| {
                    if let Some(view) = weak.upgrade() {
                        view.update(cx, |view, cx| {
                            view.draft_name = text.to_owned();
                            cx.notify();
                        });
                    }
                },
                |_, _, _| {},
                style,
            )
        });
        let search_weak = cx.weak_entity();
        let picker_search_field = cx.new(|cx| {
            text_field(
                window,
                cx,
                "搜索协议 / 型号 / 厂家…",
                move |text, _, cx| {
                    if let Some(view) = search_weak.upgrade() {
                        view.update(cx, |view, cx| {
                            view.picker_search = text.to_owned();
                            view.picker_scroll.offset = 0.0;
                            cx.notify();
                        });
                    }
                },
                |_, _, _| {},
                style,
            )
            .with_bare()
        });
        let view = Self {
            state,
            mode: AddMode::Add,
            scanning: false,
            detecting: false,
            probing_unknown: false,
            scan_ready: false,
            auto_check_pending: false,
            scan: Vec::new(),
            unknowns: Vec::new(),
            profiles: Vec::new(),
            models: Vec::new(),
            unknown_report: None,
            selected: None,
            checked: Vec::new(),
            model_picks: HashMap::new(),
            protocol_editing: false,
            picker_search: String::new(),
            picker_expanded: Vec::new(),
            offset: 0,
            protocol: String::new(),
            model: String::new(),
            link: String::new(),
            color: ColorKey::Blue,
            icon: DeviceIconName::Mouse,
            draft_name: String::new(),
            probe: None,
            status: None,
            picker: None,
            picker_scroll: ScrollViewState::new(PICKER_VISIBLE_ROWS as f32 * PICKER_ROW_H),
            menu_play: vxe_ui::motion::LottiePlay::new(false, vxe_ui::motion::MENU_LOTTIE_MS),
            menu_ticker: false,
            scan_rx: None,
            detect_rx: None,
            probe_rx: None,
            probe_cancel: None,
            probe_workers: 0,
            probe_finished: 0,
            probe_progress: Vec::new(),
            probe_results: Vec::new(),
            name_field,
            picker_search_field,
            backdrop: AuxiliaryBackdrop::default(),
            resize_gate: crate::views::ResizeBakeGate::new(),
            _state_observation: observation,
        };
        // The window scans as soon as it opens (`add-open`); do the same on
        // the first frame so the configured pre-scan list becomes interactable.
        cx.spawn(async move |view, cx| {
            // Debug QA hook: `VXE_GPUI_NO_SCAN=1` keeps the initial empty state
            // (static parity captures against the `add-empty` golden).
            if cfg!(debug_assertions) && std::env::var_os("VXE_GPUI_NO_SCAN").is_some() {
                return;
            }
            cx.background_executor()
                .timer(Duration::from_millis(30))
                .await;
            let _ = view.update(cx, |view, cx| view.start_scan(cx));
        })
        .detach();
        view
    }

    fn selected_device(&self) -> Option<&DiscoveredDevice> {
        let id = self.selected.as_deref()?;
        self.scan.iter().find(|device| device.id == id)
    }

    fn configured(&self, cx: &Context<Self>) -> Vec<Value> {
        self.state.read(cx).devices.clone()
    }

    fn existing_id(&self, cx: &Context<Self>) -> Option<String> {
        let device = self.selected_device()?;
        self.configured(cx)
            .iter()
            .find(|entry| same_hardware(entry, device))
            .and_then(|entry| entry.get("id").and_then(Value::as_str))
            .map(str::to_owned)
    }

    fn model_rows(&self) -> Vec<Choice> {
        let Some(device) = self.selected_device() else {
            return Vec::new();
        };
        model_choices(&device.model_candidates, &self.model, &device.model_label)
    }

    /// Current scan row reported model candidates (`hasModelChoices`).
    fn has_model_choices(&self) -> bool {
        self.selected_device()
            .map(|device| !device.model_candidates.is_empty())
            .unwrap_or(false)
    }

    /// A model must be picked before saving/testing (`modelNeedsPick`).
    fn model_needs_pick(&self) -> bool {
        self.has_model_choices() && self.model.trim().is_empty()
    }

    fn protocol_rows(&self) -> Vec<Choice> {
        protocol_choices(&self.profiles)
    }

    fn selector_kind(&self) -> PickerKind {
        if self.has_model_choices() && !self.protocol_editing {
            PickerKind::Model
        } else {
            PickerKind::Protocol
        }
    }

    /// Rows shown in the list: scan results once available, else configured.
    fn list_rows(&self, cx: &Context<Self>) -> (Vec<AddRow>, Vec<Value>) {
        let app = self.state.read(cx);
        let config = app.devices.clone();
        let statuses = app.statuses.clone();
        if self.scan_ready {
            (scan_rows(&self.scan, &statuses, &config), config)
        } else {
            (configured_rows(&config, &statuses), config)
        }
    }

    fn start_scan(&mut self, cx: &mut Context<Self>) {
        if self.scanning || self.detecting || self.probing_unknown {
            return;
        }
        self.scanning = true;
        self.scan_ready = false;
        self.auto_check_pending = false;
        self.status = None;
        self.probe = None;
        self.unknown_report = None;
        self.picker = None;
        self.selected = None;
        self.checked.clear();
        self.model_picks.clear();
        self.mode = AddMode::Add;
        self.offset = 0;
        self.draft_name.clear();
        self.protocol.clear();
        self.model.clear();
        self.link.clear();
        self.protocol_editing = false;
        self.picker_search.clear();
        self.picker_expanded.clear();
        println!("[add] scan requested");
        cx.notify();

        let known: Vec<DeviceSpec> = self
            .state
            .read(cx)
            .devices
            .iter()
            .map(DeviceSpec::from_json)
            .collect();
        let dirs = refresh::profile_dirs();
        let (sender, receiver) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("vxe-add-scan".to_owned())
            .spawn(move || {
                let _ = sender.send(discover::scan_batch(&dirs, &known));
            });
        match spawned {
            Ok(_) => {
                self.scan_rx = Some(receiver);
                self.pump(cx);
            }
            Err(error) => {
                self.scanning = false;
                self.status = Some(format!("扫描线程不可用：{error}"));
                cx.notify();
            }
        }
    }

    fn run_detect(&mut self, cx: &mut Context<Self>) {
        if self.scanning || self.detecting || self.probing_unknown {
            return;
        }
        let Some(device) = self.selected_device().cloned() else {
            self.status = Some("先选择一台设备再试读".to_owned());
            cx.notify();
            return;
        };
        let form = self.form();
        let spec = DeviceSpec::from_json(&build_device_value(&device, &form));
        let protocol = form.protocol.clone();
        let dirs = refresh::profile_dirs();
        let (sender, receiver) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("vxe-add-detect".to_owned())
            .spawn(move || {
                let _ = sender.send(discover::detect(&spec, &protocol, &dirs));
            });
        match spawned {
            Ok(_) => {
                self.detecting = true;
                self.probe = None;
                self.status = None;
                self.detect_rx = Some(receiver);
                println!(
                    "[add] test-read device={} protocol={}",
                    device.id, form.protocol
                );
                self.pump(cx);
            }
            Err(error) => {
                self.status = Some(format!("试读线程不可用：{error}"));
                cx.notify();
            }
        }
    }

    fn probe_picking_disabled(&self) -> bool {
        self.scanning || self.detecting || self.probing_unknown
    }

    fn run_probe_unknown(&mut self, cx: &mut Context<Self>) {
        if self.probe_picking_disabled() || self.unknowns.is_empty() {
            return;
        }
        let unknowns = self.unknowns.clone();
        let dirs = refresh::profile_dirs();
        let (sender, receiver) = mpsc::channel::<ProbeEvent>();
        let cancel = Arc::new(AtomicBool::new(false));
        let mut workers = 0usize;
        let mut spawn_error = None;
        // 并行只允许跨不同未知接口；同接口的模板在各自线程内串行轮试。
        for (index, unknown) in unknowns.into_iter().enumerate() {
            let progress_tx = sender.clone();
            let done_tx = sender.clone();
            let dirs = dirs.clone();
            let cancel_flag = Arc::clone(&cancel);
            let spawned = std::thread::Builder::new()
                .name(format!("vxe-add-probe-{index}"))
                .spawn(move || {
                    let result = discover::probe_unknown_with(
                        &dirs,
                        &unknown,
                        &cancel_flag,
                        |done, total| {
                            let _ = progress_tx.send(ProbeEvent::Progress {
                                index,
                                done,
                                total,
                            });
                        },
                    );
                    let _ = done_tx.send(ProbeEvent::Finished { unknown, result });
                });
            match spawned {
                Ok(_) => workers += 1,
                Err(error) => {
                    spawn_error = Some(error);
                    break;
                }
            }
        }
        drop(sender);
        if workers == 0 {
            self.status = Some(format!(
                "探测线程不可用：{}",
                spawn_error.map(|error| error.to_string()).unwrap_or_default()
            ));
            cx.notify();
            return;
        }
        self.probing_unknown = true;
        self.unknown_report = None;
        self.status = None;
        self.probe_cancel = Some(cancel);
        self.probe_workers = workers;
        self.probe_finished = 0;
        self.probe_progress = vec![None; self.unknowns.len()];
        self.probe_results.clear();
        self.probe_rx = Some(receiver);
        println!(
            "[add] unknown probe requested ({} interfaces, {} workers)",
            self.unknowns.len(),
            workers
        );
        self.pump(cx);
    }

    fn cancel_probe_unknown(&mut self, cx: &mut Context<Self>) {
        if let Some(cancel) = &self.probe_cancel {
            cancel.store(true, Ordering::Relaxed);
            println!("[add] unknown probe cancel requested");
            cx.notify();
        }
    }

    /// 所有接口线程结束后汇总结果并收尾。
    fn finish_probe(&mut self, cx: &mut Context<Self>) {
        let was_cancelled = self
            .probe_cancel
            .as_ref()
            .is_some_and(|cancel| cancel.load(Ordering::Relaxed));
        self.probing_unknown = false;
        self.probe_rx = None;
        self.probe_cancel = None;
        self.probe_workers = 0;
        self.probe_finished = 0;
        self.probe_progress.clear();
        let results = std::mem::take(&mut self.probe_results);
        let mut ok = 0usize;
        for (unknown, result) in results {
            let Ok(probe) = result else {
                continue;
            };
            if !probe.ok {
                continue;
            }
            ok += 1;
            self.adopt_probe(&unknown, &probe);
        }
        let failed = self.unknowns.len().saturating_sub(ok);
        self.unknown_report = Some(if ok > 0 {
            format!(
                "已适配 {ok} 台{}",
                if failed > 0 {
                    format!("，未识别 {failed} 台")
                } else {
                    String::new()
                }
            )
        } else if was_cancelled {
            "已取消自动探测".to_owned()
        } else {
            "未识别出电量协议（可抓包后手动写协议）".to_owned()
        });
        println!("[add] unknown probe finished: {ok} recognized");
        cx.notify();
    }

    /// Poll every worker channel until none is left; never blocks the UI thread.
    fn pump(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let keep = view
                    .update(cx, |view, cx| {
                        let changed = view.apply_workers(cx);
                        if changed {
                            cx.notify();
                        }
                        view.has_workers()
                    })
                    .unwrap_or_default();
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    fn has_workers(&self) -> bool {
        self.scan_rx.is_some() || self.detect_rx.is_some() || self.probe_rx.is_some()
    }

    fn apply_workers(&mut self, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        if let Some(receiver) = self.scan_rx.take() {
            match receiver.try_recv() {
                Ok(outcome) => {
                    let ScanOutcome {
                        devices,
                        unknowns,
                        profiles,
                        models,
                    } = outcome;
                    self.state.update(cx, |app, cx| {
                        let mut changed = false;
                        for (id, fields) in recognized_label_updates(&app.devices, &devices) {
                            match app.save_device_fields(&id, fields) {
                                Ok(()) => changed = true,
                                Err(error) => {
                                    eprintln!("[add] recognized label save failed: {error}")
                                }
                            }
                        }
                        if changed {
                            cx.notify();
                        }
                    });
                    self.scanning = false;
                    self.scan_ready = true;
                    self.scan = devices;
                    self.auto_check_pending = !self.scan.is_empty();
                    self.unknowns = unknowns;
                    if !profiles.is_empty() {
                        self.profiles = profiles;
                    }
                    self.models = models;
                    self.probe = None;
                    self.status = if self.scan.is_empty() {
                        Some("没有找到可读电量的设备".to_owned())
                    } else {
                        None
                    };
                    println!(
                        "[add] scan finished {} rows, {} unknown, {} profiles, {} models",
                        self.scan.len(),
                        self.unknowns.len(),
                        self.profiles.len(),
                        self.models.len()
                    );
                    changed = true;
                }
                Err(TryRecvError::Empty) => self.scan_rx = Some(receiver),
                Err(TryRecvError::Disconnected) => {
                    self.scanning = false;
                    self.status = Some("扫描线程异常结束".to_owned());
                    changed = true;
                }
            }
        }
        if let Some(receiver) = self.detect_rx.take() {
            match receiver.try_recv() {
                Ok(result) => {
                    self.detecting = false;
                    self.probe = Some((result.ok, result.text));
                    changed = true;
                }
                Err(TryRecvError::Empty) => self.detect_rx = Some(receiver),
                Err(TryRecvError::Disconnected) => {
                    self.detecting = false;
                    self.status = Some("试读线程异常结束".to_owned());
                    changed = true;
                }
            }
        }
        if let Some(receiver) = self.probe_rx.take() {
            let mut disconnected = false;
            loop {
                match receiver.try_recv() {
                    Ok(ProbeEvent::Progress { index, done, total }) => {
                        if let Some(slot) = self.probe_progress.get_mut(index) {
                            *slot = Some((done, total));
                        }
                        changed = true;
                    }
                    Ok(ProbeEvent::Finished { unknown, result }) => {
                        self.probe_results.push((unknown, result));
                        self.probe_finished += 1;
                        changed = true;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
            if self.probe_finished >= self.probe_workers {
                self.finish_probe(cx);
                changed = true;
            } else if disconnected {
                self.status = Some("探测线程异常结束".to_owned());
                self.probe_results.clear();
                self.probing_unknown = false;
                self.probe_cancel = None;
                self.probe_workers = 0;
                self.probe_finished = 0;
                self.probe_progress.clear();
                changed = true;
            } else {
                self.probe_rx = Some(receiver);
            }
        }
        changed
    }

    /// Append a recognized unknown interface to the local scan list.
    fn adopt_probe(&mut self, unknown: &UnknownHid, probe: &ProbeResult) {
        if self.scan.iter().any(|device| {
            device.vid.eq_ignore_ascii_case(&unknown.vid)
                && device.pid.eq_ignore_ascii_case(&unknown.pid)
        }) {
            return;
        }
        let index = self.scan.len();
        self.scan.push(DiscoveredDevice {
            id: format!(
                "auto{}{}",
                unknown.vid.to_lowercase(),
                unknown.pid.to_lowercase()
            ),
            label: format!("未知设备 {}:{}", unknown.vid, unknown.pid),
            vid: unknown.vid.clone(),
            pid: unknown.pid.clone(),
            wired_pid: String::new(),
            link: "2.4G".to_owned(),
            bt_addr: String::new(),
            icon: "mouse".to_owned(),
            color: pick_hex(index),
            profile: probe.profile_id.clone(),
            profile_label: probe.text.clone(),
            model: String::new(),
            model_label: String::new(),
            model_candidates: Vec::new(),
            shared_conflict: false,
            instance: String::new(),
            hit: true,
            level: probe.level,
            charging: probe.charging,
        });
    }

    fn form(&self) -> AddForm {
        AddForm {
            name: self.draft_name.clone(),
            protocol: self.protocol.clone(),
            model: self.model.clone(),
            link: self.link.clone(),
            color: self.color.as_str().to_owned(),
            icon: self.icon.as_str().to_owned(),
        }
    }

    fn clear_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = None;
        self.mode = AddMode::Add;
        self.protocol.clear();
        self.model.clear();
        self.link.clear();
        self.draft_name.clear();
        self.protocol_editing = false;
        self.probe = None;
        self.status = None;
        self.name_field
            .update(cx, |field, cx| field.set_value("", window, cx));
    }

    /// Make `device` the form owner (`selectDevice`).
    fn select_device(
        &mut self,
        device: &DiscoveredDevice,
        existing: Option<&Value>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = |entry: &Value, key: &str| {
            entry
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let (label, color, mut icon, mut protocol, mut model, mut link) = match existing {
            Some(entry) => (
                preferred_name(Some(entry), device),
                text(entry, "color"),
                text(entry, "icon"),
                {
                    let current = text(entry, "label");
                    if neutral_label(&current, device) && !device.profile.is_empty() {
                        device.profile.clone()
                    } else {
                        entry
                            .get("profile")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                            .filter(|profile| !profile.is_empty())
                            .unwrap_or_else(|| device.profile.clone())
                    }
                },
                text(entry, "model"),
                text(entry, "link"),
            ),
            None => (
                preferred_name(None, device),
                device.color.clone(),
                device.icon.clone(),
                device.profile.clone(),
                device.model.clone(),
                device.link.clone(),
            ),
        };
        // 共用 VID:PID 的设备记住上次点选的型号；选中别的再切回来不丢。
        if existing.is_none()
            && let Some(pick) = self
                .model_picks
                .get(&device.id)
                .and_then(|id| device.model_candidates.iter().find(|c| &c.id == id))
                .cloned()
        {
            model = pick.id.clone();
            if is_device_icon_key(&pick.icon) {
                icon = pick.icon.clone();
            }
            if !pick.link.is_empty() {
                link = pick.link.clone();
            }
            if !pick.profile.is_empty() {
                protocol = pick.profile.clone();
            }
        }
        self.selected = Some(device.id.clone());
        self.mode = if existing.is_some() {
            AddMode::Edit
        } else {
            AddMode::Add
        };
        self.draft_name = label;
        self.color = ColorKey::from_str(&color).unwrap_or_else(|| pick_color(&self.configured(cx)));
        self.icon = ui_device_icon(&icon);
        self.protocol = protocol;
        self.model = model;
        self.link = link;
        self.protocol_editing = false;
        // 共用 VID:PID 且候选协议不同：等用户点选型号；协议等价时默认取第一台。
        if self.model.trim().is_empty()
            && let Some(first) = auto_model_choice(&device)
        {
            self.apply_model_choice(first);
            // 自动识别出型号时，旧复合协议名（如 "VXE V3 NK / R1 Nearlink 鼠标"）改成具体型号名。
            let current = self.draft_name.trim();
            if current.is_empty()
                || neutral_label(current, device)
                || current == device.profile_label
                || current == device.model_label
            {
                self.draft_name = first.label.clone();
            }
        } else if let Some(choice) = device
            .model_candidates
            .iter()
            .find(|choice| choice.id == self.model)
        {
            let current = self.draft_name.trim();
            if current.is_empty()
                || neutral_label(current, device)
                || current == device.profile_label
            {
                self.draft_name = choice.label.clone();
            }
        }
        self.probe = device.level.map(|_| (true, hit_text(device)));
        self.status = None;
        self.picker = None;
        let name = self.draft_name.clone();
        self.name_field.update(cx, |field, cx| {
            field.set_value(name, window, cx);
        });
        println!(
            "[add] select {} name={} existing={} profile={} model={}",
            device.id,
            self.draft_name,
            existing.is_some(),
            self.protocol,
            self.model
        );
        if existing.is_none() && !self.model.trim().is_empty() {
            self.model_picks
                .insert(device.id.clone(), self.model.clone());
        }
        cx.notify();
    }

    /// Apply the form side effects of a picked model (name / icon / link /
    /// default protocol), the model branch of `choose_choice`.
    fn apply_model_choice(&mut self, choice: &vxe_core::battery::models::ModelChoice) {
        self.model = choice.id.clone();
        if is_device_icon_key(&choice.icon) {
            self.icon = ui_device_icon(&choice.icon);
        }
        if !choice.link.is_empty() {
            self.link = choice.link.clone();
        }
        if !choice.profile.is_empty() {
            self.protocol = choice.profile.clone();
        }
    }

    fn toggle_row(&mut self, row: AddRow, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(position) = self.checked.iter().position(|id| id == &row.id) {
            self.checked.remove(position);
            if self.selected.as_deref() == Some(row.id.as_str()) {
                if let Some(last) = self.checked.last().cloned() {
                    if let Some(device) = self.scan.iter().find(|device| device.id == last).cloned()
                    {
                        let config = self.configured(cx);
                        let existing = config
                            .iter()
                            .find(|entry| same_hardware(entry, &device))
                            .cloned();
                        self.select_device(&device, existing.as_ref(), window, cx);
                    }
                } else {
                    self.clear_form(window, cx);
                }
            }
            self.status = None;
            println!("[add] uncheck {}", row.id);
            cx.notify();
            return;
        }
        self.checked.push(row.id.clone());
        let Some(device) = self.scan.iter().find(|device| device.id == row.id).cloned() else {
            return;
        };
        let config = self.configured(cx);
        let existing = config
            .iter()
            .find(|entry| same_hardware(entry, &device))
            .cloned();
        self.select_device(&device, existing.as_ref(), window, cx);
        println!("[add] check {} ({} checked)", row.id, self.checked.len());
    }

    /// 把表单重置为本次扫描的识别结果 (`resetRecognized`).
    fn reset_recognized(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(device) = self.selected_device().cloned() else {
            return;
        };
        self.draft_name = device.label.clone();
        self.protocol = device.profile.clone();
        self.model = device.model.clone();
        self.link = device.link.clone();
        self.protocol_editing = false;
        // 与 `select_device` 一致：共用 VID:PID 且协议冲突时不自动取第一个候选。
        if self.model.trim().is_empty()
            && let Some(first) = auto_model_choice(&device)
        {
            self.apply_model_choice(first);
            self.draft_name = first.label.clone();
        }
        if self.mode == AddMode::Add && !self.model.trim().is_empty() {
            self.model_picks.insert(device.id.clone(), self.model.clone());
        }
        self.color =
            ColorKey::from_str(&device.color).unwrap_or_else(|| pick_color(&self.configured(cx)));
        self.icon = ui_device_icon(&device.icon);
        self.probe = device.level.map(|_| (true, hit_text(&device)));
        self.status = None;
        let name = self.draft_name.clone();
        self.name_field.update(cx, |field, cx| {
            field.set_value(name, window, cx);
        });
        println!("[add] reset recognized values for {}", device.id);
        cx.notify();
    }

    /// Apply a popover selection (`onProfilePick` / `onModelPick`).
    fn choose_choice(
        &mut self,
        kind: PickerKind,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = self.draft_name.trim().to_owned();
        let device = self.selected_device().cloned();
        let mut suggested_name: Option<String> = None;
        match kind {
            PickerKind::Protocol => {
                let choices = self.protocol_rows();
                let prev_auto = choices
                    .iter()
                    .find(|choice| choice.id == self.protocol)
                    .map(|choice| profile_model_name(&choice.label))
                    .unwrap_or_default();
                self.protocol = id.clone();
                if !id.is_empty()
                    && self.model.is_empty()
                    && let Some(device) = &device
                {
                    let suggested = choices
                        .iter()
                        .find(|choice| choice.id == id)
                        .map(|choice| profile_model_name(&choice.label))
                        .unwrap_or_default();
                    let auto = before.is_empty()
                        || neutral_label(&before, device)
                        || (!prev_auto.is_empty() && before == prev_auto);
                    if !suggested.is_empty() && auto {
                        self.draft_name = suggested.clone();
                        suggested_name = Some(suggested);
                    }
                }
            }
            PickerKind::Model => {
                let previous = device
                    .as_ref()
                    .and_then(|device| {
                        device
                            .model_candidates
                            .iter()
                            .find(|choice| choice.id == self.model)
                    })
                    .map(|choice| choice.label.clone())
                    .unwrap_or_default();
                if let (Some(choice), Some(device)) = (
                    device.as_ref().and_then(|device| {
                        device
                            .model_candidates
                            .iter()
                            .find(|choice| choice.id == id)
                    }),
                    &device,
                ) {
                    let auto = before.is_empty()
                        || neutral_label(&before, device)
                        || before == device.profile_label
                        || before == device.model_label
                        || before == previous;
                    if auto {
                        self.draft_name = choice.label.clone();
                        suggested_name = Some(choice.label.clone());
                    }
                    self.apply_model_choice(choice);
                } else {
                    self.model = id.clone();
                }
                self.protocol_editing = false;
            }
        }
        if let Some(name) = suggested_name {
            self.name_field.update(cx, |field, cx| {
                field.set_value(name, window, cx);
            });
        }
        if kind == PickerKind::Model
            && self.mode == AddMode::Add
            && let Some(device) = &device
        {
            if self.model.trim().is_empty() {
                self.model_picks.remove(&device.id);
            } else {
                self.model_picks.insert(device.id.clone(), self.model.clone());
            }
        }
        self.picker = None;
        self.picker_search.clear();
        self.probe = None;
        self.status = None;
        println!("[add] picker {:?} -> {}", kind, id);
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.probe_picking_disabled() {
            self.status = Some("请等待当前任务结束".to_owned());
            cx.notify();
            return;
        }
        let Some(device) = self.selected_device().cloned() else {
            self.status = Some("先选择一台要保存的设备".to_owned());
            cx.notify();
            return;
        };
        // 批量添加：当前高亮设备用表单值，其余按勾选顺序保留识别结果。
        if self.checked.len() > 1 {
            let config = self.configured(cx);
            let fresh = fresh_checked(&self.scan, &self.checked, &config);
            if fresh.is_empty() {
                self.status = Some("选中的设备都已添加，无需重复添加".to_owned());
                cx.notify();
                return;
            }
            if !unresolved_checked(
                &self.scan,
                &self.checked,
                &config,
                self.selected.as_deref(),
                self.model_needs_pick(),
                &self.model_picks,
            )
            .is_empty()
            {
                self.status = Some("请先为共用接收器的设备选择型号".to_owned());
                cx.notify();
                return;
            }
            let form = self.form();
            let mut ok = 0usize;
            let mut last_error = String::new();
            for fresh_device in &fresh {
                let use_form = self.selected.as_deref() == Some(fresh_device.id.as_str());
                let item_form = if use_form {
                    form.clone()
                } else {
                    let mut name = fresh_device.label.clone();
                    let mut protocol = fresh_device.profile.clone();
                    let mut model = fresh_device.model.clone();
                    let mut link = fresh_device.link.clone();
                    let mut icon = match fresh_device.icon.as_str() {
                        "keyboard" | "headset" | "earbuds" | "gamepad" => {
                            fresh_device.icon.clone()
                        }
                        _ => "mouse".to_owned(),
                    };
                    // 共用接收器的设备：优先用记住/点选的型号；协议等价时才兜底
                    // 第一个候选。协议冲突且没选过的设备已由 unresolved_checked 拦住。
                    if model.trim().is_empty()
                        && let Some(choice) = self
                            .model_picks
                            .get(&fresh_device.id)
                            .and_then(|id| {
                                fresh_device
                                    .model_candidates
                                    .iter()
                                    .find(|choice| &choice.id == id)
                            })
                            .or_else(|| auto_model_choice(fresh_device))
                    {
                        model = choice.id.clone();
                        if !choice.profile.is_empty() {
                            protocol = choice.profile.clone();
                        }
                        if !choice.link.is_empty() {
                            link = choice.link.clone();
                        }
                        if is_device_icon_key(&choice.icon) {
                            icon = choice.icon.clone();
                        }
                        let current = name.trim();
                        if current.is_empty()
                            || neutral_label(current, fresh_device)
                            || current == fresh_device.profile_label
                            || current == fresh_device.model_label
                        {
                            name = choice.label.clone();
                        }
                    }
                    AddForm {
                        name,
                        protocol,
                        model,
                        link,
                        color: ColorKey::from_str(&fresh_device.color)
                            .map(|color| color.as_str().to_owned())
                            .unwrap_or_else(|| pick_color(&config).as_str().to_owned()),
                        icon,
                    }
                };
                let value = build_device_value(fresh_device, &item_form);
                match self.state.update(cx, |app, _| app.save_device(value, None)) {
                    Ok(_) => ok += 1,
                    Err(message) => last_error = message,
                }
            }
            let total = fresh.len();
            if ok == total {
                println!("[add] batch saved {ok} devices");
                self.checked.clear();
                self.state.update(cx, |app, _| app.begin_refresh());
                self.status = None;
                crate::state::send_global_action(AppAction::RefreshNow);
                crate::state::send_global_action(AppAction::Hide(
                    vxe_core::surface::SurfaceId::Add,
                ));
            } else {
                self.status = Some(if ok > 0 {
                    format!("已添加 {ok} 台，{} 台失败：{last_error}", total - ok)
                } else {
                    last_error
                });
            }
            cx.notify();
            return;
        }
        if self.model_needs_pick() {
            self.status = Some("请先选择设备型号".to_owned());
            cx.notify();
            return;
        }
        let form = self.form();
        if let Err(message) = validate_form(&device, &form) {
            self.status = Some(message);
            cx.notify();
            return;
        }
        let existing = self.existing_id(cx);
        let value = if existing.is_some() {
            Value::Object(update_fields(&device, &form))
        } else {
            build_device_value(&device, &form)
        };
        let result = self
            .state
            .update(cx, |app, _| app.save_device(value, existing.as_deref()));
        match result {
            Ok(saved) => {
                let id = saved
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("-")
                    .to_owned();
                println!(
                    "[add] saved device={} label={} profile={} model={}",
                    id,
                    saved.get("label").and_then(Value::as_str).unwrap_or("-"),
                    form.protocol,
                    form.model
                );
                self.state.update(cx, |app, _| {
                    app.begin_refresh();
                });
                self.status = None;
                crate::state::send_global_action(AppAction::RefreshNow);
                crate::state::send_global_action(AppAction::Hide(
                    vxe_core::surface::SurfaceId::Add,
                ));
            }
            Err(message) => {
                eprintln!("[add] save failed: {message}");
                self.status = Some(format!("保存失败：{message}"));
            }
        }
        cx.notify();
    }
}

impl Render for AddView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.state.read(cx).awaiting_panel_bounds(SurfaceId::Add) {
            return div().size_full();
        }
        let (theme, unknown_count, motion, minimal) = {
            let app = self.state.read(cx);
            let minimal = crate::views::minimal_style::is_minimal(&app.store);
            crate::views::minimal_style::sync_button_motion(minimal);
            let theme = if minimal {
                Theme::minimal(app.theme)
            } else {
                Theme::from_id(app.theme)
            };
            (
                theme,
                self.unknowns.len(),
                window_motion::panel_frame(app, SurfaceId::Add, window),
                minimal,
            )
        };
        let tokens = theme.tokens;
        let metrics = window_motion::metrics(Metrics::default(), &motion);
        let style = ControlStyle::new(theme, metrics);
        let settled = self.resize_gate.settled(motion.panel_size(window), cx);
        let (backdrop, label) = if minimal {
            let pal = crate::views::minimal_style::pal(theme.id);
            (
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(metrics.s(ADD_RADIUS)))
                    .bg(pal.surface),
                None,
            )
        } else {
            self.backdrop.panel_texture(
                theme,
                window,
                self.state.read(cx),
                motion,
                ADD_RADIUS,
                settled,
            )
        };
        let window_size = motion.panel_size(window);
        // Extra height beyond the 459×586.5 design grows the device list; a
        // shorter window scrolls the form between the fixed header and footer.
        let panel_height = window_size.1;
        let extra_h = (panel_height - ADD_HEIGHT).max(0.0);
        let list_h = ADD_LIST_HEIGHT + extra_h;
        let rows_per_page = add_rows_per_page(panel_height);
        let footer_mb = (panel_height - (ADD_FOOTER_TOP + ADD_FOOTER_HEIGHT)).clamp(8.0, 37.5);
        let ink: Hsla = tokens.ink().into();
        let ink2: Hsla = tokens.ink2().into();
        let ink3: Hsla = tokens.ink3().into();
        let accent: Hsla = tokens.accent().into();
        let entity = cx.entity();

        // Menu-toggle Lottie follows the picker overlay (700 ms hamburger ↔ X).
        // The add surface has no shared animation ticker, so a local 16 ms loop
        // drives the morph while it runs.
        let now = now_ms();
        self.menu_play.set_target(self.picker.is_some(), now);
        if self.menu_play.is_animating(now) && !self.menu_ticker {
            self.menu_ticker = true;
            cx.spawn(async move |view, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(16))
                        .await;
                    let Ok(keep) = view.update(cx, |view, cx| {
                        let now = now_ms();
                        view.menu_play.set_target(view.picker.is_some(), now);
                        cx.notify();
                        if view.menu_play.is_animating(now) {
                            true
                        } else {
                            view.menu_ticker = false;
                            false
                        }
                    }) else {
                        break;
                    };
                    if !keep {
                        break;
                    }
                }
            })
            .detach();
        }
        let menu_progress = self.menu_play.sample(now);

        // 扫描完成后初始一律「全部不选中 / 不勾选」；点击条目才选中并反相勾选。
        if std::mem::take(&mut self.auto_check_pending) {
            self.checked.clear();
            self.model_picks.clear();
            self.clear_form(window, cx);
            println!("[add] default: nothing selected or checked");
        }

        let (rows, _config) = self.list_rows(cx);
        let total = rows.len();
        if total <= rows_per_page {
            self.offset = 0;
        } else {
            self.offset = self.offset.min(total - rows_per_page);
        }
        let page: Vec<AddRow> = rows
            .iter()
            .skip(self.offset)
            .take(rows_per_page)
            .cloned()
            .collect();

        // ----- header -----------------------------------------------------
        let header = div()
            .relative()
            .flex_none()
            .w_full()
            .h(px(metrics.s(59.5)))
            .when(!motion.transitioning(), |el| {
                el.on_mouse_down(gpui::MouseButton::Left, crate::shell::drag_caption)
            })
            .child(
                div()
                    .absolute()
                    .top(px(metrics.s(17.0)))
                    .left(px(metrics.s(ADD_PAD_X)))
                    .child(text_el(
                        self.mode.header(),
                        TextSpec::new(FONT_BODY, 17.85, FontWeight::BOLD),
                        ink,
                    )),
            )
            .child(
                div()
                    .absolute()
                    .top(px(metrics.s(43.35)))
                    .left(px(metrics.s(ADD_PAD_X)))
                    .right(px(metrics.s(ADD_PAD_X)))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(text_el(
                        self.mode.subtitle(),
                        TextSpec::new(FONT_BODY, 12.325, FontWeight::NORMAL),
                        ink2,
                    )),
            )
            .child(
                div()
                    .absolute()
                    .top(px(metrics.s(17.0)))
                    .right(px(metrics.s(8.5)))
                    .occlude()
                    .child(icon_button(
                        "add-close",
                        LineIconName::Close,
                        31,
                        PillButtonVariant::Ghost,
                        false,
                        |_, _, _| {
                            crate::state::send_global_action(AppAction::Hide(
                                vxe_core::surface::SurfaceId::Add,
                            ))
                        },
                        style,
                    )),
            );

        let busy = self.scanning || self.probing_unknown;
        let rescan_color = if busy { ink3 } else { accent };
        let rescan_entity = entity.clone();
        let rescan = div()
            .id("add-rescan")
            .h(px(metrics.s(16.0)))
            .flex()
            .items_center()
            .text_color(rescan_color)
            .font_family(FONT_BODY)
            .text_size(px(12.75))
            .font_weight(FontWeight::BOLD)
            .when(busy, |el| el.opacity(0.5))
            .when(!busy, |el| {
                el.cursor_pointer()
                    .hover(move |el| el.text_color(ink))
                    .on_click(move |_, _, cx| {
                        rescan_entity.update(cx, |view, cx| view.start_scan(cx));
                    })
            })
            .child(if self.scanning {
                "扫描中…"
            } else {
                "重新扫描"
            });
        let section_head = div().child(text_el(
            "本机设备",
            TextSpec::new(FONT_BODY, 12.75, FontWeight::BOLD),
            ink,
        ));
        let section_row = div()
            .flex_none()
            .w_full()
            .h(px(metrics.s(16.0)))
            .mt(px(metrics.s(11.9)))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(metrics.s(12.0)))
            .child(section_head)
            .child(rescan);

        // ----- list -------------------------------------------------------
        let list = if self.scanning || page.is_empty() {
            let (title, detail) = if self.scanning {
                (
                    "正在扫描…",
                    "扫描本机 HID 与蓝牙设备，匹配电量协议；需要时可点「试读」验证。",
                )
            } else {
                ("没有找到可读电量的设备", "蓝牙设备要先配对并连上再扫描。")
            };
            let empty_entity = entity.clone();
            div()
                .id("add-empty-list")
                .flex_none()
                .w_full()
                .mt(px(metrics.s(4.4)))
                .h(px(metrics.s(list_h)))
                .rounded(px(metrics.s(tokens.r_tile())))
                .border_1()
                .border_color(tokens.color("card-line"))
                .bg(solid_background(tokens.color("card")))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(metrics.s(6.8)))
                .px(px(metrics.s(15.3)))
                .child(text_el(
                    title,
                    TextSpec::new(FONT_BODY, 12.75, FontWeight::BOLD),
                    ink,
                ))
                .child(
                    div()
                        .max_w(px(metrics.s(260.0)))
                        .text_center()
                        .child(text_el(
                            detail,
                            TextSpec::new(FONT_BODY, 11.475, FontWeight::NORMAL),
                            tokens.color("muted").into(),
                        )),
                )
                .child(
                    div()
                        .id("add-empty-scan")
                        .opacity(if self.scanning { 0.5 } else { 1.0 })
                        .when(!self.scanning, |el| {
                            el.child(pill_button(
                                "add-rescan-cta",
                                "重新扫描",
                                PillButtonVariant::Primary,
                                ButtonSize::Sm,
                                Some(LineIconName::Refresh),
                                false,
                                move |_, _, cx| {
                                    empty_entity.update(cx, |view, cx| view.start_scan(cx));
                                },
                                style,
                            ))
                        })
                        .when(self.scanning, |el| {
                            el.child(pill_button(
                                "add-rescan-cta",
                                "扫描中…",
                                PillButtonVariant::Primary,
                                ButtonSize::Sm,
                                Some(LineIconName::Refresh),
                                true,
                                |_, _, _| {},
                                style,
                            ))
                        }),
                )
        } else {
            let mut children = Vec::new();
            for row in &page {
                children.push(
                    device_row_element(
                        row,
                        self.selected.as_deref(),
                        &self.checked,
                        entity.clone(),
                        style,
                        tokens,
                        ink,
                        ink2,
                        ink3,
                        accent,
                    )
                    .into_any_element(),
                );
            }
            let list_entity = entity.clone();
            let page_total = total;
            div()
                .id("add-list")
                .flex_none()
                .w_full()
                .mt(px(metrics.s(4.4)))
                .h(px(metrics.s(list_h)))
                .flex()
                .flex_col()
                .gap(px(metrics.s(ADD_ROW_GAP)))
                .on_scroll(move |event, _, cx| {
                    let delta = scroll_delta_px(event.delta);
                    if delta == 0.0 || page_total <= rows_per_page {
                        return;
                    }
                    cx.stop_propagation();
                    let step = if delta < 0.0 { -1i32 } else { 1i32 };
                    list_entity.update(cx, |view, cx| {
                        let next = (view.offset as i32 + step)
                            .clamp(0, (page_total - rows_per_page) as i32);
                        if next as usize != view.offset {
                            view.offset = next as usize;
                            cx.notify();
                        }
                    });
                })
                .children(children)
        };

        // ----- protocol / model row --------------------------------------
        let kind = self.selector_kind();
        let choices = match kind {
            PickerKind::Protocol => self.protocol_rows(),
            PickerKind::Model => self.model_rows(),
        };
        let current = match kind {
            PickerKind::Protocol => self.protocol.as_str(),
            PickerKind::Model => self.model.as_str(),
        };
        let current_label = choice_label(&choices, current, "自动");

        let probe_text = if self.detecting {
            "正在试读…".to_owned()
        } else if self.selected.is_none() {
            "先选择设备".to_owned()
        } else if self.model_needs_pick() {
            "请选择型号".to_owned()
        } else {
            self.probe
                .as_ref()
                .map(|(_, text)| text.clone())
                .unwrap_or_else(|| "未试读".to_owned())
        };
        let probe_color = if self.detecting {
            ink3
        } else if let Some((ok, _)) = &self.probe {
            if *ok {
                tokens.color("ink-good").into()
            } else {
                tokens.color("pal-red").into()
            }
        } else {
            ink3
        };

        let toggle = self.has_model_choices().then(|| {
            let toggle_entity = entity.clone();
            div()
                .id("add-protocol-toggle")
                .cursor_pointer()
                .text_color(accent)
                .font_family(FONT_BODY)
                .text_size(px(12.75))
                .font_weight(FontWeight::BOLD)
                .hover(move |el| el.text_color(ink))
                .on_click(move |_, _, cx| {
                    toggle_entity.update(cx, |view, cx| {
                        view.protocol_editing = !view.protocol_editing;
                        view.picker = None;
                        view.picker_search.clear();
                        cx.notify();
                    });
                })
                .child(if self.protocol_editing {
                    "返回型号"
                } else {
                    "更改协议"
                })
        });

        let (probe_done, probe_total) = self
            .probe_progress
            .iter()
            .filter_map(|slot| *slot)
            .fold((0usize, 0usize), |(done, total), (item_done, item_total)| {
                (done + item_done, total + item_total)
            });
        let probe_action_label = if self.probing_unknown {
            if probe_total > 0 {
                format!("探测中 {probe_done}/{probe_total} · 取消")
            } else {
                "探测中 · 取消".to_owned()
            }
        } else {
            format!("未知 {unknown_count} · 自动探测")
        };
        let unknown_entity = entity.clone();
        let unknown_link = (unknown_count > 0).then(|| {
            div()
                .id("add-probe-unknown")
                .min_w(px(0.0))
                .truncate()
                .cursor_pointer()
                .text_color(accent)
                .font_family(FONT_BODY)
                .text_size(px(12.75))
                .font_weight(FontWeight::BOLD)
                .hover(move |el| el.text_color(ink))
                .on_click(move |_, _, cx| {
                    unknown_entity.update(cx, |view, cx| {
                        if view.probing_unknown {
                            view.cancel_probe_unknown(cx);
                        } else {
                            view.run_probe_unknown(cx);
                        }
                    });
                })
                .child(probe_action_label)
        });
        let status_row = div()
            .id("add-status-row")
            .flex_none()
            .w_full()
            .mt(px(metrics.s(9.3)))
            .h(px(metrics.s(22.0)))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(metrics.s(12.0)))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(metrics.s(15.3)))
                    .child(text_el(
                        kind.selector_label(),
                        TextSpec::new(FONT_BODY, 12.75, FontWeight::BOLD),
                        ink,
                    ))
                    .children(toggle),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(metrics.s(6.8)))
                    .children(unknown_link)
                    .when_some(self.unknown_report.clone(), |el, report| {
                        el.child(div().flex_1().min_w(px(0.0)).truncate().child(text_el(
                            report,
                            TextSpec::new(FONT_BODY, 12.75, FontWeight::BOLD),
                            ink3,
                        )))
                    })
                    .child(
                        div()
                            .flex_none()
                            .size(px(metrics.s(5.95)))
                            .rounded_full()
                            .bg(probe_color),
                    )
                    .child(div().min_w(px(0.0)).max_w(px(metrics.s(150.0))).truncate().child(
                        text_el(
                            probe_text,
                            TextSpec::new(FONT_BODY, 12.75, FontWeight::BOLD),
                            probe_color,
                        ),
                    )),
            );

        let selector_entity = entity.clone();
        // 原型 `pselect__trigger`：独立胶囊触发钮，展开标识贴在胶囊右缘
        //（`margin-left: auto`），点整颗胶囊双向切换。
        let selector = div()
            .id("add-selector")
            .flex_1()
            .min_w(px(0.0))
            .h(px(metrics.s(28.9)))
            .px(px(metrics.s(11.9)))
            .pr(px(metrics.s(10.2)))
            .rounded_full()
            .border_1()
            .border_color(tokens.color("ctrl-line"))
            .flex()
            .items_center()
            .gap(px(metrics.s(6.8)))
            .cursor_pointer()
            .on_click(move |_, window, cx| {
                let mut opening = false;
                selector_entity.update(cx, |view, cx| {
                    if view.picker.is_some() {
                        view.picker = None;
                        view.picker_search.clear();
                    } else {
                        let kind = view.selector_kind();
                        view.picker = Some(kind);
                        view.picker_search.clear();
                        view.picker_scroll =
                            ScrollViewState::new(PICKER_VISIBLE_ROWS as f32 * PICKER_ROW_H);
                        let current = match kind {
                            PickerKind::Protocol => view.protocol.clone(),
                            PickerKind::Model => view.model.clone(),
                        };
                        let choices = match kind {
                            PickerKind::Protocol => view.protocol_rows(),
                            PickerKind::Model => view.model_rows(),
                        };
                        view.picker_expanded = choices
                            .iter()
                            .find(|choice| choice.id == current)
                            .map(|choice| vec![choice.detail.clone()])
                            .unwrap_or_default();
                        opening = true;
                    }
                    cx.notify();
                });
                if opening {
                    let field = selector_entity.read(cx).picker_search_field.clone();
                    field.update(cx, |field, cx| {
                        field.set_value("", window, cx);
                        field.focus(window, cx);
                    });
                }
            })
            .child(div().flex_1().min_w(px(0.0)).truncate().child(text_el(
                current_label.to_owned(),
                TextSpec::new(FONT_BODY, 13.0, FontWeight::BOLD),
                ink,
            )))
            .child(menu_icon(metrics.s(15.3), ink3, menu_progress))
            .press_feedback();

        let detect_entity = entity.clone();
        let test_read = pill_button(
            "add-test-read",
            if self.detecting {
                "试读中…"
            } else {
                "试读"
            },
            PillButtonVariant::Soft,
            ButtonSize::Md,
            None,
            self.probe_picking_disabled() || self.selected.is_none() || self.model_needs_pick(),
            move |_, _, cx| {
                detect_entity.update(cx, |view, cx| view.run_detect(cx));
            },
            style,
        );

        let selector_card = div()
            .flex_none()
            .w_full()
            .mt(px(metrics.s(7.2)))
            .h(px(metrics.s(44.0)))
            .px(px(metrics.s(8.0)))
            .flex()
            .items_center()
            .gap(px(metrics.s(6.8)))
            .rounded(px(metrics.s(10.2)))
            .border_1()
            .border_color(tokens.color("card-line"))
            .bg(solid_background(tokens.color("card")))
            .child(selector)
            .child(test_read);

        let name_label = div().child(text_el(
            "名称",
            TextSpec::new(FONT_BODY, 12.75, FontWeight::BOLD),
            ink,
        ));
        let reset_link = self.existing_id(cx).is_some().then(|| {
            let reset_entity = entity.clone();
            div()
                .id("add-reset-recognized")
                .cursor_pointer()
                .text_color(accent)
                .font_family(FONT_BODY)
                .text_size(px(12.75))
                .font_weight(FontWeight::BOLD)
                .hover(move |el| el.text_color(ink))
                .on_click(move |_, window, cx| {
                    reset_entity.update(cx, |view, cx| view.reset_recognized(window, cx));
                })
                .child("重置为识别结果")
        });
        let name_row = div()
            .flex_none()
            .w_full()
            .mt(px(metrics.s(13.2)))
            .h(px(metrics.s(16.0)))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(metrics.s(12.0)))
            .child(name_label)
            .children(reset_link);
        let name_box = div()
            .flex_none()
            .w_full()
            .mt(px(metrics.s(13.2)))
            .h(px(metrics.s(44.0)))
            .child(self.name_field.clone());

        let icon_row = field_row(
            "图标",
            icon_grid(self.icon, entity.clone(), tokens, metrics),
            ink,
            metrics,
        )
        .mt(px(metrics.s(13.2)));

        let save_entity = entity.clone();
        let footer_status = self.status.clone();
        let bulk_add = self.checked.len() > 1;
        let config_snapshot = self.configured(cx);
        let fresh_count = fresh_checked(&self.scan, &self.checked, &config_snapshot).len();
        let unresolved = unresolved_checked(
            &self.scan,
            &self.checked,
            &config_snapshot,
            self.selected.as_deref(),
            self.model_needs_pick(),
            &self.model_picks,
        )
        .len();
        let page_hint = {
            let mut parts: Vec<String> = Vec::new();
            if total > rows_per_page {
                parts.push(format!(
                    "滚轮翻页 · {}-{} / {total}",
                    self.offset + 1,
                    (self.offset + rows_per_page).min(total)
                ));
            }
            if !self.checked.is_empty() {
                parts.push(format!("已选 {} 台", self.checked.len()));
            }
            parts.join(" · ")
        };
        let footer_hint = footer_status.clone().unwrap_or_else(|| {
            if bulk_add {
                format!("已选 {} 台 · 表单只编辑当前高亮设备", self.checked.len())
            } else if page_hint.is_empty() {
                self.mode.footer_hint().to_owned()
            } else {
                page_hint
            }
        });
        let footer_color = if footer_status.is_some() {
            tokens.color("pal-red").into()
        } else {
            ink2
        };
        let save_label = if bulk_add {
            if fresh_count > 0 {
                format!("添加 {fresh_count} 台")
            } else {
                "无可添加".to_owned()
            }
        } else {
            self.mode.save_label().to_owned()
        };
        let save_disabled = self.probe_picking_disabled()
            || self.selected.is_none()
            || if bulk_add {
                fresh_count == 0 || unresolved > 0
            } else {
                self.model_needs_pick()
            };
        let footer = div()
            .w_full()
            .h(px(metrics.s(ADD_FOOTER_HEIGHT)))
            .flex()
            .items_center()
            .gap(px(metrics.s(10.2)))
            .child(div().flex_1().min_w(px(0.0)).truncate().child(text_el(
                footer_hint,
                TextSpec::new(FONT_BODY, 11.9, FontWeight::NORMAL),
                footer_color,
            )))
            .child(pill_button(
                "add-cancel",
                "取消",
                PillButtonVariant::Dark,
                ButtonSize::Sm,
                None,
                false,
                |_, _, _| {
                    crate::state::send_global_action(AppAction::Hide(
                        vxe_core::surface::SurfaceId::Add,
                    ))
                },
                style,
            ))
            .child(pill_button(
                "add-save",
                save_label,
                PillButtonVariant::Primary,
                ButtonSize::Sm,
                Some(LineIconName::Check),
                save_disabled,
                move |_, _, cx| {
                    save_entity.update(cx, |view, cx| view.save(cx));
                },
                style,
            ));

        // ----- choice popover --------------------------------------------
        // Taller windows keep the picker just above the selector card; shorter
        // windows anchor it above the pinned footer and cap its height.
        let picker_bottom_offset = if panel_height >= ADD_HEIGHT {
            ADD_HEIGHT - PICKER_BOTTOM
        } else {
            60.0
        };
        let max_panel_h =
            (panel_height - picker_bottom_offset - 8.0).max(PICKER_SEARCH_H + PICKER_ROW_H);
        let mut picker_layer: Vec<AnyElement> = Vec::new();
        if let Some(kind) = self.picker {
            let rows_choices = match kind {
                PickerKind::Protocol => self.protocol_rows(),
                PickerKind::Model => self.model_rows(),
            };
            let selected_value = match kind {
                PickerKind::Protocol => self.protocol.clone(),
                PickerKind::Model => self.model.clone(),
            };
            let searching = !self.picker_search.trim().is_empty();
            let expand_all = kind == PickerKind::Model || searching;
            let groups = choice_groups(&rows_choices, &self.picker_search);
            let empty_row = rows_choices
                .iter()
                .find(|choice| choice.id.is_empty())
                .cloned();
            let show_empty = !searching && empty_row.is_some();
            let expanded =
                |vendor: &str| expand_all || self.picker_expanded.iter().any(|item| item == vendor);
            let mut content_rows = usize::from(show_empty);
            for group in &groups {
                content_rows += 1 + if expanded(&group.vendor) {
                    group.items.len()
                } else {
                    0
                };
            }
            if groups.is_empty() {
                content_rows += 1;
            }
            let max_body_h = (max_panel_h - PICKER_SEARCH_H).min(PICKER_HEIGHT - PICKER_SEARCH_H);
            let body_h = ((content_rows as f32 * PICKER_ROW_H) + 10.2)
                .clamp(PICKER_ROW_H, max_body_h.max(PICKER_ROW_H));
            self.picker_scroll.viewport_height = body_h;
            self.picker_scroll.content_height = content_rows as f32 * PICKER_ROW_H + 10.2;
            self.picker_scroll.clamp_offset();

            let backdrop_entity = entity.clone();
            let dismiss = div()
                .id("add-picker-backdrop")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .on_click(move |_, _, cx| {
                    // 遮罩在卡片之上，同一点击也会落到下方 selector 的 on_click；
                    // 不停止传播的话会先关再开，视觉上就是「点图标收不起」。
                    cx.stop_propagation();
                    backdrop_entity.update(cx, |view, cx| {
                        view.picker = None;
                        view.picker_search.clear();
                        cx.notify();
                    });
                });

            let mut body_children: Vec<AnyElement> = Vec::new();

            // 固定首行：不指定 / 请选择型号（仅无搜索词时出现）。
            if let Some(choice) = empty_row.filter(|_| show_empty) {
                let click_entity = entity.clone();
                let id = choice.id.clone();
                body_children.push(
                    div()
                        .id("add-choice-none")
                        .h(px(metrics.s(PICKER_ROW_H)))
                        .px(px(metrics.s(8.5)))
                        .flex()
                        .items_center()
                        .rounded(px(metrics.s(7.0)))
                        .when(selected_value.is_empty(), |el| {
                            el.bg(solid_background(tokens.color("accent-soft")))
                        })
                        .cursor_pointer()
                        .hover(move |el| el.bg(solid_background(tokens.color("card-hi"))))
                        .on_click(move |_, window, cx| {
                            click_entity.update(cx, |view, cx| {
                                view.choose_choice(kind, id.clone(), window, cx)
                            });
                        })
                        .child(text_el(
                            choice.label.clone(),
                            TextSpec::new(FONT_BODY, 12.75, FontWeight::BOLD),
                            if selected_value.is_empty() {
                                accent
                            } else {
                                ink
                            },
                        ))
                        .press_feedback()
                        .into_any_element(),
                );
            }

            for group in &groups {
                let is_open = expanded(&group.vendor);
                let toggle_entity = entity.clone();
                let vendor = group.vendor.clone();
                body_children.push(
                    div()
                        .id(format!("add-group-{vendor}"))
                        .h(px(metrics.s(PICKER_ROW_H)))
                        .px(px(metrics.s(8.5)))
                        .flex()
                        .items_center()
                        .gap(px(metrics.s(6.8)))
                        .rounded(px(metrics.s(7.0)))
                        .cursor_pointer()
                        .text_color(ink3)
                        .hover(move |el| el.bg(solid_background(tokens.color("card-hi"))))
                        .on_click(move |_, _, cx| {
                            toggle_entity.update(cx, |view, cx| {
                                if let Some(position) =
                                    view.picker_expanded.iter().position(|item| item == &vendor)
                                {
                                    view.picker_expanded.remove(position);
                                } else {
                                    view.picker_expanded.push(vendor.clone());
                                }
                                cx.notify();
                            });
                        })
                        .child(text_el(
                            if is_open { "▾" } else { "▸" },
                            TextSpec::new(FONT_BODY, 9.35, FontWeight::NORMAL),
                            ink3,
                        ))
                        .child(div().flex_1().min_w(px(0.0)).truncate().child(text_el(
                            group.vendor.clone(),
                            TextSpec::new(FONT_BODY, 11.475, FontWeight::BOLD),
                            ink3,
                        )))
                        .child(text_el(
                            group.items.len().to_string(),
                            TextSpec::new(FONT_BODY, 10.5, FontWeight::NORMAL),
                            ink3,
                        ))
                        .press_feedback()
                        .into_any_element(),
                );
                if !is_open {
                    continue;
                }
                for choice in &group.items {
                    let active = choice.id == selected_value;
                    let click_entity = entity.clone();
                    let id = choice.id.clone();
                    body_children.push(
                        div()
                            .id(format!("add-choice-{id}"))
                            .h(px(metrics.s(PICKER_ROW_H)))
                            .pl(px(metrics.s(25.5)))
                            .pr(px(metrics.s(10.2)))
                            .flex()
                            .items_center()
                            .gap(px(metrics.s(6.8)))
                            .rounded(px(metrics.s(7.0)))
                            .when(active, |el| {
                                el.bg(solid_background(tokens.color("accent-soft")))
                            })
                            .cursor_pointer()
                            .hover(move |el| el.bg(solid_background(tokens.color("card-hi"))))
                            .on_click(move |_, window, cx| {
                                click_entity.update(cx, |view, cx| {
                                    view.choose_choice(kind, id.clone(), window, cx)
                                });
                            })
                            .child(div().flex_1().min_w(px(0.0)).truncate().child(text_el(
                                choice.label.clone(),
                                TextSpec::new(FONT_BODY, 12.75, FontWeight::SEMIBOLD),
                                if active { accent } else { ink },
                            )))
                            .press_feedback()
                            .into_any_element(),
                    );
                }
            }

            if groups.is_empty() {
                body_children.push(
                    div()
                        .py(px(metrics.s(11.9)))
                        .text_center()
                        .child(text_el(
                            "没有匹配的协议",
                            TextSpec::new(FONT_BODY, 11.475, FontWeight::NORMAL),
                            ink3,
                        ))
                        .into_any_element(),
                );
            }

            let content = div()
                .w_full()
                .flex()
                .flex_col()
                .px(px(metrics.s(5.1)))
                .py(px(metrics.s(5.1)))
                .children(body_children);
            let scroll = scroll_view(
                &theme,
                metrics,
                self.picker_scroll,
                now_ms(),
                body_h,
                content,
            );
            let wheel_entity = entity.clone();
            let scroll_area = div()
                .flex_1()
                .min_h(px(0.0))
                .on_scroll(move |event, _, cx| {
                    let delta = scroll_delta_px(event.delta);
                    if delta == 0.0 {
                        return;
                    }
                    wheel_entity.update(cx, |view, cx| {
                        view.picker_scroll.scroll_by(delta);
                        view.picker_scroll.mark_scrolled(now_ms());
                        cx.notify();
                    });
                })
                .child(scroll);

            let search_row = div()
                .flex_none()
                .h(px(metrics.s(PICKER_SEARCH_H)))
                .px(px(metrics.s(10.2)))
                .flex()
                .items_center()
                .gap(px(metrics.s(6.8)))
                .border_b_1()
                .border_color(tokens.color("card-line"))
                .child(line_icon(LineIconName::Search, metrics.s(11.9), ink3))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .h_full()
                        .child(self.picker_search_field.clone()),
                );

            let panel_h = PICKER_SEARCH_H + body_h;
            let panel = div()
                .absolute()
                .bottom(px(metrics.s(picker_bottom_offset)))
                .left(px(metrics.s(ADD_PAD_X)))
                .right(px(metrics.s(ADD_PAD_X)))
                .h(px(metrics.s(panel_h)))
                .rounded(px(metrics.s(tokens.r_tile())))
                .border_1()
                .border_color(tokens.color("card-line"))
                .bg(solid_background(tokens.color("menu-solid")))
                .flex()
                .flex_col()
                .overflow_hidden()
                .shadow(vec![
                    BoxShadow::new(
                        px(0.0),
                        px(metrics.s(22.0)),
                        Hsla::from(tokens.color("shadow-float")).opacity(0.26),
                    )
                    .blur_radius(px(metrics.s(56.0))),
                ])
                .child(search_row)
                .child(
                    div()
                        .flex_none()
                        .min_h(px(0.0))
                        .h(px(metrics.s(body_h)))
                        .child(scroll_area),
                );
            picker_layer.push(dismiss.into_any_element());
            picker_layer.push(panel.into_any_element());
        }

        let form = div()
            .w_full()
            .flex()
            .flex_col()
            .px(px(metrics.s(ADD_PAD_X)))
            .child(section_row)
            .child(list)
            .child(status_row)
            .child(selector_card)
            .child(name_row)
            .child(name_box)
            .child(icon_row);
        let footer_wrap = div()
            .flex_none()
            .w_full()
            .px(px(metrics.s(ADD_PAD_X)))
            .pt(px(metrics.s(13.3)))
            .pb(px(metrics.s(footer_mb)))
            .child(footer);
        let column = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .id("add-form-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_y_scroll()
                    .child(form),
            )
            .child(footer_wrap);

        window_motion::wrap_panel(
            self.state.read(cx),
            SurfaceId::Add,
            motion
                .panel(window, window_size, ADD_RADIUS)
                .when(tokens.theme().is_light(), |el| {
                    el.border_1().border_color(tokens.color("card-line"))
                })
                .font_family(FONT_BODY)
                .when(tokens.theme().is_light(), |el| {
                    el.bg(tokens.color("bg").opacity(motion.texture_opacity()))
                })
                .child(backdrop)
                .child(motion.group(0, column))
                .children(picker_layer),
            &motion,
            metrics,
        )
        .children(label)
    }
}

// ---------------------------------------------------------------------------
// Element helpers
// ---------------------------------------------------------------------------

fn text_el(text: impl Into<SharedString>, spec: TextSpec, color: Hsla) -> impl IntoElement {
    let text: SharedString = text.into();
    div()
        .font_family(spec.family)
        .text_size(px(spec.size))
        .font_weight(spec.weight)
        .text_color(color)
        .child(text)
}

#[allow(clippy::too_many_arguments)]
fn device_row_element(
    row: &AddRow,
    selected: Option<&str>,
    checked: &[String],
    entity: Entity<AddView>,
    style: ControlStyle,
    tokens: &'static Tokens,
    ink: Hsla,
    ink2: Hsla,
    ink3: Hsla,
    accent: Hsla,
) -> impl IntoElement {
    let metrics = style.metrics;
    let active = selected == Some(row.id.as_str());
    let is_checked = checked.iter().any(|id| id == &row.id);
    let hover_line = tokens.color("card-line-hover");
    let row_for_click = row.clone();
    let click_entity = entity.clone();
    let check_bg = if is_checked {
        accent
    } else {
        tokens.color("card").into()
    };
    let check_line = if is_checked {
        accent
    } else {
        tokens.ink3().into()
    };
    let state_color = if row.state.ends_with('%') {
        tokens.color("green-text").into()
    } else if row.added {
        ink3
    } else {
        accent
    };

    div()
        .id(format!("add-row-{}", row.id))
        .h(px(metrics.s(ADD_ROW_HEIGHT)))
        .px(px(metrics.s(10.2)))
        .pr(px(metrics.s(11.9)))
        .flex()
        .items_center()
        .gap(px(metrics.s(8.5)))
        .rounded(px(metrics.s(tokens.r_tile())))
        .border_1()
        .border_color(if active {
            tokens.accent()
        } else {
            tokens.color("card-line")
        })
        .bg(solid_background(if active {
            tokens.color("accent-soft")
        } else {
            tokens.color("card")
        }))
        .cursor_pointer()
        .hover(move |el| el.border_color(hover_line))
        .on_click(move |_, window, cx| {
            click_entity.update(cx, |view, cx| {
                view.toggle_row(row_for_click.clone(), window, cx)
            });
        })
        .child(
            div()
                .flex_none()
                .size(px(metrics.s(15.3)))
                .rounded(px(metrics.s(5.1)))
                .border_1()
                .border_color(check_line)
                .bg(check_bg)
                .flex()
                .items_center()
                .justify_center()
                .when(is_checked, |el| {
                    el.child(line_icon(
                        LineIconName::Check,
                        metrics.s(10.2),
                        Hsla::from(tokens.accent_fg()),
                    ))
                }),
        )
        .child(
            div()
                .flex_none()
                .size(px(metrics.s(25.5)))
                .flex()
                .items_center()
                .justify_center()
                .child(device_icon(ui_device_icon(row.icon), metrics.s(20.0), ink)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                // 裁剪盒上下各扩 2 px，避免紧行高 + overflow hidden 裁掉 CJK 字形下缘（如「耳机」的「耳」）。
                .child(div().truncate().py(px(2.0)).my(px(-2.0)).child(text_el(
                    row.label.clone(),
                    TextSpec::new(FONT_BODY, 12.75, FontWeight::BOLD),
                    ink,
                )))
                .child(div().truncate().py(px(2.0)).my(px(-2.0)).child(text_el(
                    row.ident.clone(),
                    TextSpec::new(FONT_BODY, 11.9, FontWeight::NORMAL),
                    ink2,
                ))),
        )
        .child(
            div()
                .flex_none()
                .h(px(metrics.s(18.7)))
                .px(px(metrics.s(6.8)))
                .rounded_full()
                .border_1()
                .border_color(tokens.color("card-line"))
                .bg(solid_background(tokens.color("card")))
                .flex()
                .items_center()
                .child(text_el(
                    row.link.clone(),
                    TextSpec::new(FONT_BODY, 10.2, FontWeight::BOLD),
                    ink2,
                )),
        )
        .child(
            div()
                .flex_none()
                .min_w(px(metrics.s(39.1)))
                .flex()
                .justify_end()
                .child(text_el(
                    row.state.clone(),
                    TextSpec::new(FONT_BODY, 11.9, FontWeight::BOLD),
                    state_color,
                )),
        )
        .press_feedback()
}

/// Device-list rows visible for a panel height: four design rows plus any
/// extra window height, capped so the list stays a manageable page.
fn add_rows_per_page(panel_h: f32) -> usize {
    let extra = (panel_h - ADD_HEIGHT).max(0.0);
    let list_h = ADD_LIST_HEIGHT + extra;
    let rows = ((list_h + ADD_ROW_GAP) / (ADD_ROW_HEIGHT + ADD_ROW_GAP)).floor();
    if rows.is_finite() {
        (rows as usize).clamp(ADD_ROWS_PER_PAGE, 12)
    } else {
        ADD_ROWS_PER_PAGE
    }
}

fn field_row(
    label: &'static str,
    control: impl IntoElement,
    ink: Hsla,
    metrics: Metrics,
) -> gpui::Div {
    div()
        .relative()
        .w_full()
        .h(px(metrics.s(28.9)))
        // 控件相对整个窗口居中（窗口中心 = 行中心），不受左侧标签列影响。
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(control),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .h_full()
                .flex()
                .items_center()
                .child(text_el(
                    label,
                    TextSpec::new(FONT_BODY, 12.75, FontWeight::BOLD),
                    ink,
                )),
        )
}

fn icon_grid(
    selected: DeviceIconName,
    entity: Entity<AddView>,
    tokens: &'static Tokens,
    metrics: Metrics,
) -> impl IntoElement {
    let color: Hsla = tokens.ink().into();
    let cells = DeviceIconName::ALL.iter().map(|name| {
        let name = *name;
        let active = name == selected;
        let click_entity = entity.clone();
        div()
            .id(format!("add-icon-{}", name.as_str()))
            .flex_none()
            .size(px(metrics.s(28.9)))
            .rounded(px(metrics.s(tokens.r_ctrl())))
            .border_1()
            .border_color(if active {
                tokens.accent()
            } else {
                tokens.color("ctrl-line")
            })
            .bg(solid_background(if active {
                tokens.color("accent-soft")
            } else {
                tokens.color("ctrl-bg")
            }))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                click_entity.update(cx, |view, cx| {
                    view.icon = name;
                    println!("[add] icon={}", name.as_str());
                    cx.notify();
                });
            })
            .child(device_icon(name, metrics.s(20.0), color))
            .press_feedback()
    });
    div()
        .flex()
        .items_center()
        .gap(px(metrics.s(5.1)))
        .children(cells)
}

/// Palette entry used by the probe-adopted rows (index-cycled hex string).
pub fn pick_hex(index: usize) -> String {
    vxe_core::config::PALETTE[index % vxe_core::config::PALETTE.len()].to_owned()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use vxe_core::battery::models::ModelChoice;

    fn approx(left: f32, right: f32) {
        assert!((left - right).abs() < 1e-4, "{left} != {right}");
    }

    fn device(id: &str, vid: &str, pid: &str) -> DiscoveredDevice {
        DiscoveredDevice {
            id: id.to_owned(),
            label: format!("示例 {id}"),
            vid: vid.to_owned(),
            pid: pid.to_owned(),
            wired_pid: String::new(),
            link: "2.4G".to_owned(),
            bt_addr: String::new(),
            icon: "keyboard".to_owned(),
            color: "purple".to_owned(),
            profile: "p1".to_owned(),
            profile_label: "P1".to_owned(),
            model: String::new(),
            model_label: String::new(),
            model_candidates: Vec::new(),
            shared_conflict: false,
            instance: String::new(),
            hit: true,
            level: None,
            charging: false,
        }
    }

    fn status(id: &str, level: Option<u8>) -> DeviceStatus {
        DeviceStatus {
            id: id.to_owned(),
            label: id.to_owned(),
            vid: String::new(),
            pid: String::new(),
            state: BatteryState::Ok,
            level,
            charging: false,
            link: "2.4G".to_owned(),
            color: "blue".to_owned(),
            colors: Default::default(),
            profile: String::new(),
            icon: String::new(),
            last: level,
            channels: Vec::new(),
        }
    }

    #[test]
    fn add_geometry_matches_the_vue_window() {
        assert_eq!((ADD_WIDTH, ADD_HEIGHT), (459.0, 586.5));
        assert_eq!((ADD_ROW_HEIGHT, ADD_ROW_GAP), (45.9, 5.1));
        assert_eq!(ADD_ROWS_PER_PAGE, 4);
        let rows = ADD_ROWS_PER_PAGE as f32 * ADD_ROW_HEIGHT
            + (ADD_ROWS_PER_PAGE - 1) as f32 * ADD_ROW_GAP;
        approx(rows, ADD_LIST_HEIGHT);
        approx(ADD_LIST_TOP + ADD_LIST_HEIGHT, 290.7);
        const { assert!(ADD_FOOTER_TOP + ADD_FOOTER_HEIGHT + 15.0 <= ADD_HEIGHT) };
    }

    #[test]
    fn device_list_rows_grow_with_taller_windows_and_never_shrink_below_design() {
        // Default design height keeps four rows.
        assert_eq!(add_rows_per_page(ADD_HEIGHT), ADD_ROWS_PER_PAGE);
        // Shorter windows keep the four-row page; the form scrolls instead.
        assert_eq!(add_rows_per_page(460.0), ADD_ROWS_PER_PAGE);
        assert_eq!(add_rows_per_page(300.0), ADD_ROWS_PER_PAGE);
        // ~100 extra px fits one more row (5 rows = 5×45.9 + 4×5.1 = 249.9).
        assert_eq!(add_rows_per_page(ADD_HEIGHT + 60.0), 5);
        assert_eq!(add_rows_per_page(ADD_HEIGHT + 120.0), 6);
        // Very tall windows cap the page so pagination stays manageable.
        assert_eq!(add_rows_per_page(4000.0), 12);
    }

    #[test]
    fn mode_labels_follow_add_and_update() {
        assert_eq!(AddMode::default(), AddMode::Add);
        assert_eq!(AddMode::Add.header(), "添加设备");
        assert_eq!(AddMode::Edit.header(), "添加设备");
        assert_eq!(AddMode::Add.save_label(), "保存");
        assert_eq!(AddMode::Edit.save_label(), "更新");
        assert_ne!(AddMode::Add.footer_hint(), AddMode::Edit.footer_hint());
        assert_eq!(PickerKind::Protocol.selector_label(), "电量协议");
        assert_eq!(PickerKind::Model.selector_label(), "设备型号");
    }

    #[test]
    fn protocol_and_model_choices_come_from_the_core_catalog() {
        let profiles = vec![
            ProfileChoice {
                id: String::new(),
                label: "不指定".to_owned(),
                vendor: "自动".to_owned(),
                keywords: String::new(),
            },
            ProfileChoice {
                id: "vxe-v3".to_owned(),
                label: "VXE V3".to_owned(),
                vendor: "VXE".to_owned(),
                keywords: String::new(),
            },
        ];
        let rows = protocol_choices(&profiles);
        assert_eq!(rows.len(), 2);
        assert_eq!(choice_label(&rows, "vxe-v3", "?"), "VXE V3");
        assert_eq!(choice_index(&rows, ""), Some(0));

        let candidates = vec![ModelChoice {
            id: "k98".to_owned(),
            label: "凌豹 K98".to_owned(),
            vendor: "凌豹".to_owned(),
            keywords: String::new(),
            profile: "k98-profile".to_owned(),
            icon: "keyboard".to_owned(),
            link: "2.4G".to_owned(),
        }];
        let models = model_choices(&candidates, "k98", "凌豹 K98");
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "");
        assert_eq!(models[1].id, "k98");

        // Unknown ids are still displayable as the current value.
        let extra = model_choices(&candidates, "other", "自定义型号");
        assert_eq!(extra[1].id, "other");
        assert_eq!(extra[1].label, "自定义型号");
        assert_eq!(protocol_choices(&[]).len(), 1);
        assert_eq!(
            model_profile_for(&candidates, &[], "k98"),
            Some("k98-profile".to_owned())
        );
        assert_eq!(
            model_profile_for(&[], &candidates, "k98").as_deref(),
            Some("k98-profile")
        );
        assert_eq!(model_profile_for(&candidates, &candidates, ""), None);
        assert_eq!(model_profile_for(&candidates, &candidates, "missing"), None);
    }

    #[test]
    fn scan_rows_mark_configured_hardware() {
        let scan = vec![
            device("newdev", "34D2", "0010"),
            device("old", "1111", "2222"),
        ];
        let config = vec![json!({"id": "cfg", "label": "旧设备", "vid": "1111", "pid": "2222"})];
        let statuses = vec![status("cfg", Some(77))];
        let rows = scan_rows(&scan, &statuses, &config);
        assert_eq!(rows.len(), 2);
        assert!(!rows[0].added);
        assert_eq!(rows[0].state, "未添加");
        assert!(rows[1].added);
        assert_eq!(rows[1].state, "77%");
        assert_eq!(rows[0].ident, "34D2:0010");
        assert_eq!(rows[0].icon, "keyboard");

        let configured = configured_rows(&config, &statuses);
        assert_eq!(configured.len(), 1);
        assert!(configured[0].added);
        assert_eq!(configured[0].state, "77%");
    }

    #[test]
    fn same_hardware_dedupes_by_identity() {
        let mut candidate = device("x", "34D2", "0010");
        assert!(same_hardware(
            &json!({"vid": "34d2", "pid": "0010"}),
            &candidate
        ));
        assert!(!same_hardware(
            &json!({"vid": "34D2", "pid": "9999"}),
            &candidate
        ));
        // Wired PID matches the wireless one.
        candidate.wired_pid = "00AA".to_owned();
        assert!(same_hardware(
            &json!({"vid": "34D2", "wired_pid": "00AA"}),
            &candidate
        ));
        candidate.wired_pid.clear();
        // Instance wins over ids.
        candidate.instance = "path-1".to_owned();
        assert!(!same_hardware(
            &json!({"vid": "34D2", "pid": "0010", "instance": "path-2"}),
            &candidate
        ));
        assert!(same_hardware(
            &json!({"vid": "34D2", "pid": "0010", "instance": "path-1"}),
            &candidate
        ));
        // Bluetooth addresses match before everything else.
        let mut bt = device("bt", "", "");
        bt.bt_addr = "AA:BB:CC:DD:EE:FF".to_owned();
        assert!(same_hardware(&json!({"bt_addr": "aa:bb:cc:dd:ee:ff"}), &bt));
        assert!(!same_hardware(&json!({"bt_addr": "11:22"}), &bt));
    }

    #[test]
    fn add_form_validation_and_payload() {
        let mut candidate = device("abcd", "34D2", "0010");
        let mut form = AddForm {
            name: String::new(),
            protocol: "p1".to_owned(),
            model: String::new(),
            link: String::new(),
            color: "purple".to_owned(),
            icon: "keyboard".to_owned(),
        };
        assert!(validate_form(&candidate, &form).is_ok());

        candidate.model_candidates = vec![
            ModelChoice {
                id: "a".to_owned(),
                label: "A".to_owned(),
                vendor: "V".to_owned(),
                keywords: String::new(),
                profile: "p1".to_owned(),
                icon: "keyboard".to_owned(),
                link: "2.4G".to_owned(),
            },
            ModelChoice {
                id: "b".to_owned(),
                label: "B".to_owned(),
                vendor: "V".to_owned(),
                keywords: String::new(),
                profile: "p2".to_owned(),
                icon: "keyboard".to_owned(),
                link: "2.4G".to_owned(),
            },
        ];
        assert!(validate_form(&candidate, &form).is_err());
        form.model = "b".to_owned();
        assert!(validate_form(&candidate, &form).is_ok());

        form.name = "自定名称".to_owned();
        let value = build_device_value(&candidate, &form);
        assert_eq!(value["label"], "自定名称");
        assert_eq!(value["profile"], "p1");
        assert_eq!(value["model"], "b");
        assert_eq!(value["color"], "purple");
        assert_eq!(value["icon"], "keyboard");
        assert_eq!(value["id"], "abcd");

        let fields = update_fields(&candidate, &form);
        assert_eq!(fields["label"], "自定名称");
        assert_eq!(fields["model"], "b");
        assert_eq!(fields["color"], "purple");
        assert!(!fields.contains_key("id"));

        let mut blind = device("blind", "", "");
        assert!(validate_form(&blind, &form).is_err());
        blind.bt_addr = "AA:BB".to_owned();
        assert!(validate_form(&blind, &form).is_ok());
    }

    #[test]
    fn free_palette_slot_prefers_unused_colours() {
        assert_eq!(pick_color(&[]), ColorKey::Blue);
        let used = vec![
            json!({"color": "blue"}),
            json!({"color": "red"}),
            json!({"color": "green"}),
        ];
        assert_eq!(pick_color(&used), ColorKey::Purple);
        let all: Vec<Value> = COLOR_KEYS
            .iter()
            .map(|key| json!({"color": key.as_str()}))
            .collect();
        assert_eq!(
            pick_color(&all),
            ColorKey::Blue,
            "wraps by configured count"
        );
        assert_eq!(pick_hex(7), vxe_core::config::PALETTE[1]);
    }

    #[test]
    fn choice_groups_filter_by_label_vendor_and_keywords() {
        let choices = vec![
            Choice {
                id: String::new(),
                label: "不指定".to_owned(),
                detail: "自动".to_owned(),
                keywords: String::new(),
            },
            Choice {
                id: "vxe-v3".to_owned(),
                label: "VXE V3".to_owned(),
                detail: "VXE".to_owned(),
                keywords: "威界".to_owned(),
            },
            Choice {
                id: "k98".to_owned(),
                label: "凌豹 K98".to_owned(),
                detail: "凌豹".to_owned(),
                keywords: "机械键盘".to_owned(),
            },
            Choice {
                id: "other".to_owned(),
                label: "Other".to_owned(),
                detail: String::new(),
                keywords: String::new(),
            },
        ];
        let groups = choice_groups(&choices, "");
        // 「其他」 last, catalog order preserved, empty id excluded.
        assert_eq!(
            groups
                .iter()
                .map(|group| group.vendor.as_str())
                .collect::<Vec<_>>(),
            vec!["VXE", "凌豹", "其他"]
        );
        assert_eq!(groups[0].items.len(), 1);

        let alias = choice_groups(&choices, "威界");
        assert_eq!(alias.len(), 1);
        assert_eq!(alias[0].items[0].id, "vxe-v3");

        let by_label = choice_groups(&choices, "k98");
        assert_eq!(by_label.len(), 1);
        assert_eq!(by_label[0].items[0].id, "k98");

        let by_vendor = choice_groups(&choices, "凌豹");
        assert_eq!(by_vendor[0].items[0].id, "k98");
        assert!(choice_groups(&choices, "没有这个").is_empty());
        assert!(
            choice_groups(&choices, "")
                .iter()
                .all(|group| group.items.iter().all(|item| !item.id.is_empty()))
        );
    }

    #[test]
    fn batch_helpers_keep_check_order_and_skip_existing() {
        let scan = vec![
            device("a", "1111", "0001"),
            device("b", "2222", "0002"),
            device("c", "3333", "0003"),
        ];
        let config = vec![json!({"id": "b-cfg", "vid": "2222", "pid": "0002"})];
        let checked = vec!["c".to_owned(), "a".to_owned(), "b".to_owned()];
        let ordered: Vec<&str> = checked_devices(&scan, &checked)
            .iter()
            .map(|device| device.id.as_str())
            .collect();
        assert_eq!(ordered, vec!["c", "a", "b"]);
        let fresh: Vec<&str> = fresh_checked(&scan, &checked, &config)
            .iter()
            .map(|device| device.id.as_str())
            .collect();
        assert_eq!(fresh, vec!["c", "a"]);

        let mut ambiguous = device("amb", "4444", "0004");
        ambiguous.model_candidates = vec![
            ModelChoice {
                id: "x".to_owned(),
                label: "X".to_owned(),
                vendor: "V".to_owned(),
                keywords: String::new(),
                profile: "p".to_owned(),
                icon: "mouse".to_owned(),
                link: "2.4G".to_owned(),
            },
            ModelChoice {
                id: "y".to_owned(),
                label: "Y".to_owned(),
                vendor: "V".to_owned(),
                keywords: String::new(),
                profile: "p".to_owned(),
                icon: "mouse".to_owned(),
                link: "2.4G".to_owned(),
            },
        ];
        let scan2 = vec![ambiguous, device("plain", "5555", "0005")];
        let checked2 = vec!["amb".to_owned(), "plain".to_owned()];
        let no_picks = HashMap::new();
        // Only the highlighted row can block; ambiguous non-selected rows fall
        // back to their remembered pick / first candidate at save time.
        assert_eq!(
            unresolved_checked(
                &scan2,
                &checked2,
                &[],
                Some("amb"),
                true,
                &no_picks
            )
            .len(),
            1
        );
        assert_eq!(
            unresolved_checked(
                &scan2,
                &checked2,
                &[],
                Some("plain"),
                true,
                &no_picks
            )
            .len(),
            1
        );
        // A selected row that already has a model no longer blocks.
        assert_eq!(
            unresolved_checked(
                &scan2,
                &checked2,
                &[],
                Some("plain"),
                false,
                &no_picks
            )
            .len(),
            0
        );

        // 候选协议不同（shared_conflict）：未高亮的勾选行也必须已有型号记录。
        let mut conflict = device("conflict", "6666", "0006");
        conflict.model_candidates = scan2[0].model_candidates.clone();
        conflict.shared_conflict = true;
        assert_eq!(auto_model_choice(&conflict), None);
        let scan3 = vec![conflict, device("plain2", "7777", "0007")];
        let checked3 = vec!["conflict".to_owned(), "plain2".to_owned()];
        assert_eq!(
            unresolved_checked(
                &scan3,
                &checked3,
                &[],
                Some("plain2"),
                false,
                &no_picks
            )
            .len(),
            1
        );
        let picks = HashMap::from([("conflict".to_owned(), "y".to_owned())]);
        assert_eq!(
            unresolved_checked(
                &scan3,
                &checked3,
                &[],
                Some("plain2"),
                false,
                &picks
            )
            .len(),
            0
        );
        // 协议等价的共用 ID 不设门槛，仍自动取第一个候选。
        let mut equivalent = device("equiv", "8888", "0008");
        equivalent.model_candidates = scan2[0].model_candidates.clone();
        assert_eq!(auto_model_choice(&equivalent).map(|c| c.id.as_str()), Some("x"));
    }

    #[test]
    fn hit_text_matches_the_vue_probe_rule() {
        let mut device = device("hit", "34D2", "0010");
        assert_eq!(hit_text(&device), "读取成功");
        device.level = Some(0);
        assert_eq!(hit_text(&device), "读取成功 · 电量 0%");
        device.charging = true;
        assert_eq!(hit_text(&device), "读取成功 · 电量 0%（充电中）");
    }

    #[test]
    fn scan_adopts_its_recognized_name_and_preserves_other_devices() {
        let mut recognized = device("vxe", "34D2", "0010");
        recognized.profile = "vxe-r1".to_owned();
        let configured = vec![
            json!({"id":"old", "vid":"34D2", "pid":"0010", "label":"34D2:0010"}),
            json!({"id":"other", "vid":"ABCD", "pid":"0010", "label":"我的鼠标"}),
        ];
        let updates = recognized_label_updates(&configured, &[recognized]);
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].0, "old");
        assert_eq!(updates[0].1["label"], "示例 vxe");
        assert_eq!(updates[0].1["profile"], "vxe-r1");
    }

    #[test]
    fn preferred_names_and_link_overrides_follow_the_vue_rules() {
        let device = device("vxe", "34D2", "0010");
        assert_eq!(profile_model_name("示例键盘 (2.4G)"), "示例键盘");
        assert_eq!(profile_model_name("示例键盘（有线）"), "示例键盘");
        assert_eq!(profile_model_name("  VXE V3  "), "VXE V3");

        assert!(neutral_label("34D2:0010 2.4G 键盘", &device));
        assert!(neutral_label("34d2:0010", &device));
        assert!(!neutral_label("我的鼠标", &device));

        assert_eq!(
            preferred_name(Some(&json!({"label": "34D2:0010 2.4G 鼠标"})), &device),
            "示例 vxe"
        );
        assert_eq!(
            preferred_name(Some(&json!({"label": "手写名称"})), &device),
            "手写名称"
        );
        assert_eq!(preferred_name(None, &device), "示例 vxe");

        let form = AddForm {
            name: String::new(),
            protocol: "p1".to_owned(),
            model: String::new(),
            link: String::new(),
            color: "blue".to_owned(),
            icon: "mouse".to_owned(),
        };
        let value = build_device_value(&device, &form);
        assert_eq!(value["link"], "2.4G");
        let form = AddForm {
            link: "蓝牙".to_owned(),
            ..form
        };
        assert_eq!(build_device_value(&device, &form)["link"], "蓝牙");
        assert!(is_device_icon_key("headset"));
        assert!(!is_device_icon_key("unknown"));
    }
}
