# CHANGELOG — 流帧 Velo 统一变更日志（PC 桌面端 + Android 移动端）

所有 PC 桌面端（`LiveFlow/`）与 Android 移动端（`VeloAndroid/`）的重要变更均按时间倒序记录于此。

---

## [2026-12-25] — PC `v2.3.0` & Android `v1.5.0` (`versionCode 150`) — 正式更名「流帧直播 · Velo Live」开源首版

### 品牌与视觉全面统一（PC + Android）
- **正式确立统一品牌「流帧直播 · Velo Live」**：PC 桌面端与 Android 移动端所有窗口标题、应用名称、顶栏、侧栏、关于页、设置向导与弹窗文案全面同步。
- **双端统一六边形快门光圈新图标**：将定制六边形光圈播放图标同步应用至 PC 端内嵌组件（`VeloLogo.vue`）及 Windows 多分辨率桌面/安装包图标（`src-tauri/icons/icon.ico` + `32/128/256px` PNG），与 Android 端 1:1 统一。

### 开源发布与安全合规工程化
- **Android 正式签名配置**：生成本地独立 Release 签名密钥并支持 `keystore.properties` 安全注入（已纳入 `.gitignore` 绝不上传；开源贡献者克隆编译自动回退 debug 签名开箱即编），更新桌面入口别名 `.VeloLiveEntry`。
- **代码安全脱敏与开源仓库就绪**：配置根级 `.gitignore`（排除本机缓存、个人路径文档、旧原型脚本、历史构建包与签名私钥），编写高颜值图文 `README.md`（配 PC 浅/深色、PC 120fps 直播间、Android 三机展示截图及详尽合规免责声明）、`LICENSE` (MIT) 与 GitHub Issue 模板。

---

## [2026-12-25] — Android `v1.4.2` (`versionCode 142`)

### 细节打磨（Android 端 `v1.4.2`）
- **移除底栏小红点**：去掉底部悬浮导航栏「我的关注」爱心图标右上角的红点提示（`VeloComponents.kt`），视觉更纯粹无打扰。
- **去除平台数量写死文案**：移除「我的关注」左上角 `FOLLOWING` 旁的「· 三平台同步」（`FavoritesScreen.kt`），并将「偏好设置」底部关于卡片徽标由「纯净三平台聚合版」改为「纯净聚合版」（`SettingsScreen.kt`），为后续接入更多直播平台做好准备。

---

## [2026-12-24] — Android `v1.4.1` (`versionCode 141`)

### 修复与增强（Android 端 `v1.4.1`）
- **根治使用途中偶发 `timeout` 与进房卡在「正在解析原生直播流…」**：
  - `HttpHelper.kt` 引入 **IPv4 优先 DNS (`ipv4FirstDns`)**，彻底规避国内双栈 Wi-Fi/5G 环境下 IPv6 偶发路由黑洞导致的 10s+ 连接挂起；
  - 将 API 客户端调整为 `HTTP/1.1` + 45 秒短保活连接池 + 16 并发/主机，杜绝移动网络下 HTTP/2 单条半开死连接拖垮同域名全部后续请求；
  - 新增 `StaleConnectionRetryInterceptor` 僵尸连接自愈拦截器（捕获 `SocketTimeoutException` / `IOException` 自动清空死池并以 `Connection: close` 重试一次）与 `ConnectivityManager.NetworkCallback` 切网自动清池；
  - `HuyaRepository.kt` 探活增设独立连接池、最多 4 路候补与 8 秒总预算上限，并使 `PlayerActivity.loadStream` 取消旧协程避免竞态，彻底告别解析无限等待。
- **桌面图标比例 1:1 精调**：按 Android 自适应图标 72dp 可见圆角方框的 `70.8%` 比例重绘 `ic_velo_fg_art.png`（`182×204` 居中于 `432×432`）及全套 `mipmap-*`，完美复刻设计稿留白比例；更新入口别名至 `.VeloCinemaEntry` 强制刷新 ColorOS 桌面图标缓存。
- **横屏亮度/音量条加大 & 弹幕最低不透明度降至 10%**：
  - 横屏左右居中浅白磨砂亮度条与音量条尺寸由 `33dp×146dp` 加大至 `44dp×188dp`（图标同步放大至 `21dp`），横屏大屏下更协调醒目；
  - 直播间「弹幕设置」与「偏好设置 → 弹幕体验」的不透明度调节下限统一由 `30%` 放宽至 **`10%`**（`0.10f`）。
- **直播广场下拉刷新 & 小卡片文字间距均衡**：
  - `DiscoverScreen.kt` 新增 `PullToRefreshBox` 下拉刷新，下拉即清当前分区缓存并刷新最新开播列表，快速剔除已下播房间；
  - 调整小卡片底栏排版，使「标题 ↔ 主播名」间距与「封面 ↔ 标题」间距完全一致（均为 `6dp`）。
- **横屏直播间新增「我的关注」常驻快切列表**：
  - 在横屏右下角「小窗」图标左侧新增「列表」图标按钮，点击后在右侧滑出磨砂「我的关注」抽屉（展开即并发刷新开播状态，按开播/人气排序）；
  - 点击列表内其他主播时通过 `switchRoomInPlace` 在当前横屏内丝滑切换视频流与弹幕，**且列表保持展开不自动收起**，方便快速连切多个关注直播间。

---

## [2026-12-24] — PC `v2.2.5` & Android `v1.4.0` (`versionCode 140`)

### PC 端修复与增强（`v2.2.5`）
- **左侧导航栏 `B站直播` 逐字像素级对齐**（`LeftSidebar.vue`）：将三平台名称由 `justify-between` 升级为 4 列等宽网格（`grid-cols-4 w-[4em]`），`B` 居中适度加宽 `scale-x-[1.18]` 并微调垂直基线，使「B / 站 / 直 / 播」分别与上方「斗 / 鱼 / 直 / 播」「虎 / 牙 / 直 / 播」逐列精准上下对齐。
- **直播间右下角新增弹幕发送栏**（`LiveDrawer.vue`、`client.ts`、`backend/mod.rs`）：在右侧聊天栏底部新增与左侧 `PlayerControls` 严格等高齐平（`pt-2 pb-2.5` + `h-[48px]`）的弹幕输入胶囊与发送按钮，新增 `POST /api/player/danmaku/local` 接口，发送后同步在 MPV 120Hz 弹幕层与右侧聊天流即时上屏（本地可见）。

### Android 端更新与增强（`v1.4.0`, `versionCode 140`）
- **全端替换为定制六边形快门光圈新图标**：将用户设计的暖橙/暗棕六边形光圈播放图标精修去边并保留中心纯白六边形内环（深浅背景皆锐利），全面替换 APK 桌面自适应图标（`ic_velo_fg_art.png` + `#FAF9F5` 米白底 + 全套 `mipmap-*` + 新入口别名 `.VeloStudioEntry`）及应用内所有 `VeloLogoIcon`（直播广场左上角、偏好设置顶栏、关于卡片）。
- **新增「弹幕屏蔽关键词」功能**（`AppPrefs.kt`、`PlayerActivity.kt`、`SettingsScreen.kt`）：支持在竖屏/横屏「弹幕设置」抽屉与「偏好设置 → 弹幕体验」中随时添加或删除屏蔽词，持久化保存并实时过滤飘屏弹幕与竖屏聊天消息（新增关键词立即清除屏幕现有命中弹幕）。

---

## [2026-12-24] — Android `v1.3.9` (`versionCode 139`)

### 修复与增强（Android 端 `v1.3.9`）
- **根治虎牙 `TX（线路5）` 等直播间进房前几秒无声（实现 0ms 秒出声）**：
  - 实时抓包定位根因：虎牙 `TX（线路5）` 高优主线在多房间（如 `#998`、`#518518`、`#707`）返回的 9 字节 FLV 头部将 `TypeFlags` 错误写为 `0x01`（缺失 `0x04` 音频标志位），但紧随其后正常推送完整 AAC 音频帧，导致 Media3 `FlvExtractor` 拒绝创建音频轨、只能靠数秒后切线才恢复声音。
  - 根治方案：在 `PlayerActivity.kt` 中新增 `FlvAudioHeaderFixDataSource` 字节流包装器，仅对前 5 字节检查并在遇到 `FLV\x01` + `flags=0x01` 时 0ms 原地补位为 `0x05`，进房首帧瞬间即刻出声，无需切线等待（同时已写入 `AGENTS.md` 协议踩坑备忘）。
- **浅白磨砂亮度条与音量条精致度升级**：
  - 重构为双层通透雾面玻璃底（中性暗雾底 + 顶光浅白渐变雾层）+ 渐变高光玻璃细描边（`0.75dp`）+ 50ms 丝滑动画乳白满宽填充 + 底部平滑反色图标，优化修长比例为横屏 `33dp×146dp` / 竖屏 `27dp×106dp`。

---

## [2026-12-23] — Android `v1.3.8` (`versionCode 138`)

### 修复与增强（Android 端 `v1.3.8`）
- **音频容灾完全静默**：移除音频轨守卫自动切换线路时的 Toast 提示，全程无打扰静默修复。
- **极简纤细磨砂亮度条与音量条**：将竖屏/横屏左右居中手势条重绘为纤细浅白半透明全圆角磨砂竖向胶囊进度条（横屏 `30dp×152dp` / 竖屏 `25dp×108dp`），采用底部向上乳白填充 + 底部自适配对比度极简图标，不滑动时自动隐藏。
- **偏好设置顶栏净化**：移除偏好设置页面右上角重复的深浅色切换圆钮，统一在「界面主题」卡片中切换。

---

## [2026-12-23] — Android `v1.3.7` (`versionCode 137`)

### 修复与增强（Android 端 `v1.3.7`）
- **彻底修复直播偶发有画无声问题**（`PlayerActivity.kt`）：
  - 为 `ExoPlayer` 显式配置媒体 `AudioAttributes`（`USAGE_MEDIA` + `AUDIO_CONTENT_TYPE_MOVIE`）并开启 `handleAudioFocus = true` 与 `setHandleAudioBecomingNoisy(true)`，同时绑定 `volumeControlStream = AudioManager.STREAM_MUSIC`，解决 ColorOS / Android 14+ 切换应用、小窗恢复或重连后音频轨被系统静默压制的问题。
  - 启用 `DefaultRenderersFactory.setEnableDecoderFallback(true)` 与 `DefaultTrackSelector` 混合音频自适应，防止部分直播间 AAC 参数异常时硬件解码器静默丢弃音频。
  - 新增 2.8s 音频轨守卫：若个别 CDN 边缘节点下发异常无音轨流，自动切换至其他可用线路；后台暂停超过 10 秒返回时自动重连最新直播边缘，避免音频缓冲区脱节。
- **新增竖屏 / 横屏画面手势亮度条与音量条**：
  - 竖屏直播间画面与横屏全屏画面左右半区分别支持上下滑动调节**屏幕亮度**（左侧，兼容高阶 4095/8191 亮度机型平滑起手）与**媒体音量**（右侧）。
  - 画面左右居中弹出圆润磨砂竖向胶囊进度条（含百分比/静音状态、暖橙渐变圆角进度柱与动态图标），停止滑动 0.85 秒后自动平滑隐藏。

---

## [2026-12-23] — PC `v2.2.4` & Android `v1.3.6` (`versionCode 136`)

### 双端同步更新
- **统一升级 B站官方风格平台图标**：将 PC 端（`LiveFlow/src/components/PlatformIcon.vue`）与 Android 端（`VeloAndroid/app/src/main/res/drawable/ic_platform_bilibili.xml`）全站所有 B站图标同步替换为官方 App 风格——粉红圆角徽章底（`#FF6699`，与虎牙/斗鱼徽章严格等比对齐）+ 纯白圆角双天线小电视 + 双竖向深粉胶囊眼（`#D63F73`）。

### Android 端修复（`v1.3.6`）
- **修复「保存凭证」按钮文字换行折叠**：为偏好设置中凭证卡片底部左侧说明增加 `weight(1f)` 弹性约束，并为「清空」「保存凭证」按钮启用单行不换行（`maxLines = 1, softWrap = false`）与紧凑最小宽度，确保任意屏幕宽度下均平铺一行显示。

---

## [2026-12-23] — Android `v1.3.5` (`versionCode 135`)

### 修复与增强（Android 端 `v1.3.5`）
- **横屏画质按钮高亮与选单配色统一**：
  - 横屏直播间右下角画质选项移除常驻橙色高亮，改为仅在点击展开画质/线路选单时呈暖橙高亮，关闭后恢复与其他按钮一致的纯净样式。
  - 修复横屏画质选单下方未选中画质项因 `.copy(alpha = 0.65f)` 将透明暗灰误放大为刺眼白灰底色的 bug，现与上方线路选项统一为深灰半透明底座。
- **全新浅底暖橙 APK 桌面图标（复刻直播广场左上角徽标）**：
  - 移除黑底背景，改用 Atelier 温润亚麻浅底 + 直播广场首页左上角同款流帧取景框暖橙矢量图标，同步重绘全部自适应矢量与 `mipmap-mdpi`~`xxxhdpi` 栅格图，并更新桌面入口别名（`.VeloHomeEntry`）确保一加/ColorOS 更新后即刻刷新图标。
- **B站 & 斗鱼手机端一键登录与清晰配置教程**：
  - **B站官方扫码登录**：对齐 PC 端接入 `/x/passport-login/web/qrcode/generate` & `poll`，新增 `zxing` 高清二维码渲染、**单台手机一键「保存二维码到相册」+「打开 B站 App」**（含 Android 11+ `<queries>` 声明），同时支持自动识别登录昵称展示。
  - **斗鱼 & B站内置网页一键登录**：新增内嵌 WebView 登录弹窗（拦截 `bilibili://`/`douyutv://` 协议防止跳转报错），登录成功后自动捕获 `acf_auth`/`SESSDATA` 等高画质 Cookie 凭证并保存。
  - **折叠式手机操作教程**：在偏好设置「平台高画质凭证」中为斗鱼与 B站分别配备简明易懂的手机端配置步骤指引及一键清空按钮。

---

## [2026-12-23] — PC `v2.2.3` & Android `v1.3.4`

### 修复与增强（PC 端 `v2.2.3`）
- **彻底修复部分虎牙直播间（如 `#798` `AL` 线路）播放 2 秒后黑屏**：
  - 根因定位：虎牙 `AL` CDN 对 `(seqid, wsSecret)` 实施一次性单会话校验，探活与正式播放复用同一 URL 会在 0.80s 触发强制 EOF（播完单个 2 秒 GOP 缓冲即黑屏）或 0.08s 返 403。
  - 修复：`huya.rs` 改为保存流签名配方，探活与正式播放分别调用 `sign_fresh()` 签发独立 `(uid, timestamp_ms, seqid, wsSecret)`，实测持续稳定拉流无断流。
- **UI 与交互升级**：
  - 每次启动软件默认直接打开「直播广场」页面（同时默认配置同步为 `discover`）。
  - 左侧导航栏「虎牙直播 / 斗鱼直播 / B站直播」按 `4em` 四字分散等宽对齐，彻底消除 `B站直播` 宽度偏短的问题。
  - 直播间左下角「刷新」右侧原停止按钮升级为 **一键无损录屏功能**（调用 MPV 原生 `stream-record` IPC，零重编码保存 `.mkv` 至非 C 盘 `VeloRecordings` 目录，录制中红点脉冲提示）。

### 修复与增强（Android 端 `v1.3.4`, `versionCode 134`）
- **同步修复虎牙 `AL` 线路探活复用 `seqid` 断流问题**（`HuyaRepository.kt` 探活与播放独立签发全新 URL）。
- **横屏界面精简净化**：
  - 右上角时间与电量去除黑灰色半透明底座，仅保留清晰文字投影；
  - 左下角去除底座与「暂停/刷新」文字，仅保留纯净暂停与刷新图标；
  - 右下角去除独立「线路」项与按钮间的小白点分隔符，仅保留画质（内含线路切换）、自动比例、弹幕与小窗/退出横屏纯图标。
- **画质与线路选择弹窗优化**：竖屏与横屏点击切换线路或画质后**不再自动关闭面板**，便于连续切换与比对。
- **弹幕设置与全屏弹幕修复**：
  - 为横屏右侧「弹幕设置」抽屉补齐竖向滚动与紧凑排版，彻底解决底部「显示区域」4 个按钮被裁切不可见的问题；
  - 将弹幕轨道池由写死 8 轨升级为按画布实际高度动态扩展（2~24 轨），彻底修复「全屏弹幕」实际仅显示在顶部 50% 的问题。
- **新增「小窗显示弹幕」开关**：支持在弹幕设置面板及系统 PiP 悬浮小窗控制栏中一键开关，开启后小窗播放时自动等比缩放呈现清晰弹幕。

---

## [2026-12-23] — PC `v2.2.2` & Android `v1.3.3`

### 修复与增强（PC 端 `v2.2.2`）
- **根治虎牙直播间 `403 Forbidden` / TLS 证书报错**：
  - 将虎牙部分高优先级线路下发的 `/huyalive` 防盗链路径规范化为标准源站路径 `/src`（实测 12/12 热门房 100% 正常出流）。
  - `RelayUpstream::huya` 开启 `relaxed_tls: true`，彻底解决虎牙线路 5（TX）302 跳转至 IPv6 边缘节点（`*.bytefcdnrd.com`）导致的 TLS 主机名校验失败。
  - 在 `huya::resolve_stream` 中补齐毫秒级流可用性自动探活（校验 HTTP 200 与 `FLV`/`#EX` 魔数），单线异常时自动按「同画质切线 → 其他线路原画 → 备用 CDN → HLS」无缝兜底。
- **彻底重构引擎自动下载与 7z 解压管线（`installer.rs` + `SetupWizardModal.vue`）**：
  - 内嵌官方 Public Domain **7-Zip 26.04 (`7zr.exe`)**，完整支持 7-Zip 23+ 新增的 ARM64 过滤器（Method `[10]`）、BCJ2、LZMA2 及多分卷 `.7z.001/.002` 多线程极速解压，彻底修复 `UnsupportedCompressionMethod("[10]")` 报错，并通过 `-bsp1` 实时回报解压进度百分比。
  - 移除已失效镜像 `ghfast.top`，新增 6 节点国内镜像池 + GitHub 官方源并发 256KB 测速选优与文件头魔数防劫持校验。
  - 升级为 **6 线程 4 MiB 分片 HTTP Range 并发下载 + `.velo_meta.json` 持久化断点续传**；下载或解压异常/取消时保留已下载分片缓存，前端新增「继续重试（断点续传）」一键按钮。
- **工程化同步**：建立根目录统一文档套件 `README.md`、`AGENTS.md`、`PROJECT_STATE.md`、`CHANGELOG.md`，并同步更新 `LiveFlow/README.md`。

### 修复与增强（Android 端 `v1.3.3`, `versionCode 133`）
- **虎牙秒开优化**：同步合入 `/huyalive -> /src` 路径规范化修复（`HuyaRepository.kt`），星秀/交友及部分主线房间无需等待探活切线即可首连秒开。

---

## [2026-12-23] — PC `v2.2.1` & Android `v1.3.2`

### PC 端 `v2.2.1`
- 修复因缺少 Tauri `custom-protocol` 特性导致的 `localhost 拒绝连接 (ERR_CONNECTION_REFUSED)` 启动报错，重新走完整 `npm run tauri build` 发布打包。
- 升级 PC 端虎牙弹幕协议为双注册（`cmd=1` + `cmd=16`）+ 9 字节官方 Tars 心跳（`ABQdAAwsNgBM`, 45s）+ 2.5s 去重窗口。
- 调整首页直播卡片布局：清晰度标签（如 `蓝光 30M`）移至封面右下角磨砂胶囊，底栏右下角统一固定展示房间分区名称。
- `mpv.rs` 保持 `--glsl-shaders-clr`，彻底杜绝继承 `mpv_PlayKit` 电影字幕遮罩导致直播底部 28% 发灰。

### Android 端 `v1.3.2` (`versionCode 132`)
- **彻底解决三平台弹幕“只加载几条就停止”问题**：
  - 定位根因：OkHttp 4.12 底层强制注入 `permessage-deflate` 导致虎牙 `cdnws.api.huya.com` 在 5–25 秒后静默断推。
  - 重写纯 Kotlin RFC 6455 TLS WebSocket (`RawWssConnection`)，零压缩扩展 + 自动 Pong + 65–75s `SO_TIMEOUT` 僵尸连接检测，统一接管虎牙、斗鱼、B站三平台弹幕。
  - 补全虎牙 `yyid` 与 `mp.huya.com` 兜底接口、45s 完整 9 字节 Tars 心跳、B站重连自动刷新 WBI Token；修复竖屏聊天列表满 160 条后停止自动滚动的 bug。
  - 实测三平台持续 65 秒以上稳定收流通过（虎牙 672 条 / 斗鱼 119 条 / B站 19 条）。

---

## [2026-12-22 ~ 2026-12-23] — PC `v2.0 ~ v2.2.0` & Android `v1.0 ~ v1.3.1`

### PC 端里程碑
- **纯 Rust 后端重写**：完全移除 Python / FastAPI / Streamlink 依赖，单二进制 `Velo.exe` 内置 Axum 服务、三平台解析/签名/中继与弹幕引擎。
- **三平台全接入**：接入虎牙、斗鱼（含 Cookie 引导与过期自动降级）、B站（含扫码登录与高帧率原画解锁），支持按需分区发现与首页平台显示定制。
- **多显卡自适应与首次启动向导**：通过 DXGI 自动识别 NVIDIA / AMD / Intel 显卡，自适应生成 TensorRT / DirectML / MVTools / RTX VSR 补帧管线。
- **Atelier Cinema UI 重构**：融合方案 B+C，确立温润浅色 / 丝绒深色双主题、左侧导航栏、双层直播顶栏、底部微凹胶囊控制坞、置顶锁比例小窗、窗口全屏、右键菜单、实时视频画质监控 (`I`) 与网络代理设置。

### Android 端里程碑
- 战略收敛为纯净无广告三平台聚合直播客户端（放弃移动端 Root/MEMC 方案）。
- 完成 Atelier Cinema 移动版 UI 重构（官方三平台图标、滑动指示动画、紧凑卡片、线路/画质分离面板、系统 PiP 双击缩放小窗、新版桌面图标）。
- 接入虎牙毫秒级自动探活切线与放宽 CDN TLS 主机名校验，解决部分房间黑屏。
