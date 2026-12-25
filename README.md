<p align="center">
  <img src="docs/screenshots/hero-banner.png" alt="流帧直播 · Velo Live" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/Nuanyouyou/Velo-Live/releases"><img src="https://img.shields.io/badge/Windows-v2.3.0-C4622D?style=flat-square&logo=windows11&logoColor=white" alt="Windows v2.3.0" /></a>
  <a href="https://github.com/Nuanyouyou/Velo-Live/releases"><img src="https://img.shields.io/badge/Android-v1.5.0-3DDC84?style=flat-square&logo=android&logoColor=white" alt="Android v1.5.0" /></a>
  <img src="https://img.shields.io/badge/PC-Tauri%20v2%20%2B%20Rust%20%2B%20Vue%203-1C1917?style=flat-square" alt="PC Stack" />
  <img src="https://img.shields.io/badge/Mobile-Kotlin%20%2B%20Compose%20%2B%20Media3-1C1917?style=flat-square" alt="Android Stack" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue?style=flat-square" alt="MIT License" /></a>
</p>

<p align="center">
  <strong>流帧直播（Velo Live）</strong> 是一款免费开源、跨平台（Windows + Android）的多平台直播聚合与画质增强播放器。<br/>
  以温润克制的 <strong>Atelier Cinema</strong> 影院美学打造统一体验：PC 端支持多显卡自适应 <strong>120fps AI 实时补帧</strong> 与原生高刷弹幕，Android 端专注轻量流畅的原生硬解观影。
</p>

---

## ✨ 为什么选择 流帧直播 · Velo Live？

- 🎨 **告别杂乱与割裂，双端统一温润影院美学**：内置「温润亚麻陶瓷（浅色）」与「丝绒暗影院（深色）」双主题，Windows 与 Android 共享一致的交互逻辑与视觉质感，专注直播画面本身。
- ⚡ **PC 端真·120fps AI 实时补帧（N / A / I 全显卡自适应）**：基于纯 Rust 嵌入式后端与零侵入 `mpv` 播放内核，通过 Windows DXGI 自动识别本机显卡（NVIDIA RTX / AMD Radeon / Intel Arc / 核显），自动匹配 **TensorRT / DirectML / Vulkan / MVTools** 补帧后端，支持 **DRBA / RIFE / MVTools / RTX VSR** 与电竞 RCAS 锐化，将 60fps 游戏直播丝滑提升至 120fps。
- 🚀 **开箱即用，告别折腾环境**：PC 端内置三步引擎配置向导（内嵌 Public Domain 7-Zip 26.04 解压核心 + 多镜像测速 + 6 线程分片断点续传），零侵入独立部署，不影响本机日常影音播放器配置。
- 📱 **Android 原生丝滑体验**：纯 Kotlin + Jetpack Compose + Media3 ExoPlayer 打造，支持直播广场下拉刷新、竖屏/横屏无缝切换、横屏右侧「我的关注」常驻快切列表、系统画中画（PiP）小窗弹幕、左右滑动浅白磨砂亮度/音量条、弹幕关键词屏蔽与移动弱网连接自愈。
- 🔒 **100% 本地直连，开源透明**：无后端转发服务器、无数据收集与追踪，所有直播流、弹幕及用户主动登录的平台凭证均仅保存在本机。

---

## 📸 界面预览

### Windows PC 桌面端（浅色亚麻 / 深色丝绒）

| 直播广场 · 温润亚麻浅色 | 直播广场 · 丝绒暗影院深色 |
| :---: | :---: |
| ![PC Discover Light](docs/screenshots/pc-discover-light.png) | ![PC Discover Dark](docs/screenshots/pc-discover-dark.png) |

### Windows PC 直播间 · 1440p 60→120fps DRBA 实时补帧与高刷弹幕

![PC Live Room 120fps](docs/screenshots/pc-liveroom.png)

### Android 移动端（直播广场 · 竖屏实时弹幕 · 我的关注深色模式）

![Android Showcase](docs/screenshots/android-showcase.png)

---

## 🎯 双端核心能力一览

| 功能模块 | Windows PC 桌面端 (`LiveFlow/`) | Android 移动端 (`VeloAndroid/`) |
| :--- | :--- | :--- |
| **聚合平台** | 虎牙 / 斗鱼 / B站（广场分区、房间号与链接直达、我的关注；后续持续扩展） | 虎牙 / 斗鱼 / B站（广场下拉刷新、搜索直达、我的关注与实时开播检测） |
| **播放引擎** | 原生 Win32 托管 `mpv --wid` + 纯 Rust 零拷贝本地流中继 | Media3 ExoPlayer + MediaCodec 原生硬解 + FLV 音频头 0ms 自动修复 |
| **高帧与画质** | **DRBA 清晰/轻量、RIFE v4.6、MVTools、RTX VSR**、RCAS 锐化、自定义画面比例 | 原生蓝光/高帧率清晰度与多线路独立切换、自动/填充/拉伸比例切换 |
| **实时弹幕** | 纯 Rust 原生 WebSocket + 120Hz ASS 亚像素弹幕 + 右侧聊天室与本地发送栏 | 纯 Kotlin RFC 6455 TLS WebSocket 持续弹幕、字号/速度/10%–100%不透明度/区域、**关键词屏蔽** |
| **观影模式** | 窗口 / 窗口全屏 (`T`) / 真全屏 (`F`) / 置顶锁比例小窗 (`P`) / 实时画质监控 (`I`) / **一键无损录屏** | 竖屏 / 横屏全屏（**加大磨砂亮度与音量手势条** + **右侧常驻关注快切列表**）/ 系统 PiP 小窗（支持小窗弹幕） |
| **账号与网络** | B站扫码登录 / 斗鱼 Cookie 指引（仅本机使用）、直连/系统/自定义代理模式 | B站扫码（支持单机存图相册扫码）& 手机网页登录、斗鱼网页登录、IPv4 优先与断网自愈重试 |

---

## 📦 下载与快速使用

前往本仓库右侧 **[Releases](https://github.com/Nuanyouyou/Velo-Live/releases)** 页面下载对应平台的最新预编译包：

| 平台 | 文件名 | 说明 |
| :--- | :--- | :--- |
| **Windows x64（安装版 · 推荐）** | `Velo-Live-2.3.0-win-x64-setup.exe` | 标准中文向导安装包，自动创建开始菜单与桌面快捷方式 |
| **Windows x64（便携版）** | `Velo-Live-2.3.0-win-x64-portable.zip` | 解压后双击 `Velo.exe` 直接运行，无需安装 |
| **Android 8.0+（APK）** | `Velo-Live-1.5.0-android.apk` | 正式签名独立 APK，支持主流 Android 手机与平板 |

### PC 端显卡补帧速查建议
首次启动 PC 端时，**引擎配置向导**会自动识别你的显卡并给出推荐方案（默认安装至非 C 盘，可自由修改路径）：
- **NVIDIA RTX 显卡**：推荐 `vsNV` 满血方案 → 优先使用 **DRBA 清晰补帧（TensorRT FP16）** 或 **RTX VSR**；
- **AMD Radeon / Intel Arc 独显**：推荐标准 **DirectML** 方案 → 免编译开箱即用 **DRBA / RIFE 120fps**；
- **核显 / 轻薄本**：可使用 **MVTools CPU 流畅补帧** 或 **原画直出** 低功耗观影。
- 若本机已安装 [`hooke007/mpv_PlayKit`](https://github.com/hooke007/mpv_PlayKit)，向导会自动发现并一键关联，**无需重复下载**，且采用零侵入启动参数，绝不改动原有配置。

### PC 端常用快捷键
- `F` / `F11` / 双击画面：进入或退出全屏　｜　`T`：窗口内全屏　｜　`P`：迷你置顶小窗
- `Space`：暂停 / 恢复　｜　`M`：静音　｜　`D`：弹幕开关　｜　`I`：实时视频画质监控　｜　`Esc`：退出全屏

---

## 🛠️ 从源码自行构建

本仓库采用 Monorepo 统一管理双端源码：

```text
Velo-Live/
├── LiveFlow/        # Windows PC 桌面端（Tauri v2 + Pure Rust + Vue 3 + TypeScript + Tailwind v4）
├── VeloAndroid/     # Android 移动端（Kotlin + Jetpack Compose + Material 3 + Media3 ExoPlayer）
├── docs/            # 项目展示截图与文档资源
├── CHANGELOG.md     # 双端统一更新日志
└── LICENSE          # MIT 开源协议
```

### 1. 构建 Windows PC 桌面端
前置依赖：Node.js 20+、Rust 工具链（stable）、Windows WebView2。

```bash
cd LiveFlow
npm install
npm run tauri build
```
> 注：Release 构建请务必通过 `npm run tauri build`（或 `cargo build --release --features custom-protocol`）以启用内嵌前端资源。

### 2. 构建 Android 移动端
前置依赖：JDK 17、Android SDK（API 35/36）、Gradle 8.13+。

```bash
cd VeloAndroid
gradle assembleRelease --no-daemon
```
> 注：若未配置本地 `keystore.properties`，Gradle 会自动回退为 debug 签名以便开箱即编；正式分发可自行配置 `keystore.properties`（已被 `.gitignore` 排除，切勿提交私钥）。

---

## 🙏 开源组件与致谢

本项目站在众多优秀开源项目的肩膀上，特此致谢：
- [mpv](https://mpv.io/) & [hooke007/mpv_PlayKit](https://github.com/hooke007/mpv_PlayKit) — 强大的本地播放内核与 VapourSynth 补帧生态
- [VapourSynth](https://www.vapoursynth.com/) / [k7sfunc](https://github.com/hooke007/mpv_PlayKit) / DRBA / RIFE / MVTools — 实时光流与 AI 补帧算法
- [7-Zip](https://www.7-zip.org/) (`7zr.exe`, Public Domain) — PC 端引擎向导多算法 7z 解压支持
- [Tauri v2](https://tauri.app/) / [Rust](https://www.rust-lang.org/) / [Vue 3](https://vuejs.org/) / [Tailwind CSS](https://tailwindcss.com/)
- [Jetpack Compose](https://developer.android.com/compose) / [AndroidX Media3](https://developer.android.com/media/media3) / [OkHttp](https://square.github.io/okhttp/) / [ZXing](https://github.com/zxing/zxing)

---

## ⚖️ 免责声明与合规说明（Disclaimer）

1. **非商业开源学习性质**：本项目（流帧直播 / Velo Live）为完全免费、无广告、无商业盈利的开源技术学习与本地播放画质增强工具，仅用于编程学习（Rust / Tauri / VapourSynth / Jetpack Compose）与个人观影体验探索。
2. **不提供、不存储、不转播任何内容**：本软件仅在用户本地设备直接访问各平台公开的网页与播放接口，**不搭建任何中转或分发服务器，不存储、不缓存、不转播任何音视频流、封面或弹幕数据**。
3. **凭据隐私与账号安全**：用户可选择登录本人平台账号以解锁平台向登录用户提供的清晰度或功能；相关 Cookie / 登录凭据**仅保存在用户本机设备**，绝不上传至任何第三方服务器。本软件不提供任何破解付费内容、绕过付费订阅或破坏平台正常计费机制的功能。
4. **商标与知识产权归属**：软件中涉及的各直播平台名称、平台图标及直播内容版权均归其各自官方或内容创作者所有，本软件展示对应平台图标仅用于明确内容来源。请用户在遵守当地法律法规及对应直播平台《用户协议》的前提下合法使用本软件。
5. **权利人响应机制**：如任何直播平台方、内容创作者或相关权利人认为本项目的任何代码、接口适配或展示内容存在不妥之处，请通过本仓库 **Issues** 联系作者，作者将在核实后第一时间配合修改或下架对应模块。
6. **开源协议**：本项目源码基于 [MIT License](LICENSE) 发布，使用本项目即代表您已阅读并同意上述全部声明，因违规使用或二次商业分发产生的一切后果由使用者自行承担。
