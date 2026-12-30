<p align="center">
  <img src="https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@de07d50/docs/screenshots/hero-banner.png" alt="流帧直播 · Velo Live" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/Nuanyouyou/Velo-Live/releases"><img src="https://img.shields.io/badge/Windows-v2.3.13-C4622D?style=flat-square&logo=windows11&logoColor=white" alt="Windows v2.3.13" /></a>
  <a href="https://github.com/Nuanyouyou/Velo-Live/releases"><img src="https://img.shields.io/badge/Android-v1.5.2-3DDC84?style=flat-square&logo=android&logoColor=white" alt="Android v1.5.2" /></a>
  <img src="https://img.shields.io/badge/PC-Tauri%20v2%20%2B%20Rust%20%2B%20Vue%203-1C1917?style=flat-square" alt="PC Stack" />
  <img src="https://img.shields.io/badge/Mobile-Kotlin%20%2B%20Compose%20%2B%20Media3-1C1917?style=flat-square" alt="Android Stack" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue?style=flat-square" alt="MIT License" /></a>
</p>

<p align="center">
  <strong>🌐 语言 / Language：</strong> <b>简体中文</b> · <a href="README_TW.md">繁體中文</a> · <a href="README_EN.md">English</a>
</p>

<p align="center">
  <strong>流帧直播（Velo Live）</strong> 是一款免费开源、跨平台（Windows + Android）的多平台聚合直播与画质增强播放器。<br/>
  双端统一采用温润克制的 <strong>Atelier Cinema 影院美学</strong>，告别杂乱网页与广告干扰，专注直播画面本身。
</p>

---

## 🎬 PC 端多显卡自适应 120fps AI 实时补帧

市面上大多数聚合直播工具仅负责“把流放出来”，而 **流帧直播 · Velo Live（Windows PC 桌面端）** 围绕高刷显示器用户深度打造了开箱即用的 **实时 AI / 光流补帧管线**，同时也为只想看原画的用户提供 **轻量无补帧模式**：

- 🚀 **60fps → 120fps 肉眼可见的丝滑提升**：内置 **DRBA（清晰 / 轻量）**、**RIFE v4.6**、**MVTools**、**RTX VSR 超分** 与 **电竞 RCAS 锐化**，在 CS2、英雄联盟、无畏契约、三角洲行动、3A 主机游戏等高速运动画面中大幅消除拖影与卡顿感，配合 **120Hz 亚像素 ASS 弹幕** 同步丝滑滚动。
- 🖥️ **NVIDIA / AMD / Intel 全显卡自适应分级**：软件启动时通过 Windows DXGI 原生探测显卡型号、真实物理索引与主屏刷新率，高配高画质、低配同样稳帧不卡顿：
  - 🟢 **NVIDIA RTX 显卡（含 Tensor Core）**：高阶 RTX 自动匹配 `TensorRT FP16` 全分辨率 `DRBA 2×` 倍帧，支持独立 `RTX VSR` 超分与可选 **「补帧叠加 RTX VSR 超分」** 进阶开关（720p/低码率源推荐搭配 `MVT 2×` 或 `DRBA 轻量`），中端 RTX 推荐 `TensorRT DRBA 轻量`；
  - 🟠 **AMD Radeon / Intel Arc / 中端 GTX 独显**：自动路由至免编译 `DirectML GPU` 混合全分辨率管线（偶数帧与静态文字/HUD 100% 保留原生 1080p 锐度，奇数 AI 帧自适应缩放稳帧）；
  - 🔵 **GTX 1650 等入门独显 / 核显 / 轻薄本**：默认启用升级版 `MVTools MVT_MQ` 半像素高精光流（100% 原生 1080p、零显卡算力瓶颈），亦可体验低负载混合高画质 `DRBA 轻量`，或直接选择 **「纯净聚合直播版（不安装补帧，约 47 MB）」** 极速安装、原画直出；
  - 🛡️ **智能防卡顿护栏**：60Hz/75Hz 显示器观看 60fps 直播自动原画直出省电零掉帧（30fps 源仍补帧至 60fps），并内置运行期实时掉帧守护，算力不足时顶部一键平顺降档。
- ⚙️ **零侵入架构 + 三步自动部署向导**：通过运行时命令行与独立临时目录托管 `mpv`；首次启动内置三步向导（多镜像并发测速 + 6 线程分片断点续传 + 内嵌 Public Domain 7-Zip 26.04 解压），无需手动折腾 Python 或插件环境。

> [!IMPORTANT]
> **📌 关于 Windows 桌面端与 Android 移动端的定位说明**  
> - 🖥️ **Windows PC 桌面端**：支持 **多平台聚合 + 120fps AI / 光流实时补帧（可按需选择不安装补帧）+ 一键无损录屏**，充分发挥桌面显卡算力与高刷屏优势。  
> - 📱 **Android 移动端**：**不包含补帧功能**，专注于 **纯净、轻量、低功耗、无广告的多平台原生硬解聚合观影**，兼顾横竖屏操控手感、持续高并发弹幕与移动弱网稳定性。

---

## 📸 实机页面与核心功能导览

### ☀️ 1. Windows PC · 直播广场（温润亚麻浅色）

![Windows PC 直播广场浅色](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@859cda4/docs/screenshots/pc-discover-light.jpg)

- 🧭 **可折叠暖调左侧导航栏**：一键切换「直播广场」「我的关注」「正在播放」，支持虎牙、斗鱼、B站快捷直达；底部集成「偏好设置」与浅/深外观滑块切换。
- 🔎 **顶部跨平台胶囊搜索**：支持输入主播名称、房间号或直接粘贴三平台直播间链接秒进，一眼查看开播状态并直达直播间。
- 🎞️ **焦点赛事画报 + 分区精选网格**：顶部焦点大卡突出热门蓝光赛事与当前生效的补帧模式（如 `蓝光 50M` · `DRBA 2×`）；下方支持按热门分区流畅切换，卡片呈现实时热度、蓝光码率标签、所属分区与一键关注。
- 📟 **底部实时硬件状态条**：清晰展示当前识别的显卡、生效推理后端与显示器刷新率。

---

### 🌙 2. Windows PC · 直播广场（丝绒暗影院深色）

![Windows PC 直播广场深色](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@859cda4/docs/screenshots/pc-discover-dark.jpg)

- 🖤 **低眩光暖炭暗黑配色**：针对夜间观赛与长时间看直播专门调校的「丝绒暗影院」深色材质，搭配温润琥珀金高亮，告别生硬刺眼的纯黑高对比。
- 🎨 **丝滑主题过渡**：支持在左下角、顶栏快捷图标或偏好设置中无缝切换浅色、深色或跟随 Windows 系统自动切换。

---

### 🎥 3. Windows PC · 120fps AI 补帧直播间（实机界面）

![Windows PC 120fps 补帧直播间](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@859cda4/docs/screenshots/pc-liveroom.png)

> *注：为避免公开仓库展示第三方实时直播版权画面，下方演示图已将视频流区域替换为柔和影院渐变舞台，外围界面、帧率遥测、播控坞与实时聊天均为实机界面。*

- 📊 **实时画质与补帧帧率遥测**：直播间顶栏实时显示源分辨率、补帧前后帧率与码率（如图中 `1440p · 60→120fps · 2.1 Mbps`），点击或按 `I` 键呼出通透半透明视频监控浮窗。
- 🎛️ **底部一体化悬浮播控坞**：集成暂停/恢复、刷新、🔴 **一键无损录屏**（纯 Rust 流中继直采无损 `.flv`，零转码、时间戳自动归零，支持在设置中自定义保存路径并一键打开所在文件夹）、音量控制、**线路与清晰度独立切换**、**`DRBA 2× / MVT 2× / RTX VSR` 补帧模式热切**、画面比例切换（自动/填充/拉伸/16:9/4:3）、弹幕开关与样式精调。
- 🪟 **多形态观影模式**：右下角快捷切换 **窗口全屏 (`T`)**、**置顶锁比例迷你小窗 (`P`)**、**真全屏悬浮 HUD (`F`)**，拖拽边框实时自适应缩放且丝滑零卡顿。
- 💬 **右侧三合一抽屉 + 底部弹幕发送栏**：支持「聊天」「弹幕设置（字号/透明度/屏幕占比/粗体/描边/屏蔽词）」「画面调校（RCAS 锐化/色彩）」随时调节；右下角配备与左侧播控栏等高齐平的弹幕发送栏，发出的弹幕同步上屏 120Hz 飘屏与聊天流。

---

### ⚙️ 4. Windows PC · 偏好设置与硬件调校

![Windows PC 偏好设置](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@859cda4/docs/screenshots/pc-settings.jpg)

- 🗂️ **清晰分类的左侧设置导航**：涵盖「常规与外观」「账号与高画质」「播放与补帧」「快捷键与硬件」「关于流帧直播」五大板块。
- 🖼️ **可视化三卡片主题切换**：直观预览并切换「温润亚麻陶瓷」「丝绒暗影院」「跟随系统外观」。
- 🔧 **高度可定制体验**：自由设置启动默认页、默认平台、直播广场显示平台与 **自定义无损录屏保存路径**；内置 **B站扫码登录**、**斗鱼 Cookie 指引**、**直连/系统/自定义代理切换**、**补帧 3 秒速选指南**、一键硬件环境诊断复制以及 **GitHub 主页 / Issues 反馈直达入口**。

---

### 📱 5. Android 移动端 · 直播广场 / 我的关注 / 偏好设置（双主题实拍）

![Android 移动端四屏联展](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@35de4a7/docs/screenshots/android-showcase-main.png)

- ☀️🌙 **直播广场（左一、左二 · 亚麻浅色 & 丝绒深色）**：延续桌面端温润影院美学，顶部集成 **主播名/房间号全平台搜索** 与一键主题切换；支持虎牙/斗鱼/B站弹簧滑块平滑切台、下拉刷新实时剔除已下播房间、焦点赛事大卡与横向黄金比例双列小卡（左上蓝光码率、左下实时热度、右上跳动爱心一键关注）。
- ❤️ **我的关注（右二 · 丝绒深色）**：实时同步全平台开播状态，顶部一眼掌握开播人数并通过横向头像光环一键进房，清晰区分「正在热播（🟢 绿点）」与「暂未开播（🔴 红点）」，支持全部/直播中/未开播快速筛选。
- ⚙️ **偏好设置（右一 · 亚麻浅色）**：提供三态可视化主题卡片、启动默认平台、**B站官方扫码（单机存图相册扫码）& 网页登录**、**斗鱼手机网页一键登录**、默认画质与后台自动小窗画中画、弹幕不透明度（低至 10%）与关键词屏蔽管理，以及关于卡片内的 **GitHub 主页与 Issues 反馈入口**。

---

### 🎬 6. Android 移动端 · 竖屏聊天与横屏沉浸观赛

![Android 竖屏与横屏直播间](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@35de4a7/docs/screenshots/android-showcase-player.png)

- 📐 **竖屏直播间（左）**：上方 16:9 原生硬解舞台支持右上角 **线路与画质独立选单**、左下实时人气、右下快捷切换 **系统画中画小窗（支持小窗显示弹幕）** 与横屏全屏；下方展示主播信息卡片、高并发持续滚动聊天流，底部配备「弹幕设置」（字号/速度/区域/不透明度/关键词屏蔽）与快捷发弹幕栏。
- 📺 **横屏沉浸观赛（右）**：极简透明顶部信息条（标题、主播人气、实时时间与电量）；画面左侧上下滑动平滑调节 **屏幕亮度**、右侧上下滑动调节 **媒体音量**（通透磨砂竖向胶囊条，松手自动隐藏）；右下角集齐画质切换、画面比例、弹幕设置、**「我的关注」右侧常驻快切列表**、画中画小窗与退出横屏。
- 🔊 **底层稳定性保障**：内置 **虎牙 FLV 音频头 0ms 自动修复**（根治部分线路进房无声）、纯 Kotlin 无压缩 RFC 6455 TLS 弹幕长连接，以及 **IPv4 优先 + 弱网断连自愈连接池**。

---

## 🎯 双端核心能力对比

| 功能模块 | 🖥️ Windows PC 桌面端 · Velo Live | 📱 Android 移动端 · Velo Live |
| :--- | :--- | :--- |
| 🌐 **聚合平台** | 虎牙 / 斗鱼 / B站（广场分区、**搜主播名/房间号/链接**、我的关注） | 虎牙 / 斗鱼 / B站（广场下拉刷新、**全平台搜主播名/房间号**、我的关注） |
| 🎞️ **播放核心** | 原生 Win32 托管 `mpv --wid` + 纯 Rust 零拷贝本地流中继 | Media3 ExoPlayer + MediaCodec 原生硬解 + FLV 音频头 0ms 自动修复 |
| ⚡ **AI 120fps 补帧** | **支持**：DRBA 清晰/轻量、RIFE v4.6、MVTools、RTX VSR（可选不安装补帧的 47MB 轻量版） | **不含补帧**（专注轻量、低功耗、纯净原生硬解观影） |
| 💬 **实时弹幕** | 纯 Rust 原生 WebSocket + 120Hz ASS 亚像素弹幕 + 右侧聊天室与发送栏 | 纯 Kotlin RFC 6455 TLS WebSocket 持续弹幕、10%–100% 不透明度、**关键词屏蔽** |
| 🪟 **观影模式** | 60fps 实时缩放窗口 / 窗口全屏 (`T`) / 真全屏 (`F`) / 置顶小窗 (`P`) / 透明画质监控 (`I`) / **自定义路径无损录屏** | 竖屏 / 横屏全屏（滑动亮度音量条 + **右侧常驻关注快切列表**）/ 系统 PiP 小窗弹幕 |
| 🔐 **账号与反馈** | B站扫码登录 / 斗鱼 Cookie 指引（仅本机使用）、直连/系统/自定义代理、内置 GitHub / Issues 反馈 | B站扫码（支持单机存图相册扫码）& 手机网页登录、斗鱼网页登录、IPv4 优先弱网自愈、内置 GitHub / Issues 反馈 |

---

## 📦 下载与快速上手

前往本仓库右侧 **[Releases](https://github.com/Nuanyouyou/Velo-Live/releases)** 页面下载最新预编译安装包：

| 平台 | 文件名 | 说明 |
| :--- | :--- | :--- |
| 🖥️ **Windows x64（安装版 · 推荐）** | `Velo-Live-2.3.13-win-x64-setup.exe` | 标准中文向导安装包，首次启动可一键安装补帧引擎或选择「不装补帧（47MB 轻量版）」，内置国内加速自动更新 |
| 📁 **Windows x64（绿色便携版）** | `Velo-Live-2.3.13-win-x64-portable.zip` | 解压后双击 `Velo.exe` 直接运行，免安装 |
| 📱 **Android 8.0+（正式签名 APK）** | `Velo-Live-1.5.2-android.apk` | 独立正式签名全架构通用安装包，内置国内加速直下覆盖更新 |

### ⌨️ PC 端常用快捷键
- `F` / `F11` / 双击画面：切换或退出全屏　｜　`T`：窗口内全屏　｜　`P`：迷你置顶小窗
- `Space`：暂停 / 恢复　｜　`M`：静音　｜　`D`：弹幕开关　｜　`I`：实时视频画质监控　｜　`Esc`：退出全屏

---

## 🛠️ 从源码自行构建

本仓库采用 Monorepo 统一管理双端源码：

```text
Velo-Live/
├── VeloLive/        # Windows PC 桌面端（Tauri v2 + Pure Rust + Vue 3 + TypeScript + Tailwind v4）
├── VeloAndroid/     # Android 移动端（Kotlin + Jetpack Compose + Material 3 + Media3 ExoPlayer）
├── docs/            # 项目展示截图与文档资源
├── version.json     # 双端应用内更新清单（经由 jsDelivr / gh-proxy 国内零限流分发）
├── CHANGELOG.md     # 双端统一更新日志
└── LICENSE          # MIT 开源协议
```

### 🖥️ 1. 构建 Windows PC 桌面端
前置依赖：Node.js 20+、Rust 工具链（stable）、Windows WebView2。

```bash
cd VeloLive
npm install
npm run tauri build
```
> 注：Release 构建请务必使用 `npm run tauri build`（或 `cargo build --release --features custom-protocol`）以启用内嵌前端资源。

### 📱 2. 构建 Android 移动端
前置依赖：JDK 17、Android SDK（API 35/36）、Gradle 8.13+。

```bash
cd VeloAndroid
gradle assembleRelease --no-daemon
```
> 注：若未配置本地 `keystore.properties`，Gradle 会自动回退为 debug 签名以便开箱即编；正式分发可自行配置 `keystore.properties`（已被 `.gitignore` 排除，切勿提交私钥）。

---

## 🙏 开源组件与致谢

- 🎬 [mpv](https://mpv.io/) & [hooke007/mpv_PlayKit](https://github.com/hooke007/mpv_PlayKit) — 强大的本地播放内核与 VapourSynth 补帧生态
- ✨ [VapourSynth](https://www.vapoursynth.com/) / k7sfunc / DRBA / RIFE / MVTools — 实时光流与 AI 补帧算法
- 📦 [7-Zip](https://www.7-zip.org/) (`7zr.exe`, Public Domain) — PC 端引擎向导多算法 7z 解压支持
- 🦀 [Tauri v2](https://tauri.app/) / [Rust](https://www.rust-lang.org/) / [Vue 3](https://vuejs.org/) / [Tailwind CSS](https://tailwindcss.com/)
- 🤖 [Jetpack Compose](https://developer.android.com/compose) / [AndroidX Media3](https://developer.android.com/media/media3) / [OkHttp](https://square.github.io/okhttp/) / [ZXing](https://github.com/zxing/zxing)

---

## ⚖️ 免责声明与合规说明（Disclaimer）

1. **非商业开源学习性质**：本项目（流帧直播 / Velo Live）为完全免费、无广告、无商业盈利的开源技术学习与本地播放画质增强工具，仅用于编程学习（Rust / Tauri / VapourSynth / Jetpack Compose）与个人观影体验探索。
2. **不提供、不存储、不转播任何内容**：本软件仅在用户本地设备直接访问各平台公开的网页与播放接口，**不搭建任何中转或分发服务器，不存储、不缓存、不转播任何音视频流、封面或弹幕数据**。
3. **凭据隐私与账号安全**：用户可选择登录本人平台账号以解锁平台向登录用户提供的清晰度或功能；相关 Cookie / 登录凭据**仅保存在用户本机设备**，绝不上传至任何第三方服务器。本软件不提供任何破解付费内容、绕过付费订阅或破坏平台正常计费机制的功能。
4. **商标与知识产权归属**：软件中涉及的各直播平台名称、平台图标及直播内容版权均归其各自官方或内容创作者所有，本软件展示对应平台图标仅用于明确内容来源。请用户在遵守当地法律法规及对应直播平台《用户协议》的前提下合法使用本软件。
5. **权利人响应机制**：如任何直播平台方、内容创作者或相关权利人认为本项目的任何代码、接口适配或展示内容存在不妥之处，请通过本仓库 **Issues** 联系作者，作者将在核实后第一时间配合修改或下架对应模块。
6. **开源协议**：本项目源码基于 [MIT License](LICENSE) 发布，使用本项目即代表您已阅读并同意上述全部声明，因违规使用或二次商业分发产生的一切后果由使用者自行承担。
