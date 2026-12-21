<h1 align="center"><img src="VXES/app_tray_gray.png" width="56" alt="VXE 图标" align="absmiddle" /> VXE</h1>
<p align="center">
  查看 Windows 已连接设备电量的托盘工具，支持无线鼠标、键盘、耳机与手柄。<br />
  通过 HID 2.4G、蓝牙系统属性与 XInput 读取，所有解析在本机完成，不联网、无遥测。
</p>

<p align="center">
  <img src="VXES/1.png" width="778" alt="主面板总览（焦点画廊）" />
</p>

---

<p align="center">
  <img src="VXES/overview-hover-preview.png" alt="焦点画廊：主面板总览、左键预览小窗与托盘悬停卡" />
</p>

<p align="center">
  <img src="VXES/overview-hover-preview-minimal.png" alt="极简：主面板总览、左键预览小窗与托盘悬停卡" />
</p>

<p align="center">
  <img src="VXES/overview-hover-preview-photo.png" alt="实物卡片：主面板总览、左键预览小窗与托盘悬停卡" />
</p>

<p align="center">主面板总览、左键预览小窗与托盘悬停卡（焦点画廊 / 极简 / 实物卡片）</p>

## 主要功能

<p align="center">
  <img src="VXES/screens-2x2.png" alt="焦点画廊风格：总览、设备、设置与添加设备（2×2）" />
</p>

| 模块 | 说明 |
|---|---|
| 焦点画廊 | 弧形双焦点轮播，自动轮播、可拖动、可切换方向；焦点卡片放大读出电量，未配图片的卡片显示闪电扩散环；默认风格 |
| 极简 | 去掉侧栏与壁纸，单页展示平均电量、在线数量、最低电量与设备卡片；设置页沿用同一套极简分组 |
| 实物卡片 | 照片卡片网格，四列设备一览；每设备可独立设置图片大小 / 位置 / 旋转 / 投影 / 光晕、显示字段与三档电量配色 |
| 柔光波纹刷新 | 双环从刷新按钮向外扩散（间隔 140ms），加载期间卡片边缘脉冲，数据到达后数值回弹并收束淡出；主窗三页与预览悬停卡共用 |
| 设备与设备列表 | 扫描添加、协议与型号选择、试读验证、拖拽排序；设备页「设备列表」可按分类、品牌、型号、VID:PID、关键词或协议搜索 462 项设备 |
| 设备诊断与反馈 | 卡片右上角进入：普通测试 ≤ 3 秒、全量测试 ≤ 30 秒，只读查询不写配置；本地脱敏日志写入 exe 同目录，可一键打开反馈收集表 |
| 托盘与低电量提醒 | 闪电 / 圆环 / 电池三种样式，按 5% 填充三档变色；约 6 秒成就式弹窗 + 提示音，或托盘图标红色闪烁 |
| 便携与隐私 | 内置 263 条厂商协议、120 个品牌分组、1006 个唯一 VID:PID；单文件便携 exe，配置与图片跟随 exe，数据不出本机 |

资源占用（Windows 10、4 台含照片设备配置短测；GPUI 原生渲染、无 WebView，VXE 单进程）：主面板打开稳态约 **37–40 MiB**（任务管理器「内存」列，即专用工作集），私有提交约 **106 MiB**；关窗释放显卡并回收后托盘空闲约 **3.3 MiB**（专用工作集）／私有提交约 **18 MiB**。实际占用会随设备数、图片、缩放变化。

## 自由缩放自适应

<p align="center">
  <img src="VXES/styles-resize.png" alt="焦点画廊、极简与实物卡片在宽窗 960×660 与窄窗 560×440 下的自适应" />
</p>

窗口可自由缩放（最小 520×380，最大到工作区），焦点画廊、极简与实物卡片在同一宽高下自动重排；设备页固定四列卡片并合并修改卡片入口。

## 柔光波纹刷新

<p align="center">
  <img src="VXES/refresh-ripple.png" alt="柔光波纹刷新效果：刷新开始、柔光外扩、覆盖主窗、数据到达" />
</p>

手动或自动刷新时，柔光双环从刷新按钮依次向外扩散，加载期间卡片边缘脉冲高亮；数据到达后电量数字轻微回弹并收束淡出，覆盖主窗三页与预览悬停卡。

## 测试功能

<p align="center">
  <img src="VXES/diagnostics.png" alt="设备诊断与反馈：选择模式、只读测试中、日志与反馈收集表" />
</p>

设备页卡片右上角提供诊断入口：普通测试约 3 秒、全量测试上限 30 秒，全程只读当前目标设备；测试结束生成脱敏日志 `diag-normal-设备名.txt` / `diag-full-设备名.txt` 写入 exe 同目录，并在窗口中给出日志位置与反馈收集表入口。

## 托盘图标

<p align="center">
  <img src="VXES/tray-states.png" alt="托盘图标三种样式、六档电量、闪烁 / 无读数与低电量弹窗" />
</p>

托盘图标可选闪电 / 圆环 / 电池三种样式，按电量在红 / 黄 / 绿三档间变色并按 5% 填充；无读数时显示蓝色满格，低电量时按当前样式红色闪烁。

## 支持设备（持续更新）

<details>
<summary><b>展开查看支持的品牌与型号</b></summary>

电量来源分三类：

1. **HID 2.4G 厂商协议**：内置 263 条协议、120 个品牌分组、1006 个唯一 VID:PID（含有线 PID），覆盖鼠标、键盘、耳机与手柄接收器。
2. **蓝牙系统电量**：Windows 能为已配对蓝牙设备提供电量属性时直接读取，无需厂商协议；另含 GATT 电池服务、BLE 广播与蓝牙 RFCOMM 分路电量。
3. **XInput 手柄**：最多 4 个槽位，原生四档电量映射为 5 / 20 / 50 / 100%。

### 内置协议覆盖

| 品牌 | 设备型号 | 通信方式 |
|---|---|---|
| 0x83 通用 | 0x83 特征报告通用帧（中颖 / 万灵 / 兰族 / 游狼 / 迈从贴牌） | HID Feature 写读 |
| 艾酷 Akko | 艾酷 Akko V9 Dash Pro 键盘<br>艾酷 Akko Dash V9 Ultra 键盘<br>Akko Verge S9 Ultra 耳机 | HID 写读 |
| 艾泰克 ATK | 艾泰克 ATK F1 Pro Max 鼠标<br>艾泰克 ATK F1 V3 鼠标<br>艾泰克 ATK F1 Ultimate 鼠标<br>艾泰克 ATK A9 Ultimate 鼠标<br>艾泰克 ATK Zero 鼠标<br>艾泰克 ATK A9 PRO MAX 8K 鼠标<br>艾泰克 ATK N9V2 ULTIMATE 耳机<br>艾泰克 ATK V100 键盘<br>艾泰克 ATK Z87 系列键盘<br>艾泰克 ATK 烈空幻影 PHANTOM 8K / 8K M1 接收器<br>艾泰克 ATK A87 Pro 键盘<br>艾泰克 ATK A9 Air 大师+ 鼠标<br>艾泰克 ATK V75X 有线键盘<br>ATK Holtek 无线接收器 / MADLIONS MAD G 鼠标<br>ATK Mercury I / M1 耳机 | HID 写读；HID Feature 写读 |
| 奥帝兹 Audeze | 奥帝兹 Audeze Maxwell Xbox 有线耳机<br>Audeze Maxwell / Maxwell 2 耳机 | HID 写读 |
| 奥丁（俗称）Glorious | 奥丁（俗称）Glorious Model O/D 无线鼠标<br>奥丁 Glorious Model O 2 / D 2 PRO 鼠标 | HID Feature 写读 |
| 八位堂 8BitDo | 八位堂 8BitDo Ultimate 2.4G 手柄<br>八位堂 8BitDo 手柄<br>八位堂 8BitDo Retro 87 键盘 | 被动监听；HID 写读 |
| 北通 BETOP | 北通 宙斯 2 手柄<br>北通 T9 手柄<br>北通 鲲鹏 40 KP40A 手柄<br>北通 鲲鹏 20 KP20 手柄<br>北通 KP40D 手柄<br>北通 BETOP KP20D / KP40D / KP50 / KP70 手柄 | 被动监听；HID 写读 |
| 寸渊影弑 DARKRIM | 寸渊影弑 DARKRIM SHADOW 耳机 | HID 写读 |
| 达尔优 DAREU | 达尔优 DAREU A950 有线鼠标<br>达尔优 DAREU A955 有线鼠标<br>DAREU EK75 Pro 键盘<br>DAREU A980 Pro 鼠标<br>DAREU EH925 耳机<br>达尔优 A950 AIR V2 鼠标 | HID Feature 写读；HID 写读；被动监听 |
| 达摩鲨 Darmoshark | 达摩鲨 Darmoshark M3 / M3S 鼠标（Telink） | HID Feature 写读 |
| 多彩 / 英菲克 | 多彩 / 英菲克 2.4G 鼠标<br>英菲克 Inphic IN9 鼠标 | 被动监听；HID Feature 写读 |
| 多彩 DELUX | 多彩 DELUX M800 mini 鼠标<br>多彩 GH8K / M900 Ultra 2.4G 鼠标 | 被动监听；HID 写读 |
| 恩杰 NZXT | 恩杰 NZXT Lift Elite 无线鼠标 | HID 写读 |
| 飞智 Flydigi | 飞智 Flydigi V1 手柄（黑武士 2/3/4 Pro、八爪鱼 3/4、冰原狼 2）<br>飞智 Flydigi Vader 4 Pro 手柄<br>飞智 Flydigi APEX5 手柄<br>飞智 Flydigi 新架构手柄<br>飞智 Flydigi 黑武士5 Pro 手柄 | HID 写读 |
| 腹灵 FL-ESPORTS | 腹灵 FL-ESPORTS FL980 V3 键盘 | HID Feature 写读 |
| 盖世小鸡 GameSir | 盖世小鸡 GameSir G7 Pro 8K 手柄<br>盖世小鸡 GameSir G7 Pro 手柄（0B 查询）<br>盖世小鸡 GameSir Nova Vision 手柄<br>盖世小鸡 GameSir 旋风 2 Cyclone 2 手柄<br>盖世小鸡 GameSir G7 Pro / 旋风2 手柄<br>盖世小鸡 GameSir G7 Pro 手柄（6701 / 0F 0B 查询）<br>GameSir NovaPro 手柄<br>GameSir Super Nova / NovaPro 手柄<br>GameSir Tarantula Pro 手柄<br>盖世小鸡 GameSir Nova 手柄 | HID 写读 |
| 高斯 GANSS | 高斯 GS3104T-Pro 键盘 | HID 写读 |
| 攻击鲨 Attack Shark | 攻击鲨 Attack Shark R11 Ultra 鼠标 | HID 写读 |
| 海盗船 Corsair | 海盗船 Corsair HS80 Max Wireless 耳机<br>海盗船 Corsair HS80 RGB USB 耳机<br>海盗船 Corsair HS80 RGB Wireless 耳机<br>海盗船 Corsair Virtuoso RGB Wireless 耳机<br>海盗船 Corsair Virtuoso Max 耳机<br>海盗船 Corsair Virtuoso SE / XT 耳机接收器<br>海盗船 Corsair Void v2 Wireless 耳机<br>海盗船 Corsair Slipstream 接收器（Scimitar Elite SE / Dark Core Pro SE）<br>海盗船 Corsair Virtuoso / Void v2 / HS80 Max / Dark Core（Bragi 协议）<br>海盗船 Corsair Void Elite Wireless 耳机<br>海盗船 Corsair Void / HS70 / HS80 耳机（老协议） | HID 写读 |
| 黑爵 AJAZZ | 黑爵 AJAZZ AJ199 4K 鼠标<br>黑爵 AJAZZ AK820 Max Plus / Attack Shark X98 有线键盘<br>黑爵 AJAZZ AK820 Max Plus / XY 键盘<br>黑爵 AJAZZ AK870 键盘 | HID 写读；HID Feature 写读 |
| 红龙 Redragon | 红龙 Redragon M916 鼠标 | HID 写读 |
| 华硕 ASUS | ASUS ROG Strix Go 2.4 (USB) 耳机<br>ASUS TUF Gaming H3 Wireless 耳机 | HID Feature 读；HID 写读 |
| 华硕 ROG | 华硕 ROG HARPE 鼠标<br>华硕 ROG KERIS 鼠标<br>华硕 ROG Cetra Open Wireless 耳机<br>华硕 ROG Cetra SpeedNova 耳机<br>华硕 ROG Strix Impact II Wireless 鼠标<br>华硕 ROG Keris AimPoint 等直连鼠标<br>华硕 ROG PELTA / DELTA II 耳机<br>华硕 ROG Omni AZOTH 系列键盘<br>华硕 ROG SPEEDNOVA 8K 鼠标<br>华硕 ROG Strix Go 2.4 / Electro Punk 耳机 | HID 写读；HID 写读（控制输出）；HID Feature 写读 |
| 极度未知 HyperX | 极度未知 HyperX Cloud III Wireless 耳机<br>极度未知 HyperX Cloud II Core Wireless 耳机<br>HyperX Instant Pair 接收器（Cloud III S / Cloud Flight 2）<br>HyperX Cloud MIX 2 耳机<br>极度未知 HyperX Cloud III S / Stinger 3 耳机<br>HyperX Pulsefire Haste 2 Core Wireless 鼠标<br>极度未知 HyperX Pulsefire Haste 2 无线鼠标<br>HyperX Pulsefire Saga Pro 鼠标<br>HyperX Cloud II Wireless（Kingston 版）耳机<br>HyperX Pulsefire Haste Wireless 鼠标<br>HyperX Pulsefire Dart 鼠标<br>极度未知 HyperX Cloud II Wireless 耳机<br>极度未知 HyperX Cloud Alpha 2 耳机<br>极度未知 HyperX Cloud Alpha Wireless 耳机<br>极度未知 HyperX Cloud Flight 2 耳机<br>极度未知 HyperX Cloud Flight 耳机（旧接收器）<br>极度未知 HyperX Cloud Flight 耳机（新接收器）<br>极度未知 HyperX Cloud Flight PlayStation 版耳机<br>极度未知 HyperX Cloud Flight 耳机（HP 接收器）<br>极度未知 HyperX Cloud Stinger Core Wireless 耳机 | HID 写读；被动监听；HID Feature 写读 |
| 捷波朗 Jabra | Jabra Link 390 无线耳机<br>Jabra Link 380 / Evolve2 65 耳机 | HID 写读 |
| 京东京造 | 京东京造无线鼠标（Keychron Link-KM 代工） | HID 写读 |
| 珂芝 KZZI | 珂芝 KZZI EVision 键盘（22FB 等） | HID 写读 |
| 渴创 Keychron | Keychron Nape Pro 轨迹球<br>Keychron K5 Max 键盘<br>Keychron K10 HE ANSI 键盘<br>Keychron Q6 Ultra 8K 键盘<br>渴创 Keychron M1/M2/M3/M6/M7 鼠标<br>渴创 Keychron M4 鼠标<br>渴创 Keychron 8K 接收器鼠标<br>渴创 Keychron Link-KM / JZ 接收器鼠标<br>Keychron / Lemokey 无线键盘（QMK raw HID 2.4G 接收器） | HID 写读；HID Feature 写读 |
| 骷髅头 Skullcandy | 骷髅头 Skullcandy PLYR 耳机<br>骷髅头 Skullcandy Crusher PLYR 720 耳机 | HID 写读 |
| 酷冷至尊 Cooler Master | 酷冷至尊 Cooler Master MM712 鼠标 | HID 写读 |
| 莱奥伯格 LEOBOG | 莱奥伯格 LEOBOG Hi75c Pro 键盘<br>莱奥伯格 LEOBOG HI98PRO 键盘<br>莱奥伯格 LEOBOG Hi87 Pro / X98 Pro 键盘 | HID 写读 |
| 兰族 LAMZU | 兰族 LAMZU Atlantis 4K 鼠标<br>兰族 LAMZU Paro Aurora 鼠标<br>兰族 LAMZU Maya X 鼠标<br>兰族 LAMZU Inca 鼠标 | HID 写读；HID Feature 写读 |
| 狼途 Langtu | 狼途 SXS-W910 鼠标<br>狼途 Langtu M8LED PRO 鼠标 | HID Feature 写读 |
| 狼蛛 AULA | 狼蛛 AULA 昆仑 L5 Ultra 鼠标<br>狼蛛 AULA 昆仑 X5 鼠标<br>狼蛛 F99 Pro 键盘<br>狼蛛 F108 Pro 键盘<br>狼蛛 AULA L9 Ultra 鼠标<br>狼蛛 AULA G9 耳机<br>狼蛛 AULA F75 / F87 Pro 键盘<br>狼蛛 AULA HERO 68 Air 键盘<br>狼蛛 AULA SC580SE 鼠标 | HID 写读；被动监听；HID 写读（分片）；HID Feature 写读 |
| 雷柏 Rapoo | 雷柏 Rapoo 7B 接收器（VT 系列一代）<br>雷柏 Rapoo 一代 VT / MT 接收器鼠标<br>雷柏 Rapoo VT 系列无线鼠标（145B / 1466 / 1B0F 等接收器）<br>雷柏 VT 系列鼠标<br>雷柏 Rapoo V700DIY 键盘<br>雷柏 Rapoo MT560 鼠标<br>雷柏 VT3 Pro（旧协议）鼠标 | 被动监听 |
| 雷蛇 Razer | 雷蛇 毒蝰 Viper V2 Pro 鼠标<br>雷蛇 Razer BlackShark V2 Pro (2020) / V2 HyperSpeed 耳机<br>雷蛇 Razer Barracuda Pro 耳机<br>雷蛇 Razer Barracuda X (2022) 耳机<br>雷蛇 Razer BlackShark V2 Pro 2023 耳机<br>雷蛇 Razer Diamondback Chroma 鼠标<br>雷蛇 Razer Atheris 鼠标<br>雷蛇 Razer Pro Click 鼠标<br>雷蛇 Razer DeathAdder V2 X HyperSpeed 鼠标<br>雷蛇 Razer Cobra Pro 鼠标<br>雷蛇 Razer DeathAdder V3 HyperSpeed 鼠标<br>雷蛇 Razer Barracuda X Chroma 耳机<br>雷蛇 Razer Viper V3 HyperSpeed 鼠标<br>雷蛇 Razer DeathAdder V4 Pro 鼠标<br>雷蛇 Razer Basilisk V3 35K 鼠标<br>雷蛇 Razer Basilisk V3 Pro 35K 鼠标<br>雷蛇 Razer Basilisk X HyperSpeed 鼠标<br>雷蛇 Razer Naga Pro 鼠标<br>雷蛇 Razer Orochi V2 鼠标<br>雷蛇 Razer Naga V2 Pro 鼠标<br>雷蛇 Razer Naga V2 HyperSpeed 鼠标<br>雷蛇 Razer Basilisk V3 X HyperSpeed 鼠标<br>Razer Nari Essential 耳机<br>Razer Barracuda X (2021) 耳机<br>Razer Barracuda 2.4 耳机<br>Razer Kraken V4 / Kraken V4 Pro 耳机<br>Razer Lancehead Wireless 鼠标<br>Razer Mamba Wireless 鼠标<br>Razer Barracuda X (2022) 耳机<br>雷蛇 Razer BlackShark V3 / V3 Pro / V3X 耳机 | HID Feature 写读；HID 写读；HID Feature 读 |
| 雷神 THUNDEROBOT | 雷神 ML903 mini / ML903 S 鼠标<br>雷神 THUNDEROBOT ML903 NearLink Se 鼠标 | HID 写读 |
| 联想 拯救者 | 联想拯救者 Legion M6X S / SE / L 鼠标<br>联想拯救者 Legion M6X Pro 鼠标<br>联想拯救者 Legion M6X Pro 8K 鼠标<br>联想 Lenovo 无线 VoIP 耳机 | HID 写读；HID Feature 写读 |
| 凌豹 LEOBOG | 凌豹 K98 Pro 键盘<br>凌豹 LEOBOG LB-M1Pro 鼠标<br>凌豹 M1 Pro 鼠标<br>凌豹 K98 键盘<br>凌豹 M5PRO Max 鼠标 | HID 写读；HID Feature 读；HID Feature 写读 |
| 罗技 Logitech | 罗技 Logitech G522 LIGHTSPEED 耳机<br>罗技 Logitech G325 耳机<br>罗技 Logitech G735 耳机<br>罗技 Logitech G435 耳机（046D:0ADF） | HID 写读 |
| 迈从 MCHOSE | 迈从 G75 Pro 键盘<br>迈从 Z75S 键盘<br>迈从 K99 键盘<br>迈从 GX87 键盘<br>迈从 G75 键盘<br>迈从 A7 V3 Pro 鼠标<br>迈从 A7 V3 Ultra+ 鼠标<br>迈从 G87 V2 键盘<br>迈从 41E4 键盘接收器<br>迈从 V9 Turbo+ 耳机<br>迈从 V9 Turbo 耳机<br>迈从 X9 耳机<br>迈从 V9 Pro 2 耳机<br>迈从 R9 耳机<br>迈从 MCHOSE A5 V2 Ultra 鼠标<br>迈从 MCHOSE K7 Ultra 鼠标<br>迈从 MCHOSE V7 Pro 鼠标<br>迈从 MCHOSE G98 V3 鼠标<br>迈从 MCHOSE A5 Ultra 鼠标（Feature 0x11）<br>迈从 G87 V2 1K 键盘<br>迈从 G98 V2 / G98 Pro 键盘<br>迈从 V9 PRO 耳机<br>迈从 S9 PRO 耳机<br>迈从 G9 耳机<br>迈从 V9 耳机<br>迈从 MCHOSE G3 V2 / G3 V2 Pro 鼠标<br>迈从 MCHOSE G3 A / G3 V2 / A7e / G7 鼠标（Gmouse 族）<br>迈从 MCHOSE V9 Turbo 耳机<br>迈从 G7 鼠标<br>迈从 MCHOSE L7 Pro 鼠标<br>迈从 A7 V2 Ultra+ 鼠标（输入报告变体）<br>迈从 MCHOSE A5 Pro / AX5 Pro 鼠标（旧驱动）<br>迈从 MCHOSE 旧 A7 鼠标<br>迈从 MCHOSE A7 V2 Ultra / Pro / AX5 / L7 / M7 鼠标（Feature 0x11）<br>迈从 MCHOSE A5 V3 / K7 V2 鼠标（V2 协议 Report 0x4D）<br>迈从 MCHOSE HUB native 无线（13 4A 帧）<br>迈从 MCHOSE HUB native 有线（Feature 06 87）<br>迈从 MCHOSE Feature 反码通用变体 | HID 写读；被动监听；HID Feature 写读 |
| 漫步者 HECATE | 漫步者 HECATE G3 MAX 无线耳机<br>漫步者 HECATE G4 MAX 底座版耳机<br>漫步者 HECATE GX03 ULTRA 真无线耳机<br>漫步者 HECATE G4 MAX / G5 Max 鼠标<br>漫步者 HECATE G3M Pro 鼠标<br>漫步者 HECATE G3M PRO 升级版 / G3M ULTRA 鼠标<br>漫步者 HECATE G5M Pro 鼠标 | HID 写读 |
| 魅谷 IMECOO | 魅谷 IMECOO P1 鼠标 | HID 写读 |
| 墨将 MOJHON | 墨将 MOJHON 烈风2 GALE2 手柄 | HID 写读 |
| 怒喵 Angry Miao | 怒喵 Angry Miao AM Infinity .97 / 8K 鼠标 | HID 写读 |
| 派世 Pulsar | 派世 Pulsar X2 鼠标<br>派世 Pulsar Link 8K 鼠标<br>派世 Pulsar Xlite V3 鼠标<br>Pulsar X2 V3 鼠标<br>Pulsar X2 V3 eS 鼠标<br>Pulsar 8K 接收器（X2 V3 等）<br>Pulsar Feinmann FO1 鼠标<br>Pulsar 1K 接收器<br>Pulsar PRO Dongle<br>Pulsar ZYWOO The Chosen X 鼠标 | HID 写读 |
| 其他 | L9 X1 鼠标<br>Phantom PRO 无线鼠标 | HID Feature 写读；HID 写读 |
| 前行者 EWEADN | 前行者 EWEADN X87 键盘<br>前行者 EWEADN X87 Pro 键盘<br>前行者 EWEADN S9 PRO 8K 鼠标<br>前行者 EWEADN 无线鼠标（1033 / 1055）<br>前行者 EWEADN S9 鼠标 | HID 写读；HID Feature 写读 |
| 任天堂 Nintendo | 任天堂 Joy-Con (L) 手柄<br>任天堂 Joy-Con (R) 手柄<br>任天堂 Switch Pro 手柄 | 被动监听 |
| 容源 Rongyuan | 容源 Rongyuan 2.4G 键盘接收器<br>容源 Rongyuan 2.4G 键盘接收器（扩展 PID） | HID Feature 写读 |
| 赛洛斯 Scyrox | 赛洛斯 Scyrox 无线 / 有线游戏鼠标（F5F4 / F515）<br>赛洛斯 Scyrox 8K 鼠标<br>Scyrox V12L 鼠标<br>Scyrox V8s 鼠标<br>Scyrox V12M 鼠标（395A:0006）<br>SCYROX V12M Ultra 鼠标（395A:000A） | HID 写读 |
| 赛睿 SteelSeries | 赛睿 Arctis Nova Pro Wireless 无线基座<br>赛睿 SteelSeries Arctis Nova Pro Wireless 耳机<br>赛睿 Arctis Nova 7 WoW Edition 耳机<br>赛睿 SteelSeries Arctis Nova 7 耳机<br>赛睿 SteelSeries Arctis 7+ 耳机<br>赛睿 SteelSeries Arctis Nova 5 耳机<br>赛睿 SteelSeries Arctis 1 耳机<br>赛睿 SteelSeries Arctis 7 耳机<br>赛睿 SteelSeries Aerox / Prime 无线鼠标<br>赛睿 SteelSeries Arctis Nova 3P / 3X 耳机<br>赛睿 SteelSeries Arctis GameBuds 耳机 | HID 写读 |
| 水月雨 MOONDROP | 水月雨 MOONDROP GM01 Pro 耳机 | HID 写读 |
| 索尼 Sony | 索尼 Sony INZONE H5 耳机<br>索尼 PULSE 3D / Gold / Platinum 耳机<br>索尼 DualSense / DualSense Edge 手柄（USB）<br>索尼 DualShock 4 手柄（USB）<br>索尼 Sony INZONE H9 II 耳机 | HID 写读；被动监听；HID 写读（控制输出） |
| 钛度 TAIDU | 钛度 TSG809 鼠标<br>钛度 HJSDZHI S1-V2 鼠标 | HID 写读 |
| 瓦尔基里 Valkyrie | 瓦尔基里 Valkyrie VK M1 PRO / M2 / M3 / M5 PRO 鼠标<br>瓦尔基里 Valkyrie VK M3 Basic / VK M5 鼠标 | HID Feature 写读 |
| 外星人 Alienware | 外星人 Alienware AW920H 耳机 | HID Feature 写读 |
| 万灵竞记 WLmouse | 万灵竞记 WLmouse Huan 鼠标<br>万灵竞记 WLmouse Strider 鼠标<br>万灵竞记 WLmouse YING Magnesium 鼠标<br>万灵竞记 WLmouse Sword X 鼠标<br>万灵竞记 WLmouse 1K 接收器<br>万灵竞记 WLmouse Beast X 鼠标<br>WLmouse Beast X 4K（Gen.1）鼠标 | HID Feature 写读；HID 写读 |
| 威界 VXE | 威界 VXE R1 鼠标<br>威界 VXE V3 NK 鼠标<br>威界 VXE R1 Pro Max 鼠标<br>威界 VXE R1 SE+ 鼠标<br>威界 VXE MAD R 鼠标<br>威界 VXE MAD R Major Plus 鼠标 | HID 写读 |
| 微星 MSI | 微星 MSI VERSA 300 Elite 无线鼠标<br>微星 MSI Clutch GM31 轻量无线鼠标<br>微星 MSI Clutch GM41 Lightweight Wireless 鼠标 | HID 写读 |
| 乌龟海岸 Turtle Beach | Turtle Beach Stealth 700 Gen 3 耳机 | HID 写读 |
| 西伯利亚 XIBERIA | 西伯利亚 XIBERIA K03S Wireless 7.1 耳机<br>西伯利亚 XIBERIA T7 / T7 GT 耳机<br>西伯利亚 T7 / T7 GT 耳机 | HID 写读 |
| 小米 Xiaomi | 小米 Xiaomi Gaming Mouse 2 鼠标 | HID 写读 |
| 血手幽灵 Bloody | 血手幽灵 Bloody E-Signal 无线鼠标（R72 / R73 / R76 / R77） | HID Feature 写读 + 被动 |
| 因科特 Incott | 因科特 Incott G23 Pro / G24 / Ghero / Zero 有线鼠标<br>因科特 Incott G23 / G24 / Zero 鼠标 | HID Feature 写读 |
| 樱桃 CHERRY | 樱桃 CHERRY MX 2.0S WL Pro 键盘<br>樱桃 CHERRY PIXIU75 键盘<br>樱桃 CHERRY MX 3.0S / MX 8.3 / MX-LP 2.1 无线键盘 | HID 写读；HID Feature 写读 |
| 游狼 G-Wolves | 游狼 G-Wolves WARG 8K 鼠标<br>游狼 G-Wolves 新协议无线鼠标<br>游狼 G-Wolves 旧协议无线鼠标 | HID 写读；HID Feature 写读 |
| 御斧 ROYALAXE | 御斧 ROYALAXE R108 2.4G 键盘 | HID Feature 写读 |
| 卓威 ZOWIE | 卓威 ZOWIE EC2-DW 鼠标<br>卓威 ZOWIE DW 无线鼠标<br>卓威 ZOWIE EC-CW 鼠标 | HID 写读 |
| AJAZZ | AJAZZ AJ159P 鼠标 | HID 写读 |
| AKG | AKG N9 Hybrid 耳机 | HID 写读 |
| Amazon | Amazon Luna 手柄 | 被动监听 |
| Areson / Redragon | 红龙 REDRAGON K1NG M999 键盘<br>Areson / Redragon 无线鼠标（25A7 17B GetPower）<br>Redragon 无线鼠标（Sinowealth 258A:002F 接收器） | HID 写读；HID Feature 写读 |
| ASTRO | ASTRO A30 LIGHTSPEED 耳机<br>ASTRO A50 Gen 5 / A50 X 耳机<br>ASTRO A50 Gen 3 / Gen 4 / A20 耳机 | HID 写读 |
| CompX 公版 | iRocks / DAREU EM901X / Sharkoon 无线鼠标（CompX Feature 17B 变体） | HID Feature 写读 |
| CROCIRIS | CROCIRIS X7 8K 鼠标 | HID 写读 |
| Dark Project | Dark Project ME5 Pro 鼠标<br>Dark Project HS5 V2 耳机 | HID 写读 |
| DEXP | DEXP GS Flare 鼠标 | HID 写读 |
| Endgame Gear | Endgame Gear OP1we 鼠标<br>Endgame Gear OP1w / XM2w 4K(v2) 鼠标 | HID Feature 写读 |
| ENDORFY | ENDORFY Viro Wireless 耳机 | HID 写读 |
| EPOS | EPOS H3PRO Hybrid 耳机 | HID Feature 写读 |
| Evision 方案 | Evision 方案 2.4G 键盘（WOB Rainy75 / Wave75 / 多彩 M618XSD 等） | HID 写读 |
| EWEADN | EWEADN X23 Pro 鼠标<br>EWEADN A5 Pro 鼠标 | HID 写读 |
| Fantech | Fantech Raigor 鼠标 | HID 写读 |
| FIFINE | FIFINE HT6 无线耳机 | HID 写读 |
| Finalmouse | Finalmouse UltralightX / Starlight X 鼠标 | HID 写读 |
| Fractal Design | Fractal Design Scape 耳机 | HID 写读 |
| Genesis | Genesis Zircon 660 鼠标 | HID 写读 |
| GravaStar | GravaStar Mercury X 鼠标 | HID 写读 |
| Havit | Havit Houyi M4 Pro X 鼠标 | HID 写读 |
| Hitscan | Hitscan Hyperlight 鼠标<br>Hitscan Hyperlight X / N 鼠标 | HID 写读；HID Feature 写读 |
| iKF | iKF LinkCodec 无线耳机（V11 Pro 2.0 / Turbo 等） | HID 写读 |
| JBL | JBL Quantum 800 / 810 / 610 / 360 耳机<br>JBL Quantum 600 耳机<br>JBL Quantum 650 Wireless 耳机<br>JBL Quantum 910 / TWS / 350 耳机<br>JBL Quantum 350 无线耳机 | HID Feature 读；HID 写读；被动监听 |
| Kysona | Kysona M600 鼠标 | HID 写读 |
| Lofree | 洛斐 Lofree Hypace 鼠标<br>Lofree Flow Lite84 / Hyzen 键盘 | HID 写读 |
| MAONO | MAONO PD200W 无线麦克风<br>MAONO DGM20W 无线麦克风 | HID 写读 |
| Ninjutso | Ninjutso Sora V2 有线鼠标<br>Ninjutso Sora V2 鼠标<br>Ninjutso Ten / Ten Air 鼠标<br>Ninjutso Sora V3 鼠标 | HID Feature 写读；HID 写读 |
| NuPhy | NuPhy IO 键盘（WH80 / Node 100 LP / EVO75s 等） | HID 写读 |
| NVIDIA | NVIDIA SHIELD 手柄 | HID 写读 |
| Orbital | Orbital Pathfinder V1 鼠标 | HID 写读 |
| Poly | Poly / Plantronics BT600 耳机 | HID 写读 |
| Press Play | Press Play ICARUS V2 Nearlink 鼠标 | HID 写读 |
| RAWM | RAWM HS 接收器鼠标 | HID 写读 |
| Red Square | Red Square Airox SE 鼠标 | HID 写读 |
| ROCCAT 冰豹 | ROCCAT Kone Pro Air 鼠标<br>ROCCAT Kone XP Air 鼠标<br>ROCCAT Syn Max Air 耳机 | HID 写读；HID Feature 读 |
| Royal Kludge / Bytech | Royal Kludge RK M3 鼠标<br>Royal Kludge MG6 Pro 鼠标 | HID Feature 写读；HID 写读 |
| SKN | SKN 青龙 4.0 / 青龙 Ultra-Link 8K 键盘 | HID 写读 |
| Solakaka | Solakaka SM809 Pro 鼠标 | HID 写读 |
| SONiX 方案 | SONiX 方案 2.4G 键盘（RK R75 Pro / 狼蛛 F87ProV2D / AJAZZ MK87PRO 等） | HID 写读 |
| Sprime | Sprime PM1 鼠标 | HID 写读 |
| Steam | Steam Controller（2015 接收器）<br>Steam Controller（2026 Puck） | 被动监听 |
| TOGAR | TOGAR T9 键盘 | HID Feature 写读 |
| Turtle Beach | Turtle Beach Stealth Pro 耳机 | HID 写读 |
| Valkyrie | Valkyrie VK M3 Lite 鼠标（有线） | HID 写读 |
| Vancer | Vancer Akitsu Medium 鼠标 | HID Feature 写读 |
| VAXEE | VAXEE / ZYGEN 8K 接收器（XE V2 / NP-01 Ergo 8K）<br>VAXEE / ZYGEN 鼠标 | HID 写读 |
| VGN | VGN 蜻蜓 3 Pro Max 鼠标<br>VGN Y2 V2 Pro Max 鼠标<br>VGN F1 V2 Pro Max 鼠标<br>VGN 蜻蜓 3 Ultra 鼠标<br>VGN F1 V5 Ultra 鼠标<br>VGN F2 V2 Ultra 鼠标<br>VGN 蜻蜓 F1 Pro 4K 鼠标<br>VGN 蜻蜓 F1 Pro 有线鼠标<br>VGN 蜻蜓 F2 大师+ 鼠标<br>VGN 蜻蜓 F2 Pro Max 鼠标<br>VGN 蜻蜓 F1 SE 鼠标<br>VGN 蜻蜓 F2 Ultra+ 鼠标<br>VGN 大师三 鼠标<br>VGN 蜻蜓 F1 V2 Extreme 鼠标<br>VGN Falcon 3 Extreme 鼠标<br>VGN 蜻蜓 3 Pro 鼠标<br>VGN 蜻蜓 King 鼠标<br>VGN V98 Pro 键盘<br>VGN 蜻蜓 Dragonfly 3 / kc2 系列鼠标<br>VGN 蜻蜓 F1 V5 Turbo+ 鼠标<br>VGN 北影 2.4G 键盘<br>VGN F1 / Fantech Helios Go XD5 无线鼠标（25A7 CompX Feature）<br>VGN Siren V2 耳机<br>VGN 蜻蜓 Dragonfly3 SE 鼠标<br>VGN 蜻蜓 F1 Moba 鼠标<br>VGN Y2 鼠标<br>VGN 周听 Pro / OMNISOUND 耳机（372E:10BB） | HID Feature 写读；HID 写读；HID 写读（控制输出） |
| WAIZOWL | WAIZOWL OGM 鼠标 | HID 写读 |
| WOB / PMO | WOB Rainy 75 键盘<br>WOB Wave75 键盘<br>WOB Zen65 RGB 键盘<br>WOB WOBKEY Rainy S1 无线鼠标<br>PMO / WOB RDR 2.4G 键盘（Aurora 80 / P75 / Wave75 / PMO 80）<br>WOB Rainy75 V2 键盘 | HID 写读；HID Feature 写读；被动监听 |
| Zaopin | Zaopin ZPW MAX 8K 鼠标<br>Zaopin Z2 Mini 鼠标 | HID 写读 |

表中 120 个品牌行、436 个型号条目；设备页「设备列表」的设备库共 462 项（436 款型号 + 26 项通用通道）。完整电量来源、未纳入范围与统计见 `全部支持设备.md`。

部分键盘与鼠标共用公版接收器 VID/PID，软件会先读取会话 ACK 型号码，再选择对应协议。扫描不到时可使用「自动探测」逐个尝试协议模板，命中后生成外置协议 JSON。

</details>

## 项目参考

| 项目 | 参考内容 |
|---|---|
| [atk-battery-tray](https://github.com/su1073033508-ops/atk-battery-tray) | 项目灵感来源：托盘常驻、快速查看无线设备电量的产品方向 |
| [XBatteryStatus](https://github.com/JinShichang/XBatteryStatus) | 低电量通知参考：提醒弹窗的出现时机、视觉层次与电量呈现方式 |
