# 流帧直播 · Velo Live — Android 移动端 (`VeloAndroid/`)

> 本目录为 **流帧直播 · Velo Live** 跨端开源项目的 **Android 原生移动端**（包名 `com.velo.live`）。  
> 完整项目介绍、双端界面预览、下载说明与合规声明请参阅根目录 [README.md](../README.md) 与 [CHANGELOG.md](../CHANGELOG.md)。

## 技术栈

- **语言与界面**：Kotlin + Jetpack Compose + Material 3（Atelier Cinema 浅/深双主题）
- **播放核心**：AndroidX Media3 ExoPlayer (`1.5.1`) + OkHttp DataSource + FLV 音频头 0ms 自动修复
- **网络与弹幕**：IPv4 优先 DNS、HTTP/1.1 抗死连接池与切网自愈重试；纯 Kotlin RFC 6455 TLS WebSocket 持续弹幕（支持关键词屏蔽与 10%–100% 不透明度调节）

## 本地构建

前置依赖：JDK 17、Android SDK（API 35/36）、Gradle 8.13+。

```bash
gradle assembleRelease --no-daemon
```

> 若需使用自有正式签名密钥，可在 `VeloAndroid/` 根目录新建本地 `keystore.properties`（已被 `.gitignore` 忽略，请勿提交私钥）：
> ```properties
> storeFile=/path/to/your-release.jks
> storePassword=your_store_password
> keyAlias=your_key_alias
> keyPassword=your_key_password
> ```
