//! 硬件同一性判定与卡面识别码。

/// 一台设备（已有配置项或新发现项）的硬件标识字段。
///
/// 合并了 TS 的 `DeviceConfig` / `DiscoveredDevice` 里参与判定与展示的字段：
/// 蓝牙地址、设备实例、型号、VID/PID（含有线 PID）、以及兜底的 id/key。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HardwareRefs {
    pub id: String,
    pub key: String,
    pub vid: String,
    pub pid: String,
    pub wired_pid: String,
    pub bt_addr: String,
    pub instance: String,
    pub model: String,
}

/// TS `norm`：`(value ?? '').trim().toLowerCase()`。
fn norm(value: &str) -> String {
    value.trim().to_lowercase()
}

/// 是否同一台硬件：HID 看 vid + pid/wired_pid，蓝牙看地址。
///
/// 优先级与 TS 一致：蓝牙地址 → (实例, 型号) → 型号 → VID/PID → id/key 兜底。
/// 有硬件标识时不用 id 兜底，避免不同设备恰好同 id 被误判。
pub fn is_same_device(existing: &HardwareRefs, candidate: &HardwareRefs) -> bool {
    let addr = norm(&candidate.bt_addr);
    if !addr.is_empty() {
        return norm(&existing.bt_addr) == addr;
    }

    let instance = norm(&candidate.instance);
    let model = norm(&candidate.model);
    let existing_instance = norm(&existing.instance);
    let existing_model = norm(&existing.model);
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

    let vid = norm(&candidate.vid);
    let pids: Vec<String> = [norm(&candidate.pid), norm(&candidate.wired_pid)]
        .into_iter()
        .filter(|pid| !pid.is_empty())
        .collect();
    if !vid.is_empty() && !pids.is_empty() {
        if norm(&existing.vid) != vid {
            return false;
        }
        let existing_pids: Vec<String> = [norm(&existing.pid), norm(&existing.wired_pid)]
            .into_iter()
            .filter(|pid| !pid.is_empty())
            .collect();
        return pids.iter().any(|pid| existing_pids.contains(pid));
    }

    let id = norm(&candidate.id);
    !id.is_empty() && (norm(&existing.id) == id || norm(&existing.key) == id)
}

/// `Number(value)` 的简化版：空串 / 空白 → 0，无法解析 → `NaN`。
fn js_number(value: &str) -> f64 {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return 0.0;
    }
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        return i64::from_str_radix(hex, 16)
            .map(|v| v as f64)
            .unwrap_or(f64::NAN);
    }
    trimmed.parse::<f64>().unwrap_or(f64::NAN)
}

/// `String(Number)` 的简化版：整数值不带 `.0`，`NaN` 输出 `NaN`。
fn js_number_string(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_owned()
    } else if value == 0.0 {
        "0".to_owned()
    } else if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// 卡面副标题的「代码」：蓝牙显地址、XInput 显槽位、其余 `VID:PID`。
pub fn device_ident(vid: &str, pid: &str, bt_addr: &str) -> String {
    let addr = bt_addr.trim();
    if !addr.is_empty() {
        return addr.to_uppercase();
    }
    let vid = vid.trim();
    let pid = pid.trim();
    if vid.to_uppercase() == "XINPUT" {
        return format!("XInput {} 号位", js_number_string(js_number(pid) + 1.0));
    }
    format!("{vid}:{pid}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refs() -> HardwareRefs {
        HardwareRefs::default()
    }

    #[test]
    fn bt_address_takes_precedence() {
        let existing = HardwareRefs {
            bt_addr: "AA:BB:CC:DD:EE:FF".to_owned(),
            id: "dev-1".to_owned(),
            ..refs()
        };
        let matched = HardwareRefs {
            bt_addr: "  aa:bb:cc:dd:ee:ff ".to_owned(),
            id: "other-id".to_owned(),
            ..refs()
        };
        assert!(is_same_device(&existing, &matched));

        let mismatched = HardwareRefs {
            bt_addr: "aa:bb:cc:dd:ee:00".to_owned(),
            ..refs()
        };
        assert!(!is_same_device(&existing, &mismatched));

        // 候选有地址时不再回落到 id 兜底
        let no_addr_existing = HardwareRefs {
            id: "dev-1".to_owned(),
            ..refs()
        };
        assert!(!is_same_device(&no_addr_existing, &mismatched));
    }

    #[test]
    fn instance_and_model_precedence() {
        let existing = HardwareRefs {
            instance: "USB\\VID_046D".to_owned(),
            model: "gpro-x".to_owned(),
            key: "dev-1".to_owned(),
            ..refs()
        };
        // 实例 + 型号都一致
        let same = HardwareRefs {
            instance: "usb\\vid_046d".to_owned(),
            model: "GPRO-X".to_owned(),
            ..refs()
        };
        assert!(is_same_device(&existing, &same));

        // 实例一致、型号为空 → 不看型号
        let no_model = HardwareRefs {
            instance: "usb\\vid_046d".to_owned(),
            ..refs()
        };
        assert!(is_same_device(&existing, &no_model));

        // 实例一致但型号不同 → 否
        let other_model = HardwareRefs {
            instance: "usb\\vid_046d".to_owned(),
            model: "g502".to_owned(),
            ..refs()
        };
        assert!(!is_same_device(&existing, &other_model));

        // 实例不同 → 立刻否（不再看 vid）
        let other_instance = HardwareRefs {
            instance: "usb\\vid_046d&pid_0001".to_owned(),
            vid: "046d".to_owned(),
            pid: "c52b".to_owned(),
            ..refs()
        };
        let existing_with_vid = HardwareRefs {
            instance: "USB\\VID_046D".to_owned(),
            vid: "046d".to_owned(),
            pid: "c52b".to_owned(),
            ..refs()
        };
        assert!(!is_same_device(&existing_with_vid, &other_instance));
    }

    #[test]
    fn model_only_mismatch_rejects() {
        let existing = HardwareRefs {
            model: "gpro-x".to_owned(),
            vid: "046d".to_owned(),
            pid: "c52b".to_owned(),
            ..refs()
        };
        let different_model = HardwareRefs {
            model: "g502".to_owned(),
            vid: "046d".to_owned(),
            pid: "c52b".to_owned(),
            ..refs()
        };
        assert!(!is_same_device(&existing, &different_model));

        // 实例缺失时，型号只在一侧有 → 不影响判定
        let only_model = HardwareRefs {
            model: "gpro-x".to_owned(),
            vid: "046d".to_owned(),
            pid: "c52b".to_owned(),
            ..refs()
        };
        let no_model = HardwareRefs {
            vid: "046d".to_owned(),
            pid: "c52b".to_owned(),
            ..refs()
        };
        assert!(is_same_device(&only_model, &no_model));
    }

    #[test]
    fn vid_pid_matching() {
        let existing = HardwareRefs {
            vid: "046D".to_owned(),
            pid: "c52b".to_owned(),
            wired_pid: "c534".to_owned(),
            ..refs()
        };
        // 无线 pid 命中
        let wireless = HardwareRefs {
            vid: "046d".to_owned(),
            pid: "C52B".to_owned(),
            ..refs()
        };
        assert!(is_same_device(&existing, &wireless));

        // 有线 pid 命中（候选 pid 与 existing wired_pid 交换）
        let wired = HardwareRefs {
            vid: "046d".to_owned(),
            pid: "c534".to_owned(),
            ..refs()
        };
        assert!(is_same_device(&existing, &wired));

        // vid 不同 → 否
        let other_vid = HardwareRefs {
            vid: "05ac".to_owned(),
            pid: "c52b".to_owned(),
            ..refs()
        };
        assert!(!is_same_device(&existing, &other_vid));

        // pid 都不在 existing 里 → 否
        let other_pid = HardwareRefs {
            vid: "046d".to_owned(),
            pid: "1111".to_owned(),
            wired_pid: "2222".to_owned(),
            ..refs()
        };
        assert!(!is_same_device(&existing, &other_pid));

        // 候选只有 vid 没有 pid → 不进入 VID 分支，回落 id 兜底
        let vid_only = HardwareRefs {
            vid: "zzzz".to_owned(),
            id: "key-9".to_owned(),
            ..refs()
        };
        let existing_id = HardwareRefs {
            id: "key-9".to_owned(),
            ..refs()
        };
        assert!(is_same_device(&existing_id, &vid_only));
    }

    #[test]
    fn id_and_key_fallback() {
        let existing = HardwareRefs {
            id: "Keyboard-1".to_owned(),
            key: "KBD-9".to_owned(),
            ..refs()
        };
        assert!(is_same_device(
            &existing,
            &HardwareRefs {
                id: "keyboard-1".to_owned(),
                ..refs()
            }
        ));
        assert!(is_same_device(
            &existing,
            &HardwareRefs {
                id: "kbd-9".to_owned(),
                ..refs()
            }
        ));
        assert!(!is_same_device(
            &existing,
            &HardwareRefs {
                id: "keyboard-2".to_owned(),
                ..refs()
            }
        ));
        // 候选 id 为空 → 永不匹配
        assert!(!is_same_device(&existing, &refs()));
        // 两边都空 → 不匹配
        assert!(!is_same_device(&refs(), &refs()));
    }

    #[test]
    fn device_ident_table() {
        let cases = [
            ("05ac", "024f", "", "05ac:024f"),
            ("", "", "aa:bb:cc", "AA:BB:CC"),
            // 地址前后空白被裁掉，走 VID:PID
            ("05ac", "024f", "  ", "05ac:024f"),
            ("xinput", "0", "", "XInput 1 号位"),
            ("xinput", "3", "", "XInput 4 号位"),
            ("XINPUT", "", "", "XInput 1 号位"),
            ("xinput", "2.5", "", "XInput 3.5 号位"),
            ("", "", "", ":"),
        ];
        for (vid, pid, bt, want) in cases {
            assert_eq!(device_ident(vid, pid, bt), want, "{vid}/{pid}/{bt}");
        }
    }

    #[test]
    fn number_helpers_match_js() {
        assert_eq!(js_number(""), 0.0);
        assert_eq!(js_number("   "), 0.0);
        assert_eq!(js_number("3"), 3.0);
        assert_eq!(js_number(" 2.5 "), 2.5);
        assert_eq!(js_number("0x10"), 16.0);
        assert!(js_number("abc").is_nan());
        assert_eq!(js_number_string(4.0), "4");
        assert_eq!(js_number_string(3.5), "3.5");
        assert_eq!(js_number_string(f64::NAN), "NaN");
        assert_eq!(js_number_string(0.0), "0");
    }
}
