# 流帧直播 · Velo Live — Windows PC 桌面端 (`LiveFlow/`)

> 本目录为 **流帧直播 · Velo Live** 跨端开源项目的 **Windows x64 PC 桌面端**。  
> 完整项目介绍、双端界面预览、下载说明与合规声明请参阅根目录 [README.md](../README.md) 与 [CHANGELOG.md](../CHANGELOG.md)。

## 技术栈

- **外壳与原生后端**：Tauri v2 + **纯 Rust**（Axum 本地服务、多平台公开流解析与零拷贝本地 FLV 中继、Tars/STT/WBI WebSocket 弹幕、DXGI 多显卡识别、6 线程断点续传引擎安装器、内嵌 Public Domain 7-Zip 26.04、Win32 原生窗口与热键托管）
- **前端界面**：Vue 3 + TypeScript + Pinia + Tailwind CSS v4（Atelier Cinema 浅/深双主题）
- **播放与补帧核心**：外置零侵入 `mpv.exe --wid` + 多显卡自适应 VapourSynth 补帧（NVIDIA TensorRT / AMD & Intel DirectML / MVTools / RTX VSR）

## 本地构建

前置依赖：Node.js 20+、Rust Stable 工具链、Windows WebView2。

```bash
npm install
npm run tauri build
```
