<p align="center">
  <img src="https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@de07d50/docs/screenshots/hero-banner.png" alt="Velo Live" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/Nuanyouyou/Velo-Live/releases"><img src="https://img.shields.io/badge/Windows-v2.3.13-C4622D?style=flat-square&logo=windows11&logoColor=white" alt="Windows v2.3.13" /></a>
  <a href="https://github.com/Nuanyouyou/Velo-Live/releases"><img src="https://img.shields.io/badge/Android-v1.5.2-3DDC84?style=flat-square&logo=android&logoColor=white" alt="Android v1.5.2" /></a>
  <img src="https://img.shields.io/badge/PC-Tauri%20v2%20%2B%20Rust%20%2B%20Vue%203-1C1917?style=flat-square" alt="PC Stack" />
  <img src="https://img.shields.io/badge/Mobile-Kotlin%20%2B%20Compose%20%2B%20Media3-1C1917?style=flat-square" alt="Android Stack" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue?style=flat-square" alt="MIT License" /></a>
</p>

<p align="center">
  <strong>🌐 Language:</strong> <a href="README.md">简体中文</a> · <a href="README_TW.md">繁體中文</a> · <b>English</b>
</p>

<p align="center">
  <strong>Velo Live (流帧直播)</strong> is a free, open-source, cross-platform (Windows + Android) multi-platform live stream aggregator and video enhancement player.<br/>
  Crafted with a unified, warm, and restrained <strong>Atelier Cinema</strong> aesthetic on both desktop and mobile—free from cluttered web pages and ads, keeping the focus strictly on the stream.
</p>

---

## 🎬 Adaptive Multi-GPU 120fps AI Frame Interpolation (Windows PC)

While most live stream aggregators simply play raw streams, **Velo Live for Windows PC** is purpose-built for high-refresh-rate monitors with an out-of-the-box **real-time AI & optical-flow frame interpolation pipeline**, while also offering a **lightweight no-interpolation mode** for users who only want clean original playback:

- 🚀 **Silky-Smooth 60fps → 120fps Motion**: Built-in **DRBA (Standard / Lite)**, **RIFE v4.6**, **MVTools**, **NVIDIA RTX VSR Super Resolution**, and **FidelityFX RCAS sharpening** dramatically eliminate motion blur and judder in fast-paced games (CS2, League of Legends, Valorant, Delta Force, AAA console titles), paired with **120Hz sub-pixel ASS danmaku** scrolling.
- 🖥️ **Automatic Multi-Vendor GPU Tiering (NVIDIA / AMD / Intel)**: Uses native Windows DXGI detection at startup to identify GPU models, physical adapter indices, and display refresh rates—delivering full quality on high-end cards and rock-solid smoothness on entry-level hardware:
  - 🟢 **NVIDIA RTX GPUs (with Tensor Cores)**: High-tier RTX cards automatically match full-resolution `TensorRT FP16` `DRBA 2×`, supporting standalone `RTX VSR` and an optional **Interpolation + RTX VSR Stacking** toggle (great with `MVT 2×` or `DRBA Lite` on 720p/low-bitrate streams); mid-tier RTX cards default to `TensorRT DRBA Lite`.
  - 🟠 **AMD Radeon / Intel Arc / Mid-Tier GTX dGPUs**: Automatically route to zero-compile `DirectML GPU` hybrid full-resolution pipelines (preserving 100% native 1080p even frames and static HUD/text sharpness while adaptively scaling odd AI frames for steady 120fps).
  - 🔵 **Entry dGPUs (GTX 1650, RX 6400) / iGPUs / Ultrabooks**: Default to upgraded `MVTools MVT_MQ` per-pixel FlowFPS optical flow (100% native 1080p even frames, zero GPU bottleneck), while also supporting lightweight `DRBA Lite` / FP16 `RIFE 2×` DirectML—or choose the **Pure Aggregator Pack (~47 MB, no interpolation)** for instant, ultra-light playback.
  - 🛡️ **Smart Anti-Stutter Guardrails**: Automatically passes through 60fps streams on 60Hz/75Hz displays to save power (while still interpolating 30fps streams to 60fps), and includes a runtime frame-drop guard offering one-click smooth tier downgrade if hardware load spikes.
- ⚙️ **Zero-Intrusion Architecture + 3-Step Auto-Setup Wizard**: Manages `mpv` purely via runtime CLI flags and an isolated temp directory without touching existing local player configs. Features multi-mirror speed-testing, 6-thread HTTP Range resumable downloads, and an embedded Public Domain **7-Zip 26.04** extractor—zero manual Python or plugin setup required.

> [!IMPORTANT]
> **📌 Platform Scope: Windows Desktop vs. Android Mobile**  
> - 🖥️ **Windows PC Desktop**: Multi-platform aggregation + **real-time 120fps AI / optical-flow interpolation** (optional, skippable) + **one-click lossless recording**, harnessing desktop GPU compute and high-refresh monitors.  
> - 📱 **Android Mobile**: **Does not include frame interpolation.** Focuses exclusively on a **clean, lightweight, low-power, ad-free native hardware-decoded live aggregator**, optimized for portrait/landscape ergonomics, sustained high-concurrency danmaku, and weak mobile networks.

---

## 📸 Screenshots & Feature Tour

### ☀️ 1. Windows PC · Discover Plaza (Warm Linen Light)

![Windows PC Discover Light](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@859cda4/docs/screenshots/pc-discover-light.jpg)

- 🧭 **Collapsible Warm Left Rail**: Quick navigation across Discover, Following, and Now Playing, with direct shortcuts to Huya, Douyu, and Bilibili plus Settings and a Light/Dark theme slider at the bottom.
- 🔎 **Unified Cross-Platform Search Pill**: Search by streamer name, room ID, or paste a room URL from any supported platform to check live status and jump straight in.
- 🎞️ **Featured Hero Poster + Category Grid**: Highlights top Blu-ray broadcasts alongside the active interpolation engine (e.g. `Blu-ray 50M` · `DRBA 2×`), with smooth category switching, viewer counts, bitrate badges, category tags, and one-click follow.
- 📟 **Live Hardware Status Bar**: Displays the detected primary GPU, active inference backend, and monitor refresh rate at a glance.

---

### 🌙 2. Windows PC · Discover Plaza (Velvet Cinema Dark)

![Windows PC Discover Dark](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@859cda4/docs/screenshots/pc-discover-dark.jpg)

- 🖤 **Low-Glare Warm Charcoal Palette**: Tailored for late-night viewing with warm amber highlights instead of harsh pure-black high-contrast glare.
- 🎨 **Fluid Theme Transitions**: Switch seamlessly between Light, Dark, or Follow Windows System from the sidebar, title bar, or Settings.

---

### 🎥 3. Windows PC · 120fps AI Live Room

![Windows PC 120fps Live Room](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@859cda4/docs/screenshots/pc-liveroom.png)

> *Note: To avoid displaying copyrighted third-party live footage in a public repository, the video stage below uses a soft cinema gradient placeholder. All surrounding UI, telemetry, control dock, and live chat are real application captures.*

- 📊 **Real-Time Telemetry & Monitor Overlay**: Top bar displays live source resolution, interpolated FPS, and bitrate (e.g. `1440p · 60→120fps · 2.1 Mbps`). Click or press `I` to open the translucent stats monitor overlay.
- 🎛️ **All-in-One Control Dock**: Pause/resume, refresh, 🔴 **one-click lossless recording** (pure Rust stream relay writing zero-reencode `.flv` files with zero-based timestamps and custom save folder), volume slider, **independent CDN line & quality selectors**, hot-switching **`DRBA 2× / MVT 2× / RTX VSR`**, aspect ratio presets (Auto / Fill / Stretch / 16:9 / 4:3), and danmaku controls.
- 🪟 **Versatile Viewing Modes**: Instantly toggle **Window Fullscreen (`T`)**, **Always-on-Top Aspect-Locked Mini Window (`P`)**, and **True Fullscreen Floating HUD (`F`)**, with smooth real-time border resizing.
- 💬 **3-in-1 Right Drawer + Danmaku Input Bar**: Switch between Live Chat, Danmaku Settings (font size, opacity, screen area, bold, outline, keyword blocklist), and Visual Tuning (RCAS sharpness, color). Includes a flush bottom input bar synced to both 120Hz ASS overlay and chat feed.

---

### ⚙️ 4. Windows PC · Preferences & Hardware Tuning

![Windows PC Preferences](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@859cda4/docs/screenshots/pc-settings.jpg)

- 🗂️ **Categorized Settings Sidebar**: Organized into General & Appearance, Accounts & High Quality, Playback & Interpolation, Shortcuts & Hardware, and About Velo Live.
- 🖼️ **Visual 3-Card Theme Picker**: Preview and switch between Warm Linen, Velvet Cinema, and System Auto.
- 🔧 **Deep Customization**: Configure default landing page, default platform, visible discover platforms, and **custom lossless recording directory**; built-in **Bilibili QR login**, **Douyu Cookie guide**, **Direct / System / Custom proxy modes**, **3-second interpolation picker guide**, one-click hardware diagnostics copy, and **GitHub / Issues feedback links**.

---

### 📱 5. Android Mobile · Discover / Following / Preferences (Light & Dark)

![Android Mobile 4-Screen Showcase](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@35de4a7/docs/screenshots/android-showcase-main.png)

- ☀️🌙 **Discover Plaza (Left two · Light & Dark)**: Shares the warm Atelier Cinema design language with **cross-platform streamer/room search**, spring-animated platform switcher, pull-to-refresh to clear offline streams, featured hero card, and golden-ratio 2-column stream cards.
- ❤️ **Following (Third · Dark)**: Real-time live status sync across platforms with an avatar quick-jump strip, clear live (🟢) vs. offline (🔴) indicators, and All / Live / Offline filters.
- ⚙️ **Preferences (Right · Light)**: 3-mode visual theme cards, default platform, **Bilibili official QR login (supports saving QR to gallery for single-device scanning) & Web login**, **Douyu one-tap mobile Web login**, default quality & auto-PiP, danmaku opacity (down to 10%) & keyword blocklist, plus **GitHub & Issues links**.

---

### 🎬 6. Android Mobile · Portrait Chat & Landscape Cinema

![Android Portrait and Landscape Player](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@35de4a7/docs/screenshots/android-showcase-player.png)

- 📐 **Portrait Live Room (Left)**: Top 16:9 native hardware-decoded stage with independent **Line & Quality picker**, viewer badge, **System PiP (with optional PiP danmaku)**, and fullscreen toggle; below sits the streamer info bar, sustained auto-scrolling live chat, danmaku settings drawer, and chat input.
- 📺 **Landscape Immersive Mode (Right)**: Minimal transparent top status bar (title, viewers, clock, battery); vertical swipe on the left adjusts **screen brightness** and on the right adjusts **media volume** with frosted translucent capsule indicators; bottom-right dock includes quality, aspect ratio, danmaku settings, **pinned Following quick-switch drawer**, PiP, and exit fullscreen.
- 🔊 **Rock-Solid Playback Engine**: Features **0ms Huya FLV audio header auto-fix** (preventing silent rooms on faulty CDN headers), pure Kotlin uncompressed RFC 6455 TLS WebSocket danmaku, and an **IPv4-first self-healing network pool** for unstable mobile networks.

---

## 🎯 Cross-Platform Feature Matrix

| Feature | 🖥️ Windows PC · Velo Live | 📱 Android · Velo Live |
| :--- | :--- | :--- |
| 🌐 **Platforms** | Huya / Douyu / Bilibili (Discover, **Search by Name / ID / URL**, Following) | Huya / Douyu / Bilibili (Pull-to-Refresh, **Global Name / ID Search**, Following) |
| 🎞️ **Playback Core** | Native Win32 embedded `mpv --wid` + Pure Rust zero-copy local stream relay | Media3 ExoPlayer + MediaCodec native HW decode + 0ms FLV audio header fix |
| ⚡ **120fps AI Interpolation** | **Supported**: DRBA Standard/Lite, RIFE v4.6, MVTools, RTX VSR (optional 47MB no-interpolation pack) | **Not included** (focused on lightweight, low-power native HW playback) |
| 💬 **Live Danmaku** | Pure Rust native WebSocket + 120Hz ASS sub-pixel overlay + Chat drawer | Pure Kotlin RFC 6455 TLS WebSocket, 10%–100% opacity, **Keyword Blocklist** |
| 🪟 **Viewing Modes** | Smooth resizable window / Window FS (`T`) / Fullscreen (`F`) / Mini (`P`) / Stats HUD (`I`) / **Lossless `.flv` Recording** | Portrait / Landscape (swipe brightness & volume + **Pinned Following Drawer**) / System PiP with danmaku |
| 🔐 **Accounts & Network** | Bilibili QR / Douyu Cookie (local only), Direct / System / Custom Proxy, In-app Updater & Issues link | Bilibili QR & Web login, Douyu Web login, IPv4-first self-healing pool, In-app Updater & Issues link |

---

## 📦 Download & Quick Start

Download the latest prebuilt installers from the **[Releases](https://github.com/Nuanyouyou/Velo-Live/releases)** page:

| Platform | File Name | Description |
| :--- | :--- | :--- |
| 🖥️ **Windows x64 (Installer · Recommended)** | `Velo-Live-2.3.13-win-x64-setup.exe` | Standard NSIS setup wizard; first launch installs an auto-matched interpolation engine or the 47MB lightweight pack, with mirror-accelerated in-app updates |
| 📁 **Windows x64 (Portable ZIP)** | `Velo-Live-2.3.13-win-x64-portable.zip` | Unzip and launch `Velo.exe` directly, no installation required |
| 📱 **Android 8.0+ (Signed APK)** | `Velo-Live-1.5.2-android.apk` | Universal release-signed APK with mirror-accelerated in-app auto-update |

### ⌨️ Windows PC Shortcuts
- `F` / `F11` / Double-click video: Toggle Fullscreen　｜　`T`: Window Fullscreen　｜　`P`: Mini Always-on-Top Window
- `Space`: Play / Pause　｜　`M`: Mute　｜　`D`: Toggle Danmaku　｜　`I`: Live Stats Monitor　｜　`Esc`: Exit Fullscreen

---

## 🛠️ Build from Source

Both desktop and mobile codebases live in this unified monorepo:

```text
Velo-Live/
├── VeloLive/        # Windows PC Desktop (Tauri v2 + Pure Rust + Vue 3 + TypeScript + Tailwind v4)
├── VeloAndroid/     # Android Mobile (Kotlin + Jetpack Compose + Material 3 + Media3 ExoPlayer)
├── docs/            # Showcase screenshots and documentation assets
├── version.json     # In-app auto-update manifest (served via jsDelivr / gh-proxy)
├── CHANGELOG.md     # Unified release changelog
└── LICENSE          # MIT License
```

### 🖥️ 1. Build Windows PC Desktop
Prerequisites: Node.js 20+, Rust toolchain (stable), Windows WebView2.

```bash
cd VeloLive
npm install
npm run tauri build
```
> Note: Always use `npm run tauri build` (or `cargo build --release --features custom-protocol`) for release builds so bundled frontend assets are embedded properly.

### 📱 2. Build Android Mobile
Prerequisites: JDK 17, Android SDK (API 35/36), Gradle 8.13+.

```bash
cd VeloAndroid
gradle assembleRelease --no-daemon
```
> Note: Without a local `keystore.properties`, Gradle automatically falls back to debug signing for instant local builds. For official distribution, configure your own `keystore.properties` (gitignored—never commit private keys).

---

## 🙏 Open-Source Acknowledgments

- 🎬 [mpv](https://mpv.io/) & [hooke007/mpv_PlayKit](https://github.com/hooke007/mpv_PlayKit) — Powerful local playback engine and VapourSynth interpolation ecosystem
- ✨ [VapourSynth](https://www.vapoursynth.com/) / k7sfunc / DRBA / RIFE / MVTools — Real-time optical-flow and AI frame interpolation algorithms
- 📦 [7-Zip](https://www.7-zip.org/) (`7zr.exe`, Public Domain) — Multi-algorithm 7z extraction inside the PC setup wizard
- 🦀 [Tauri v2](https://tauri.app/) / [Rust](https://www.rust-lang.org/) / [Vue 3](https://vuejs.org/) / [Tailwind CSS](https://tailwindcss.com/)
- 🤖 [Jetpack Compose](https://developer.android.com/compose) / [AndroidX Media3](https://developer.android.com/media/media3) / [OkHttp](https://square.github.io/okhttp/) / [ZXing](https://github.com/zxing/zxing)

---

## ⚖️ Disclaimer & Compliance

1. **Non-Commercial & Educational Purpose**: Velo Live is a completely free, ad-free, non-commercial open-source project created for technical learning (Rust / Tauri / VapourSynth / Jetpack Compose) and personal viewing enhancement.
2. **No Hosting, Storage, or Rebroadcasting of Content**: The application accesses publicly available web and stream endpoints directly from the user's local device. **It operates no relay or redistribution servers, and never stores, caches, or rebroadcasts any video/audio streams, thumbnails, or danmaku data.**
3. **Credential Privacy & Account Safety**: Users may optionally sign in to their own accounts to access quality tiers or features officially offered to logged-in users. All cookies and credentials are **stored strictly on the local device** and are never uploaded to third-party servers. This software does not unlock paid content, bypass subscriptions, or interfere with platform billing.
4. **Trademarks & Intellectual Property**: All platform names, logos, and broadcast content belong to their respective owners and creators; platform icons are displayed solely to identify the content source. Please use this software in compliance with local laws and each platform's Terms of Service.
5. **Rights Holder Takedown / Contact**: If any platform, creator, or rights holder has concerns regarding any code, interface adaptation, or displayed asset in this repository, please open an **Issue** on GitHub and the author will promptly review and address or remove the relevant module.
6. **License**: Released under the [MIT License](LICENSE). By using this project, you acknowledge and agree to the terms above and assume full responsibility for your usage.
