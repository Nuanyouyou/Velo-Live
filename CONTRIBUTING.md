# Contributing to Velo Live / 参与流帧直播贡献指南

[English](#english) · [简体中文](#简体中文)

Thank you for your interest in **Velo Live (流帧直播)**! Whether you are fixing a bug, improving multi-GPU interpolation pipelines, adding platform support, or improving translations, contributions are warmly welcome.

---

<a id="english"></a>

## English

### Repository Structure

This repository is a unified monorepo containing both desktop and mobile clients:

```text
Velo-Live/
├── VeloLive/                  # Windows Desktop (Rust + Tauri v2 + Vue 3 + TypeScript + VapourSynth)
│   ├── src/                   # Vue 3 + Tailwind CSS v4 frontend
│   ├── src-tauri/src/         # Rust backend (stream parsers, FLV relay/recorder, mpv host, DXGI GPU tiering)
│   └── backend/runtime_assets/# VapourSynth 2x interpolation scripts (DRBA / RIFE / MVTools)
├── VeloAndroid/               # Android Mobile (Native Kotlin + Jetpack Compose + Media3 ExoPlayer)
├── docs/screenshots/          # README visual assets
├── .github/workflows/         # Automated CI checks
├── README.md                  # Default documentation (Simplified Chinese)
├── README_EN.md               # English documentation
├── README_TW.md               # Traditional Chinese documentation
├── SECURITY.md                # Security policy
└── version.json               # In-app updater release manifest
```

### Development & Local Verification

#### 1. Windows PC Desktop (`VeloLive/`)

Prerequisites: **Node.js 20+**, **Rust stable**, and **Microsoft Edge WebView2** (pre-installed on Windows 10/11).

```powershell
cd VeloLive
npm ci

# Frontend type-check & production bundle
npm run build

# Rust backend check & offline unit tests
cd src-tauri
cargo check --features custom-protocol
cargo test --lib classify_nvidia_amd_intel_gpus_accurately
cargo test --lib semver_comparison_works

# Full desktop installer build (always build with custom-protocol via tauri CLI)
cd ..
npm run tauri build
```

#### 2. Android Mobile (`VeloAndroid/`)

Prerequisites: **JDK 17**, **Android SDK (API 36)**, and **Gradle 8.13** (or Android Studio).

```bash
cd VeloAndroid
gradle assembleDebug --no-daemon
```

> Contributors do not need a release keystore—`app/build.gradle.kts` automatically falls back to debug signing when `keystore.properties` is absent.

#### 3. VapourSynth Pipeline Scripts (`VeloLive/backend/runtime_assets/`)

```bash
python3 -m py_compile VeloLive/backend/runtime_assets/*.vpy
```

### Ways to Contribute

- **Bug Fixes & Stability**: Stream parsing edge cases, FLV/HLS/danmaku resilience, Win32 viewport/fullscreen polish, and Media3 playback fixes.
- **GPU Interpolation Tuning**: Real-world performance profiling across NVIDIA, AMD, and Intel GPUs without intrusive modifications to user-installed `mpv` configs.
- **Platform Adapters**: Clean, modular implementations for additional live-streaming platforms (read-only playback & danmaku).
- **Testing & Automation**: Unit tests for binary parsers, hardware routing, and CI improvements.
- **Documentation & Localization**: Keeping `README.md`, `README_EN.md`, and `README_TW.md` accurate and clear.

### Pull Request Guidelines

1. Fork the repository and create a descriptive branch (e.g., `fix/huya-flv-header` or `feat/ci-parser-tests`).
2. Keep PRs focused and well-scoped; describe the root cause and verification steps in the PR description.
3. Ensure all CI checks (`scripts-and-manifest`, `pc-windows`, `android-debug`) pass.
4. **Hard Rules**:
   - **Never commit** personal cookies, tokens, keystores (`*.jks`, `keystore.properties`), `local.properties`, or local machine paths.
   - Keep `VeloLive` zero-intrusion toward external `mpv` installations (`--glsl-shaders-clr`, `--load-auto-profiles=no`, runtime-only script injection).
   - Keep `VeloAndroid` strictly focused on clean, ad-free native hardware playback (no Root / vendor MEMC hacks).

---

<a id="简体中文"></a>

## 简体中文

感谢关注并参与 **流帧直播 · Velo Live**！无论是修复协议/播放器 Bug、优化多显卡补帧性能、扩展直播平台适配，还是完善文档与多语言翻译，都非常欢迎。

### 仓库结构

- `VeloLive/`：Windows PC 桌面端（Rust + Tauri v2 + Vue 3 + TypeScript + VapourSynth）
- `VeloAndroid/`：Android 移动端（原生 Kotlin + Jetpack Compose + Media3 ExoPlayer）
- `.github/workflows/`：GitHub Actions 自动化构建与检查

### 本地构建与验证

- **PC 桌面端**（需要 Node.js 20+ 与 Rust 稳定版）：
  - 在 `VeloLive/` 执行 `npm ci` 与 `npm run build` 检查前端类型与打包；
  - 在 `VeloLive/src-tauri/` 执行 `cargo check --features custom-protocol` 与离线单元测试；
  - 完整打包请始终使用 `npm run tauri build`（确保启用 `custom-protocol`）。
- **Android 移动端**（需要 JDK 17、Android SDK 36 与 Gradle 8.13）：
  - 在 `VeloAndroid/` 执行 `gradle assembleDebug --no-daemon`（未配置正式签名时自动回退 debug 签名，克隆即可编译）。
- **VapourSynth 脚本检查**：
  - 执行 `python3 -m py_compile VeloLive/backend/runtime_assets/*.vpy`。

### 提交 PR 须知

1. 从 `main` 拉取语义化分支（如 `fix/...`、`feat/...`、`docs/...`），保持单次 PR 聚焦清晰。
2. 在 PR 描述中写明改动原因与实测验证步骤，确保 GitHub Actions CI 全部通过。
3. **红线约定**：
   - 严禁提交个人 Cookie、密钥文件（`*.jks` / `keystore.properties` / `local.properties`）或个人路径信息；
   - PC 端保持对本地 `mpv` 配置的零侵入设计；
   - Android 端保持纯净无广告原生硬解定位，不引入 Root 或厂商私有 MEMC 注入代码。
