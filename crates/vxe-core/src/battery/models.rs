//! 设备型号目录：描述“这是哪台设备”，与“怎么读”的协议库分开。
//!
//! 每个型号一条独立信息（名称、厂商、图标、VID/PID、型号码、默认协议、
//! 产品名匹配串）。多个型号可以共用同一份读取协议；VID:PID 被共用时，
//! 扫描会返回多个候选，由添加窗让用户选择。
//!
//! 没有显式条目的协议会自动生成一条同 id 的型号（名称取协议名），
//! 保证旧协议始终有可展示的设备身份；常用共用型号在 `MODELS_JSON` 里拆开。

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::profiles::{KnownId, Profile};

/// 一个可选择的设备型号。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model {
    #[serde(default)]
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub vendor: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub link: String,
    /// 默认读取协议（profile id）。
    pub profile: String,
    #[serde(default)]
    pub known_ids: Vec<KnownId>,
    #[serde(default)]
    pub model_code: Option<u16>,
    /// HID 产品串匹配片段（不区分大小写）；空 = 不参与产品名匹配。
    #[serde(default)]
    pub products: Vec<String>,
    #[serde(default)]
    pub keywords: String,
}

/// 添加窗下拉用的轻量选项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelChoice {
    pub id: String,
    pub label: String,
    pub vendor: String,
    pub keywords: String,
    pub profile: String,
    pub icon: String,
    pub link: String,
}

/// 一次型号识别的结果。`selected` 为空且候选非空 = 需要用户选择。
#[derive(Debug, Clone)]
pub struct ModelPick<'a> {
    pub candidates: Vec<&'a Model>,
    pub selected: Option<&'a Model>,
}

impl ModelPick<'_> {
    #[must_use]
    pub fn ambiguous(&self) -> bool {
        self.selected.is_none() && self.candidates.len() > 1
    }
}

pub fn choice(model: &Model) -> ModelChoice {
    ModelChoice {
        id: model.id.clone(),
        label: model.label.clone(),
        vendor: model.vendor.clone(),
        keywords: model.keywords.clone(),
        profile: model.profile.clone(),
        icon: model.icon.clone(),
        link: model.link.clone(),
    }
}

/// 显式拆分的型号。未列出的协议自动生成同 id 型号。
const MODELS_JSON: &str = r#"{
  "rainy75-keyboard": {
    "label": "WOB Rainy 75 键盘",
    "vendor": "WOB",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "rainy75-keyboard",
    "known_ids": [
      {
        "vid": "320F",
        "pid": "5088",
        "wired_pid": ""
      }
    ],
    "products": [
      "RAINY 75",
      "RAINY75",
      "WIRELESS GAMING KEYBOARD"
    ],
    "keywords": "Rainy 75 WOB"
  },
  "vxe-r1": {
    "label": "威界 VXE R1 鼠标",
    "vendor": "威界 VXE",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vxe-v3-nk",
    "known_ids": [
      {
        "vid": "373B",
        "pid": "10C9",
        "wired_pid": "10C7"
      }
    ],
    "products": [
      "R1"
    ],
    "keywords": "R1 Nearlink 星闪 蜻蜓 VXE"
  },
  "vxe-v3-nk-mouse": {
    "label": "威界 VXE V3 NK 鼠标",
    "vendor": "威界 VXE",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vxe-v3-nk",
    "known_ids": [
      {
        "vid": "373B",
        "pid": "10C9",
        "wired_pid": "10C7"
      }
    ],
    "products": [
      "V3"
    ],
    "keywords": "V3 NK 蜻蜓 Dragonfly VXE"
  },
  "mchose-g75-pro": {
    "label": "迈从 G75 Pro 键盘",
    "vendor": "迈从 MCHOSE",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "mchose-kb",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "FA09",
        "wired_pid": ""
      },
      {
        "vid": "258A",
        "pid": "01BB",
        "wired_pid": ""
      }
    ],
    "products": [
      "G75 PRO"
    ],
    "keywords": "G75 Pro 迈从"
  },
  "mchose-z75s": {
    "label": "迈从 Z75S 键盘",
    "vendor": "迈从 MCHOSE",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "mchose-kb",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "FA09",
        "wired_pid": ""
      },
      {
        "vid": "258A",
        "pid": "01BB",
        "wired_pid": ""
      }
    ],
    "products": [
      "Z75S"
    ],
    "keywords": "Z75S 迈从"
  },
  "mchose-k99": {
    "label": "迈从 K99 键盘",
    "vendor": "迈从 MCHOSE",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "mchose-kb",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "FA09",
        "wired_pid": ""
      },
      {
        "vid": "258A",
        "pid": "01BB",
        "wired_pid": ""
      }
    ],
    "products": [
      "K99"
    ],
    "keywords": "K99 迈从"
  },
  "mchose-gx87": {
    "label": "迈从 GX87 键盘",
    "vendor": "迈从 MCHOSE",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "mchose-kb",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "FA09",
        "wired_pid": ""
      },
      {
        "vid": "258A",
        "pid": "01BB",
        "wired_pid": ""
      }
    ],
    "products": [
      "GX87"
    ],
    "keywords": "GX87 迈从"
  },
  "mchose-g75": {
    "label": "迈从 G75 键盘",
    "vendor": "迈从 MCHOSE",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "mchose-kb",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "FA09",
        "wired_pid": ""
      },
      {
        "vid": "258A",
        "pid": "01BB",
        "wired_pid": ""
      }
    ],
    "products": [
      "G75"
    ],
    "keywords": "G75 迈从"
  },
  "leobog-hi75c-pro": {
    "label": "莱奥伯格 LEOBOG Hi75c Pro 键盘",
    "vendor": "莱奥伯格 LEOBOG",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "leobog-hi75c",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "FA09",
        "wired_pid": ""
      }
    ],
    "products": [
      "HI75C"
    ],
    "keywords": "Hi75c Pro LEOBOG"
  },
  "leobog-hi98-pro": {
    "label": "莱奥伯格 LEOBOG HI98PRO 键盘",
    "vendor": "莱奥伯格 LEOBOG",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "leobog-hi75c",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "FA09",
        "wired_pid": ""
      }
    ],
    "products": [
      "HI98"
    ],
    "keywords": "HI98PRO LEOBOG"
  },
  "vxe-r1-pro-max": {
    "label": "威界 VXE R1 Pro Max 鼠标",
    "vendor": "威界 VXE",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vxe-r1-family",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F58A",
        "wired_pid": "F58C"
      }
    ],
    "products": [
      "R1 PRO MAX"
    ],
    "keywords": "R1 Pro Max VXE"
  },
  "vxe-r1-se-plus": {
    "label": "威界 VXE R1 SE+ 鼠标",
    "vendor": "威界 VXE",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vxe-r1-family",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F58E",
        "wired_pid": "F58F"
      }
    ],
    "products": [
      "R1 SE"
    ],
    "keywords": "R1 SE+ VXE"
  },
  "vgn-dragonfly3-pro-max": {
    "label": "VGN 蜻蜓 3 Pro Max 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-ryms",
    "known_ids": [
      {
        "vid": "391D",
        "pid": "1A04",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A08",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A13",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A25",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A2B",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A41",
        "wired_pid": ""
      }
    ],
    "products": [
      "3 PRO MAX"
    ],
    "keywords": "蜻蜓 3 Pro Max VGN"
  },
  "vgn-y2-v2-pro-max": {
    "label": "VGN Y2 V2 Pro Max 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-ryms",
    "known_ids": [
      {
        "vid": "391D",
        "pid": "1A04",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A08",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A13",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A25",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A2B",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A41",
        "wired_pid": ""
      }
    ],
    "products": [
      "Y2 V2"
    ],
    "keywords": "Y2 V2 Pro Max VGN"
  },
  "vgn-f1-v2-pro-max": {
    "label": "VGN F1 V2 Pro Max 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-ryms",
    "known_ids": [
      {
        "vid": "391D",
        "pid": "1A04",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A08",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A13",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A25",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A2B",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A41",
        "wired_pid": ""
      }
    ],
    "products": [
      "F1 V2"
    ],
    "keywords": "F1 V2 Pro Max VGN"
  },
  "vgn-dragonfly3-ultra": {
    "label": "VGN 蜻蜓 3 Ultra 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-ryms",
    "known_ids": [
      {
        "vid": "391D",
        "pid": "1A04",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A08",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A13",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A25",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A2B",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A41",
        "wired_pid": ""
      }
    ],
    "products": [
      "3 ULTRA"
    ],
    "keywords": "蜻蜓 3 Ultra VGN"
  },
  "vgn-f1-v5-ultra": {
    "label": "VGN F1 V5 Ultra 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-ryms",
    "known_ids": [
      {
        "vid": "391D",
        "pid": "1A04",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A08",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A13",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A25",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A2B",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A41",
        "wired_pid": ""
      }
    ],
    "products": [
      "F1 V5"
    ],
    "keywords": "F1 V5 Ultra VGN"
  },
  "vgn-f2-v2-ultra": {
    "label": "VGN F2 V2 Ultra 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-ryms",
    "known_ids": [
      {
        "vid": "391D",
        "pid": "1A04",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A08",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A13",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A25",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A2B",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A41",
        "wired_pid": ""
      }
    ],
    "products": [
      "F2 V2"
    ],
    "keywords": "F2 V2 Ultra VGN"
  },
  "atk-f1-pro-max": {
    "label": "艾泰克 ATK F1 Pro Max 鼠标",
    "vendor": "艾泰克 ATK",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "atk-f1-family",
    "known_ids": [
      {
        "vid": "373B",
        "pid": "101B",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "101A",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "1015",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "1303",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "12A9",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "11D9",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "11E4",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "1085",
        "wired_pid": ""
      }
    ],
    "products": [
      "F1 PRO MAX"
    ],
    "keywords": "F1 Pro Max ATK"
  },
  "atk-f1-v3": {
    "label": "艾泰克 ATK F1 V3 鼠标",
    "vendor": "艾泰克 ATK",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "atk-f1-family",
    "known_ids": [
      {
        "vid": "373B",
        "pid": "101B",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "101A",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "1015",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "1303",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "12A9",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "11D9",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "11E4",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "1085",
        "wired_pid": ""
      }
    ],
    "products": [
      "F1 V3"
    ],
    "keywords": "F1 V3 ATK"
  },
  "atk-f1-ultimate": {
    "label": "艾泰克 ATK F1 Ultimate 鼠标",
    "vendor": "艾泰克 ATK",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "atk-f1-family",
    "known_ids": [
      {
        "vid": "373B",
        "pid": "101B",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "101A",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "1015",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "1303",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "12A9",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "11D9",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "11E4",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "1085",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "1031",
        "wired_pid": "102E"
      }
    ],
    "products": [
      "F1 ULTIMATE"
    ],
    "keywords": "F1 Ultimate ATK"
  },
  "asus-rog-omni-harpe": {
    "label": "华硕 ROG HARPE 鼠标",
    "vendor": "华硕 ROG",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "asus-rog-omni-mouse",
    "known_ids": [
      {
        "vid": "0B05",
        "pid": "1ACE",
        "wired_pid": ""
      }
    ],
    "products": [
      "HARPE"
    ],
    "keywords": "HARPE Omni 华硕 ROG"
  },
  "asus-rog-omni-keris": {
    "label": "华硕 ROG KERIS 鼠标",
    "vendor": "华硕 ROG",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "asus-rog-omni-mouse",
    "known_ids": [
      {
        "vid": "0B05",
        "pid": "1ACE",
        "wired_pid": ""
      }
    ],
    "products": [
      "KERIS"
    ],
    "keywords": "KERIS Omni 华硕 ROG"
  },
  "hyperx-cloud3": {
    "label": "极度未知 HyperX Cloud III Wireless 耳机",
    "vendor": "极度未知 HyperX",
    "icon": "headset",
    "link": "2.4G",
    "profile": "hyperx-cloud3-wireless",
    "known_ids": [
      {
        "vid": "03F0",
        "pid": "05B7",
        "wired_pid": ""
      },
      {
        "vid": "03F0",
        "pid": "0C9D",
        "wired_pid": ""
      },
      {
        "vid": "03F0",
        "pid": "0FCC",
        "wired_pid": ""
      }
    ],
    "products": [
      "CLOUD III"
    ],
    "keywords": "Cloud III HyperX Wireless"
  },
  "hyperx-cloud2-core": {
    "label": "极度未知 HyperX Cloud II Core Wireless 耳机",
    "vendor": "极度未知 HyperX",
    "icon": "headset",
    "link": "2.4G",
    "profile": "hyperx-cloud3-wireless",
    "known_ids": [
      {
        "vid": "03F0",
        "pid": "0995",
        "wired_pid": ""
      },
      {
        "vid": "03F0",
        "pid": "0795",
        "wired_pid": ""
      }
    ],
    "products": [
      "CLOUD II"
    ],
    "keywords": "Cloud II Core HyperX Wireless"
  },
  "pulsar-x2": {
    "label": "派世 Pulsar X2 鼠标",
    "vendor": "派世 Pulsar",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "pulsar-x2",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F508",
        "wired_pid": ""
      },
      {
        "vid": "3554",
        "pid": "F507",
        "wired_pid": ""
      },
      {
        "vid": "3710",
        "pid": "5406",
        "wired_pid": ""
      },
      {
        "vid": "3710",
        "pid": "3414",
        "wired_pid": ""
      },
      {
        "vid": "3710",
        "pid": "5501",
        "wired_pid": ""
      }
    ],
    "products": [
      "X2"
    ],
    "keywords": "X2 Pulsar"
  },
  "pulsar-link-8k": {
    "label": "派世 Pulsar Link 8K 鼠标",
    "vendor": "派世 Pulsar",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "pulsar-x2",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F508",
        "wired_pid": ""
      },
      {
        "vid": "3554",
        "pid": "F507",
        "wired_pid": ""
      },
      {
        "vid": "3710",
        "pid": "5406",
        "wired_pid": ""
      },
      {
        "vid": "3710",
        "pid": "3414",
        "wired_pid": ""
      },
      {
        "vid": "3710",
        "pid": "5501",
        "wired_pid": ""
      }
    ],
    "products": [
      "LINK"
    ],
    "keywords": "Link 8K Pulsar"
  },
  "mchose-a7-v3-pro": {
    "label": "迈从 A7 V3 Pro 鼠标",
    "vendor": "迈从 MCHOSE",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "mchose-a7-v3",
    "known_ids": [
      {
        "vid": "3837",
        "pid": "1018",
        "wired_pid": ""
      },
      {
        "vid": "3837",
        "pid": "1014",
        "wired_pid": ""
      }
    ],
    "products": [
      "A7 V3"
    ],
    "keywords": "A7 V3 Pro 迈从"
  },
  "mchose-a7-v3-ultra": {
    "label": "迈从 A7 V3 Ultra+ 鼠标",
    "vendor": "迈从 MCHOSE",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "mchose-a7-v3",
    "known_ids": [
      {
        "vid": "3837",
        "pid": "1018",
        "wired_pid": ""
      },
      {
        "vid": "3837",
        "pid": "1014",
        "wired_pid": ""
      }
    ],
    "products": [
      "A7 V3 ULTRA"
    ],
    "keywords": "A7 V3 Ultra+ 迈从"
  },
  "taidu-tsg809": {
    "label": "钛度 TSG809 鼠标",
    "vendor": "钛度 TAIDU",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "taidu-tsg809",
    "known_ids": [
      {
        "vid": "A8A5",
        "pid": "",
        "wired_pid": ""
      },
      {
        "vid": "A8A4",
        "pid": "",
        "wired_pid": ""
      },
      {
        "vid": "3A37",
        "pid": "",
        "wired_pid": ""
      }
    ],
    "products": [
      "TSG809"
    ],
    "keywords": "TSG809 钛度"
  },
  "hjsdzhi-s1-v2": {
    "label": "钛度 HJSDZHI S1-V2 鼠标",
    "vendor": "钛度 TAIDU",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "taidu-tsg809",
    "known_ids": [
      {
        "vid": "A8A5",
        "pid": "",
        "wired_pid": ""
      },
      {
        "vid": "A8A4",
        "pid": "",
        "wired_pid": ""
      },
      {
        "vid": "3A37",
        "pid": "",
        "wired_pid": ""
      }
    ],
    "products": [
      "S1-V2"
    ],
    "keywords": "S1-V2 HJSDZHI"
  }
}"#;

/// A/B 扩充型号：补充多型号共用 profile 的具体型号名，避免全部落到协议名。
const COMMUNITY_MODELS_JSON: &str = r#"{
  "atk-a9-ultimate": {
    "label": "艾泰克 ATK A9 Ultimate 鼠标",
    "vendor": "艾泰克 ATK",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "atk-f1-family",
    "known_ids": [
      {
        "vid": "373B",
        "pid": "11B6",
        "wired_pid": ""
      }
    ],
    "products": [
      "A9 ULTIMATE"
    ],
    "keywords": "A9 Ultimate 艾泰克 ATK"
  },
  "atk-zero": {
    "label": "艾泰克 ATK Zero 鼠标",
    "vendor": "艾泰克 ATK",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "atk-vxe-nordic54",
    "known_ids": [
      {
        "vid": "373B",
        "pid": "1155",
        "wired_pid": "1154"
      },
      {
        "vid": "373B",
        "pid": "124F",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "1216",
        "wired_pid": ""
      }
    ],
    "products": [
      "ZERO"
    ],
    "keywords": "Zero 艾泰克 ATK"
  },
  "vgn-f1-pro-4k": {
    "label": "VGN 蜻蜓 F1 Pro 4K 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-f1-pro",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F505",
        "wired_pid": ""
      }
    ],
    "products": [
      "F1 PRO"
    ],
    "keywords": "F1 Pro 4K VGN 蜻蜓"
  },
  "vgn-f1-pro-wired": {
    "label": "VGN 蜻蜓 F1 Pro 有线鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "USB",
    "profile": "vgn-f1-pro",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F502",
        "wired_pid": ""
      }
    ],
    "products": [
      "F1 PRO"
    ],
    "keywords": "F1 Pro 有线 VGN 蜻蜓 有线鼠标"
  },
  "vgn-f2-master": {
    "label": "VGN 蜻蜓 F2 大师+ 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-f2-compx",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "FB56",
        "wired_pid": ""
      },
      {
        "vid": "3554",
        "pid": "FB57",
        "wired_pid": ""
      }
    ],
    "products": [
      "F2"
    ],
    "keywords": "F2 大师 VGN 蜻蜓"
  },
  "vgn-f2-pro-max": {
    "label": "VGN 蜻蜓 F2 Pro Max 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-f2-compx",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "FB3D",
        "wired_pid": ""
      },
      {
        "vid": "3554",
        "pid": "FB3E",
        "wired_pid": ""
      }
    ],
    "products": [
      "F2 PRO MAX"
    ],
    "keywords": "F2 Pro Max VGN 蜻蜓"
  },
  "mchose-g87-v2": {
    "label": "迈从 G87 V2 键盘",
    "vendor": "迈从 MCHOSE",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "mchose-qhw-keyboard",
    "known_ids": [
      {
        "vid": "3837",
        "pid": "3033",
        "wired_pid": ""
      }
    ],
    "products": [
      "G87"
    ],
    "keywords": "G87 V2 迈从"
  },
  "mchose-kb-41e4": {
    "label": "迈从 41E4 键盘接收器",
    "vendor": "迈从 MCHOSE",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "mchose-kb-ff04",
    "known_ids": [
      {
        "vid": "41E4",
        "pid": "2001",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "41E4 接收器 迈从 MCHOSE 键盘接收器"
  },
  "mchose-v9-turbo-plus": {
    "label": "迈从 V9 Turbo+ 耳机",
    "vendor": "迈从 MCHOSE",
    "icon": "headset",
    "link": "2.4G",
    "profile": "mchose-v9-headset",
    "known_ids": [
      {
        "vid": "3837",
        "pid": "600A",
        "wired_pid": ""
      },
      {
        "vid": "291D",
        "pid": "385D",
        "wired_pid": ""
      }
    ],
    "products": [
      "V9 TURBO+"
    ],
    "keywords": "V9 Turbo+ 迈从"
  },
  "mchose-v9-turbo": {
    "label": "迈从 V9 Turbo 耳机",
    "vendor": "迈从 MCHOSE",
    "icon": "headset",
    "link": "2.4G",
    "profile": "mchose-v9-headset",
    "known_ids": [
      {
        "vid": "3837",
        "pid": "600D",
        "wired_pid": ""
      }
    ],
    "products": [
      "V9 TURBO"
    ],
    "keywords": "V9 Turbo 迈从"
  },
  "mchose-x9": {
    "label": "迈从 X9 耳机",
    "vendor": "迈从 MCHOSE",
    "icon": "headset",
    "link": "2.4G",
    "profile": "mchose-v9-headset",
    "known_ids": [
      {
        "vid": "3837",
        "pid": "6045",
        "wired_pid": ""
      }
    ],
    "products": [
      "X9"
    ],
    "keywords": "X9 迈从"
  },
  "mchose-v9-pro2": {
    "label": "迈从 V9 Pro 2 耳机",
    "vendor": "迈从 MCHOSE",
    "icon": "headset",
    "link": "2.4G",
    "profile": "mchose-v9-pro2-headset",
    "known_ids": [
      {
        "vid": "3837",
        "pid": "6011",
        "wired_pid": ""
      }
    ],
    "products": [
      "MCHOSE V9 Pro 2"
    ],
    "keywords": "V9 Pro 2 V9PRO2 6011 耳机 MCHOSE"
  },
  "mchose-r9": {
    "label": "迈从 R9 耳机",
    "vendor": "迈从 MCHOSE",
    "icon": "headset",
    "link": "2.4G",
    "profile": "mchose-r9-headset",
    "known_ids": [
      {
        "vid": "3837",
        "pid": "6013",
        "wired_pid": ""
      }
    ],
    "products": [
      "MCHOSE R9"
    ],
    "keywords": "R9 6013 耳机 MCHOSE"
  },
  "vxe-mad-r": {
    "label": "威界 VXE MAD R 鼠标",
    "vendor": "威界 VXE",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "compx-ff02-17b",
    "known_ids": [
      {
        "vid": "373B",
        "pid": "104D",
        "wired_pid": "103F"
      }
    ],
    "products": [
      "MAD R"
    ],
    "keywords": "MAD R 104D 103F VXE 鼠标"
  },
  "vxe-mad-r-major-plus": {
    "label": "威界 VXE MAD R Major Plus 鼠标",
    "vendor": "威界 VXE",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "compx-ff02-17b",
    "known_ids": [
      {
        "vid": "373B",
        "pid": "1040",
        "wired_pid": "104C"
      }
    ],
    "products": [
      "MAD R MAJOR PLUS"
    ],
    "keywords": "MAD R Major Plus 1040 104C VXE 鼠标"
  },
  "atk-a9-pro-max-8k": {
    "label": "艾泰克 ATK A9 PRO MAX 8K 鼠标",
    "vendor": "艾泰克 ATK",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "atk-f1-family",
    "known_ids": [
      {
        "vid": "373B",
        "pid": "1196",
        "wired_pid": ""
      }
    ],
    "keywords": "A9 PRO MAX 8K 艾泰克 ATK"
  },
  "vgn-f1-se": {
    "label": "VGN 蜻蜓 F1 SE 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-f1-pro",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "FB50",
        "wired_pid": ""
      }
    ],
    "keywords": "VGN F1 SE 蜻蜓 鼠标"
  },
  "vgn-f2-ultra-plus": {
    "label": "VGN 蜻蜓 F2 Ultra+ 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-f2-compx",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "FB49",
        "wired_pid": ""
      }
    ],
    "keywords": "VGN F2 Ultra 蜻蜓 鼠标"
  },
  "vgn-master3": {
    "label": "VGN 大师三 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-ryms",
    "known_ids": [
      {
        "vid": "391D",
        "pid": "1005",
        "wired_pid": ""
      }
    ],
    "keywords": "VGN 大师三 鼠标"
  },
  "mchose-a5-v2-ultra": {
    "label": "迈从 MCHOSE A5 V2 Ultra 鼠标",
    "vendor": "迈从 MCHOSE",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "mchose-a7-v3",
    "known_ids": [
      {
        "vid": "3837",
        "pid": "100C",
        "wired_pid": ""
      }
    ],
    "keywords": "MCHOSE A5 V2 Ultra 迈从 鼠标"
  },
  "mchose-k7-ultra": {
    "label": "迈从 MCHOSE K7 Ultra 鼠标",
    "vendor": "迈从 MCHOSE",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "mchose-a7-v3",
    "known_ids": [
      {
        "vid": "3837",
        "pid": "1001",
        "wired_pid": ""
      }
    ],
    "keywords": "MCHOSE K7 Ultra 迈从 鼠标"
  },
  "mchose-v7-pro": {
    "label": "迈从 MCHOSE V7 Pro 鼠标",
    "vendor": "迈从 MCHOSE",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "mchose-a7-v3",
    "known_ids": [
      {
        "vid": "3837",
        "pid": "101D",
        "wired_pid": ""
      }
    ],
    "keywords": "MCHOSE V7 Pro 迈从 鼠标"
  },
  "mchose-g98-v3": {
    "label": "迈从 MCHOSE G98 V3 鼠标",
    "vendor": "迈从 MCHOSE",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "mchose-a7-v3",
    "known_ids": [
      {
        "vid": "3837",
        "pid": "1015",
        "wired_pid": ""
      }
    ],
    "keywords": "MCHOSE G98 V3 迈从 鼠标"
  },
  "mchose-a5-ultra": {
    "label": "迈从 MCHOSE A5 Ultra 鼠标",
    "vendor": "迈从 MCHOSE",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "mchose-a5-ultra",
    "known_ids": [
      {
        "vid": "0BDA",
        "pid": "4762",
        "wired_pid": ""
      }
    ],
    "keywords": "MCHOSE A5 Ultra 迈从 鼠标"
  },
  "royalaxe-r108-24g": {
    "label": "御斧 ROYALAXE R108 2.4G 键盘",
    "vendor": "御斧 ROYALAXE",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "royalaxe-r108-24g",
    "known_ids": [
      {
        "vid": "25A7",
        "pid": "2420",
        "wired_pid": ""
      }
    ],
    "products": [
      "2.4G Wireless Device"
    ],
    "keywords": "御斧 御府 ROYALAXE R108 2.4G 键盘 Akko"
  },
  "pulsar-xlite-v3": {
    "label": "派世 Pulsar Xlite V3 鼠标",
    "vendor": "派世 Pulsar",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "compx-report8",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F509",
        "wired_pid": ""
      }
    ],
    "products": [
      "XLITE V3"
    ],
    "keywords": "Pulsar 派世 Xlite V3 鼠标"
  },
  "lamzu-atlantis-4k": {
    "label": "兰族 LAMZU Atlantis 4K 鼠标",
    "vendor": "兰族 LAMZU",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "compx-report8",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F510",
        "wired_pid": ""
      },
      {
        "vid": "3554",
        "pid": "F50F",
        "wired_pid": ""
      }
    ],
    "products": [
      "LAMZU"
    ],
    "keywords": "LAMZU 兰族 Atlantis 4K 鼠标"
  },
  "zaopin-zpw-max": {
    "label": "Zaopin ZPW MAX 8K 鼠标",
    "vendor": "Zaopin",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "compx-report8",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F527",
        "wired_pid": ""
      }
    ],
    "products": [
      "ZAOPIN"
    ],
    "keywords": "Zaopin ZPW MAX 鼠标"
  },
  "gravastar-mercury-x": {
    "label": "GravaStar Mercury X 鼠标",
    "vendor": "GravaStar",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "compx-report8",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F54B",
        "wired_pid": ""
      },
      {
        "vid": "3554",
        "pid": "F548",
        "wired_pid": ""
      }
    ],
    "products": [
      "MERCURY"
    ],
    "keywords": "GravaStar Mercury 鼠标"
  },
  "redragon-m916": {
    "label": "红龙 Redragon M916 鼠标",
    "vendor": "红龙 Redragon",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "compx-report8",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F54F",
        "wired_pid": ""
      },
      {
        "vid": "3554",
        "pid": "F54D",
        "wired_pid": ""
      }
    ],
    "products": [
      "M916"
    ],
    "keywords": "Redragon 红龙 M916 鼠标"
  },
  "ajazz-aj199-4k": {
    "label": "黑爵 AJAZZ AJ199 4K 鼠标",
    "vendor": "黑爵 AJAZZ",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "compx-report8",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F567",
        "wired_pid": ""
      }
    ],
    "products": [
      "AJ199"
    ],
    "keywords": "AJAZZ 黑爵 AJ199 鼠标"
  },
  "lofree-hypace": {
    "label": "洛斐 Lofree Hypace 鼠标",
    "vendor": "Lofree",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "compx-report8",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "FB16",
        "wired_pid": ""
      },
      {
        "vid": "3554",
        "pid": "FB14",
        "wired_pid": ""
      }
    ],
    "products": [
      "HYPACE"
    ],
    "keywords": "Lofree 洛斐 Hypace 鼠标"
  },
  "attack-shark-r11-ultra": {
    "label": "攻击鲨 Attack Shark R11 Ultra 鼠标",
    "vendor": "攻击鲨 Attack Shark",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "compx-report8",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "FB44",
        "wired_pid": ""
      },
      {
        "vid": "3554",
        "pid": "FB43",
        "wired_pid": ""
      }
    ],
    "products": [
      "R11"
    ],
    "keywords": "Attack Shark 攻击鲨 R11 Ultra 鼠标"
  },
  "dark-project-me5": {
    "label": "Dark Project ME5 Pro 鼠标",
    "vendor": "Dark Project",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "compx-report8",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F5BC",
        "wired_pid": ""
      }
    ],
    "products": [
      "ME5"
    ],
    "keywords": "Dark Project ME5 Pro 鼠标"
  },
  "vgn-dragonfly-f1-v2-extreme": {
    "label": "VGN 蜻蜓 F1 V2 Extreme 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-hub-ldms",
    "known_ids": [
      {
        "vid": "391D",
        "pid": "1A18",
        "wired_pid": ""
      }
    ],
    "products": [
      "F1 V2"
    ],
    "keywords": "VGN 蜻蜓 F1 V2 Extreme 鼠标"
  },
  "vgn-falcon3-extreme": {
    "label": "VGN Falcon 3 Extreme 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-hub-ldms",
    "known_ids": [
      {
        "vid": "391D",
        "pid": "1A29",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A2A",
        "wired_pid": ""
      }
    ],
    "products": [
      "FALCON 3"
    ],
    "keywords": "VGN Falcon 3 Extreme 鼠标"
  },
  "vgn-dragonfly3-pro": {
    "label": "VGN 蜻蜓 3 Pro 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-hub-yongjiaxin",
    "known_ids": [
      {
        "vid": "391D",
        "pid": "1A03",
        "wired_pid": ""
      }
    ],
    "products": [
      "DRAGONFLY 3 PRO"
    ],
    "keywords": "VGN 蜻蜓 3 SE 鼠标"
  },
  "vgn-dragonfly-king": {
    "label": "VGN 蜻蜓 King 鼠标",
    "vendor": "VGN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "vgn-hub-king",
    "known_ids": [
      {
        "vid": "372E",
        "pid": "10AD",
        "wired_pid": ""
      },
      {
        "vid": "9981",
        "pid": "7002",
        "wired_pid": ""
      }
    ],
    "products": [
      "KING"
    ],
    "keywords": "VGN 蜻蜓 King 鼠标"
  },
  "gamesir-g7-pro-8k": {
    "label": "盖世小鸡 GameSir G7 Pro 8K 手柄",
    "vendor": "盖世小鸡 GameSir",
    "icon": "gamepad",
    "link": "2.4G",
    "profile": "gamesir-report12-f2",
    "known_ids": [
      {
        "vid": "3537",
        "pid": "1035",
        "wired_pid": ""
      },
      {
        "vid": "3537",
        "pid": "10C5",
        "wired_pid": "10C6"
      }
    ],
    "products": [
      "G7 PRO"
    ],
    "keywords": "GameSir 盖世小鸡 G7 Pro 8K 手柄"
  },
  "gamesir-g7-pro-editions": {
    "label": "盖世小鸡 GameSir G7 Pro 手柄（0B 查询）",
    "vendor": "盖世小鸡 GameSir",
    "icon": "gamepad",
    "link": "2.4G",
    "profile": "gamesir-report12-0b",
    "known_ids": [
      {
        "vid": "3537",
        "pid": "10B7",
        "wired_pid": "10C7"
      },
      {
        "vid": "3537",
        "pid": "10C8",
        "wired_pid": "10C9"
      },
      {
        "vid": "3537",
        "pid": "10CA",
        "wired_pid": "10CB"
      },
      {
        "vid": "3537",
        "pid": "10CC",
        "wired_pid": "10CD"
      },
      {
        "vid": "3537",
        "pid": "10CE",
        "wired_pid": ""
      },
      {
        "vid": "3537",
        "pid": "10FD",
        "wired_pid": "10FE"
      }
    ],
    "products": [
      "G7 PRO"
    ],
    "keywords": "GameSir 盖世小鸡 G7 Pro 手柄"
  },
  "gamesir-nova-vision": {
    "label": "盖世小鸡 GameSir Nova Vision 手柄",
    "vendor": "盖世小鸡 GameSir",
    "icon": "gamepad",
    "link": "2.4G",
    "profile": "gamesir-ff7a",
    "known_ids": [
      {
        "vid": "3537",
        "pid": "10BD",
        "wired_pid": ""
      }
    ],
    "products": [
      "NOVA VISION"
    ],
    "keywords": "GameSir 盖世小鸡 Nova Vision 手柄"
  },
  "lenovo-legion-m6x-s": {
    "label": "联想拯救者 Legion M6X S / SE / L 鼠标",
    "vendor": "联想 拯救者",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "lenovo-legion-m6x",
    "known_ids": [
      {
        "vid": "17EF",
        "pid": "61DE",
        "wired_pid": "61DD"
      },
      {
        "vid": "17EF",
        "pid": "61DB",
        "wired_pid": "61DA"
      },
      {
        "vid": "17EF",
        "pid": "62DE",
        "wired_pid": "62DD"
      }
    ],
    "products": [
      "M6X"
    ],
    "keywords": "Lenovo 联想 拯救者 Legion M6X 鼠标"
  },
  "lenovo-legion-m6x-pro": {
    "label": "联想拯救者 Legion M6X Pro 鼠标",
    "vendor": "联想 拯救者",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "lenovo-legion-m6x-pro",
    "known_ids": [
      {
        "vid": "17EF",
        "pid": "61B7",
        "wired_pid": ""
      },
      {
        "vid": "17EF",
        "pid": "61B8",
        "wired_pid": ""
      }
    ],
    "products": [
      "M6X PRO"
    ],
    "keywords": "Lenovo 联想 拯救者 Legion M6X Pro 鼠标"
  },
  "lenovo-legion-m6x-pro-8k": {
    "label": "联想拯救者 Legion M6X Pro 8K 鼠标",
    "vendor": "联想 拯救者",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "lenovo-legion-m6x-pro-8k",
    "known_ids": [
      {
        "vid": "17EF",
        "pid": "61E0",
        "wired_pid": ""
      }
    ],
    "products": [
      "M6X PRO 8K"
    ],
    "keywords": "Lenovo 联想 拯救者 Legion M6X Pro 8K 鼠标"
  },
  "lenovo-voip-headset": {
    "label": "联想 Lenovo 无线 VoIP 耳机",
    "vendor": "联想",
    "icon": "headset",
    "link": "2.4G",
    "profile": "lenovo-voip-headset",
    "known_ids": [
      {
        "vid": "17EF",
        "pid": "A07D",
        "wired_pid": ""
      }
    ],
    "products": [
      "VOIP"
    ],
    "keywords": "Lenovo 联想 VoIP 耳机"
  },
  "msi-versa-300-elite": {
    "label": "微星 MSI VERSA 300 Elite 无线鼠标",
    "vendor": "微星 MSI",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "msi-versa-300",
    "known_ids": [
      {
        "vid": "0DB0",
        "pid": "9E22",
        "wired_pid": ""
      }
    ],
    "products": [
      "VERSA 300"
    ],
    "keywords": "MSI 微星 VERSA 300 Elite 鼠标"
  },
  "msi-clutch-gm31": {
    "label": "微星 MSI Clutch GM31 轻量无线鼠标",
    "vendor": "微星 MSI",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "msi-clutch-gm31",
    "known_ids": [
      {
        "vid": "0DB0",
        "pid": "0D3C",
        "wired_pid": "0D3B"
      }
    ],
    "products": [
      "GM31"
    ],
    "keywords": "MSI 微星 Clutch GM31 鼠标"
  },
  "fifine-ht6": {
    "label": "FIFINE HT6 无线耳机",
    "vendor": "FIFINE",
    "icon": "headset",
    "link": "2.4G",
    "profile": "fifine-ht6",
    "known_ids": [
      {
        "vid": "3142",
        "pid": "00C3",
        "wired_pid": ""
      }
    ],
    "products": [
      "HT6"
    ],
    "keywords": "FIFINE HT6 耳机"
  },
  "jabra-link-390": {
    "label": "Jabra Link 390 无线耳机",
    "vendor": "Jabra",
    "icon": "headset",
    "link": "2.4G",
    "profile": "jabra-link-390",
    "known_ids": [
      {
        "vid": "0B0E",
        "pid": "2E50",
        "wired_pid": ""
      },
      {
        "vid": "0B0E",
        "pid": "2E51",
        "wired_pid": ""
      },
      {
        "vid": "0B0E",
        "pid": "2E56",
        "wired_pid": ""
      },
      {
        "vid": "0B0E",
        "pid": "2E57",
        "wired_pid": ""
      }
    ],
    "products": [
      "JABRA"
    ],
    "keywords": "Jabra 捷波朗 Link 390 Evolve 耳机"
  },
  "steam-controller-2015": {
    "label": "Steam Controller（2015 接收器）",
    "vendor": "Steam",
    "icon": "gamepad",
    "link": "2.4G",
    "profile": "steam-controller-2015",
    "known_ids": [
      {
        "vid": "28DE",
        "pid": "1142",
        "wired_pid": ""
      }
    ],
    "products": [
      "STEAM CONTROLLER"
    ],
    "keywords": "Steam Controller 手柄"
  },
  "steam-controller-2026": {
    "label": "Steam Controller（2026 Puck）",
    "vendor": "Steam",
    "icon": "gamepad",
    "link": "2.4G",
    "profile": "steam-controller-2026",
    "known_ids": [
      {
        "vid": "28DE",
        "pid": "1302",
        "wired_pid": ""
      },
      {
        "vid": "28DE",
        "pid": "1303",
        "wired_pid": ""
      },
      {
        "vid": "28DE",
        "pid": "1304",
        "wired_pid": ""
      },
      {
        "vid": "28DE",
        "pid": "1305",
        "wired_pid": ""
      }
    ],
    "products": [
      "STEAM CONTROLLER"
    ],
    "keywords": "Steam Controller 手柄 Puck Proteus Nereid"
  },
  "nvidia-shield-controller": {
    "label": "NVIDIA SHIELD 手柄",
    "vendor": "NVIDIA",
    "icon": "gamepad",
    "link": "2.4G",
    "profile": "nvidia-shield-controller",
    "known_ids": [
      {
        "vid": "0955",
        "pid": "7210",
        "wired_pid": ""
      },
      {
        "vid": "0955",
        "pid": "7214",
        "wired_pid": ""
      }
    ],
    "products": [
      "SHIELD"
    ],
    "keywords": "NVIDIA SHIELD 手柄"
  },
  "amazon-luna-controller": {
    "label": "Amazon Luna 手柄",
    "vendor": "Amazon",
    "icon": "gamepad",
    "link": "蓝牙",
    "profile": "amazon-luna-controller",
    "known_ids": [
      {
        "vid": "0171",
        "pid": "0419",
        "wired_pid": ""
      }
    ],
    "products": [
      "LUNA"
    ],
    "keywords": "Amazon Luna 手柄 蓝牙"
  },
  "jbl-quantum-350-810": {
    "label": "JBL Quantum 800 / 810 / 610 / 360 耳机",
    "vendor": "JBL",
    "icon": "headset",
    "link": "2.4G",
    "profile": "jbl-quantum-hidv1",
    "known_ids": [
      { "vid": "0ECB", "pid": "203E", "wired_pid": "" },
      { "vid": "0ECB", "pid": "205C", "wired_pid": "" },
      { "vid": "0ECB", "pid": "2069", "wired_pid": "" },
      { "vid": "0ECB", "pid": "2115", "wired_pid": "" }
    ],
    "keywords": "JBL Quantum 800 810 610 360 耳机"
  },
  "vgn-v98-pro": {
    "label": "VGN V98 Pro 键盘",
    "vendor": "VGN",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "vgn-v98-kb",
    "known_ids": [
      { "vid": "320F", "pid": "5088", "wired_pid": "" }
    ],
    "products": ["V98"],
    "keywords": "VGN V98 Pro 键盘"
  },
  "wob-wave75": {
    "label": "WOB Wave75 键盘",
    "vendor": "WOB",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "rainy75-keyboard",
    "known_ids": [
      { "vid": "320F", "pid": "5088", "wired_pid": "" }
    ],
    "products": ["WAVE 75", "WAVE75"],
    "keywords": "Wave75 WOB 键盘"
  },
  "mchose-g87-v2-1k": {
    "label": "迈从 G87 V2 1K 键盘",
    "vendor": "迈从 MCHOSE",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "mchose-kb",
    "known_ids": [
      { "vid": "3837", "pid": "201B", "wired_pid": "" }
    ],
    "products": ["G87"],
    "keywords": "G87 V2 1K 201B 迈从"
  },
  "mchose-g98-v2": {
    "label": "迈从 G98 V2 / G98 Pro 键盘",
    "vendor": "迈从 MCHOSE",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "mchose-kb-ff04",
    "known_ids": [
      { "vid": "41E4", "pid": "2004", "wired_pid": "" }
    ],
    "products": ["G98"],
    "keywords": "G98 V2 Pro 2004 迈从"
  },
  "eweadn-x87": {
    "label": "前行者 EWEADN X87 键盘",
    "vendor": "前行者 EWEADN",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "eweadn-x87",
    "known_ids": [
      { "vid": "0C45", "pid": "FEFE", "wired_pid": "" }
    ],
    "products": ["X87"],
    "keywords": "EWEADN 前行者 X87 键盘"
  },
  "eweadn-x87-pro": {
    "label": "前行者 EWEADN X87 Pro 键盘",
    "vendor": "前行者 EWEADN",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "eweadn-x87",
    "known_ids": [
      { "vid": "0C45", "pid": "FEFE", "wired_pid": "" }
    ],
    "products": ["X87 PRO"],
    "keywords": "EWEADN 前行者 X87 Pro 键盘"
  },
  "xiberia-k03s": {
    "label": "西伯利亚 XIBERIA K03S Wireless 7.1 耳机",
    "vendor": "西伯利亚 XIBERIA",
    "icon": "headset",
    "link": "2.4G",
    "profile": "xiberia-k03s",
    "known_ids": [
      { "vid": "36F9", "pid": "C001", "wired_pid": "" }
    ],
    "products": ["K03S"],
    "keywords": "XIBERIA 西伯利亚 K03S 耳机"
  },
  "wob-zen65": {
    "label": "WOB Zen65 RGB 键盘",
    "vendor": "WOB",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "zen65-wobhub",
    "known_ids": [
      { "vid": "36B0", "pid": "3025", "wired_pid": "" }
    ],
    "products": ["ZEN65"],
    "keywords": "Zen65 RGB WOB WOBHub 键盘"
  },
  "leobog-k98-pro": {
    "label": "凌豹 K98 Pro 键盘",
    "vendor": "凌豹 LEOBOG",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "bytech-20b-keyboard",
    "known_ids": [
      { "vid": "258A", "pid": "0150", "wired_pid": "" }
    ],
    "products": ["K98"],
    "keywords": "凌豹 K98 Pro 0150 键盘"
  },
  "mchose-v9-pro": {
    "label": "迈从 V9 PRO 耳机",
    "vendor": "迈从 MCHOSE",
    "icon": "headset",
    "link": "2.4G",
    "profile": "mchose-v9-headset",
    "known_ids": [
      { "vid": "291D", "pid": "385D", "wired_pid": "" }
    ],
    "products": ["MCHOSE V9 PRO", "V9 PRO"],
    "keywords": "V9 PRO 耳机 迈从"
  },
  "mchose-s9-pro": {
    "label": "迈从 S9 PRO 耳机",
    "vendor": "迈从 MCHOSE",
    "icon": "headset",
    "link": "2.4G",
    "profile": "mchose-v9-headset",
    "known_ids": [
      { "vid": "291D", "pid": "385D", "wired_pid": "" }
    ],
    "products": ["MCHOSE S9 PRO", "S9 PRO"],
    "keywords": "S9 PRO 耳机 迈从 不支持电量"
  },
  "mchose-g9": {
    "label": "迈从 G9 耳机",
    "vendor": "迈从 MCHOSE",
    "icon": "headset",
    "link": "2.4G",
    "profile": "mchose-v9-headset",
    "known_ids": [
      { "vid": "291D", "pid": "385D", "wired_pid": "" }
    ],
    "products": ["MCHOSE G9", "G9"],
    "keywords": "G9 耳机 迈从 不支持电量"
  },
  "mchose-v9": {
    "label": "迈从 V9 耳机",
    "vendor": "迈从 MCHOSE",
    "icon": "headset",
    "link": "2.4G",
    "profile": "mchose-v9-headset",
    "known_ids": [
      { "vid": "291D", "pid": "385D", "wired_pid": "" }
    ],
    "products": ["MCHOSE V9"],
    "keywords": "V9 耳机 迈从 不支持电量"
  },
  "razer-viper-v2-pro": {
    "label": "雷蛇 毒蝰 Viper V2 Pro 鼠标",
    "vendor": "雷蛇 Razer",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "razer-90b-feature",
    "known_ids": [
      { "vid": "1532", "pid": "00A5", "wired_pid": "00A6" }
    ],
    "products": ["VIPER V2 PRO", "VIPER V2"],
    "keywords": "Viper V2 Pro 毒蝰 雷蛇 鼠标 90B"
  },
  "audeze-maxwell-xbox": {  
    "id": "audeze-maxwell-xbox",
    "label": "奥帝兹 Audeze Maxwell Xbox 有线耳机",
    "vendor": "奥帝兹 Audeze",
    "profile": "audeze-maxwell",
    "known_ids": [
      {
        "vid": "3329",
        "pid": "4B1E",
        "wired_pid": ""
      }
    ],
    "products": [
      "maxwell"
    ],
    "keywords": "Maxwell Xbox USB-C Audeze"
  
  },
  "skullcandy-plyr": {  
    "id": "skullcandy-plyr",
    "label": "骷髅头 Skullcandy PLYR 耳机",
    "vendor": "骷髅头 Skullcandy",
    "profile": "audeze-maxwell",
    "known_ids": [
      {
        "vid": "34F0",
        "pid": "3210",
        "wired_pid": ""
      }
    ],
    "products": [
      "plyr"
    ],
    "keywords": "Skullcandy PLYR 骷髅头"
  
  },
  "skullcandy-crusher-plyr-720": {  
    "id": "skullcandy-crusher-plyr-720",
    "label": "骷髅头 Skullcandy Crusher PLYR 720 耳机",
    "vendor": "骷髅头 Skullcandy",
    "profile": "audeze-maxwell",
    "known_ids": [
      {
        "vid": "34F0",
        "pid": "5310",
        "wired_pid": ""
      }
    ],
    "products": [
      "plyr 720",
      "crusher"
    ],
    "keywords": "Crusher PLYR 720 骷髅头"
  
  },
  "endorfy-viro": {  
    "id": "endorfy-viro",
    "label": "ENDORFY Viro Wireless 耳机",
    "vendor": "ENDORFY",
    "profile": "audeze-maxwell",
    "known_ids": [
      {
        "vid": "3738",
        "pid": "0072",
        "wired_pid": ""
      }
    ],
    "products": [
      "viro"
    ],
    "keywords": "ENDORFY Viro Wireless"
  
  },
  "audeze-maxwell": {  
    "id": "audeze-maxwell",
    "label": "Audeze Maxwell / Maxwell 2 耳机",
    "vendor": "Audeze",
    "profile": "audeze-maxwell",
    "known_ids": [
      {
        "vid": "3329",
        "pid": "4B18",
        "wired_pid": ""
      },
      {
        "vid": "3329",
        "pid": "4B19",
        "wired_pid": ""
      },
      {
        "vid": "3329",
        "pid": "4B1A",
        "wired_pid": ""
      },
      {
        "vid": "3329",
        "pid": "4B28",
        "wired_pid": ""
      },
      {
        "vid": "3329",
        "pid": "4B29",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Audeze Maxwell 2 耳机"
  
  },
  "corsair-hs80-max": {  
    "id": "corsair-hs80-max",
    "label": "海盗船 Corsair HS80 Max Wireless 耳机",
    "vendor": "海盗船 Corsair",
    "profile": "corsair-bragi",
    "known_ids": [
      {
        "vid": "1B1C",
        "pid": "0A97",
        "wired_pid": ""
      }
    ],
    "products": [
      "hs80 max"
    ],
    "keywords": "Corsair HS80 Max Wireless"
  
  },
  "corsair-hs80-rgb-usb": {  
    "id": "corsair-hs80-rgb-usb",
    "label": "海盗船 Corsair HS80 RGB USB 耳机",
    "vendor": "海盗船 Corsair",
    "profile": "corsair-bragi",
    "known_ids": [
      {
        "vid": "1B1C",
        "pid": "0A69",
        "wired_pid": ""
      }
    ],
    "products": [
      "hs80 rgb usb"
    ],
    "keywords": "Corsair HS80 RGB USB"
  
  },
  "corsair-hs80-rgb-wireless": {  
    "id": "corsair-hs80-rgb-wireless",
    "label": "海盗船 Corsair HS80 RGB Wireless 耳机",
    "vendor": "海盗船 Corsair",
    "profile": "corsair-bragi",
    "known_ids": [
      {
        "vid": "1B1C",
        "pid": "0A6B",
        "wired_pid": ""
      }
    ],
    "products": [
      "hs80 rgb wireless"
    ],
    "keywords": "Corsair HS80 RGB Wireless"
  
  },
  "corsair-virtuoso-rgb-wireless": {  
    "id": "corsair-virtuoso-rgb-wireless",
    "label": "海盗船 Corsair Virtuoso RGB Wireless 耳机",
    "vendor": "海盗船 Corsair",
    "profile": "corsair-bragi",
    "known_ids": [
      {
        "vid": "1B1C",
        "pid": "0A42",
        "wired_pid": ""
      }
    ],
    "products": [
      "virtuoso"
    ],
    "keywords": "Corsair Virtuoso RGB Wireless XT SE"
  
  },
  "corsair-virtuoso-max": {  
    "id": "corsair-virtuoso-max",
    "label": "海盗船 Corsair Virtuoso Max 耳机",
    "vendor": "海盗船 Corsair",
    "profile": "corsair-bragi",
    "known_ids": [
      {
        "vid": "1B1C",
        "pid": "2A02",
        "wired_pid": ""
      }
    ],
    "products": [
      "virtuoso max"
    ],
    "keywords": "Corsair Virtuoso Max"
  
  },
  "corsair-virtuoso-xt-receivers": {  
    "id": "corsair-virtuoso-xt-receivers",
    "label": "海盗船 Corsair Virtuoso SE / XT 耳机接收器",
    "vendor": "海盗船 Corsair",
    "profile": "corsair-bragi",
    "known_ids": [
      {
        "vid": "1B1C",
        "pid": "0A40",
        "wired_pid": ""
      },
      {
        "vid": "1B1C",
        "pid": "0A3E",
        "wired_pid": ""
      },
      {
        "vid": "1B1C",
        "pid": "0A3D",
        "wired_pid": ""
      },
      {
        "vid": "1B1C",
        "pid": "0A64",
        "wired_pid": ""
      },
      {
        "vid": "1B1C",
        "pid": "0A62",
        "wired_pid": ""
      }
    ],
    "products": [
      "virtuoso"
    ],
    "keywords": "Corsair Virtuoso SE XT receiver Bragi"
  
  },
  "corsair-void-v2-wireless": {  
    "id": "corsair-void-v2-wireless",
    "label": "海盗船 Corsair Void v2 Wireless 耳机",
    "vendor": "海盗船 Corsair",
    "profile": "corsair-bragi",
    "known_ids": [
      {
        "vid": "1B1C",
        "pid": "2A08",
        "wired_pid": ""
      }
    ],
    "products": [
      "void v2",
      "void wireless v2"
    ],
    "keywords": "Corsair Void v2 Wireless"
  
  },
  "corsair-slipstream-receiver": {  
    "id": "corsair-slipstream-receiver",
    "label": "海盗船 Corsair Slipstream 接收器（Scimitar Elite SE / Dark Core Pro SE）",
    "vendor": "海盗船 Corsair",
    "profile": "corsair-bragi",
    "known_ids": [
      {
        "vid": "1B1C",
        "pid": "2B00",
        "wired_pid": ""
      },
      {
        "vid": "1B1C",
        "pid": "1BDC",
        "wired_pid": ""
      }
    ],
    "products": [
      "slipstream",
      "scimitar",
      "dark core"
    ],
    "keywords": "Corsair Slipstream 2B00 1BDC Bragi"
  
  },
  "corsair-bragi": {  
    "id": "corsair-bragi",
    "label": "海盗船 Corsair Virtuoso / Void v2 / HS80 Max / Dark Core（Bragi 协议）",
    "vendor": "海盗船 Corsair",
    "profile": "corsair-bragi",
    "known_ids": [
      {
        "vid": "1B1C",
        "pid": "",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Corsair 海盗船 Virtuoso Void HS80 Max Dark Core Bragi 耳机 鼠标"
  
  },
  "corsair-void-elite": {  
    "id": "corsair-void-elite",
    "label": "海盗船 Corsair Void Elite Wireless 耳机",
    "vendor": "海盗船 Corsair",
    "profile": "corsair-void-legacy",
    "known_ids": [
      {
        "vid": "1B1C",
        "pid": "0A55",
        "wired_pid": ""
      }
    ],
    "products": [
      "void elite"
    ],
    "keywords": "Corsair Void Elite Wireless"
  
  },
  "corsair-void-legacy": {  
    "id": "corsair-void-legacy",
    "label": "海盗船 Corsair Void / HS70 / HS80 耳机（老协议）",
    "vendor": "海盗船 Corsair",
    "profile": "corsair-void-legacy",
    "known_ids": [
      {
        "vid": "1B1C",
        "pid": "",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Corsair 海盗船 Void Elite HS70 HS80 耳机"
  
  },
  "rog-cetra-open": {  
    "id": "rog-cetra-open",
    "label": "华硕 ROG Cetra Open Wireless 耳机",
    "vendor": "华硕 ROG",
    "profile": "asus-rog-cetra",
    "known_ids": [
      {
        "vid": "0B05",
        "pid": "1CAC",
        "wired_pid": ""
      }
    ],
    "products": [
      "cetra open"
    ],
    "keywords": "ROG Cetra Open Wireless"
  
  },
  "asus-rog-cetra": {  
    "id": "asus-rog-cetra",
    "label": "华硕 ROG Cetra SpeedNova 耳机",
    "vendor": "华硕 ROG",
    "profile": "asus-rog-cetra",
    "known_ids": [
      {
        "vid": "0B05",
        "pid": "1AD3",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "ROG Cetra SpeedNova 耳机 华硕"
  
  },
  "hyperx-instant-pair": {  
    "id": "hyperx-instant-pair",
    "label": "HyperX Instant Pair 接收器（Cloud III S / Cloud Flight 2）",
    "vendor": "极度未知 HyperX",
    "profile": "hyperx-cloud-iii-s-02cc",
    "known_ids": [
      {
        "vid": "03F0",
        "pid": "01BF",
        "wired_pid": ""
      },
      {
        "vid": "03F0",
        "pid": "01C5",
        "wired_pid": ""
      }
    ],
    "products": [
      "cloud iii",
      "cloud flight"
    ],
    "keywords": "HyperX Instant Pair 01BF 01C5"
  
  },
  "hyperx-cloud-mix-2": {  
    "id": "hyperx-cloud-mix-2",
    "label": "HyperX Cloud MIX 2 耳机",
    "vendor": "极度未知 HyperX",
    "profile": "hyperx-cloud-iii-s-02cc",
    "known_ids": [
      {
        "vid": "03F0",
        "pid": "0FAE",
        "wired_pid": ""
      }
    ],
    "products": [
      "cloud mix"
    ],
    "keywords": "HyperX Cloud MIX 2"
  
  },
  "hyperx-cloud-iii-s-02cc": {  
    "id": "hyperx-cloud-iii-s-02cc",
    "label": "极度未知 HyperX Cloud III S / Stinger 3 耳机",
    "vendor": "极度未知 HyperX",
    "profile": "hyperx-cloud-iii-s-02cc",
    "known_ids": [
      {
        "vid": "03F0",
        "pid": "02CC",
        "wired_pid": ""
      },
      {
        "vid": "03F0",
        "pid": "06BE",
        "wired_pid": ""
      },
      {
        "vid": "03F0",
        "pid": "03C6",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Cloud III S 02CC 06BE Stinger 3 03C6 耳机 HyperX Receiver"
  
  },
  "hyperx-haste2-core": {  
    "id": "hyperx-haste2-core",
    "label": "HyperX Pulsefire Haste 2 Core Wireless 鼠标",
    "vendor": "极度未知 HyperX",
    "profile": "hyperx-pulsefire-haste2",
    "known_ids": [
      {
        "vid": "03F0",
        "pid": "0AB5",
        "wired_pid": ""
      }
    ],
    "products": [
      "haste 2 core"
    ],
    "keywords": "HyperX Pulsefire Haste 2 Core Wireless"
  
  },
  "hyperx-pulsefire-haste2": {  
    "id": "hyperx-pulsefire-haste2",
    "label": "极度未知 HyperX Pulsefire Haste 2 无线鼠标",
    "vendor": "极度未知 HyperX",
    "profile": "hyperx-pulsefire-haste2",
    "known_ids": [
      {
        "vid": "03F0",
        "pid": "0D97",
        "wired_pid": ""
      },
      {
        "vid": "03F0",
        "pid": "0F98",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "HyperX Pulsefire Haste 2 无线鼠标"
  
  },
  "jabra-link-380": {  
    "id": "jabra-link-380",
    "label": "Jabra Link 380 / Evolve2 65 耳机",
    "vendor": "捷波朗 Jabra",
    "profile": "jabra-link-390",
    "known_ids": [
      {
        "vid": "0B0E",
        "pid": "24C7",
        "wired_pid": ""
      },
      {
        "vid": "0B0E",
        "pid": "24C8",
        "wired_pid": ""
      },
      {
        "vid": "0B0E",
        "pid": "24C9",
        "wired_pid": ""
      },
      {
        "vid": "0B0E",
        "pid": "24CA",
        "wired_pid": ""
      },
      {
        "vid": "0B0E",
        "pid": "24E9",
        "wired_pid": ""
      }
    ],
    "products": [
      "evolve2",
      "link 380"
    ],
    "keywords": "Jabra Link 380 Evolve2 65"
  
  },
  "razer-blackshark-v2-pro-2020": {  
    "id": "razer-blackshark-v2-pro-2020",
    "label": "雷蛇 Razer BlackShark V2 Pro (2020) / V2 HyperSpeed 耳机",
    "vendor": "雷蛇 Razer",
    "profile": "razer-headset-64b",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "0528",
        "wired_pid": ""
      }
    ],
    "products": [
      "blackshark"
    ],
    "keywords": "Razer BlackShark V2 Pro 2020 HyperSpeed"
  
  },
  "razer-barracuda-pro": {  
    "id": "razer-barracuda-pro",
    "label": "雷蛇 Razer Barracuda Pro 耳机",
    "vendor": "雷蛇 Razer",
    "profile": "razer-headset-64b",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "053A",
        "wired_pid": ""
      }
    ],
    "products": [
      "barracuda pro"
    ],
    "keywords": "Razer Barracuda Pro"
  
  },
  "razer-barracuda-x-2022": {  
    "id": "razer-barracuda-x-2022",
    "label": "雷蛇 Razer Barracuda X (2022) 耳机",
    "vendor": "雷蛇 Razer",
    "profile": "razer-headset-64b",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "0552",
        "wired_pid": ""
      }
    ],
    "products": [
      "barracuda x"
    ],
    "keywords": "Razer Barracuda X 2022 0552"
  
  },
  "razer-headset-64b": {  
    "id": "razer-headset-64b",
    "label": "雷蛇 Razer BlackShark V2 Pro 2023 耳机",
    "vendor": "雷蛇 Razer",
    "profile": "razer-headset-64b",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "0555",
        "wired_pid": ""
      },
      {
        "vid": "1532",
        "pid": "0556",
        "wired_pid": ""
      },
      {
        "vid": "1532",
        "pid": "0557",
        "wired_pid": ""
      },
      {
        "vid": "1532",
        "pid": "0565",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Razer BlackShark V2 Pro 2023 BlackShark V2 HyperSpeed 耳机"
  
  },
  "razer-diamondback-chroma": {  
    "id": "razer-diamondback-chroma",
    "label": "雷蛇 Razer Diamondback Chroma 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "004C",
        "wired_pid": ""
      }
    ],
    "products": [
      "diamondback"
    ],
    "keywords": "Razer Diamondback Chroma"
  
  },
  "razer-atheris": {  
    "id": "razer-atheris",
    "label": "雷蛇 Razer Atheris 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "0062",
        "wired_pid": ""
      }
    ],
    "products": [
      "atheris"
    ],
    "keywords": "Razer Atheris"
  
  },
  "razer-pro-click": {  
    "id": "razer-pro-click",
    "label": "雷蛇 Razer Pro Click 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "0077",
        "wired_pid": ""
      },
      {
        "vid": "1532",
        "pid": "0080",
        "wired_pid": ""
      },
      {
        "vid": "1532",
        "pid": "009A",
        "wired_pid": ""
      }
    ],
    "products": [
      "pro click"
    ],
    "keywords": "Razer Pro Click"
  
  },
  "razer-deathadder-v2-x": {  
    "id": "razer-deathadder-v2-x",
    "label": "雷蛇 Razer DeathAdder V2 X HyperSpeed 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "009C",
        "wired_pid": ""
      }
    ],
    "products": [
      "deathadder v2 x"
    ],
    "keywords": "Razer DeathAdder V2 X HyperSpeed"
  
  },
  "razer-cobra-pro": {  
    "id": "razer-cobra-pro",
    "label": "雷蛇 Razer Cobra Pro 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "00AF",
        "wired_pid": ""
      },
      {
        "vid": "1532",
        "pid": "00B0",
        "wired_pid": ""
      }
    ],
    "products": [
      "cobra pro"
    ],
    "keywords": "Razer Cobra Pro"
  
  },
  "razer-deathadder-v3-hyperspeed": {  
    "id": "razer-deathadder-v3-hyperspeed",
    "label": "雷蛇 Razer DeathAdder V3 HyperSpeed 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "00C4",
        "wired_pid": ""
      },
      {
        "vid": "1532",
        "pid": "00C5",
        "wired_pid": ""
      }
    ],
    "products": [
      "deathadder v3"
    ],
    "keywords": "Razer DeathAdder V3 HyperSpeed"
  
  },
  "razer-barracuda-x-chroma": {  
    "id": "razer-barracuda-x-chroma",
    "label": "雷蛇 Razer Barracuda X Chroma 耳机",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "0574",
        "wired_pid": ""
      }
    ],
    "products": [
      "barracuda x chroma"
    ],
    "keywords": "Razer Barracuda X Chroma 90B"
  
  },
  "mchose-g3-v2": {  
    "id": "mchose-g3-v2",
    "label": "迈从 MCHOSE G3 V2 / G3 V2 Pro 鼠标",
    "vendor": "迈从 MCHOSE",
    "profile": "mchose-gmouse",
    "known_ids": [
      {
        "vid": "3837",
        "pid": "4245",
        "wired_pid": ""
      }
    ],
    "products": [
      "g3 v2",
      "g3 a"
    ],
    "keywords": "MCHOSE G3 V2 Pro Gmouse"
  
  },
  "mchose-gmouse": {  
    "id": "mchose-gmouse",
    "label": "迈从 MCHOSE G3 A / G3 V2 / A7e / G7 鼠标（Gmouse 族）",
    "vendor": "迈从 MCHOSE",
    "profile": "mchose-gmouse",
    "known_ids": [
      {
        "vid": "A8A5",
        "pid": "2255",
        "wired_pid": ""
      },
      {
        "vid": "A8A4",
        "pid": "",
        "wired_pid": ""
      },
      {
        "vid": "3837",
        "pid": "418C",
        "wired_pid": ""
      },
      {
        "vid": "3837",
        "pid": "4042",
        "wired_pid": ""
      },
      {
        "vid": "3837",
        "pid": "4012",
        "wired_pid": ""
      },
      {
        "vid": "3837",
        "pid": "4013",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "MCHOSE 迈从 G3 A G3 V2 A7e G7 鼠标 gmouse"
  
  },
  "mchose-v9-turbo-2": {  
    "id": "mchose-v9-turbo-2",
    "label": "迈从 MCHOSE V9 Turbo 耳机",
    "vendor": "迈从 MCHOSE",
    "profile": "mchose-v9-headset",
    "known_ids": [
      {
        "vid": "3837",
        "pid": "6009",
        "wired_pid": ""
      }
    ],
    "products": [
      "v9 turbo"
    ],
    "keywords": "MCHOSE V9 Turbo Headset"
  
  },
  "hecate-g3-max": {  
    "id": "hecate-g3-max",
    "label": "漫步者 HECATE G3 MAX 无线耳机",
    "vendor": "漫步者 HECATE",
    "profile": "hecate-g5-max",
    "known_ids": [
      {
        "vid": "35BB",
        "pid": "A226",
        "wired_pid": ""
      }
    ],
    "products": [
      "g3 max"
    ],
    "keywords": "HECATE G3 MAX Wireless"
  
  },
  "hecate-g4-max": {  
    "id": "hecate-g4-max",
    "label": "漫步者 HECATE G4 MAX 底座版耳机",
    "vendor": "漫步者 HECATE",
    "profile": "hecate-g5-max",
    "known_ids": [
      {
        "vid": "35BB",
        "pid": "A22B",
        "wired_pid": ""
      },
      {
        "vid": "35BB",
        "pid": "A22C",
        "wired_pid": ""
      }
    ],
    "products": [
      "g4 max"
    ],
    "keywords": "HECATE G4 MAX"
  
  },
  "hecate-gx03-ultra": {  
    "id": "hecate-gx03-ultra",
    "label": "漫步者 HECATE GX03 ULTRA 真无线耳机",
    "vendor": "漫步者 HECATE",
    "profile": "hecate-g5-max",
    "known_ids": [
      {
        "vid": "35BB",
        "pid": "A217",
        "wired_pid": ""
      }
    ],
    "products": [
      "gx03"
    ],
    "keywords": "HECATE GX03 ULTRA TWS"
  
  },
  "hecate-g5-max": {  
    "id": "hecate-g5-max",
    "label": "漫步者 HECATE G4 MAX / G5 Max 鼠标",
    "vendor": "漫步者 HECATE",
    "profile": "hecate-g5-max",
    "known_ids": [
      {
        "vid": "35BB",
        "pid": "A22D",
        "wired_pid": ""
      },
      {
        "vid": "35BB",
        "pid": "A00B",
        "wired_pid": ""
      },
      {
        "vid": "35BB",
        "pid": "A228",
        "wired_pid": ""
      },
      {
        "vid": "35BB",
        "pid": "A23F",
        "wired_pid": ""
      },
      {
        "vid": "35BB",
        "pid": "A211",
        "wired_pid": ""
      },
      {
        "vid": "35BB",
        "pid": "A229",
        "wired_pid": ""
      },
      {
        "vid": "35BB",
        "pid": "A23E",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "HECATE 漫步者 G4 MAX G5 Max 鼠标"
  
  },
  "steelseries-nova-pro-wireless-base": {  
    "id": "steelseries-nova-pro-wireless-base",
    "label": "赛睿 Arctis Nova Pro Wireless 无线基座",
    "vendor": "赛睿 SteelSeries",
    "profile": "steelseries-nova-pro",
    "known_ids": [
      {
        "vid": "1038",
        "pid": "225D",
        "wired_pid": ""
      }
    ],
    "products": [
      "nova pro"
    ],
    "keywords": "SteelSeries Nova Pro Wireless 225D"
  
  },
  "steelseries-nova-pro": {  
    "id": "steelseries-nova-pro",
    "label": "赛睿 SteelSeries Arctis Nova Pro Wireless 耳机",
    "vendor": "赛睿 SteelSeries",
    "profile": "steelseries-nova-pro",
    "known_ids": [
      {
        "vid": "1038",
        "pid": "12E0",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "12E5",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "SteelSeries Arctis Nova Pro Wireless 耳机"
  
  },
  "steelseries-nova7-wow": {  
    "id": "steelseries-nova7-wow",
    "label": "赛睿 Arctis Nova 7 WoW Edition 耳机",
    "vendor": "赛睿 SteelSeries",
    "profile": "steelseries-arctis-nova7",
    "known_ids": [
      {
        "vid": "1038",
        "pid": "22AB",
        "wired_pid": ""
      }
    ],
    "products": [
      "nova 7"
    ],
    "keywords": "SteelSeries Nova 7 WoW"
  
  },
  "steelseries-arctis-nova7": {  
    "id": "steelseries-arctis-nova7",
    "label": "赛睿 SteelSeries Arctis Nova 7 耳机",
    "vendor": "赛睿 SteelSeries",
    "profile": "steelseries-arctis-nova7",
    "known_ids": [
      {
        "vid": "1038",
        "pid": "2202",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "2206",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "223A",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "2258",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "227A",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "227E",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "229E",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "22A1",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "22A4",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "22A5",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "22A9",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "22AD",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "220A",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "22A7",
        "wired_pid": ""
      },
      {
        "vid": "1038",
        "pid": "2298",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "SteelSeries Arctis Nova 7 7X 7P 耳机"
  
  },
  "dark-project-hs5-v2": {  
    "id": "dark-project-hs5-v2",
    "label": "Dark Project HS5 V2 耳机",
    "vendor": "Dark Project",
    "profile": "atk-n9v2-ultimate",
    "known_ids": [
      {
        "vid": "10D6",
        "pid": "B011",
        "wired_pid": ""
      }
    ],
    "products": [
      "hs5"
    ],
    "keywords": "Dark Project HS5 V2 10D6:B011"
  
  },
  "atk-n9v2-ultimate": {  
    "id": "atk-n9v2-ultimate",
    "label": "艾泰克 ATK N9V2 ULTIMATE 耳机",
    "vendor": "艾泰克 ATK",
    "profile": "atk-n9v2-ultimate",
    "known_ids": [
      {
        "vid": "373B",
        "pid": "1262",
        "wired_pid": ""
      },
      {
        "vid": "373B",
        "pid": "12D6",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "N9 V2 ULTRA ULTIMATE 海王星 耳机 ATK N9V2"
  
  },
  "jbl-quantum-600": {  
    "id": "jbl-quantum-600",
    "label": "JBL Quantum 600 耳机",
    "vendor": "JBL",
    "profile": "jbl-quantum-hidv1",
    "known_ids": [
      {
        "vid": "0ECB",
        "pid": "203C",
        "wired_pid": ""
      }
    ],
    "products": [
      "quantum 600"
    ],
    "keywords": "JBL Quantum 600"
  
  },
  "xiberia-t7-gt": {  
    "id": "xiberia-t7-gt",
    "label": "西伯利亚 XIBERIA T7 / T7 GT 耳机",
    "vendor": "西伯利亚 XIBERIA",
    "profile": "xiberia-t7",
    "known_ids": [
      {
        "vid": "36F9",
        "pid": "F008",
        "wired_pid": ""
      }
    ],
    "products": [
      "t7"
    ],
    "keywords": "XIBERIA T7 T7 GT F008"
  
  },
  "xiberia-t7": {  
    "id": "xiberia-t7",
    "label": "西伯利亚 T7 / T7 GT 耳机",
    "vendor": "西伯利亚 XIBERIA",
    "profile": "xiberia-t7",
    "known_ids": [
      {
        "vid": "36F9",
        "pid": "",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "XIBERIA T7 耳机 西伯利亚 GT"
  
  },
  "betop-zeus-2": {  
    "id": "betop-zeus-2",
    "label": "北通 宙斯 2 手柄",
    "vendor": "北通 BETOP",
    "profile": "betop-t9-passive",
    "known_ids": [
      {
        "vid": "20BC",
        "pid": "5075",
        "wired_pid": ""
      }
    ],
    "products": [
      "zeus",
      "宙斯"
    ],
    "keywords": "BETOP 宙斯 2 5075"
  
  },
  "betop-t9-passive": {  
    "id": "betop-t9-passive",
    "label": "北通 T9 手柄",
    "vendor": "北通 BETOP",
    "profile": "betop-t9-passive",
    "known_ids": [
      {
        "vid": "20BC",
        "pid": "5073",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "北通 BETOP T9 手柄 接收器"
  
  },
  "betop-kp40a": {  
    "id": "betop-kp40a",
    "label": "北通 鲲鹏 40 KP40A 手柄",
    "vendor": "北通 BETOP",
    "profile": "beitong-kp40d",
    "known_ids": [
      {
        "vid": "20BC",
        "pid": "5127",
        "wired_pid": ""
      }
    ],
    "products": [
      "kp40a"
    ],
    "keywords": "BETOP KP40A 5127"
  
  },
  "betop-kp20": {  
    "id": "betop-kp20",
    "label": "北通 鲲鹏 20 KP20 手柄",
    "vendor": "北通 BETOP",
    "profile": "beitong-kp40d",
    "known_ids": [
      {
        "vid": "20BC",
        "pid": "5128",
        "wired_pid": ""
      }
    ],
    "products": [
      "kp20"
    ],
    "keywords": "BETOP KP20 5128"
  
  },
  "beitong-kp40d": {  
    "id": "beitong-kp40d",
    "label": "北通 KP40D 手柄",
    "vendor": "北通 BETOP",
    "profile": "beitong-kp40d",
    "known_ids": [
      {
        "vid": "20BC",
        "pid": "515C",
        "wired_pid": ""
      },
      {
        "vid": "20BC",
        "pid": "5159",
        "wired_pid": ""
      },
      {
        "vid": "20BC",
        "pid": "5170",
        "wired_pid": ""
      },
      {
        "vid": "20BC",
        "pid": "5166",
        "wired_pid": ""
      },
      {
        "vid": "20BC",
        "pid": "5164",
        "wired_pid": ""
      },
      {
        "vid": "20BC",
        "pid": "514A",
        "wired_pid": ""
      },
      {
        "vid": "20BC",
        "pid": "5151",
        "wired_pid": ""
      },
      {
        "vid": "20BC",
        "pid": "5153",
        "wired_pid": ""
      },
      {
        "vid": "20BC",
        "pid": "5134",
        "wired_pid": ""
      },
      {
        "vid": "20BC",
        "pid": "5130",
        "wired_pid": ""
      },
      {
        "vid": "20BC",
        "pid": "516E",
        "wired_pid": ""
      },
      {
        "vid": "20BC",
        "pid": "5160",
        "wired_pid": ""
      },
      {
        "vid": "20BC",
        "pid": "5174",
        "wired_pid": ""
      },
      {
        "vid": "20BC",
        "pid": "518B",
        "wired_pid": ""
      },
      {
        "vid": "20BC",
        "pid": "518D",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "北通 BETOP KP40D 手柄 接收器 2.4G"
  
  },
  "flydigi-v1-family": {  
    "id": "flydigi-v1-family",
    "label": "飞智 Flydigi V1 手柄（黑武士 2/3/4 Pro、八爪鱼 3/4、冰原狼 2）",
    "vendor": "飞智 Flydigi",
    "profile": "flydigi-vader4",
    "known_ids": [
      {
        "vid": "04B4",
        "pid": "2410",
        "wired_pid": ""
      },
      {
        "vid": "04B4",
        "pid": "2411",
        "wired_pid": ""
      },
      {
        "vid": "04B4",
        "pid": "2413",
        "wired_pid": ""
      },
      {
        "vid": "04B4",
        "pid": "2414",
        "wired_pid": ""
      },
      {
        "vid": "04B4",
        "pid": "2415",
        "wired_pid": ""
      },
      {
        "vid": "04B5",
        "pid": "2410",
        "wired_pid": ""
      },
      {
        "vid": "04B5",
        "pid": "2411",
        "wired_pid": ""
      },
      {
        "vid": "04B5",
        "pid": "2412",
        "wired_pid": ""
      },
      {
        "vid": "04B5",
        "pid": "2413",
        "wired_pid": ""
      },
      {
        "vid": "04B5",
        "pid": "2414",
        "wired_pid": ""
      },
      {
        "vid": "04B5",
        "pid": "2415",
        "wired_pid": ""
      }
    ],
    "products": [
      "flydigi"
    ],
    "keywords": "Flydigi V1 黑武士 八爪鱼 冰原狼 05 EC"
  
  },
  "flydigi-vader4": {  
    "id": "flydigi-vader4",
    "label": "飞智 Flydigi Vader 4 Pro 手柄",
    "vendor": "飞智 Flydigi",
    "profile": "flydigi-vader4",
    "known_ids": [
      {
        "vid": "04B4",
        "pid": "2412",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Flydigi Vader 4 Pro 手柄"
  
  },
  "gamesir-cyclone-2": {  
    "id": "gamesir-cyclone-2",
    "label": "盖世小鸡 GameSir 旋风 2 Cyclone 2 手柄",
    "vendor": "盖世小鸡 GameSir",
    "profile": "gamesir-g7-pro",
    "known_ids": [
      {
        "vid": "3537",
        "pid": "101D",
        "wired_pid": ""
      },
      {
        "vid": "3537",
        "pid": "102A",
        "wired_pid": ""
      },
      {
        "vid": "3537",
        "pid": "1053",
        "wired_pid": ""
      },
      {
        "vid": "3537",
        "pid": "0575",
        "wired_pid": ""
      }
    ],
    "products": [
      "cyclone"
    ],
    "keywords": "GameSir Cyclone 2 旋风 2 101D 102A 1053"
  
  },
  "gamesir-g7-pro": {  
    "id": "gamesir-g7-pro",
    "label": "盖世小鸡 GameSir G7 Pro / 旋风2 手柄",
    "vendor": "盖世小鸡 GameSir",
    "profile": "gamesir-g7-pro",
    "known_ids": [
      {
        "vid": "3537",
        "pid": "10B9",
        "wired_pid": ""
      },
      {
        "vid": "3537",
        "pid": "100B",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "GameSir G7 Pro 旋风2 手柄"
  
  },
  "gamesir-g7-pro-6701": {  
    "id": "gamesir-g7-pro-6701",
    "label": "盖世小鸡 GameSir G7 Pro 手柄（6701 / 0F 0B 查询）",
    "vendor": "盖世小鸡 GameSir",
    "profile": "gamesir-report12-0b",
    "known_ids": [
      {
        "vid": "3537",
        "pid": "6701",
        "wired_pid": ""
      }
    ],
    "products": [
      "g7 pro"
    ],
    "keywords": "GameSir G7 Pro 6701 0F 0B"
  
  },
  "hecate-g3m-pro": {  
    "id": "hecate-g3m-pro",
    "label": "漫步者 HECATE G3M Pro 鼠标",
    "vendor": "漫步者 HECATE",
    "profile": "hecate-g3m",
    "known_ids": [
      {
        "vid": "320F",
        "pid": "706B",
        "wired_pid": ""
      }
    ],
    "products": [
      "g3m"
    ],
    "keywords": "HECATE G3M Pro 706B"
  
  },
  "hecate-g3m": {  
    "id": "hecate-g3m",
    "label": "漫步者 HECATE G3M Pro 鼠标",
    "vendor": "漫步者 HECATE",
    "profile": "hecate-g3m",
    "known_ids": [
      {
        "vid": "320F",
        "pid": "706E",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "HECATE 漫步者 G3M Pro 鼠标"
  
  },
  "nintendo-joycon-l": {  
    "id": "nintendo-joycon-l",
    "label": "任天堂 Joy-Con (L) 手柄",
    "vendor": "任天堂 Nintendo",
    "profile": "nintendo-switch-pro-passive",
    "known_ids": [
      {
        "vid": "057E",
        "pid": "2006",
        "wired_pid": ""
      }
    ],
    "products": [
      "joy-con"
    ],
    "keywords": "Nintendo Joy-Con L 2006"
  
  },
  "nintendo-joycon-r": {  
    "id": "nintendo-joycon-r",
    "label": "任天堂 Joy-Con (R) 手柄",
    "vendor": "任天堂 Nintendo",
    "profile": "nintendo-switch-pro-passive",
    "known_ids": [
      {
        "vid": "057E",
        "pid": "2007",
        "wired_pid": ""
      }
    ],
    "products": [
      "joy-con"
    ],
    "keywords": "Nintendo Joy-Con R 2007"
  
  },
  "nintendo-switch-pro-passive": {  
    "id": "nintendo-switch-pro-passive",
    "label": "任天堂 Switch Pro 手柄",
    "vendor": "任天堂 Nintendo",
    "profile": "nintendo-switch-pro-passive",
    "known_ids": [
      {
        "vid": "057E",
        "pid": "2009",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Nintendo 任天堂 Switch Pro 手柄 无线"
  
  },
  "atk-v100": {  
    "id": "atk-v100",
    "label": "艾泰克 ATK V100 键盘",
    "vendor": "艾泰克 ATK",
    "profile": "atk-z87-keyboard",
    "known_ids": [
      {
        "vid": "373B",
        "pid": "305F",
        "wired_pid": ""
      }
    ],
    "products": [
      "v100"
    ],
    "keywords": "ATK V100 keyboard 305F"
  
  },
  "atk-z87-keyboard": {  
    "id": "atk-z87-keyboard",
    "label": "艾泰克 ATK Z87 系列键盘",
    "vendor": "艾泰克 ATK",
    "profile": "atk-z87-keyboard",
    "known_ids": [
      {
        "vid": "373B",
        "pid": "1012",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "ATK Z87 系列键盘"
  
  },
  "eightbitdo-ultimate-24g": {  
    "id": "eightbitdo-ultimate-24g",
    "label": "八位堂 8BitDo Ultimate 2.4G 手柄",
    "vendor": "八位堂 8BitDo",
    "profile": "eightbitdo-passive",
    "known_ids": [
      {
        "vid": "2DC8",
        "pid": "3106",
        "wired_pid": ""
      }
    ],
    "products": [
      "ultimate"
    ],
    "keywords": "8BitDo Ultimate 2DC8:3106"
  
  },
  "eightbitdo-passive": {  
    "id": "eightbitdo-passive",
    "label": "八位堂 8BitDo 手柄",
    "vendor": "八位堂 8BitDo",
    "profile": "eightbitdo-passive",
    "known_ids": [
      {
        "vid": "2DC8",
        "pid": "6000",
        "wired_pid": ""
      },
      {
        "vid": "2DC8",
        "pid": "6100",
        "wired_pid": ""
      },
      {
        "vid": "2DC8",
        "pid": "6001",
        "wired_pid": ""
      },
      {
        "vid": "2DC8",
        "pid": "6101",
        "wired_pid": ""
      },
      {
        "vid": "2DC8",
        "pid": "6003",
        "wired_pid": ""
      },
      {
        "vid": "2DC8",
        "pid": "6006",
        "wired_pid": ""
      },
      {
        "vid": "2DC8",
        "pid": "6009",
        "wired_pid": ""
      },
      {
        "vid": "2DC8",
        "pid": "6012",
        "wired_pid": ""
      },
      {
        "vid": "2DC8",
        "pid": "6011",
        "wired_pid": ""
      },
      {
        "vid": "2DC8",
        "pid": "202F",
        "wired_pid": ""
      },
      {
        "vid": "2DC8",
        "pid": "310B",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "8BitDo 八位堂 SF30 SN30 Pro Ultimate 手柄"
  
  },
  "rk-m3-mouse": {  
    "id": "rk-m3-mouse",
    "label": "Royal Kludge RK M3 鼠标",
    "vendor": "Royal Kludge",
    "profile": "eweadn-s9pro",
    "known_ids": [
      {
        "vid": "372E",
        "pid": "1019",
        "wired_pid": ""
      },
      {
        "vid": "372E",
        "pid": "102A",
        "wired_pid": ""
      }
    ],
    "products": [
      "rk m3",
      "m3"
    ],
    "keywords": "RK M3 1019 102A"
  
  },
  "l9-x1-mouse": {  
    "id": "l9-x1-mouse",
    "label": "L9 X1 鼠标",
    "vendor": "其他",
    "profile": "eweadn-s9pro",
    "known_ids": [
      {
        "vid": "372E",
        "pid": "101F",
        "wired_pid": ""
      }
    ],
    "products": [
      "l9 x1"
    ],
    "keywords": "L9 X1 101F"
  
  },
  "eweadn-s9pro": {  
    "id": "eweadn-s9pro",
    "label": "前行者 EWEADN S9 PRO 8K 鼠标",
    "vendor": "前行者 EWEADN",
    "profile": "eweadn-s9pro",
    "known_ids": [
      {
        "vid": "372E",
        "pid": "1026",
        "wired_pid": ""
      },
      {
        "vid": "372E",
        "pid": "1027",
        "wired_pid": ""
      },
      {
        "vid": "372E",
        "pid": "1029",
        "wired_pid": ""
      },
      {
        "vid": "372E",
        "pid": "103D",
        "wired_pid": ""
      },
      {
        "vid": "372E",
        "pid": "105E",
        "wired_pid": ""
      },
      {
        "vid": "372E",
        "pid": "106E",
        "wired_pid": ""
      },
      {
        "vid": "372E",
        "pid": "107B",
        "wired_pid": ""
      },
      {
        "vid": "372E",
        "pid": "107C",
        "wired_pid": ""
      },
      {
        "vid": "372E",
        "pid": "108A",
        "wired_pid": ""
      },
      {
        "vid": "372E",
        "pid": "108D",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "前行者 EWEADN S9 PRO 8K"
  
  },
  "lamzu-paro-aurora": {  
    "id": "lamzu-paro-aurora",
    "label": "兰族 LAMZU Paro Aurora 鼠标",
    "vendor": "兰族 LAMZU",
    "profile": "lamzu-maya-x",
    "known_ids": [
      {
        "vid": "37B0",
        "pid": "0007",
        "wired_pid": ""
      },
      {
        "vid": "37B0",
        "pid": "000D",
        "wired_pid": ""
      },
      {
        "vid": "37B0",
        "pid": "000E",
        "wired_pid": ""
      }
    ],
    "products": [
      "paro",
      "aurora"
    ],
    "keywords": "LAMZU Paro Aurora 37B0"
  
  },
  "vancer-akitsu-medium": {  
    "id": "vancer-akitsu-medium",
    "label": "Vancer Akitsu Medium 鼠标",
    "vendor": "Vancer",
    "profile": "lamzu-maya-x",
    "known_ids": [
      {
        "vid": "373E",
        "pid": "0066",
        "wired_pid": ""
      },
      {
        "vid": "373E",
        "pid": "0067",
        "wired_pid": ""
      }
    ],
    "products": [
      "akitsu"
    ],
    "keywords": "Vancer Akitsu Medium 373E"
  
  },
  "lamzu-maya-x": {  
    "id": "lamzu-maya-x",
    "label": "兰族 LAMZU Maya X 鼠标",
    "vendor": "兰族 LAMZU",
    "profile": "lamzu-maya-x",
    "known_ids": [
      {
        "vid": "373E",
        "pid": "001C",
        "wired_pid": ""
      },
      {
        "vid": "373E",
        "pid": "001D",
        "wired_pid": ""
      },
      {
        "vid": "373E",
        "pid": "001E",
        "wired_pid": ""
      },
      {
        "vid": "37B0",
        "pid": "003A",
        "wired_pid": ""
      },
      {
        "vid": "37B0",
        "pid": "003B",
        "wired_pid": ""
      },
      {
        "vid": "37B0",
        "pid": "0044",
        "wired_pid": ""
      },
      {
        "vid": "373E",
        "pid": "0016",
        "wired_pid": ""
      },
      {
        "vid": "37B0",
        "pid": "001F",
        "wired_pid": ""
      },
      {
        "vid": "37B0",
        "pid": "0009",
        "wired_pid": ""
      },
      {
        "vid": "37B0",
        "pid": "0010",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "LAMZU Maya X Maya X V2 鼠标"
  
  },
  "thunderobot-ml903-mini": {  
    "id": "thunderobot-ml903-mini",
    "label": "雷神 ML903 mini / ML903 S 鼠标",
    "vendor": "雷神 THUNDEROBOT",
    "profile": "thunderobot-ml903",
    "known_ids": [
      {
        "vid": "369B",
        "pid": "0114",
        "wired_pid": ""
      },
      {
        "vid": "369B",
        "pid": "0134",
        "wired_pid": ""
      }
    ],
    "products": [
      "ml903"
    ],
    "keywords": "ThundeRobot ML903 mini S 0114 0134"
  
  },
  "thunderobot-ml903": {  
    "id": "thunderobot-ml903",
    "label": "雷神 THUNDEROBOT ML903 NearLink Se 鼠标",
    "vendor": "雷神 THUNDEROBOT",
    "profile": "thunderobot-ml903",
    "known_ids": [
      {
        "vid": "369B",
        "pid": "0234",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Thunderobot 雷神 ML903 NearLink 鼠标"
  
  },
  "g-wolves-warg-8k": {  
    "id": "g-wolves-warg-8k",
    "label": "游狼 G-Wolves WARG 8K 鼠标",
    "vendor": "游狼 G-Wolves",
    "profile": "compx-report8",
    "known_ids": [
      {
        "vid": "33E4",
        "pid": "4219",
        "wired_pid": ""
      }
    ],
    "products": [
      "warg"
    ],
    "keywords": "G-Wolves WARG 8K 4219"
  
  },
  "phantom-pro": {  
    "id": "phantom-pro",
    "label": "Phantom PRO 无线鼠标",
    "vendor": "其他",
    "profile": "compx-report8",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F5CA",
        "wired_pid": ""
      },
      {
        "vid": "3554",
        "pid": "F5CC",
        "wired_pid": ""
      }
    ],
    "products": [
      "phantom pro"
    ],
    "keywords": "Phantom PRO F5CA F5CC"
  
  },
  "zowie-ec2-dw": {  
    "id": "zowie-ec2-dw",
    "label": "卓威 ZOWIE EC2-DW 鼠标",
    "vendor": "卓威 ZOWIE",
    "profile": "zowie-dw",
    "known_ids": [
      {
        "vid": "04A5",
        "pid": "800D",
        "wired_pid": ""
      }
    ],
    "products": [
      "ec2"
    ],
    "keywords": "ZOWIE EC2-DW 800D"
  
  },
  "zowie-dw": {  
    "id": "zowie-dw",
    "label": "卓威 ZOWIE DW 无线鼠标",
    "vendor": "卓威 ZOWIE",
    "profile": "zowie-dw",
    "known_ids": [
      {
        "vid": "04A5",
        "pid": "800A",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "ZOWIE U2-DW S2-DW 鼠标"
  
  },
  "langtu-sxs-w910": {  
    "id": "langtu-sxs-w910",
    "label": "狼途 SXS-W910 鼠标",
    "vendor": "狼途 Langtu",
    "profile": "langtu-m8led",
    "known_ids": [
      {
        "vid": "B6A4",
        "pid": "4101",
        "wired_pid": ""
      }
    ],
    "products": [
      "sxs",
      "w910"
    ],
    "keywords": "Langtu SXS-W910 4101"
  
  },
  "langtu-m8led": {  
    "id": "langtu-m8led",
    "label": "狼途 Langtu M8LED PRO 鼠标",
    "vendor": "狼途 Langtu",
    "profile": "langtu-m8led",
    "known_ids": [
      {
        "vid": "B6A4",
        "pid": "40C1",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Langtu 狼途 M8LED PRO 鼠标"
  
  },
  "vgn-dragonfly-3-kc2": {  
    "id": "vgn-dragonfly-3-kc2",
    "label": "VGN 蜻蜓 Dragonfly 3 / kc2 系列鼠标",
    "vendor": "VGN",
    "profile": "vgn-f1-kc2",
    "known_ids": [
      {
        "vid": "391D",
        "pid": "1A20",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A21",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A22",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A35",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A36",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A3B",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A3C",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1A3E",
        "wired_pid": ""
      }
    ],
    "products": [
      "dragonfly"
    ],
    "keywords": "VGN 蜻蜓 Dragonfly 3 kc2 391D"
  
  },
  "vgn-f1-kc2": {  
    "id": "vgn-f1-kc2",
    "label": "VGN 蜻蜓 F1 V5 Turbo+ 鼠标",
    "vendor": "VGN",
    "profile": "vgn-f1-kc2",
    "known_ids": [
      {
        "vid": "391D",
        "pid": "1A23",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "1026",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "VGN 蜻蜓 F1 V5 Turbo"
  
  },
  "razer-viper-v3-hyperspeed": {  
    "id": "razer-viper-v3-hyperspeed",
    "label": "雷蛇 Razer Viper V3 HyperSpeed 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "00B8",
        "wired_pid": ""
      }
    ],
    "products": [
      "viper v3"
    ],
    "keywords": "Razer Viper V3 HyperSpeed 00B8"
  
  },
  "razer-deathadder-v4-pro": {  
    "id": "razer-deathadder-v4-pro",
    "label": "雷蛇 Razer DeathAdder V4 Pro 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "00BE",
        "wired_pid": ""
      },
      {
        "vid": "1532",
        "pid": "00BF",
        "wired_pid": ""
      }
    ],
    "products": [
      "deathadder v4"
    ],
    "keywords": "Razer DeathAdder V4 Pro 00BE 00BF"
  
  },
  "razer-basilisk-v3-35k": {  
    "id": "razer-basilisk-v3-35k",
    "label": "雷蛇 Razer Basilisk V3 35K 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "00CB",
        "wired_pid": ""
      }
    ],
    "products": [
      "basilisk v3 35k"
    ],
    "keywords": "Razer Basilisk V3 35K 00CB"
  
  },
  "razer-basilisk-v3-pro-35k": {  
    "id": "razer-basilisk-v3-pro-35k",
    "label": "雷蛇 Razer Basilisk V3 Pro 35K 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "00D7",
        "wired_pid": ""
      }
    ],
    "products": [
      "basilisk v3 pro 35k"
    ],
    "keywords": "Razer Basilisk V3 Pro 35K 00D7"
  
  },
  "razer-basilisk-x-hyperspeed": {  
    "id": "razer-basilisk-x-hyperspeed",
    "label": "雷蛇 Razer Basilisk X HyperSpeed 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "0083",
        "wired_pid": ""
      }
    ],
    "products": [
      "basilisk x"
    ],
    "keywords": "Razer Basilisk X HyperSpeed 0083"
  
  },
  "razer-naga-pro": {  
    "id": "razer-naga-pro",
    "label": "雷蛇 Razer Naga Pro 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "008F",
        "wired_pid": ""
      },
      {
        "vid": "1532",
        "pid": "0090",
        "wired_pid": ""
      }
    ],
    "products": [
      "naga pro"
    ],
    "keywords": "Razer Naga Pro 008F 0090"
  
  },
  "razer-orochi-v2": {  
    "id": "razer-orochi-v2",
    "label": "雷蛇 Razer Orochi V2 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "0094",
        "wired_pid": ""
      }
    ],
    "products": [
      "orochi v2"
    ],
    "keywords": "Razer Orochi V2 0094"
  
  },
  "razer-naga-v2-pro": {  
    "id": "razer-naga-v2-pro",
    "label": "雷蛇 Razer Naga V2 Pro 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "00A7",
        "wired_pid": ""
      },
      {
        "vid": "1532",
        "pid": "00A8",
        "wired_pid": ""
      }
    ],
    "products": [
      "naga v2 pro"
    ],
    "keywords": "Razer Naga V2 Pro 00A7 00A8"
  
  },
  "razer-naga-v2-hyperspeed": {  
    "id": "razer-naga-v2-hyperspeed",
    "label": "雷蛇 Razer Naga V2 HyperSpeed 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "00B4",
        "wired_pid": ""
      }
    ],
    "products": [
      "naga v2 hyperspeed"
    ],
    "keywords": "Razer Naga V2 HyperSpeed 00B4"
  
  },
  "razer-basilisk-v3-x-hyperspeed": {  
    "id": "razer-basilisk-v3-x-hyperspeed",
    "label": "雷蛇 Razer Basilisk V3 X HyperSpeed 鼠标",
    "vendor": "雷蛇 Razer",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "00B9",
        "wired_pid": ""
      }
    ],
    "products": [
      "basilisk v3 x"
    ],
    "keywords": "Razer Basilisk V3 X HyperSpeed 00B9"
  
  },
  "valkyrie-vk-m1-pro": {  
    "id": "valkyrie-vk-m1-pro",
    "label": "瓦尔基里 Valkyrie VK M1 PRO / M2 / M3 / M5 PRO 鼠标",
    "vendor": "瓦尔基里 Valkyrie",
    "profile": "valkyrie-vk",
    "known_ids": [
      {
        "vid": "374A",
        "pid": "A301",
        "wired_pid": ""
      }
    ],
    "products": [
      "vk"
    ],
    "keywords": "Valkyrie VK M1 Pro M2 M3 M5 Pro A301"
  
  },
  "valkyrie-vk-m3-basic": {  
    "id": "valkyrie-vk-m3-basic",
    "label": "瓦尔基里 Valkyrie VK M3 Basic / VK M5 鼠标",
    "vendor": "瓦尔基里 Valkyrie",
    "profile": "valkyrie-vk",
    "known_ids": [
      {
        "vid": "374A",
        "pid": "A322",
        "wired_pid": ""
      }
    ],
    "products": [
      "vk"
    ],
    "keywords": "Valkyrie VK M3 Basic M5 A322"
  
  },
  "valkyrie-vk": {  
    "id": "valkyrie-vk",
    "label": "瓦尔基里 Valkyrie VK M1 PRO / M2 / M3 / M5 PRO 鼠标",
    "vendor": "瓦尔基里 Valkyrie",
    "profile": "valkyrie-vk",
    "known_ids": [
      {
        "vid": "374A",
        "pid": "",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Valkyrie 瓦尔基里 VK M1 PRO M2 M3 M5 PRO 鼠标"
  
  },
  "wlmouse-huan": {  
    "id": "wlmouse-huan",
    "label": "万灵竞记 WLmouse Huan 鼠标",
    "vendor": "万灵竞记 WLmouse",
    "profile": "feature-0x83-generic",
    "known_ids": [
      {
        "vid": "36A7",
        "pid": "A863",
        "wired_pid": ""
      },
      {
        "vid": "36A7",
        "pid": "A864",
        "wired_pid": ""
      }
    ],
    "products": [
      "huan"
    ],
    "keywords": "WLmouse Huan A863 A864"
  
  },
  "wlmouse-strider": {  
    "id": "wlmouse-strider",
    "label": "万灵竞记 WLmouse Strider 鼠标",
    "vendor": "万灵竞记 WLmouse",
    "profile": "feature-0x83-generic",
    "known_ids": [
      {
        "vid": "36A7",
        "pid": "A872",
        "wired_pid": ""
      },
      {
        "vid": "36A7",
        "pid": "A873",
        "wired_pid": ""
      }
    ],
    "products": [
      "strider"
    ],
    "keywords": "WLmouse Strider A872 A873"
  
  },
  "wlmouse-ying": {  
    "id": "wlmouse-ying",
    "label": "万灵竞记 WLmouse YING Magnesium 鼠标",
    "vendor": "万灵竞记 WLmouse",
    "profile": "feature-0x83-generic",
    "known_ids": [
      {
        "vid": "36A7",
        "pid": "A874",
        "wired_pid": ""
      },
      {
        "vid": "36A7",
        "pid": "A875",
        "wired_pid": ""
      }
    ],
    "products": [
      "ying"
    ],
    "keywords": "WLmouse YING A874 A875"
  
  },
  "wlmouse-sword-x": {  
    "id": "wlmouse-sword-x",
    "label": "万灵竞记 WLmouse Sword X 鼠标",
    "vendor": "万灵竞记 WLmouse",
    "profile": "feature-0x83-generic",
    "known_ids": [
      {
        "vid": "36A7",
        "pid": "A878",
        "wired_pid": ""
      },
      {
        "vid": "36A7",
        "pid": "A879",
        "wired_pid": ""
      }
    ],
    "products": [
      "sword x"
    ],
    "keywords": "WLmouse Sword X A878 A879"
  
  },
  "wlmouse-1k-receiver": {  
    "id": "wlmouse-1k-receiver",
    "label": "万灵竞记 WLmouse 1K 接收器",
    "vendor": "万灵竞记 WLmouse",
    "profile": "feature-0x83-generic",
    "known_ids": [
      {
        "vid": "36A7",
        "pid": "A882",
        "wired_pid": ""
      }
    ],
    "products": [
      "wlmouse"
    ],
    "keywords": "WLmouse 1K receiver A882"
  
  },
  "feature-0x83-generic": {  
    "id": "feature-0x83-generic",
    "label": "0x83 特征报告通用帧（中颖 / 万灵 / 兰族 / 游狼 / 迈从贴牌）",
    "vendor": "0x83 通用",
    "profile": "feature-0x83-generic",
    "known_ids": [
      {
        "vid": "36A7",
        "pid": "",
        "wired_pid": ""
      },
      {
        "vid": "33E4",
        "pid": "",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "0x83 通用 中颖 万灵 兰族 游狼 迈从 贴牌 鼠标"
  
  },
  "rog-strix-impact-ii-wireless": {  
    "id": "rog-strix-impact-ii-wireless",
    "label": "华硕 ROG Strix Impact II Wireless 鼠标",
    "vendor": "华硕 ROG",
    "profile": "asus-rog-mouse",
    "known_ids": [
      {
        "vid": "0B05",
        "pid": "1949",
        "wired_pid": ""
      }
    ],
    "products": [
      "impact ii"
    ],
    "keywords": "ROG Strix Impact II Wireless 1949"
  
  },
  "asus-rog-mouse": {  
    "id": "asus-rog-mouse",
    "label": "华硕 ROG Keris AimPoint 等直连鼠标",
    "vendor": "华硕 ROG",
    "profile": "asus-rog-mouse",
    "known_ids": [
      {
        "vid": "0B05",
        "pid": "",
        "wired_pid": ""
      },
      {
        "vid": "0B05",
        "pid": "1A66",
        "wired_pid": ""
      },
      {
        "vid": "0B05",
        "pid": "1A68",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "华硕 ROG Keris AimPoint 等直连"
  
  },
  "redragon-k1ng-m999": {  
    "id": "redragon-k1ng-m999",
    "label": "红龙 REDRAGON K1NG M999 键盘",
    "vendor": "Areson / Redragon",
    "profile": "evision-keyboard",
    "known_ids": [
      {
        "vid": "320F",
        "pid": "226F",
        "wired_pid": ""
      }
    ],
    "products": [
      "k1ng",
      "m999"
    ],
    "keywords": "Redragon K1NG M999 226F"
  
  },
  "kzzi-evision": {  
    "id": "kzzi-evision",
    "label": "珂芝 KZZI EVision 键盘（22FB 等）",
    "vendor": "珂芝 KZZI",
    "profile": "evision-keyboard",
    "known_ids": [
      {
        "vid": "320F",
        "pid": "22FB",
        "wired_pid": ""
      }
    ],
    "products": [
      "kzzi"
    ],
    "keywords": "KZZI EVision 320F:22FB 22FE"
  
  },
  "evision-keyboard": {  
    "id": "evision-keyboard",
    "label": "Evision 方案 2.4G 键盘（WOB Rainy75 / Wave75 / 多彩 M618XSD 等）",
    "vendor": "Evision 方案",
    "profile": "evision-keyboard",
    "known_ids": [
      {
        "vid": "320F",
        "pid": "",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Evision WOB Rainy75 Wave75 多彩 M618XSD 键盘"
  
  },
  "atk-phantom-8k-m1": {  
    "id": "atk-phantom-8k-m1",
    "label": "艾泰克 ATK 烈空幻影 PHANTOM 8K / 8K M1 接收器",
    "vendor": "艾泰克 ATK",
    "profile": "atk-vxe-nordic54",
    "known_ids": [
      {
        "vid": "373B",
        "pid": "12F5",
        "wired_pid": ""
      }
    ],
    "products": [
      "phantom"
    ],
    "keywords": "ATK PHANTOM 8K M1 dongle 12F5"
  
  },
  "akko-v9-dash-pro": {  
    "id": "akko-v9-dash-pro",
    "label": "艾酷 Akko V9 Dash Pro 键盘",
    "vendor": "艾酷 Akko",
    "profile": "hecate-g3m",
    "known_ids": [
      {
        "vid": "38EE",
        "pid": "000C",
        "wired_pid": ""
      }
    ],
    "products": [
      "v9 dash",
      "dash pro"
    ],
    "keywords": "Akko V9 Dash Pro 38EE:000C"
  
  },
  "akko-dash-v9-ultra": {  
    "id": "akko-dash-v9-ultra",
    "label": "艾酷 Akko Dash V9 Ultra 键盘",
    "vendor": "艾酷 Akko",
    "profile": "hecate-g3m",
    "known_ids": [
      {
        "vid": "38EE",
        "pid": "000F",
        "wired_pid": ""
      }
    ],
    "products": [
      "v9 ultra",
      "dash v9"
    ],
    "keywords": "Akko Dash V9 Ultra 38EE:000F"
  
  },
  "scyrox-f5f4": {  
    "id": "scyrox-f5f4",
    "label": "赛洛斯 Scyrox 无线 / 有线游戏鼠标（F5F4 / F515）",
    "vendor": "赛洛斯 Scyrox",
    "profile": "scyrox-8k",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F5F4",
        "wired_pid": ""
      }
    ],
    "products": [
      "scyrox"
    ],
    "keywords": "Scyrox F5F4 F515 鼠标"
  
  },
  "scyrox-8k": {  
    "id": "scyrox-8k",
    "label": "赛洛斯 Scyrox 8K 鼠标",
    "vendor": "赛洛斯 Scyrox",
    "profile": "scyrox-8k",
    "known_ids": [
      {
        "vid": "3554",
        "pid": "F517",
        "wired_pid": ""
      },
      {
        "vid": "3554",
        "pid": "F5F7",
        "wired_pid": "F5F6"
      }
    ],
    "products": [],
    "keywords": "Scyrox 8K 接收器 鼠标"
  
  },
  "hyperx-pulsefire-saga-pro": {  
    "id": "hyperx-pulsefire-saga-pro",
    "label": "HyperX Pulsefire Saga Pro 鼠标",
    "vendor": "极度未知 HyperX",
    "profile": "hyperx-pulsefire-haste2",
    "known_ids": [
      {
        "vid": "03F0",
        "pid": "06BF",
        "wired_pid": ""
      }
    ],
    "products": [
      "saga pro"
    ],
    "keywords": "HyperX Pulsefire Saga Pro 06BF"
  
  },
  "delux-m800-mini": {  
    "id": "delux-m800-mini",
    "label": "多彩 DELUX M800 mini 鼠标",
    "vendor": "多彩 DELUX",
    "profile": "delux-inphic-passive",
    "known_ids": [
      {
        "vid": "1D57",
        "pid": "FA2A",
        "wired_pid": ""
      }
    ],
    "products": [
      "m800 mini"
    ],
    "keywords": "Delux M800 mini 1D57:FA2A"
  
  },
  "delux-inphic-passive": {  
    "id": "delux-inphic-passive",
    "label": "多彩 / 英菲克 2.4G 鼠标",
    "vendor": "多彩 / 英菲克",
    "profile": "delux-inphic-passive",
    "known_ids": [
      {
        "vid": "1D57",
        "pid": "FA60",
        "wired_pid": "FA61"
      },
      {
        "vid": "1D57",
        "pid": "FA65",
        "wired_pid": ""
      },
      {
        "vid": "1D57",
        "pid": "212C",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "DELUX Inphic Attack Shark 鼠标 2.4G"
  
  },
  "lingbao-lb-m1pro": {  
    "id": "lingbao-lb-m1pro",
    "label": "凌豹 LEOBOG LB-M1Pro 鼠标",
    "vendor": "凌豹 Lingbao",
    "profile": "lingbao-m1pro",
    "known_ids": [
      {
        "vid": "088D",
        "pid": "052E",
        "wired_pid": ""
      }
    ],
    "products": [
      "m1pro"
    ],
    "keywords": "LEOBOG LB-M1Pro 088D:052E"
  
  },
  "lingbao-m1pro": {  
    "id": "lingbao-m1pro",
    "label": "凌豹 M1 Pro 鼠标",
    "vendor": "凌豹 Lingbao",
    "profile": "lingbao-m1pro",
    "known_ids": [
      {
        "vid": "088D",
        "pid": "052F",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "凌豹 M1 Pro"
  
  },
  "incott-g23-wired": {  
    "id": "incott-g23-wired",
    "label": "因科特 Incott G23 Pro / G24 / Ghero / Zero 有线鼠标",
    "vendor": "因科特 Incott",
    "profile": "incott-g23",
    "known_ids": [
      {
        "vid": "093A",
        "pid": "622C",
        "wired_pid": ""
      }
    ],
    "products": [
      "g23",
      "g24",
      "ghero"
    ],
    "keywords": "Incott G23 G24 Ghero Zero 622C Wraith W1"
  
  },
  "incott-g23": {  
    "id": "incott-g23",
    "label": "因科特 Incott G23 / G24 / Zero 鼠标",
    "vendor": "因科特 Incott",
    "profile": "incott-g23",
    "known_ids": [
      {
        "vid": "093A",
        "pid": "522C",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Incott 因科特 G23 G24 Zero 鼠标"
  
  },
  "ninjutso-sora-v2-wired": {  
    "id": "ninjutso-sora-v2-wired",
    "label": "Ninjutso Sora V2 有线鼠标",
    "vendor": "Ninjutso",
    "profile": "ninjutso-sora-v2",
    "known_ids": [
      {
        "vid": "1915",
        "pid": "AE11",
        "wired_pid": ""
      }
    ],
    "products": [
      "sora v2"
    ],
    "keywords": "Ninjutso Sora V2 AE11"
  
  },
  "ninjutso-sora-v2": {  
    "id": "ninjutso-sora-v2",
    "label": "Ninjutso Sora V2 鼠标",
    "vendor": "Ninjutso",
    "profile": "ninjutso-sora-v2",
    "known_ids": [
      {
        "vid": "1915",
        "pid": "AE1C",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Ninjutso Sora V2 鼠标"
  
  },
  "endgame-op1we": {  
    "id": "endgame-op1we",
    "label": "Endgame Gear OP1we 鼠标",
    "vendor": "Endgame Gear",
    "profile": "endgame-gear",
    "known_ids": [
      {
        "vid": "3367",
        "pid": "1961",
        "wired_pid": ""
      }
    ],
    "products": [
      "op1we"
    ],
    "keywords": "Endgame Gear OP1we 1961"
  
  },
  "endgame-gear": {  
    "id": "endgame-gear",
    "label": "Endgame Gear OP1w / XM2w 4K(v2) 鼠标",
    "vendor": "Endgame Gear",
    "profile": "endgame-gear",
    "known_ids": [
      {
        "vid": "3367",
        "pid": "1970",
        "wired_pid": ""
      },
      {
        "vid": "3367",
        "pid": "1968",
        "wired_pid": ""
      },
      {
        "vid": "3367",
        "pid": "1972",
        "wired_pid": ""
      },
      {
        "vid": "3367",
        "pid": "1982",
        "wired_pid": ""
      },
      {
        "vid": "3367",
        "pid": "1984",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Endgame Gear OP1w XM2w 4K 鼠标"
  
  },
  "vaxee-8k-receiver": {  
    "id": "vaxee-8k-receiver",
    "label": "VAXEE / ZYGEN 8K 接收器（XE V2 / NP-01 Ergo 8K）",
    "vendor": "VAXEE",
    "profile": "vaxee-3057",
    "known_ids": [
      {
        "vid": "3057",
        "pid": "2002",
        "wired_pid": ""
      }
    ],
    "products": [
      "xe v2",
      "np-01"
    ],
    "keywords": "VAXEE ZYGEN 8K 2002 XE V2 NP-01"
  
  },
  "vaxee-3057": {  
    "id": "vaxee-3057",
    "label": "VAXEE / ZYGEN 鼠标",
    "vendor": "VAXEE",
    "profile": "vaxee-3057",
    "known_ids": [
      {
        "vid": "3057",
        "pid": "1001",
        "wired_pid": ""
      },
      {
        "vid": "3057",
        "pid": "1002",
        "wired_pid": ""
      },
      {
        "vid": "3057",
        "pid": "0005",
        "wired_pid": ""
      },
      {
        "vid": "3057",
        "pid": "2001",
        "wired_pid": ""
      },
      {
        "vid": "3057",
        "pid": "1003",
        "wired_pid": ""
      },
      {
        "vid": "3057",
        "pid": "1004",
        "wired_pid": ""
      },
      {
        "vid": "3057",
        "pid": "1005",
        "wired_pid": ""
      },
      {
        "vid": "3057",
        "pid": "1006",
        "wired_pid": ""
      },
      {
        "vid": "3057",
        "pid": "1007",
        "wired_pid": ""
      },
      {
        "vid": "3057",
        "pid": "1008",
        "wired_pid": ""
      },
      {
        "vid": "3057",
        "pid": "1009",
        "wired_pid": ""
      },
      {
        "vid": "3057",
        "pid": "1010",
        "wired_pid": ""
      },
      {
        "vid": "3057",
        "pid": "1011",
        "wired_pid": ""
      },
      {
        "vid": "3057",
        "pid": "1012",
        "wired_pid": ""
      },
      {
        "vid": "3057",
        "pid": "1013",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "VAXEE ZYGEN 无线鼠标"
  
  },
  "aula-kunlun-l5-ultra": {  
    "id": "aula-kunlun-l5-ultra",
    "label": "狼蛛 AULA 昆仑 L5 Ultra 鼠标",
    "vendor": "狼蛛 AULA",
    "profile": "aula-x5",
    "known_ids": [
      {
        "vid": "38A6",
        "pid": "2F1A",
        "wired_pid": ""
      }
    ],
    "products": [
      "l5"
    ],
    "keywords": "AULA 昆仑 L5 Ultra 2F1A"
  
  },
  "aula-x5": {  
    "id": "aula-x5",
    "label": "狼蛛 AULA 昆仑 X5 鼠标",
    "vendor": "狼蛛 AULA",
    "profile": "aula-x5",
    "known_ids": [
      {
        "vid": "38A6",
        "pid": "28F9",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "AULA 狼蛛 昆仑 X5 Kunlun X5 鼠标"
  
  },
  "eweadn-1033-1055": {  
    "id": "eweadn-1033-1055",
    "label": "前行者 EWEADN 无线鼠标（1033 / 1055）",
    "vendor": "前行者 EWEADN",
    "profile": "eweadn-s9pro",
    "known_ids": [
      {
        "vid": "372E",
        "pid": "1033",
        "wired_pid": ""
      },
      {
        "vid": "372E",
        "pid": "1055",
        "wired_pid": ""
      }
    ],
    "products": [
      "eweadn"
    ],
    "keywords": "EWEADN 1033 1055 BY-tech"
  
  },
  "ajazz-ak820-max-plus-wired": {  
    "id": "ajazz-ak820-max-plus-wired",
    "label": "黑爵 AJAZZ AK820 Max Plus / Attack Shark X98 有线键盘",
    "vendor": "黑爵 AJAZZ",
    "profile": "ajazz-ak820-max-plus",
    "known_ids": [
      {
        "vid": "1A2C",
        "pid": "A034",
        "wired_pid": ""
      },
      {
        "vid": "1A2C",
        "pid": "A036",
        "wired_pid": ""
      }
    ],
    "products": [
      "ak820",
      "x98"
    ],
    "keywords": "AJAZZ AK820 Max Plus Attack Shark X98 有线 A034 A036"
  
  },
  "ajazz-ak820-max-plus": {  
    "id": "ajazz-ak820-max-plus",
    "label": "黑爵 AJAZZ AK820 Max Plus / XY 键盘",
    "vendor": "黑爵 AJAZZ",
    "profile": "ajazz-ak820-max-plus",
    "known_ids": [
      {
        "vid": "1A2C",
        "pid": "8FFF",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "AJAZZ 黑爵 AK820 Max Plus XY 键盘"
  
  },
  "fl980-v3": {  
    "id": "fl980-v3",
    "label": "腹灵 FL-ESPORTS FL980 V3 键盘",
    "vendor": "腹灵 FL-ESPORTS",
    "profile": "rongyuan-keyboard",
    "known_ids": [
      {
        "vid": "3151",
        "pid": "4015",
        "wired_pid": ""
      }
    ],
    "products": [
      "fl980"
    ],
    "keywords": "FL980 V3 4015"
  
  },
  "wob-rainy-s1": {  
    "id": "wob-rainy-s1",
    "label": "WOB WOBKEY Rainy S1 无线鼠标",
    "vendor": "WOB",
    "profile": "rongyuan-keyboard",
    "known_ids": [
      {
        "vid": "3151",
        "pid": "5043",
        "wired_pid": ""
      }
    ],
    "products": [
      "rainy s1"
    ],
    "keywords": "WOB Rainy S1 5043"
  
  },
  "rongyuan-keyboard": {  
    "id": "rongyuan-keyboard",
    "label": "容源 Rongyuan 2.4G 键盘接收器",
    "vendor": "容源 Rongyuan",
    "profile": "rongyuan-keyboard",
    "known_ids": [
      {
        "vid": "3151",
        "pid": "4011",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "502B",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "5055",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "2A05",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "2A07",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "4014",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "4017",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "4021",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "4027",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "4038",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "5006",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "5008",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "5037",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "5038",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "503D",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "503F",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "5040",
        "wired_pid": ""
      },
      {
        "vid": "3151",
        "pid": "5042",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Rongyuan 容源 接收器 键盘 2.4G 键盘接收器"
  
  },
  "leobog-hi87-pro": {  
    "id": "leobog-hi87-pro",
    "label": "莱奥伯格 LEOBOG Hi87 Pro / X98 Pro 键盘",
    "vendor": "莱奥伯格 LEOBOG",
    "profile": "vgn-beiying-kb",
    "known_ids": [
      {
        "vid": "258A",
        "pid": "02D7",
        "wired_pid": ""
      }
    ],
    "products": [
      "hi87",
      "x98"
    ],
    "keywords": "LEOBOG Hi87 Pro X98 Pro 02D7"
  
  },
  "vgn-beiying-kb": {  
    "id": "vgn-beiying-kb",
    "label": "VGN 北影 2.4G 键盘",
    "vendor": "VGN",
    "profile": "vgn-beiying-kb",
    "known_ids": [
      {
        "vid": "258A",
        "pid": "024F",
        "wired_pid": ""
      },
      {
        "vid": "258A",
        "pid": "027F",
        "wired_pid": ""
      },
      {
        "vid": "258A",
        "pid": "027B",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "2A01",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "2A02",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "VGN 北影 beiying 键盘 2.4G"
  
  },
  "logitech-g522": {  
    "id": "logitech-g522",
    "label": "罗技 Logitech G522 LIGHTSPEED 耳机",
    "vendor": "罗技 Logitech",
    "profile": "logitech-g325",
    "known_ids": [
      {
        "vid": "046D",
        "pid": "0B18",
        "wired_pid": ""
      }
    ],
    "products": [
      "g522"
    ],
    "keywords": "Logitech G522 LIGHTSPEED 0B18"
  
  },
  "logitech-g325": {  
    "id": "logitech-g325",
    "label": "罗技 Logitech G325 耳机",
    "vendor": "罗技 Logitech",
    "profile": "logitech-g325",
    "known_ids": [
      {
        "vid": "046D",
        "pid": "0B21",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Logitech 罗技 G325 耳机"
  
  },
  "msi-clutch-gm41": {  
    "id": "msi-clutch-gm41",
    "label": "微星 MSI Clutch GM41 Lightweight Wireless 鼠标",
    "vendor": "微星 MSI",
    "profile": "msi-clutch-gm31",
    "known_ids": [
      {
        "vid": "0DB0",
        "pid": "0D4B",
        "wired_pid": ""
      },
      {
        "vid": "0DB0",
        "pid": "0D4C",
        "wired_pid": ""
      }
    ],
    "products": [
      "gm41"
    ],
    "keywords": "MSI Clutch GM41 Lightweight Wireless 0D4B 0D4C"
  
  },
  "hecate-g3m-pro-ultra": {  
    "id": "hecate-g3m-pro-ultra",
    "label": "漫步者 HECATE G3M PRO 升级版 / G3M ULTRA 鼠标",
    "vendor": "漫步者 HECATE",
    "profile": "compx-report8",
    "known_ids": [
      {
        "vid": "35BB",
        "pid": "D3FB",
        "wired_pid": ""
      },
      {
        "vid": "35BB",
        "pid": "D3FC",
        "wired_pid": ""
      }
    ],
    "products": [
      "g3m"
    ],
    "keywords": "HECATE G3M PRO ULTRA D3FB D3FC"
  
  },
  "dareu-a950-wired": {  
    "id": "dareu-a950-wired",
    "label": "达尔优 DAREU A950 有线鼠标",
    "vendor": "达尔优 DAREU",
    "profile": "compx-feature-17b",
    "known_ids": [
      {
        "vid": "260D",
        "pid": "1084",
        "wired_pid": ""
      }
    ],
    "products": [
      "a950"
    ],
    "keywords": "DAREU A950 wired 1084 CompX"
  
  },
  "dareu-a955-wired": {  
    "id": "dareu-a955-wired",
    "label": "达尔优 DAREU A955 有线鼠标",
    "vendor": "达尔优 DAREU",
    "profile": "compx-feature-17b",
    "known_ids": [
      {
        "vid": "260D",
        "pid": "1097",
        "wired_pid": ""
      }
    ],
    "products": [
      "a955"
    ],
    "keywords": "DAREU A955 wired 1097 CompX"
  
  },
  "vgn-f1-fantech-25a7": {  
    "id": "vgn-f1-fantech-25a7",
    "label": "VGN F1 / Fantech Helios Go XD5 无线鼠标（25A7 CompX Feature）",
    "vendor": "VGN / Fantech",
    "profile": "compx-feature-17b",
    "known_ids": [
      {
        "vid": "25A7",
        "pid": "FA7B",
        "wired_pid": ""
      },
      {
        "vid": "25A7",
        "pid": "FA7C",
        "wired_pid": ""
      }
    ],
    "products": [
      "f1",
      "xd5"
    ],
    "keywords": "VGN F1 Fantech Helios Go XD5 FA7B FA7C CompX Feature"
  
  },
  "compx-feature-17b": {  
    "id": "compx-feature-17b",
    "label": "iRocks / DAREU EM901X / Sharkoon 无线鼠标（CompX Feature 17B 变体）",
    "vendor": "CompX 公版",
    "profile": "compx-feature-17b",
    "known_ids": [
      {
        "vid": "14A5",
        "pid": "C009",
        "wired_pid": ""
      },
      {
        "vid": "260D",
        "pid": "1074",
        "wired_pid": ""
      },
      {
        "vid": "260D",
        "pid": "1090",
        "wired_pid": ""
      },
      {
        "vid": "260D",
        "pid": "1125",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "iRocks M31R DAREU EM901X 达尔优 Sharkoon 旋刚 SGM50W 14A5 260D 鼠标"
  
  },
  "rapoo-7b-receiver": {  
    "id": "rapoo-7b-receiver",
    "label": "雷柏 Rapoo 7B 接收器（VT 系列一代）",
    "vendor": "雷柏 Rapoo",
    "profile": "raptoo-7b-passive",
    "known_ids": [
      {
        "vid": "24AE",
        "pid": "1214",
        "wired_pid": ""
      },
      {
        "vid": "24AE",
        "pid": "1601",
        "wired_pid": ""
      }
    ],
    "products": [
      "rapoo",
      "vt"
    ],
    "keywords": "Rapoo 7B 1214 1601"
  
  },
  "raptoo-7b-passive": {  
    "id": "raptoo-7b-passive",
    "label": "雷柏 Rapoo 一代 VT / MT 接收器鼠标",
    "vendor": "雷柏 Rapoo",
    "profile": "raptoo-7b-passive",
    "known_ids": [
      {
        "vid": "24AE",
        "pid": "185A",
        "wired_pid": ""
      },
      {
        "vid": "24AE",
        "pid": "1200",
        "wired_pid": ""
      },
      {
        "vid": "24AE",
        "pid": "1870",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Rapoo 雷柏 VT9 Air MT760 VT9 PRO 鼠标"
  
  },
  "rapoo-vt-receivers": {  
    "id": "rapoo-vt-receivers",
    "label": "雷柏 Rapoo VT 系列无线鼠标（145B / 1466 / 1B0F 等接收器）",
    "vendor": "雷柏 Rapoo",
    "profile": "raptoo-vt-passive",
    "known_ids": [
      {
        "vid": "24AE",
        "pid": "145B",
        "wired_pid": ""
      },
      {
        "vid": "24AE",
        "pid": "1466",
        "wired_pid": ""
      },
      {
        "vid": "24AE",
        "pid": "1B0F",
        "wired_pid": ""
      },
      {
        "vid": "24AE",
        "pid": "1B11",
        "wired_pid": ""
      },
      {
        "vid": "24AE",
        "pid": "1B13",
        "wired_pid": ""
      },
      {
        "vid": "24AE",
        "pid": "465B",
        "wired_pid": ""
      },
      {
        "vid": "24AE",
        "pid": "4666",
        "wired_pid": ""
      }
    ],
    "products": [
      "rapoo",
      "vt"
    ],
    "keywords": "Rapoo VT 145B 1466 1B0F 1B11 1B13 465B 4666"
  
  },
  "raptoo-vt-passive": {  
    "id": "raptoo-vt-passive",
    "label": "雷柏 VT 系列鼠标",
    "vendor": "雷柏 Rapoo",
    "profile": "raptoo-vt-passive",
    "known_ids": [
      {
        "vid": "24AE",
        "pid": "",
        "wired_pid": ""
      },
      {
        "vid": "24AE",
        "pid": "1413",
        "wired_pid": "4613"
      },
      {
        "vid": "24AE",
        "pid": "1464",
        "wired_pid": "4664"
      },
      {
        "vid": "24AE",
        "pid": "1417",
        "wired_pid": ""
      }
    ],
    "products": [],
    "keywords": "Rapoo 雷柏 VT 鼠标 系列鼠标"
  
  },
  "fractal-scape":   {
    "id": "fractal-scape",
    "label": "Fractal Design Scape 耳机",
    "vendor": "Fractal Design",
    "icon": "headset",
    "link": "2.4G",
    "profile": "fractal-scape",
    "known_ids": [
      {
        "vid": "36BC",
        "pid": "0001",
        "wired_pid": ""
      }
    ],
    "products": [
      "scape"
    ],
    "keywords": "Fractal Design Scape 耳机 36BC"
  },
  "waizowl-ogm":   {
    "id": "waizowl-ogm",
    "label": "WAIZOWL OGM 鼠标",
    "vendor": "WAIZOWL",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "waizowl-ogm",
    "known_ids": [
      {
        "vid": "1915",
        "pid": "0723",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "0725",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "0727",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "0728",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "07A0",
        "wired_pid": ""
      }
    ],
    "products": [
      "ogm",
      "waizowl"
    ],
    "keywords": "WAIZOWL OGM PRO V2 8K 0727 0728 07A0 0723 0725 鼠标"
  },
  "raigor-mouse":   {
    "id": "raigor-mouse",
    "label": "Fantech Raigor 鼠标",
    "vendor": "Fantech",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "raigor-mouse",
    "known_ids": [
      {
        "vid": "1EA7",
        "pid": "0066",
        "wired_pid": ""
      },
      {
        "vid": "1EA7",
        "pid": "0064",
        "wired_pid": ""
      },
      {
        "vid": "32C2",
        "pid": "0064",
        "wired_pid": ""
      }
    ],
    "products": [
      "raigor",
      "fantech"
    ],
    "keywords": "Fantech Raigor III 1EA7 0066 0064 32C2 0064 鼠标"
  },
  "havit-houyi-m4prox":   {
    "id": "havit-houyi-m4prox",
    "label": "Havit Houyi M4 Pro X 鼠标",
    "vendor": "Havit",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "havit-dexp-ff0f",
    "known_ids": [
      {
        "vid": "32C2",
        "pid": "0027",
        "wired_pid": ""
      }
    ],
    "products": [
      "havit",
      "houyi"
    ],
    "keywords": "Havit Houyi M4 Pro X 32C2 0027 鼠标"
  },
  "dexp-gs-flare":   {
    "id": "dexp-gs-flare",
    "label": "DEXP GS Flare 鼠标",
    "vendor": "DEXP",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "havit-dexp-ff0f",
    "known_ids": [
      {
        "vid": "32C2",
        "pid": "0027",
        "wired_pid": ""
      }
    ],
    "products": [
      "dexp",
      "flare"
    ],
    "keywords": "DEXP GS Flare 32C2 0027 鼠标"
  },
  "eweadn-x23-pro":   {
    "id": "eweadn-x23-pro",
    "label": "EWEADN X23 Pro 鼠标",
    "vendor": "EWEADN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "elan-000a-passive",
    "known_ids": [
      {
        "vid": "04F3",
        "pid": "026F",
        "wired_pid": ""
      },
      {
        "vid": "04F3",
        "pid": "026E",
        "wired_pid": ""
      }
    ],
    "products": [
      "x23"
    ],
    "keywords": "EWEADN X23 Pro 04F3 026F 026E 鼠标"
  },
  "solakaka-sm809-pro":   {
    "id": "solakaka-sm809-pro",
    "label": "Solakaka SM809 Pro 鼠标",
    "vendor": "Solakaka",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "elan-000a-passive",
    "known_ids": [
      {
        "vid": "04F3",
        "pid": "026F",
        "wired_pid": ""
      },
      {
        "vid": "04F3",
        "pid": "026E",
        "wired_pid": ""
      }
    ],
    "products": [
      "sm809",
      "mmo"
    ],
    "keywords": "Solakaka SM809 Pro 04F3 026F 026E 鼠标"
  },
  "dareu-ek75pro":   {
    "id": "dareu-ek75pro",
    "label": "DAREU EK75 Pro 键盘",
    "vendor": "达尔优 DAREU",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "dareu-togran",
    "known_ids": [
      {
        "vid": "260D",
        "pid": "0042",
        "wired_pid": ""
      },
      {
        "vid": "260D",
        "pid": "0046",
        "wired_pid": ""
      }
    ],
    "products": [
      "ek75"
    ],
    "keywords": "DAREU 达尔优 EK75 Pro 260D 0042 0046 键盘"
  },
  "dareu-a980pro":   {
    "id": "dareu-a980pro",
    "label": "DAREU A980 Pro 鼠标",
    "vendor": "达尔优 DAREU",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "dareu-togran",
    "known_ids": [
      {
        "vid": "260D",
        "pid": "1131",
        "wired_pid": ""
      },
      {
        "vid": "260D",
        "pid": "1148",
        "wired_pid": ""
      }
    ],
    "products": [
      "a980"
    ],
    "keywords": "DAREU 达尔优 A980 Pro 260D 1131 1148 鼠标"
  },
  "keychron-nape":   {
    "id": "keychron-nape",
    "label": "Keychron Nape Pro 轨迹球",
    "vendor": "渴创 Keychron",
    "icon": "mouse",
    "link": "USB",
    "profile": "keychron-nape",
    "known_ids": [
      {
        "vid": "3434",
        "pid": "0440",
        "wired_pid": ""
      }
    ],
    "products": [
      "nape"
    ],
    "keywords": "Keychron Nape Pro 3434 0440 轨迹球"
  },
  "hyperx-cloud2-kingston":   {
    "id": "hyperx-cloud2-kingston",
    "label": "HyperX Cloud II Wireless（Kingston 版）耳机",
    "vendor": "极度未知 HyperX",
    "icon": "headset",
    "link": "2.4G",
    "profile": "hyperx-cloud2-kingston",
    "known_ids": [
      {
        "vid": "0951",
        "pid": "1718",
        "wired_pid": ""
      },
      {
        "vid": "0951",
        "pid": "16EA",
        "wired_pid": ""
      },
      {
        "vid": "0951",
        "pid": "16EB",
        "wired_pid": ""
      }
    ],
    "products": [
      "cloud ii",
      "cloud flight s",
      "hyperx"
    ],
    "keywords": "HyperX Cloud II Wireless 0951 1718 Cloud Flight S 16EA 16EB 耳机"
  },
  "poly-bt600":   {
    "id": "poly-bt600",
    "label": "Poly / Plantronics BT600 耳机",
    "vendor": "Poly",
    "icon": "headset",
    "link": "2.4G",
    "profile": "poly-bt600",
    "known_ids": [
      {
        "vid": "047F",
        "pid": "02EE",
        "wired_pid": ""
      },
      {
        "vid": "047F",
        "pid": "02F7",
        "wired_pid": ""
      },
      {
        "vid": "047F",
        "pid": "02E6",
        "wired_pid": ""
      }
    ],
    "products": [
      "poly",
      "plantronics",
      "voyager"
    ],
    "keywords": "Poly Plantronics BT600 Voyager 8200 UC 047F 02EE 02F7 耳机"
  },
  "xiaomi-mouse2":   {
    "id": "xiaomi-mouse2",
    "label": "小米 Xiaomi Gaming Mouse 2 鼠标",
    "vendor": "小米 Xiaomi",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "xiaomi-mouse2",
    "known_ids": [
      {
        "vid": "2717",
        "pid": "5111",
        "wired_pid": ""
      },
      {
        "vid": "2717",
        "pid": "5110",
        "wired_pid": ""
      }
    ],
    "products": [
      "xiaomi",
      "gaming mouse 2"
    ],
    "keywords": "Xiaomi 小米 Gaming Mouse 2 游戏鼠标 2717 5111 5110"
  },
  "royal-kludge-mg6pro":   {
    "id": "royal-kludge-mg6pro",
    "label": "Royal Kludge MG6 Pro 鼠标",
    "vendor": "Royal Kludge",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "royal-kludge-mg6pro",
    "known_ids": [
      {
        "vid": "2E3C",
        "pid": "00A6",
        "wired_pid": ""
      },
      {
        "vid": "2E3C",
        "pid": "00A5",
        "wired_pid": ""
      },
      {
        "vid": "2E3C",
        "pid": "00E6",
        "wired_pid": ""
      },
      {
        "vid": "2E3C",
        "pid": "00E5",
        "wired_pid": ""
      }
    ],
    "products": [
      "mg6",
      "royal kludge",
      "rk"
    ],
    "keywords": "Royal Kludge RK MG6 Pro 2E3C 00A6 00A5 00E6 00E5 鼠标"
  },
  "niceboy-zircon-660":   {
    "id": "niceboy-zircon-660",
    "label": "Genesis Zircon 660 鼠标",
    "vendor": "Genesis",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "niceboy-zircon",
    "known_ids": [
      {
        "vid": "331A",
        "pid": "502D",
        "wired_pid": ""
      }
    ],
    "products": [
      "zircon",
      "genesis",
      "niceboy"
    ],
    "keywords": "Genesis Zircon 660 Niceboy 331A 502D 鼠标"
  },
  "ajazz-aj159p":   {
    "id": "ajazz-aj159p",
    "label": "AJAZZ AJ159P 鼠标",
    "vendor": "AJAZZ",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "ajazz-5c2f",
    "known_ids": [
      {
        "vid": "249A",
        "pid": "5C2F",
        "wired_pid": ""
      }
    ],
    "products": [
      "aj159",
      "ajazz"
    ],
    "keywords": "AJAZZ AJ159P AJ179 Meetion 249A 5C2F 鼠标"
  },
  "red-square-airox-se":   {
    "id": "red-square-airox-se",
    "label": "Red Square Airox SE 鼠标",
    "vendor": "Red Square",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "ajazz-5c2f",
    "known_ids": [
      {
        "vid": "249A",
        "pid": "5C2F",
        "wired_pid": ""
      }
    ],
    "products": [
      "airox",
      "g300"
    ],
    "keywords": "Red Square Airox SE G300 Meetion 249A 5C2F 鼠标"
  },
  "hyperx-pulsefire-haste-wireless":   {
    "id": "hyperx-pulsefire-haste-wireless",
    "label": "HyperX Pulsefire Haste Wireless 鼠标",
    "vendor": "极度未知 HyperX",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "hyperx-pulsefire-wireless",
    "known_ids": [
      {
        "vid": "03F0",
        "pid": "028E",
        "wired_pid": ""
      },
      {
        "vid": "03F0",
        "pid": "048E",
        "wired_pid": ""
      }
    ],
    "products": [
      "pulsefire haste"
    ],
    "keywords": "HyperX Pulsefire Haste Wireless 03F0 028E 048E 鼠标"
  },
  "hyperx-pulsefire-dart":   {
    "id": "hyperx-pulsefire-dart",
    "label": "HyperX Pulsefire Dart 鼠标",
    "vendor": "极度未知 HyperX",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "hyperx-pulsefire-wireless",
    "known_ids": [
      {
        "vid": "0951",
        "pid": "16E1",
        "wired_pid": ""
      }
    ],
    "products": [
      "pulsefire dart"
    ],
    "keywords": "HyperX Pulsefire Dart 0951 16E1 鼠标"
  },
  "astro-a30":   {
    "id": "astro-a30",
    "label": "ASTRO A30 LIGHTSPEED 耳机",
    "vendor": "ASTRO",
    "icon": "headset",
    "link": "2.4G",
    "profile": "astro-a30-f2",
    "known_ids": [
      {
        "vid": "9886",
        "pid": "0062",
        "wired_pid": ""
      }
    ],
    "products": [
      "a30",
      "astro"
    ],
    "keywords": "ASTRO A30 LIGHTSPEED 9886 0062 耳机"
  },
  "razer-nari-essential":   {
    "id": "razer-nari-essential",
    "label": "Razer Nari Essential 耳机",
    "vendor": "雷蛇 Razer",
    "icon": "headset",
    "link": "2.4G",
    "profile": "razer-avnera-headset",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "051E",
        "wired_pid": ""
      }
    ],
    "products": [
      "nari"
    ],
    "keywords": "Razer 雷蛇 Nari Essential 1532 051E 耳机"
  },
  "razer-barracuda-x-2021":   {
    "id": "razer-barracuda-x-2021",
    "label": "Razer Barracuda X (2021) 耳机",
    "vendor": "雷蛇 Razer",
    "icon": "headset",
    "link": "2.4G",
    "profile": "razer-avnera-headset",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "0536",
        "wired_pid": ""
      }
    ],
    "products": [
      "barracuda x"
    ],
    "keywords": "Razer 雷蛇 Barracuda X 2021 1532 0536 耳机"
  },
  "razer-barracuda-2-4":   {
    "id": "razer-barracuda-2-4",
    "label": "Razer Barracuda 2.4 耳机",
    "vendor": "雷蛇 Razer",
    "icon": "headset",
    "link": "2.4G",
    "profile": "razer-barracuda-2-4",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "053C",
        "wired_pid": ""
      }
    ],
    "products": [
      "barracuda"
    ],
    "keywords": "Razer 雷蛇 Barracuda 2.4 1532 053C 耳机"
  },
  "razer-kraken-v4":   {
    "id": "razer-kraken-v4",
    "label": "Razer Kraken V4 / Kraken V4 Pro 耳机",
    "vendor": "雷蛇 Razer",
    "icon": "headset",
    "link": "2.4G",
    "profile": "razer-kraken-v4",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "056B",
        "wired_pid": ""
      },
      {
        "vid": "1532",
        "pid": "056C",
        "wired_pid": ""
      }
    ],
    "products": [
      "kraken v4"
    ],
    "keywords": "Razer 雷蛇 Kraken V4 Pro 1532 056B 056C 耳机"
  },
  "rog-strix-go-wired":   {
    "id": "rog-strix-go-wired",
    "label": "ASUS ROG Strix Go 2.4 (USB) 耳机",
    "vendor": "华硕 ASUS",
    "icon": "headset",
    "link": "USB",
    "profile": "rog-strix-go-wired",
    "known_ids": [
      {
        "vid": "0B05",
        "pid": "18D7",
        "wired_pid": ""
      }
    ],
    "products": [
      "strix go"
    ],
    "keywords": "ASUS 华硕 ROG Strix Go 2.4 USB 0B05 18D7 耳机"
  },
  "razer-lancehead-wireless":   {
    "id": "razer-lancehead-wireless",
    "label": "Razer Lancehead Wireless 鼠标",
    "vendor": "雷蛇 Razer",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "006F",
        "wired_pid": ""
      },
      {
        "vid": "1532",
        "pid": "0070",
        "wired_pid": ""
      }
    ],
    "products": [
      "lancehead"
    ],
    "keywords": "Razer 雷蛇 Lancehead Wireless 006F 0070 鼠标"
  },
  "razer-mamba-wireless":   {
    "id": "razer-mamba-wireless",
    "label": "Razer Mamba Wireless 鼠标",
    "vendor": "雷蛇 Razer",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "razer-90b-feature",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "0072",
        "wired_pid": ""
      },
      {
        "vid": "1532",
        "pid": "0073",
        "wired_pid": ""
      }
    ],
    "products": [
      "mamba"
    ],
    "keywords": "Razer 雷蛇 Mamba Wireless 0072 0073 鼠标"
  },
  "roccat-kone-pro-air":   {
    "id": "roccat-kone-pro-air",
    "label": "ROCCAT Kone Pro Air 鼠标",
    "vendor": "ROCCAT 冰豹",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "roccat-kone-pro-air",
    "known_ids": [
      {
        "vid": "1E7D",
        "pid": "2C8E",
        "wired_pid": ""
      },
      {
        "vid": "1E7D",
        "pid": "2C92",
        "wired_pid": ""
      }
    ],
    "products": [
      "kone pro"
    ],
    "keywords": "ROCCAT 冰豹 Kone Pro Air 1E7D 2C8E 2C92 鼠标"
  },
  "roccat-kone-xp-air":   {
    "id": "roccat-kone-xp-air",
    "label": "ROCCAT Kone XP Air 鼠标",
    "vendor": "ROCCAT 冰豹",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "roccat-kone-xp-air",
    "known_ids": [
      {
        "vid": "1E7D",
        "pid": "2CB2",
        "wired_pid": ""
      },
      {
        "vid": "1E7D",
        "pid": "2CB6",
        "wired_pid": ""
      }
    ],
    "products": [
      "kone xp"
    ],
    "keywords": "ROCCAT 冰豹 Kone XP Air 1E7D 2CB2 2CB6 鼠标"
  },
  "roccat-syn-max-air":   {
    "id": "roccat-syn-max-air",
    "label": "ROCCAT Syn Max Air 耳机",
    "vendor": "ROCCAT 冰豹",
    "icon": "headset",
    "link": "2.4G",
    "profile": "roccat-syn-max-air",
    "known_ids": [
      {
        "vid": "1E7D",
        "pid": "3A3F",
        "wired_pid": ""
      }
    ],
    "products": [
      "syn max"
    ],
    "keywords": "ROCCAT 冰豹 Syn Max Air 1E7D 3A3F 耳机"
  },
  "razer-barracuda-x-2022-ys":   {
    "id": "razer-barracuda-x-2022-ys",
    "label": "Razer Barracuda X (2022) 耳机",
    "vendor": "雷蛇 Razer",
    "icon": "headset",
    "link": "2.4G",
    "profile": "razer-barracuda-x-2022-ys",
    "known_ids": [
      {
        "vid": "1532",
        "pid": "054E",
        "wired_pid": ""
      },
      {
        "vid": "1532",
        "pid": "0550",
        "wired_pid": ""
      }
    ],
    "products": [
      "barracuda x"
    ],
    "keywords": "Razer 雷蛇 Barracuda X 2022 1532 054E 0550 耳机"
  },
  "jbl-quantum-650":   {
    "id": "jbl-quantum-650",
    "label": "JBL Quantum 650 Wireless 耳机",
    "vendor": "JBL",
    "icon": "headset",
    "link": "2.4G",
    "profile": "jbl-quantum-hidv3",
    "known_ids": [
      {
        "vid": "0ECB",
        "pid": "2125",
        "wired_pid": ""
      },
      {
        "vid": "0ECB",
        "pid": "2126",
        "wired_pid": ""
      }
    ],
    "products": [
      "quantum 650"
    ],
    "keywords": "JBL Quantum 650 Wireless 0ECB 2125 2126 耳机"
  },
  "ninjutso-ten":   {
    "id": "ninjutso-ten",
    "label": "Ninjutso Ten / Ten Air 鼠标",
    "vendor": "Ninjutso",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "ninjutso-ten-sora3",
    "known_ids": [
      {
        "vid": "093A",
        "pid": "EB01",
        "wired_pid": ""
      },
      {
        "vid": "093A",
        "pid": "E020",
        "wired_pid": ""
      }
    ],
    "products": [
      "ten"
    ],
    "keywords": "Ninjutso Ten Ten Air 093A EB01 E020 鼠标"
  },
  "ninjutso-sora-v3":   {
    "id": "ninjutso-sora-v3",
    "label": "Ninjutso Sora V3 鼠标",
    "vendor": "Ninjutso",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "ninjutso-ten-sora3",
    "known_ids": [
      {
        "vid": "093A",
        "pid": "EB02",
        "wired_pid": ""
      },
      {
        "vid": "093A",
        "pid": "E010",
        "wired_pid": ""
      }
    ],
    "products": [
      "sora v3"
    ],
    "keywords": "Ninjutso Sora V3 093A EB02 E010 鼠标"
  },
  "sprime-pm1":   {
    "id": "sprime-pm1",
    "label": "Sprime PM1 鼠标",
    "vendor": "Sprime",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "sprime-pm1",
    "known_ids": [
      {
        "vid": "1915",
        "pid": "AC1C",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "AD8C",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "AC11",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "AC12",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "AC13",
        "wired_pid": ""
      }
    ],
    "products": [
      "pm1"
    ],
    "keywords": "Sprime PM1 1915 AC1C AD8C AC11 AC12 AC13 鼠标"
  },
  "pulsar-x2-v3":   {
    "id": "pulsar-x2-v3",
    "label": "Pulsar X2 V3 鼠标",
    "vendor": "派世 Pulsar",
    "icon": "mouse",
    "link": "USB",
    "profile": "pulsar-fusion2",
    "known_ids": [
      {
        "vid": "3710",
        "pid": "3402",
        "wired_pid": ""
      }
    ],
    "products": [
      "x2 v3"
    ],
    "keywords": "Pulsar 派世 X2 V3 3710 3402 鼠标"
  },
  "pulsar-x2-v3-es":   {
    "id": "pulsar-x2-v3-es",
    "label": "Pulsar X2 V3 eS 鼠标",
    "vendor": "派世 Pulsar",
    "icon": "mouse",
    "link": "USB",
    "profile": "pulsar-fusion2",
    "known_ids": [
      {
        "vid": "3710",
        "pid": "3406",
        "wired_pid": ""
      }
    ],
    "products": [
      "x2 v3 es"
    ],
    "keywords": "Pulsar 派世 X2 V3 eS 3710 3406 鼠标"
  },
  "pulsar-8k-dongle":   {
    "id": "pulsar-8k-dongle",
    "label": "Pulsar 8K 接收器（X2 V3 等）",
    "vendor": "派世 Pulsar",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "pulsar-fusion2",
    "known_ids": [
      {
        "vid": "3710",
        "pid": "5403",
        "wired_pid": ""
      }
    ],
    "products": [
      "dongle",
      "x2 v3"
    ],
    "keywords": "Pulsar 派世 X2 V3 8K 接收器 3710 5403 鼠标"
  },
  "pulsar-feinmann-fo1":   {
    "id": "pulsar-feinmann-fo1",
    "label": "Pulsar Feinmann FO1 鼠标",
    "vendor": "派世 Pulsar",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "pulsar-fusion2",
    "known_ids": [
      {
        "vid": "3710",
        "pid": "5404",
        "wired_pid": ""
      }
    ],
    "products": [
      "feinmann"
    ],
    "keywords": "Pulsar 派世 Feinmann FO1 3710 5404 鼠标"
  },
  "pulsar-1k-dongle":   {
    "id": "pulsar-1k-dongle",
    "label": "Pulsar 1K 接收器",
    "vendor": "派世 Pulsar",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "pulsar-fusion2",
    "known_ids": [
      {
        "vid": "3710",
        "pid": "5402",
        "wired_pid": ""
      }
    ],
    "products": [
      "dongle"
    ],
    "keywords": "Pulsar 派世 1K 接收器 3710 5402 鼠标"
  },
  "pulsar-pro-dongle":   {
    "id": "pulsar-pro-dongle",
    "label": "Pulsar PRO Dongle",
    "vendor": "派世 Pulsar",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "pulsar-b4",
    "known_ids": [
      {
        "vid": "3710",
        "pid": "5405",
        "wired_pid": ""
      }
    ],
    "products": [
      "dongle",
      "pro"
    ],
    "keywords": "Pulsar 派世 PRO Dongle 3710 5405 鼠标"
  },
  "pulsar-zywoo":   {
    "id": "pulsar-zywoo",
    "label": "Pulsar ZYWOO The Chosen X 鼠标",
    "vendor": "派世 Pulsar",
    "icon": "mouse",
    "link": "USB",
    "profile": "pulsar-b4",
    "known_ids": [
      {
        "vid": "3710",
        "pid": "7401",
        "wired_pid": ""
      }
    ],
    "products": [
      "zywoo"
    ],
    "keywords": "Pulsar 派世 ZYWOO The Chosen X 3710 7401 鼠标"
  },
  "scyrox-v12l":   {
    "id": "scyrox-v12l",
    "label": "Scyrox V12L 鼠标",
    "vendor": "赛洛斯 Scyrox",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "scyrox-v12l-v8s",
    "known_ids": [
      {
        "vid": "395A",
        "pid": "0004",
        "wired_pid": ""
      }
    ],
    "products": [
      "v12l"
    ],
    "keywords": "Scyrox 赛洛斯 V12L 395A 0004 鼠标"
  },
  "scyrox-v8s":   {
    "id": "scyrox-v8s",
    "label": "Scyrox V8s 鼠标",
    "vendor": "赛洛斯 Scyrox",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "scyrox-v12l-v8s",
    "known_ids": [
      {
        "vid": "395A",
        "pid": "000E",
        "wired_pid": ""
      }
    ],
    "products": [
      "v8s"
    ],
    "keywords": "Scyrox 赛洛斯 V8s 395A 000E 鼠标"
  },
  "8bitdo-retro87":   {
    "id": "8bitdo-retro87",
    "label": "八位堂 8BitDo Retro 87 键盘",
    "vendor": "八位堂 8BitDo",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "8bitdo-retro87",
    "known_ids": [
      {
        "vid": "2DC8",
        "pid": "202E",
        "wired_pid": ""
      },
      {
        "vid": "2DC8",
        "pid": "2028",
        "wired_pid": ""
      }
    ],
    "products": [
      "retro 87"
    ],
    "keywords": "8BitDo Retro 87 Keyboard 2DC8 202E 2028 键盘"
  },
  "gamesir-novapro":   {
    "id": "gamesir-novapro",
    "label": "GameSir NovaPro 手柄",
    "vendor": "盖世小鸡 GameSir",
    "icon": "gamepad",
    "link": "USB",
    "profile": "gamesir-sapjoy",
    "known_ids": [
      {
        "vid": "3537",
        "pid": "100E",
        "wired_pid": ""
      }
    ],
    "products": [
      "novapro",
      "gamesir"
    ],
    "keywords": "GameSir 盖世小鸡 NovaPro 3537 100E 手柄"
  },
  "gamesir-super-nova":   {
    "id": "gamesir-super-nova",
    "label": "GameSir Super Nova / NovaPro 手柄",
    "vendor": "盖世小鸡 GameSir",
    "icon": "gamepad",
    "link": "2.4G",
    "profile": "gamesir-sapjoy",
    "known_ids": [
      {
        "vid": "3537",
        "pid": "103E",
        "wired_pid": ""
      }
    ],
    "products": [
      "super nova",
      "novapro",
      "gamesir"
    ],
    "keywords": "GameSir 盖世小鸡 Super Nova Tarantula Pro 3537 103E 手柄"
  },
  "gamesir-tarantula-pro":   {
    "id": "gamesir-tarantula-pro",
    "label": "GameSir Tarantula Pro 手柄",
    "vendor": "盖世小鸡 GameSir",
    "icon": "gamepad",
    "link": "2.4G",
    "profile": "gamesir-sapjoy",
    "known_ids": [
      {
        "vid": "3537",
        "pid": "1050",
        "wired_pid": ""
      }
    ],
    "products": [
      "tarantula",
      "gamesir"
    ],
    "keywords": "GameSir 盖世小鸡 Tarantula Pro 3537 1050 手柄"
  },
  "eweadn-a5pro":   {
    "id": "eweadn-a5pro",
    "label": "EWEADN A5 Pro 鼠标",
    "vendor": "EWEADN",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "eweadn-a5pro",
    "known_ids": [
      {
        "vid": "258A",
        "pid": "0138",
        "wired_pid": ""
      },
      {
        "vid": "258A",
        "pid": "0136",
        "wired_pid": ""
      }
    ],
    "products": [
      "a5 pro",
      "a5pro"
    ],
    "keywords": "EWEADN A5 Pro 258A 0136 0138 鼠标"
  },
  "asus-tuf-h3":   {
    "id": "asus-tuf-h3",
    "label": "ASUS TUF Gaming H3 Wireless 耳机",
    "vendor": "华硕 ASUS",
    "icon": "headset",
    "link": "2.4G",
    "profile": "asus-tuf-h3",
    "known_ids": [
      {
        "vid": "0B05",
        "pid": "1963",
        "wired_pid": ""
      }
    ],
    "products": [
      "tuf gaming h3",
      "tuf h3"
    ],
    "keywords": "ASUS 华硕 TUF Gaming H3 Wireless 0B05 1963 耳机"
  },
  "maono-pd200w":   {
    "id": "maono-pd200w",
    "label": "MAONO PD200W 无线麦克风",
    "vendor": "MAONO",
    "icon": "headset",
    "link": "2.4G",
    "profile": "maono-microphone",
    "known_ids": [
      {
        "vid": "352F",
        "pid": "040E",
        "wired_pid": ""
      }
    ],
    "products": [
      "pd200w",
      "maono"
    ],
    "keywords": "MAONO PD200W 352F 040E 麦克风"
  },
  "maono-dgm20w":   {
    "id": "maono-dgm20w",
    "label": "MAONO DGM20W 无线麦克风",
    "vendor": "MAONO",
    "icon": "headset",
    "link": "2.4G",
    "profile": "maono-microphone",
    "known_ids": [
      {
        "vid": "352F",
        "pid": "041A",
        "wired_pid": ""
      }
    ],
    "products": [
      "dgm20w",
      "maono"
    ],
    "keywords": "MAONO DGM20W 352F 041A 麦克风"
  },
  "keychron-k5max":   {
    "id": "keychron-k5max",
    "label": "Keychron K5 Max 键盘",
    "vendor": "渴创 Keychron",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "keychron-k5max",
    "known_ids": [
      {
        "vid": "3434",
        "pid": "0A50",
        "wired_pid": ""
      }
    ],
    "products": [
      "k5 max",
      "keychron"
    ],
    "keywords": "Keychron K5 Max 3434 0A50 键盘"
  },
  "keychron-k10he":   {
    "id": "keychron-k10he",
    "label": "Keychron K10 HE ANSI 键盘",
    "vendor": "渴创 Keychron",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "keychron-k10he",
    "known_ids": [
      {
        "vid": "3434",
        "pid": "0EA0",
        "wired_pid": ""
      }
    ],
    "products": [
      "k10 he",
      "keychron"
    ],
    "keywords": "Keychron K10 HE ANSI 3434 0EA0 键盘"
  },
  "rapoo-v700diy":   {
    "id": "rapoo-v700diy",
    "label": "雷柏 Rapoo V700DIY 键盘",
    "vendor": "雷柏 Rapoo",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "rapoo-v700diy-passive",
    "known_ids": [
      {
        "vid": "24AE",
        "pid": "4824",
        "wired_pid": ""
      }
    ],
    "products": [
      "v700",
      "rapoo"
    ],
    "keywords": "Rapoo 雷柏 V700DIY 24AE 4824 键盘"
  },
  "dareu-eh925":   {
    "id": "dareu-eh925",
    "label": "DAREU EH925 耳机",
    "vendor": "达尔优 DAREU",
    "icon": "headset",
    "link": "2.4G",
    "profile": "dareu-eh925-passive",
    "known_ids": [
      {
        "vid": "260D",
        "pid": "2033",
        "wired_pid": ""
      }
    ],
    "products": [
      "eh925",
      "dareu"
    ],
    "keywords": "DAREU 达尔优 EH925 260D 2033 耳机"
  },
  "vgn-siren-v2":   {
    "id": "vgn-siren-v2",
    "label": "VGN Siren V2 耳机",
    "vendor": "VGN",
    "icon": "headset",
    "link": "2.4G",
    "profile": "vgn-siren-v2",
    "known_ids": [
      {
        "vid": "391D",
        "pid": "0003",
        "wired_pid": ""
      },
      {
        "vid": "391D",
        "pid": "0010",
        "wired_pid": ""
      }
    ],
    "products": [
      "siren v2"
    ],
    "keywords": "VGN Siren V2 391D 0003 0010 耳机"
  },
  "valkyrie-vk-m3-lite-wired":   {
    "id": "valkyrie-vk-m3-lite-wired",
    "label": "Valkyrie VK M3 Lite 鼠标（有线）",
    "vendor": "Valkyrie",
    "icon": "mouse",
    "link": "USB",
    "profile": "valkyrie-vk-m3-lite-wired",
    "known_ids": [
      {
        "vid": "249A",
        "pid": "5C2E",
        "wired_pid": ""
      }
    ],
    "products": [
      "vk m3",
      "valkyrie"
    ],
    "keywords": "Valkyrie VK M3 Lite 249A 5C2E 鼠标"
  },
  "keychron-q6-ultra-8k":   {
    "id": "keychron-q6-ultra-8k",
    "label": "Keychron Q6 Ultra 8K 键盘",
    "vendor": "渴创 Keychron",
    "icon": "keyboard",
    "link": "2.4G",
    "profile": "keychron-nape",
    "known_ids": [
      {
        "vid": "3434",
        "pid": "1260",
        "wired_pid": ""
      }
    ],
    "products": [
      "q6 ultra"
    ],
    "keywords": "Keychron Q6 Ultra 8K 3434 1260 键盘"
  },
  "togar-t9":   {
    "id": "togar-t9",
    "label": "TOGAR T9 键盘",
    "vendor": "TOGAR",
    "icon": "keyboard",
    "link": "USB",
    "profile": "bytech-wired",
    "known_ids": [
      {
        "vid": "258A",
        "pid": "00FD",
        "wired_pid": ""
      }
    ],
    "products": [
      "togar"
    ],
    "keywords": "TOGAR T9 258A 00FD 键盘"
  },
  "orbital-pathfinder":   {
    "id": "orbital-pathfinder",
    "label": "Orbital Pathfinder V1 鼠标",
    "vendor": "Orbital",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "orbital-pathfinder",
    "known_ids": [
      {
        "vid": "1915",
        "pid": "0746",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "0747",
        "wired_pid": ""
      }
    ],
    "products": [
      "pathfinder",
      "orbital"
    ],
    "keywords": "Orbital Pathfinder V1 1915 0746 0747 鼠标"
  },
  "rawm-mouse":   {
    "id": "rawm-mouse",
    "label": "RAWM HS 接收器鼠标",
    "vendor": "RAWM",
    "icon": "mouse",
    "link": "2.4G",
    "profile": "rawm-mouse",
    "known_ids": [
      {
        "vid": "1915",
        "pid": "2346",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "232A",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "232B",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "2335",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "2336",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "233B",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "233C",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "2347",
        "wired_pid": ""
      },
      {
        "vid": "1915",
        "pid": "234B",
        "wired_pid": ""
      }
    ],
    "products": [
      "rawm",
      "hs receiver"
    ],
    "keywords": "RAWM HS Receiver 1915 2346 232A 232B 2335 2336 233B 233C 2347 234B 鼠标"
  },
  "turtle-beach-stealth-pro":   {
    "id": "turtle-beach-stealth-pro",
    "label": "Turtle Beach Stealth Pro 耳机",
    "vendor": "Turtle Beach",
    "icon": "headset",
    "link": "2.4G",
    "profile": "turtle-beach-stealth-pro",
    "known_ids": [
      {
        "vid": "10F5",
        "pid": "229B",
        "wired_pid": ""
      },
      {
        "vid": "10F5",
        "pid": "229E",
        "wired_pid": ""
      }
    ],
    "products": [
      "stealth pro"
    ],
    "keywords": "Turtle Beach Stealth Pro 10F5 229B 229E 耳机"
  }
}"#;

fn guess_icon(label: &str) -> String {
    let low = label.to_lowercase();
    if low.contains("键盘") || low.contains("keyboard") {
        "keyboard".to_string()
    } else if low.contains("耳塞") || low.contains("earbuds") {
        "earbuds".to_string()
    } else if low.contains("耳机") || low.contains("headset") || low.contains("audio") {
        "headset".to_string()
    } else if low.contains("手柄") || low.contains("gamepad") {
        "gamepad".to_string()
    } else {
        "mouse".to_string()
    }
}

fn default_link(label: &str) -> String {
    if label.contains("蓝牙") {
        "蓝牙".to_string()
    } else {
        "2.4G".to_string()
    }
}

fn normalize_id(id: &str) -> String {
    id.trim().to_uppercase()
}

fn normalize_model(mut model: Model) -> Option<Model> {
    model.id = model.id.trim().to_string();
    model.label = model.label.trim().to_string();
    model.profile = model.profile.trim().to_lowercase();
    if model.id.is_empty() || model.label.is_empty() || model.profile.is_empty() {
        return None;
    }
    for known in &mut model.known_ids {
        known.vid = normalize_id(&known.vid);
        known.pid = normalize_id(&known.pid);
        known.wired_pid = normalize_id(&known.wired_pid);
    }
    model.known_ids.retain(|known| !known.vid.is_empty());
    if model.icon.is_empty() {
        model.icon = guess_icon(&model.label);
    }
    if model.link.is_empty() {
        model.link = default_link(&model.label);
    }
    model.products = model
        .products
        .into_iter()
        .map(|value| value.trim().to_lowercase())
        .filter(|value| !value.is_empty())
        .collect();
    Some(model)
}

fn synthetic(profile: &Profile) -> Model {
    Model {
        id: profile.id.clone(),
        label: profile.label.clone(),
        vendor: profile.vendor.clone(),
        icon: guess_icon(&profile.label),
        link: default_link(&profile.label),
        profile: profile.id.clone(),
        known_ids: profile.known_ids.clone(),
        model_code: profile.model_code,
        products: Vec::new(),
        keywords: profile.keywords.clone(),
    }
}

/// 载入显式型号 + 协议表里没有显式条目的自动型号。
pub fn load(profiles: &HashMap<String, Profile>) -> HashMap<String, Model> {
    let mut models = HashMap::new();
    let mut explicit: HashMap<String, Model> = HashMap::new();
    for text in [MODELS_JSON, COMMUNITY_MODELS_JSON] {
        if let Ok(map) = serde_json::from_str::<HashMap<String, Model>>(text) {
            explicit.extend(map);
        }
    }
    let mut covered: HashSet<String> = HashSet::new();
    for (id, model) in explicit {
        let mut model = model;
        model.id = id;
        if let Some(model) = normalize_model(model) {
            covered.insert(model.profile.clone());
            models.insert(model.id.clone(), model);
        }
    }
    for profile in profiles.values() {
        if covered.contains(&profile.id) {
            continue;
        }
        let model = synthetic(profile);
        models.entry(model.id.clone()).or_insert(model);
    }
    models
}

fn candidate_pids(pid: &str, wired_pid: &str) -> Vec<String> {
    let mut pids = Vec::new();
    for value in [pid, wired_pid] {
        let value = value.trim().to_uppercase();
        if !value.is_empty() && !pids.contains(&value) {
            pids.push(value);
        }
    }
    pids
}

/// 同 VID/PID 的型号候选；精确 PID 优先，没有精确命中时退回同 VID 的通配型号。
pub fn for_ids<'a>(
    vid: &str,
    pid: &str,
    wired_pid: &str,
    table: &'a HashMap<String, Model>,
) -> Vec<&'a Model> {
    let vid = vid.trim().to_uppercase();
    if vid.is_empty() {
        return Vec::new();
    }
    let pids = candidate_pids(pid, wired_pid);
    let mut exact: Vec<&Model> = table
        .values()
        .filter(|model| {
            model.known_ids.iter().any(|known| {
                known.vid == vid
                    && ((!known.pid.is_empty() && pids.contains(&known.pid))
                        || (!known.wired_pid.is_empty() && pids.contains(&known.wired_pid)))
            })
        })
        .collect();
    if exact.is_empty() {
        exact = table
            .values()
            .filter(|model| {
                model
                    .known_ids
                    .iter()
                    .any(|known| known.vid == vid && known.pid.is_empty())
            })
            .collect();
    }
    exact.sort_by(|a, b| a.id.cmp(&b.id));
    exact
}

/// 识别优先级：型号码 > 产品名 > 唯一候选；多个候选留给添加窗。
pub fn pick<'a>(
    vid: &str,
    pid: &str,
    wired_pid: &str,
    model_code: Option<u16>,
    product: &str,
    table: &'a HashMap<String, Model>,
) -> ModelPick<'a> {
    let candidates = for_ids(vid, pid, wired_pid, table);
    if candidates.is_empty() {
        return ModelPick {
            candidates,
            selected: None,
        };
    }
    if let Some(code) = model_code {
        let by_code: Vec<&Model> = candidates
            .iter()
            .copied()
            .filter(|model| model.model_code == Some(code))
            .collect();
        if by_code.len() == 1 {
            return ModelPick {
                selected: by_code.first().copied(),
                candidates,
            };
        }
        if !by_code.is_empty() {
            return ModelPick {
                candidates: by_code,
                selected: None,
            };
        }
    }
    let product = product.trim().to_lowercase();
    if !product.is_empty() {
        let scored: Vec<(&Model, usize)> = candidates
            .iter()
            .copied()
            .filter_map(|model| {
                model
                    .products
                    .iter()
                    .filter(|pattern| product.contains(*pattern))
                    .map(String::len)
                    .max()
                    .map(|length| (model, length))
            })
            .collect();
        if let Some(best) = scored.iter().map(|(_, length)| *length).max() {
            let by_product: Vec<&Model> = scored
                .iter()
                .filter(|(_, length)| *length == best)
                .map(|(model, _)| *model)
                .collect();
            if by_product.len() == 1 {
                return ModelPick {
                    selected: by_product.first().copied(),
                    candidates,
                };
            }
            let mut by_product = by_product;
            by_product.sort_by(|a, b| a.id.cmp(&b.id));
            return ModelPick {
                candidates: by_product,
                selected: None,
            };
        }
    }
    if candidates.len() == 1 {
        return ModelPick {
            selected: candidates.first().copied(),
            candidates,
        };
    }
    ModelPick {
        candidates,
        selected: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pid_expansion_reaches_explicit_models_not_only_their_profiles() {
        let (profiles, errors) = crate::battery::profiles::load(&[]);
        assert!(errors.is_empty(), "{errors:?}");
        let models = load(&profiles);
        for (id, vid, pid) in [
            ("vxe-mad-r-major-plus", "373B", "1040"),
            ("scyrox-8k", "3554", "F5F7"),
            ("pulsar-link-8k", "3710", "3414"),
            ("lamzu-inca", "37B0", "0009"),
            ("mchose-a7-v3-pro", "3837", "1014"),
            ("mchose-g87-v2", "3837", "3033"),
            ("mchose-v9-turbo-plus", "291D", "385D"),
        ] {
            let model = models.get(id).unwrap_or_else(|| panic!("缺少型号 {id}"));
            let matches = model
                .known_ids
                .iter()
                .any(|known| known.vid == vid && known.pid == pid);
            let (lookup_profiles, errors) = crate::battery::profiles::load(&[]);
            assert!(errors.is_empty(), "{errors:?}");
            let assigned = crate::battery::profiles::for_ids(vid, pid, "", &lookup_profiles)
                .map(|profile| profile.id.as_str());
            assert!(
                matches && assigned == Some(model.profile.as_str()),
                "{id} 须通过同一 PID 认领并读到 {profile}，实际为 {assigned:?}",
                profile = model.profile
            );
        }
    }

    #[test]
    fn issue_device_models_claim_their_pids_and_candidates() {
        let (profiles, errors) = crate::battery::profiles::load(&[]);
        assert!(errors.is_empty(), "{errors:?}");
        let models = load(&profiles);
        for (id, profile, vid, pid) in [
            ("vgn-v98-pro", "vgn-v98-kb", "320F", "5088"),
            ("wob-wave75", "rainy75-keyboard", "320F", "5088"),
            ("mchose-g87-v2-1k", "mchose-kb", "3837", "201B"),
            ("mchose-g98-v2", "mchose-kb-ff04", "41E4", "2004"),
            ("eweadn-x87", "eweadn-x87", "0C45", "FEFE"),
            ("eweadn-x87-pro", "eweadn-x87", "0C45", "FEFE"),
            ("xiberia-k03s", "xiberia-k03s", "36F9", "C001"),
            ("wob-zen65", "zen65-wobhub", "36B0", "3025"),
        ] {
            let model = models.get(id).unwrap_or_else(|| panic!("缺少型号 {id}"));
            assert_eq!(model.profile, profile, "{id}");
            assert!(model.known_ids.iter().any(|known| known.vid == vid && known.pid == pid), "{id} 应认领 {vid}:{pid}");
        }
        let candidates = for_ids("320F", "5088", "", &models);
        assert!(candidates.iter().any(|model| model.id == "rainy75-keyboard"));
        assert!(candidates.iter().any(|model| model.id == "vgn-v98-pro"));
        assert!(candidates.iter().any(|model| model.id == "wob-wave75"));
        let picked = pick("320F", "5088", "", None, "VGN V98 Pro Keyboard", &models);
        assert_eq!(picked.selected.map(|model| model.id.as_str()), Some("vgn-v98-pro"));
        let picked = pick("0C45", "FEFE", "", None, "EWEADN X87 Pro", &models);
        assert_eq!(picked.selected.map(|model| model.id.as_str()), Some("eweadn-x87-pro"));
    }

    #[test]
    fn loads_community_models() {
        let (profiles, errors) = crate::battery::profiles::load(&[]);
        assert!(errors.is_empty(), "{errors:?}");
        let models = load(&profiles);
        assert!(models.contains_key("atk-a9-ultimate"));
        assert!(models.contains_key("mchose-g87-v2"));
        assert!(models.contains_key("mchose-v9-turbo-plus"));
        assert!(models.contains_key("mchose-v9-pro2"));
        assert!(models.contains_key("mchose-r9"));
        assert!(models.contains_key("vxe-mad-r"));
        assert_eq!(models["mchose-g87-v2"].profile, "mchose-qhw-keyboard");
        assert_eq!(models["mchose-x9"].profile, "mchose-v9-headset");
        assert_eq!(models["mchose-v9-pro2"].profile, "mchose-v9-pro2-headset");
        assert_eq!(models["vxe-mad-r"].profile, "compx-ff02-17b");
    }

    #[test]
    fn batch_2026_12_04_models_resolve_to_their_profiles() {
        let (profiles, errors) = crate::battery::profiles::load(&[]);
        assert!(errors.is_empty(), "{errors:?}");
        let models = load(&profiles);
        // 补 PID 时新建的型号：显式型号的 known_ids 独立于协议表，
        // 不建型号的话这些 PID 在添加页扫不到。
        for (id, profile, vid, pid) in [
            ("atk-a9-pro-max-8k", "atk-f1-family", "373B", "1196"),
            ("vgn-f1-se", "vgn-f1-pro", "3554", "FB50"),
            ("vgn-f2-ultra-plus", "vgn-f2-compx", "3554", "FB49"),
            ("vgn-master3", "vgn-ryms", "391D", "1005"),
            ("mchose-a5-v2-ultra", "mchose-a7-v3", "3837", "100C"),
            ("mchose-k7-ultra", "mchose-a7-v3", "3837", "1001"),
            ("mchose-v7-pro", "mchose-a7-v3", "3837", "101D"),
            ("mchose-g98-v3", "mchose-a7-v3", "3837", "1015"),
            ("mchose-a5-ultra", "mchose-a5-ultra", "0BDA", "4762"),
            ("royalaxe-r108-24g", "royalaxe-r108-24g", "25A7", "2420"),
        ] {
            let model = models.get(id).unwrap_or_else(|| panic!("缺少型号 {id}"));
            assert_eq!(model.profile, profile, "{id}");
            assert!(
                model
                    .known_ids
                    .iter()
                    .any(|known| known.vid == vid && known.pid == pid),
                "{id} 应认领 {vid}:{pid}"
            );
        }
    }

    #[test]
    fn community3_passive_profiles_get_synthetic_models() {
        let (profiles, errors) = crate::battery::profiles::load(&[]);
        assert!(errors.is_empty(), "{errors:?}");
        let models = load(&profiles);
        // 没有显式型号的协议由 synthetic() 自动生成，known_ids 继承协议表。
        for id in [
            "dualsense-usb-passive",
            "dualshock4-usb-passive",
            "eightbitdo-passive",
            "sony-pulse-passive",
            "jbl-quantum-passive",
            "rapoo-vt3pro-passive",
            "mchose-a7v2-input-passive",
        ] {
            let model = models.get(id).unwrap_or_else(|| panic!("缺少型号 {id}"));
            assert_eq!(model.profile, id);
            assert!(!model.known_ids.is_empty(), "{id} 应继承协议表的 known_ids");
        }
    }

    #[test]
    fn every_model_pid_is_claimed_by_its_profile() {
        let (profiles, errors) = crate::battery::profiles::load(&[]);
        assert!(errors.is_empty(), "{errors:?}");
        let models = load(&profiles);
        // 虚拟设备全量核对：每个型号认领的 VID:PID 必须被其默认协议认领，
        // 否则添加页扫到的设备会按另一套协议读取（复用批次的两张表漂移）。
        let mut gaps = Vec::new();
        for model in models.values() {
            let profile = profiles
                .get(&model.profile)
                .unwrap_or_else(|| panic!("型号 {} 的协议 {} 不存在", model.id, model.profile));
            for known in &model.known_ids {
                for pid in [&known.pid, &known.wired_pid] {
                    if pid.is_empty() {
                        continue;
                    }
                    if !profile
                        .known_ids
                        .iter()
                        .any(|k| k.vid == known.vid && (k.pid == *pid || k.wired_pid == *pid))
                    {
                        gaps.push(format!(
                            "{} ({vid}:{pid}) -> {}",
                            model.id,
                            profile.id,
                            vid = known.vid,
                            pid = pid
                        ));
                    }
                }
            }
        }
        assert!(gaps.is_empty(), "型号与协议表漂移：{gaps:#?}");
    }

    #[test]
    fn community12_virtual_devices_have_models() {
        let (profiles, errors) = crate::battery::profiles::load(&[]);
        assert!(errors.is_empty(), "{errors:?}");
        let models = load(&profiles);
        // 虚拟设备全量核对：43 条新协议的每个 VID:PID 在添加页都要能扫到型号候选，
        // 且至少一个候选的默认协议就是该协议（显式或 synthetic 均可）。
        let mut pairs = 0;
        for id in [
            "fractal-scape",
            "waizowl-ogm",
            "raigor-mouse",
            "havit-dexp-ff0f",
            "elan-000a-passive",
            "dareu-togran",
            "keychron-nape",
            "hyperx-cloud2-kingston",
            "poly-bt600",
            "xiaomi-mouse2",
            "royal-kludge-mg6pro",
            "niceboy-zircon",
            "ajazz-5c2f",
            "hyperx-pulsefire-wireless",
            "astro-a30-f2",
            "razer-avnera-headset",
            "razer-barracuda-2-4",
            "razer-kraken-v4",
            "rog-strix-go-wired",
            "roccat-kone-pro-air",
            "roccat-kone-xp-air",
            "roccat-syn-max-air",
            "razer-barracuda-x-2022-ys",
            "jbl-quantum-hidv3",
            "ninjutso-ten-sora3",
            "sprime-pm1",
            "pulsar-fusion2",
            "pulsar-b4",
            "scyrox-v12l-v8s",
            "8bitdo-retro87",
            "gamesir-sapjoy",
            "eweadn-a5pro",
            "asus-tuf-h3",
            "maono-microphone",
            "keychron-k5max",
            "keychron-k10he",
            "rapoo-v700diy-passive",
            "dareu-eh925-passive",
            "vgn-siren-v2",
            "valkyrie-vk-m3-lite-wired",
            "orbital-pathfinder",
            "rawm-mouse",
            "turtle-beach-stealth-pro",
        ] {
            let profile = &profiles[id];
            for known in &profile.known_ids {
                let candidates = for_ids(&known.vid, &known.pid, "", &models);
                assert!(
                    candidates.iter().any(|model| model.profile == id),
                    "{vid}:{pid} 应扫到协议 {id} 的型号候选",
                    vid = known.vid,
                    pid = known.pid
                );
                pairs += 1;
            }
        }
        assert_eq!(pairs, 99);
        // 产品串挑选：单候选直接选定，多候选按产品名分流。
        let picked = pick("36BC", "0001", "", None, "Fractal Design Scape", &models);
        assert_eq!(
            picked.selected.map(|model| model.profile.as_str()),
            Some("fractal-scape")
        );
        let picked = pick("3434", "0A50", "", None, "Keychron K5 Max", &models);
        assert_eq!(
            picked.selected.map(|model| model.profile.as_str()),
            Some("keychron-k5max")
        );
    }

    #[test]
    fn observed_wired_pid_matches_models() {
        let (profiles, errors) = crate::battery::profiles::load(&[]);
        assert!(errors.is_empty(), "{errors:?}");
        let models = load(&profiles);
        let candidates = for_ids("373B", "10C7", "", &models);
        let ids: Vec<&str> = candidates.iter().map(|model| model.id.as_str()).collect();
        assert!(ids.contains(&"vxe-r1"), "{ids:?}");
        assert!(ids.contains(&"vxe-v3-nk-mouse"), "{ids:?}");
    }
}
