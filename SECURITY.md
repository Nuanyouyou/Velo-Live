# Security Policy / 安全策略

[English](#english) · [简体中文](#简体中文)

---

<a id="english"></a>

## English

### Supported Versions

Security fixes are maintained for the latest minor release lines of both clients in this monorepo:

| Component | Version | Supported |
| :--- | :--- | :---: |
| Windows PC Desktop (`VeloLive/`) | `2.3.x` | Yes |
| Android Mobile (`VeloAndroid/`) | `1.5.x` | Yes |
| Older versions | `< 2.3` / `< 1.5` | No |

### Scope & Security-Sensitive Surfaces

We especially welcome responsible disclosures involving:

- **Local Rust HTTP Stream Relay & Lossless Recorder** (`VeloLive/src-tauri/src/backend/relay.rs`) — local loopback binding, stream header/tag parsing, and recording path handling.
- **Binary Protocol & Danmaku Parsers** (`tars.rs`, `huya.rs`, `douyu.rs`, `bilibili.rs`, and Android `LiveDanmakuClient.kt`) — untrusted network payloads, FLV/Tars/WebSocket/zlib/brotli decoding, and memory/resource exhaustion.
- **Runtime Engine Downloader & Extractor** (`VeloLive/src-tauri/src/backend/installer.rs`) — mirror selection, segmented download integrity, archive extraction paths, and updater verification (`updater.rs`).
- **Credential & Cookie Privacy** — accidental logging, leakage, or unsafe persistence of optional user cookies or proxy settings.

### Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub Issues.**

Instead, please report them privately using GitHub Security Advisories:

1. Open a private report at: [New Security Advisory](https://github.com/Nuanyouyou/Velo-Live/security/advisories/new)
2. Include the affected component (`VeloLive` or `VeloAndroid`), version, reproduction steps, and potential impact.
3. Avoid including real personal credentials, private cookies, or tokens in your report.

We aim to acknowledge reports within **72 hours** and coordinate a fix and release disclosure once confirmed.

---

<a id="简体中文"></a>

## 简体中文

### 受支持版本

本仓库目前仅对双端最新次版本分支提供安全修复：

| 组件 | 版本 | 是否支持 |
| :--- | :--- | :---: |
| Windows PC 桌面端（`VeloLive/`） | `2.3.x` | 支持 |
| Android 移动端（`VeloAndroid/`） | `1.5.x` | 支持 |
| 更早版本 | `< 2.3` / `< 1.5` | 不支持 |

### 重点关注的安全边界

特别欢迎针对以下模块的负责任漏洞披露：

- **本地 Rust FLV 流中继与无损录屏**（`VeloLive/src-tauri/src/backend/relay.rs`）：本地回环监听、流头与标签解析、录制保存路径边界校验。
- **二进制流与实时弹幕协议解析**（`tars.rs` / `huya.rs` / `douyu.rs` / `bilibili.rs` 及 Android 端 `LiveDanmakuClient.kt`）：不可信网络载荷、FLV/Tars/WebSocket/zlib/brotli 解码及异常输入导致的资源耗尽或崩溃。
- **依赖引擎下载安装器与自动更新**（`installer.rs` / `updater.rs`）：镜像校验、分片下载完整性、解压路径安全与安装包启动校验。
- **凭据与隐私保护**：用户可选 Cookie 或代理配置在日志、报错或本地存储中的意外泄露风险。

### 如何报告安全漏洞

**请勿通过公开 GitHub Issue 提交安全漏洞。**

请通过 GitHub 官方私密漏洞披露通道提交：

1. 前往 [新建 Security Advisory](https://github.com/Nuanyouyou/Velo-Live/security/advisories/new) 提交私密报告。
2. 说明受影响端（`VeloLive` 或 `VeloAndroid`）、版本号、复现步骤与可能影响。
3. 报告中切勿附带真实个人 Cookie、账号密码或私钥。

我们通常会在 **72 小时内** 确认收到，并在验证后尽快安排修复与版本发布。
