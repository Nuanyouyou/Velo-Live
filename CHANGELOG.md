# CHANGELOG — 流帧 Velo 统一变更日志（PC 桌面端 + Android 移动端）

所有 PC 桌面端（`VeloLive/`）与 Android 移动端（`VeloAndroid/`）的重要变更均按时间倒序记录于此。

---

## [2026-12-30] — 工程规范 — 新增 `SECURITY.md`、`CONTRIBUTING.md` 与 GitHub Actions CI

- 新增中英双语安全策略 [SECURITY.md](SECURITY.md) 与开源贡献指南 [CONTRIBUTING.md](CONTRIBUTING.md)。
- 新增最小自动化 CI 工作流 [.github/workflows/ci.yml](.github/workflows/ci.yml)，覆盖 VapourSynth `.vpy` 语法与 `version.json` 校验、Windows 前端类型构建 + Rust `custom-protocol` 编译与离线单元测试，以及 Android Debug APK 自动化构建检查。

---

## [2026-12-30] — 文档 — GitHub README 新增简体中文 / 繁體中文 / English 三语切换

- 新增 [README_TW.md](README_TW.md)（地道繁體中文）与 [README_EN.md](README_EN.md)（完整英文说明），并在默认简体中文 [README.md](README.md) 及多语文档顶部加入醒目的三语切换导航栏，同步修正下载表格中的安装包版本号为 `v2.3.13`。

---

## [2026-12-29] — PC `v2.3.13` — 全系补帧管线深度实机压测与再优化（15/15 场景通过，高低端显卡吞吐飙升 +15% ~ +361%）

### Windows PC 桌面端（`v2.3.13`）
- **消除三套 `.vpy` 脚本偶数原画帧冗余求值（`drba_live.vpy` / `rife_live.vpy` / `mvt_live.vpy`）**：去除 `CopyFrameProps(..., even)` 导致的每一帧偶数原画仍被强制跑完 `Bilinear + YUV→RGBH→YUV` 或 `FlowFPS` 的白费算力，仅懒引用 `even_meta` 帧率元数据，直接砍半偶数帧 CPU 与内存带宽开销。
- **校准全档位 VapourSynth 缓冲并发深度与直播时钟同步（`mpv.rs`）**：
  - 高/中端独显恢复 `buffered-frames=10:concurrent-frames=8`（修复 `v2.3.12` 中 `conc=4` 限制导致高配 `MVT 2×` 与 `DRBA 2×` 管线气泡掉帧）；
  - 入门卡/核显在严格保持单流 `Gpu_T=1`（4GB 显存安全、杜绝 780M 硬复位）的前提下升级为 `buffered-frames=10:concurrent-frames=4`（纯 CPU 光流 `10/6`），彻底消除 `conc=2` 下超过 8.33ms 抖动即丢帧的问题（实测 `DRBA 轻量 DML` 实时丢帧由 `54 → 1`、稳态丢帧 `+0`）；
  - 直播补帧统一切换 `--video-sync=audio`（对齐 `mpv_PlayKit` 针对 `>32fps` 流的官方实践），并为 `vsr`/`none` 补全 `--load-auto-profiles=no`、为入门卡补全 `--dscale=bilinear`。
- **入门显卡 DirectML 吞吐暴涨 +131% ~ +158%（`drba_live.vpy` / `rife_live.vpy` / `hardware.rs`）**：
  - `DRBA` DirectML 在入门/核显上采用 128px 瓦片整除零浪费尺寸（`DRBA 轻量 640×384`、`DRBA 2× 768×384`），彻底消除 `432p→512p` 37.5% 黑边填充算力浪费（实测吞吐 `236.8 → 609.9 fps`、`214.5 → 494.7 fps`）；
  - `RIFE 2×` DirectML 优先调用 `vsmlrt.RIFE(_implementation=1, fp16=True)`（`640×352` 32px 整除），绕过上游 `k7f.RIFE_DML(turbo=True)` 强制 FP32 瓶颈，吞吐由 `191.6 → 444.8 fps`（+132%，在 Turing GTX 1650 上享 2× FP16 硬件速率）；
  - `hardware.rs` 严格校验 `dml` 路径下 `_fp16.onnx` 存在性。
- **高配显卡 & 竖屏 & 异常流全面防掉帧（`mvt_live.vpy` / `rife_live.vpy` / `drba_live.vpy`）**：
  - `MVT 2×` 高核主机由掉帧的 1080p `MVT_MQ(qty_lv=2)` 升级为「100% 原生 1080p 偶数帧 + 810p `MVT_MQ(qty_lv=1)` 逐像素 FlowFPS 奇数帧 + 原画静态锁」，吞吐从 `79.5 → 366.8 fps`（+361%）；4 线程老 CPU 亦达 `275.7 fps`（1440p `246.7 fps`）；
  - `RIFE 2×` TensorRT 高配改用 `1280×720` 混合奇数帧，吞吐 `235.5 → 311.9 fps`、消除实时丢帧；
  - 竖屏高清直播（`1080×1920@60`）偶数帧直出原生竖屏、仅转置 60fps 奇数插值帧，CPU 转置开销减半、实时稳态丢帧由 `+21 → +0`；
  - 新增 `fps_in > 125`（FLV 1000fps 虚标时基）自动规范化与 `65 < fps_in <= 125` 原生高刷流无报错直通守卫。

---

## [2026-12-29] — PC `v2.3.12` — 根治 GTX 1650 / 4GB 入门卡与 4 核 CPU 全线补帧卡顿及核显 DirectML 安全加固

### Windows PC 桌面端（`v2.3.12`）
- **修复无 Tensor Core 显卡（如 GTX 1650/1660/10xx）安装 `vs_nv` 后仍被强推 TensorRT 导致编译卡死与爆显存的问题（`hardware.rs`）**：自动路由策略改为仅真正具备 Tensor Core 的 NVIDIA RTX 显卡（`supports_rtx_vsr`）默认走 TensorRT，无 Tensor Core 的 GTX 卡自动优先走免编译低显存 DirectML（仍保留手动切换选项）。
- **入门独显（4GB VRAM）与核显全面启用单流 `Gpu_T=1` 与显式 `:concurrent-frames=` 限流（`drba_live.vpy` / `rife_live.vpy` / `mpv.rs`）**：
  - 将 `entry` / `igpu` 档位的 DirectML / TensorRT 并发流由 `2` 降至 `1`、VapourSynth 并发帧上限显式限制为 `concurrent-frames=2`（光流模式 `4`），显存占用直接减半以杜绝 4GB 显存溢出到共享内存造成的幻灯片掉帧，同时规避 AMD Ryzen APU（如 Radeon 780M）并发 DirectML `gpu_t=2` 触发驱动级硬复位的隐患。
- **重塑 4核/6核 CPU 上的 `MVT 2×` 通用光流管线（`mvt_live.vpy`）**：
  - 针对 `entry` / `igpu` 或 `<=12` 逻辑线程 CPU（如 GTX 1650 常见的 i5-9300H / 10300H / 9400F），升级为「**100% 原生 1080p 偶数帧 + 720p 快速逐像素 FlowFPS 奇数帧（`qty_lv=1` / ≤6 线程走 `MVT_LQ`）+ 100% 原画静态文字锁**」混合管线，相比全 1080p `MVT_MQ(qty_lv=2)` 提速 4~5 倍且杜绝块状撕裂；8核16线程及以上高配主机保持全 1080p `MVT_MQ(qty_lv=2)` 不变。
- **细化 `DRBA` / `RIFE` 在入门卡与核显上的混合档位与 `mpv` 轻量呈帧（`drba_live.vpy` / `rife_live.vpy` / `mpv.rs`）**：
  - DirectML 模式正式区分 `DRBA 2×` 与 `DRBA 轻量`（`entry`/`igpu` 为 `480p` / `432p`，`mid` 为 `720p` / `540p`，`high` 为 `810p` / `720p`）；`RIFE 2×` 在 `entry`/`igpu` DirectML FP32 路径下调至 `384p` 混合奇数帧；`entry`/`igpu` 开启补帧时 `mpv` 自动切为轻量 `bilinear` 呈帧并跳过重型 120fps RCAS 着色器、1440p 原画流改用高速 Bilinear 预处理，释放 20~40% 显卡与 CPU 余量。高阶 RTX 独显画质与性能零妥协。

---

## [2026-12-28] — PC `v2.3.11` — 补帧模式统一「直白倍帧」命名、小窗叠加 RTX 超分与选单无滚动全量展示

### Windows PC 桌面端（`v2.3.11`）
- **补帧与超分模式全面升级「直白倍帧」命名体系（`types/index.ts` / 全端 UI / `doctor.rs`）**：
  - 去掉写死的 `120` 后缀（因 60fps 源补至 120fps、30fps 源补至 60fps，本质均为 2× 倍帧），统一为：`DRBA 2×`（`DRBA 清晰倍帧`）、`DRBA 轻量`（`DRBA 轻量倍帧`）、`RIFE 2×`（`RIFE 柔和倍帧`）、`MVT 2×`（`MVTools 通用光流`）、`RTX VSR`（`NVIDIA RTX 超分`）、`原画直出`（`原画直出（关闭补帧）`）；同步更新全端选单、详解面板、掉帧守护提示、画质监控、硬件体检与设置指南文案。
- **小窗模式（Mini HUD）新增「叠加 RTX VSR 超分」开关（`MiniHudView.vue`）**：
  - 小窗底部引擎弹出菜单新增 RTX 显卡专属「叠加 RTX VSR 超分」开关与实时适配提示（非 RTX 显卡自动隐藏），叠加生效后小窗底部胶囊同步显示 `+ VSR`，切换线路/引擎/叠加开关即时同步回主窗口状态；同步优化小窗底栏响应式断点，确保在默认 520px 宽度下引擎按钮始终可见、绝不溢出。
- **窗口与全屏模式下「线路」与「画面比例」选单去除上下滚动条（`PlayerControls.vue` / `BarPopoverView.vue` / `FullscreenHudView.vue`）**：
  - 提高 `line` 与 `aspect`（及 `quality`）弹层动态计算高度并取消低矮上限，对线路与画面比例选单关闭 `overflow-y-auto` 改为全量一览展开，无需上下滑动即可直接点击切换。

---

## [2026-12-28] — PC `v2.3.10` — 全屏顶栏浮岛重塑、小窗精准贴合与窗口/小窗弹幕清晰度放大

### Windows PC 桌面端（`v2.3.10`）
- **重构全屏 / 窗口全屏顶部悬停栏（`FullscreenTopHudView.vue` / `hud.rs` / `tauri.conf.json`）**：将原有容易在浅色模式下产生发白雾面并与画面文字重叠的渐变条，升级为与底栏完全对称的通透磨砂浮岛（`TOP_HUD_HEIGHT = 62.0`，圆角边框 + 柔影，浅/深双主题下均清晰利落），加粗突出主播名与房号徽标，右侧帧率状态装入清晰等宽胶囊。
- **修复小窗悬停操控层比视频画面大一圈与按钮贴边溢出（`hud.rs` / `MiniHudView.vue`）**：`layout_mini_hud` 改用视频视口子窗口的真实物理屏幕矩形（`get_viewport_screen_rect`，彻底剔除 Win11 无边框窗口外部隐形缩放边距），实现操控层与小窗画面 1:1 严丝合缝贴合；重排小窗顶/中/底三栏尺寸与响应式断点（窄小窗下自动折叠低优先级项、始终保障「画质」与「弹幕」完整不溢出）。
- **升级窗口与小窗模式弹幕自适应清晰度放大（`huya_danmaku.lua`）**：摒弃旧版固定物理像素阈值（高分屏窗口/小窗几乎不生效），改为按视频高度占显示器物理高度比例（`vh / display-height`）平滑补偿放大——全屏保持 `1.0x` 原比例不变，普通窗口约 `+33%`、小窗约 `+80%` 自动放大，跨 1080p/2K/4K 任意 DPI 均清晰易读。

---

## [2026-12-28] — PC `v2.3.9` — 真实有效帧率监测、户外 30→60 帧源校正与模式说明精简

### Windows PC 桌面端（`v2.3.9`）
- **修复算力超载卡顿时帧率仍虚标 120fps 的问题（`backend/mod.rs`）**：`mpv` 的 `estimated-vf-fps` 仅反映滤镜时间戳标称帧率，不扣除渲染/解码丢帧；现改为按每秒 `frame-drop-count + decoder-frame-drop-count` 增量扣除并平滑滤波，畅玩无丢帧时保持 `120.0 fps`，一旦显卡超载丢帧（如 `DRBA 120 + VSR` / `RIFE + VSR`）即如实掉帧显示（如 `48 fps` / `32 fps`），不再误导用户。
- **修复户外/手机 30fps 实拍流误显「60→60fps」的问题（`backend/mpv.rs` / `backend/mod.rs`）**：实测虎牙部分户外/手机直播间（如 `#485503`）实际源帧率仅 `~29–30fps`，但 FLV 容器头硬写 `framerate=60`，导致 2 倍补帧（`30→60fps`）后顶部胶囊错显 `60→60fps`；现结合 `video-out-params/pixelformat` 与高刷屏 2× 补帧状态自动校正源帧率显示为 `30→60fps`，同时避免运行期掉帧守护误报。
- **精简并优化模式说明文案（`types/index.ts` / `BarPopoverView.vue` / `FullscreenHudView.vue`）**：移除「200+fps 高帧率余裕」「吞吐高 33%」等依赖单机测试的跑分话术，改为普适客观表述，并在选单底部对 `DRBA 120 / RIFE + VSR` 高负载组合增加橙色预警提示。

---

## [2026-12-28] — PC `v2.3.8` — 新增可选「叠加 RTX VSR 超分」开关（RTX 显卡专属）

### Windows PC 桌面端（`v2.3.8`）
- **新增补帧后叠加 NVIDIA RTX VSR 硬件超分管线（`models.rs` / `mpv.rs` / `backend/mod.rs`）**：
  - 在 `EngineConfig` 中新增 `vsr_stack: bool`（默认 `false`），`PlayerTelemetry` 新增 `vsr_stacked: bool` 实时反映生效状态；
  - 仅在检测到 NVIDIA RTX 显卡（`supports_rtx_vsr == true`）且处于补帧模式时激活：自动将 `d3d11vpp=scale=...:scaling-mode=nvidia:format=nv12` 串联在 `vapoursynth=...` 补帧滤镜之后，锁定 `--gpu-api=d3d11` 并自动停用 RCAS 着色器以避免双重锐化白边；非 RTX 显卡与非补帧模式自动安全屏蔽。
  - 实机 1440p60 直播流 `mpv.exe` 验证：`MVT 120 + RTX VSR` 与 `DRBA 轻量 + RTX VSR` 均稳锁 **`120.0 fps`**、`2560×1440`、`NVIDIA RTX Super Resolution enabled.`、零 D3D11 报错。
- **全场景 UI 开关与智能护栏联动（`BarPopoverView.vue` / `FullscreenHudView.vue` / `PlayerControls.vue` / `LiveDrawer.vue` / `SettingsView.vue` / `StatsMonitorView.vue` / `stores/app.ts` / `hud.rs`）**：
  - 底部补帧选单（无滚动条、恒定高度防闪烁）、全屏/窗口全屏 HUD、右侧「画面」抽屉与「偏好设置 → 播放与补帧」均新增 RTX 专属 **「叠加 RTX VSR 超分」** 开关，并按当前补帧模式动态提示算力适配建议（`MVT 120` 零冲突最稳 / `DRBA 轻量` 搭配低中档 / `DRBA 120` 需 4070 Ti+）；
  - 底部状态胶囊实时显示 `+ VSR`，画质监控浮窗实时显示 `+ RTX VSR` 与解码渲染管线；若用户在高负载组合（如 `DRBA 120 + VSR`）下持续掉帧，运行期掉帧守护提供 **「关闭叠加 VSR」** 一键恢复。

---

## [2026-12-28] — PC `v2.3.7` — 根治 RIFE 120 冻屏卡死、全系四档补帧性能与画质升级、补帧选单无滚动零闪烁与 RTX VSR 指引

### Windows PC 桌面端（`v2.3.7`）
- **根治 `RIFE 120` 直播画面冻屏卡死（吞吐暴涨 3.5 倍：`58 → 200+ fps`）**：
  - 实机 VSPipe 基准排查定位旧版 `rife_live.vpy` 在 TensorRT 下强制对 `rife_v4.26` 跑全 1080p `scale=1.0`，RTX 4060 Laptop 仅能跑 **58.0 fps**（不足 120fps 一半），导致直播流缓冲区饥饿直接冻屏；
  - 升级为 **RIFE v4.6（`model=46`）混合全分辨率高画质管线**：保留 100% 原生 1080p 偶数帧与静态文字锁，奇数 AI 帧按显卡档位固定 810p（高配卡，`200.8 fps`）/ 720p（主流卡，`202.8 fps`）推理，经实机 1440p60 真流连续 10s 验证稳锁 `120.0 fps` 零卡死。
- **全系补帧模式性能与画质同步再进化**：
  - **`DRBA 120` / `DRBA 轻量` / `RIFE 120` / `MVT 120` 统一改用 AVX2 原生 C++ `std.MaskedMerge(..., first_plane=True)`** 替代三路 `akarin.Expr` + `ShufflePlanes` + UV 重采样：`DRBA 120` 零画质损失免费提速 **+6.2%**（`141.9 → 150.7 fps`）；
  - **`DRBA 轻量` TensorRT 真正轻量化（`143.0 → 190.9 fps`，+33.5%）**：TRT 60→120fps 下升级为「100% 原生 1080p 偶数帧 + 720p DRBA 奇数帧」混合管线，让 RTX 3050/4050 或边玩游戏边看直播用户切实大幅降低显卡负载；
  - **`MVT 120` 画质质变**：由旧版块状 `BlockFPS (block=True)` 升级为逐像素 **`FlowFPS (block=False)`** 半像素光流扭曲，显著消除高速镜头下的 16×16 方块撕裂与锯齿边缘，CPU 依然稳跑 **`170.8 fps`**（实机 `120.0 fps / 0 drops`）。
- **彻底解决补帧模式选单滚动条与「模式说明」悬停反复弹跳闪烁（`BarPopoverView.vue` / `FullscreenHudView.vue` / `PlayerControls.vue` / `hud.rs`）**：
  - 普通窗口与全屏/窗口全屏下的左侧补帧选单均全量直接展示、**移除上下滚动条**（右侧「模式说明」面板保留流畅内部滚动）；
  - 展开/收起「模式说明」保持窗口高度恒定、`Y` 坐标零偏移，并在 `hud.rs` 中改用单次原子 Win32 `SetWindowPos` 锁死主选单卡片屏幕坐标（靠屏幕右缘时自动向左延伸并翻转排列，主卡片纹丝不动）+ 无间隙悬停桥接，彻底杜绝闪烁弹跳。
- **完善 `NVIDIA RTX VSR` 驱动开启指引（`types/index.ts` / `SettingsView.vue`）**：在「模式说明」、右侧画面抽屉与偏好设置中明确提示需先在 **NVIDIA App → 系统 → 视频 → RTX 视频增强 → 超分辨率**（或 NVIDIA 控制面板）中开启开关并调节画质档位。

---

## [2026-12-28] — PC `v2.3.6` — 修复 RIFE/MVT 补帧、RTX VSR 紫屏、掉帧误报并新增直播间模式详解浮层

### Windows PC 桌面端（`v2.3.6`）
- **修复 `MVT 120` 与 `RIFE 120` 在直播流下未触发补帧（仍 60fps）的 Bug**：
  - `mvt_live.vpy`：`MVT_MQ` 输出 CFR 帧率与 mpv 直播流 VFR（`fps=0/1`）在 `Interleave` 时冲突，三套 `.vpy` 脚本统一加入 `if even.fps_num > 0 and even.fps_den > 0: AssumeFPS(..., src=even)` 安全对齐守卫；
  - `rife_live.vpy`：移除与 `rife_v4.26` 不兼容的手动 `vsmlrt.RIFE(scale=0.5, _implementation=1)` 路径，统一走官方 `k7f.RIFE_NV`；
  - 经 1440p60 虎牙真流实机 `mpv.exe` 验收：`DRBA 120`（`120.8fps`）、`DRBA 轻量`（`120.0fps`）、`RIFE 120`（`119.9fps`）、`MVT 120`（`120.0fps`）全部满帧生效。
- **彻底修复 `NVIDIA RTX VSR` 紫屏 Bug（`mpv.rs`）**：将 `d3d11vpp` 输出格式由 `:format=bgra` 修正为 `:format=nv12`，根治现代 `mpv`（`gpu-next`/D3D11）下 `CreateShaderResourceView` 报 `0x80070057` 引发的纯紫屏，实机验证 `NVIDIA RTX Super Resolution enabled.` 且输出真实无紫屏 `3414×1920` 画面。
- **修复「算力负载偏高」误报并修正画质监控解码管线文案（`app.ts` / `StatsMonitorView.vue`）**：在 `sync_player`、`player.state != 'playing'` 及引擎变更时自动重置 14s 预热与 8s 滑动检测窗口，彻底消除通过底部选单切换引擎引发的误报；画质监控准确展示 `硬解 (d3d11va-copy)` 状态。
- **新增直播间补帧选单「? 模式说明」侧边详解浮层（`BarPopoverView.vue` / `FullscreenHudView.vue` / `hud.rs`）**：普通窗口、窗口全屏与全屏模式下的补帧选单右上角均新增「模式说明」按钮，悬停即可预览、点击可固定在隔壁弹出与偏好设置同款的各模式详细选型说明与本机 GPU 推荐徽标。

---

## [2026-12-28] — PC `v2.3.5` — 多显卡自适应高画质补帧全面升级与运行期掉帧守护

### Windows PC 桌面端（`v2.3.5`）
- **重塑多显卡精细分级与原生 DXGI 物理索引绑定（`hardware.rs` / `doctor.rs`）**：
  - 精准区分具备 Tensor Core 的高阶 RTX（RTX 3060 Ti / 4060+ / 50xx → 推荐 `vs_nv` + 满血 `DRBA 120`）、中端 RTX（RTX 2050/2060/3050/4050/3060 Laptop → 推荐 `vs_nv` + `DRBA 轻量`）、主流 AMD/Intel/GTX 独显（推荐 `standard_dml` + 混合高画质 `DRBA 轻量`）与无 Tensor Core 的入门独显/核显（**GTX 1650 / 1050 Ti / RX 6400 / 6500 XT / Arc A380 / 核显** → 推荐 `standard_dml` + 升级版 `MVTools MVT_MQ` 高精光流），彻底避免低配卡被错误推入超负荷 AI 档位。
  - 在 `GpuAdapterInfo` 中保留 Windows 原生 `IDXGIFactory1::EnumAdapters1(idx)` 物理索引（`dxgi_index`），防止双显卡/虚拟显示器笔记本在 DirectML 模式下错绑核显。
- **DirectML 创新升级「全分辨率原画偶数帧 + 自适应缩放 AI 奇数帧」混合高画质管线（`drba_live.vpy` / `rife_live.vpy`）**：
  - 解决原先 DirectML 强跑 1080p60→120fps 导致连 RTX 4060 也仅 109fps、GTX 1650 与核显严重卡顿的问题；新管线完整保留 100% 原生 1080p 清晰度作为偶数原画帧与静态文字/HUD 锁定基准，仅对 8.3ms 瞬时奇数 AI 插值帧按显卡档位（`high=810p / mid=720p / entry & igpu=540p`）推理回升并补偿锐度，兼顾原生 1080p 锐度与高帧率稳帧（实测 Radeon 780M 核显由 48.9fps 跃升至 152.7fps+，RTX 4060 DirectML RIFE 由 37.3fps 提升至稳态 140+fps）。
- **MVTools 升级至 `MVT_MQ` 半像素高精光流 + 清晰原帧静态锁（`mvt_live.vpy`）**：
  - 由旧版 `MVT_LQ`（`pel=1, blksize=32`）升级为 `MVT_MQ`（`pel=2, sharp=2, rfilter=4, blksize=16`, 内置切屏防重影），并将静态锁同步升级为与 DRBA 一致的严格 3 帧阈值 + 形态学开运算 + 羽化清晰原帧锁定（彻底摒弃旧版 `0.5*(prev+next)` 双帧糊影），实测 1080p60→120fps 达 **445fps**，让 GTX 1650 等入门卡零画质损失稳跑 120Hz。
- **硬解减负、60Hz 智能直出护栏与运行期掉帧一键降档（`mpv.rs` / `app.ts`）**：
  - 启用 `mpv_PlayKit` 官方推荐的 `--hwdec=auto-copy`（`h264,hevc,vp8,vp9,av1`），由 GPU 专用解码模块解码释放 CPU 资源；
  - 透传 `VELO_DISPLAY_HZ` 至三套 `.vpy` 脚本：60Hz/75Hz 显示器观看 50~60fps 直播自动原画直出（实测 0% 额外负载），观看 30fps 直播仍自动补帧至 60fps；
  - 前端新增运行期实时掉帧守护：高刷环境下若连续 6 秒明显达不到目标帧率或密集掉帧，在顶部安全区弹出不遮挡画面的提示并提供 **「一键切至更流畅档位」** 快捷按钮。

---

## [2026-12-27] — PC `v2.3.4` & Android `v1.5.2` (`versionCode 152`) — 双端应用内自动更新检测与国内镜像加速直下升级

### Windows PC 桌面端（`v2.3.4`）
- **新增应用内自动更新检测与更新日志弹窗**：冷启动 2.5s 后静默检查新版本，亦可在「偏好设置 → 关于流帧直播」随时点击 **「检查更新」** 手动触发；同步并发探测 GitHub Releases API 与国内零限流 CDN 清单（`version.json`），择取最高版本并清晰展示本次更新内容。
- **双通道更新体验 + 国内加速节点并发测速**：支持 **「直接下载更新」**（下载前并发对国内镜像池与 GitHub 官方直连进行 64KB 测速与 PE 魔数 `MZ` 校验，自动择优高速节点，海外/香港用户亦会自动直连 GitHub，下载完一键拉起安装向导并自动退出旧进程无缝升级）与 **「前往 GitHub 更新」** 两种选择，并支持「忽略此版本」持久化。

### Android 移动端（`v1.5.2` · `versionCode 152`）
- **新增应用内自动更新检测与更新弹窗**：启动后静默检查新版本，支持在「偏好设置 → 关于」随时点击 **「检查更新」**；双源检测（GitHub Releases API + 国内 CDN `version.json`）规避国内直连限流。
- **应用内国内加速直下 + 一键覆盖安装**：多镜像并发测速并校验 APK 魔数（`PK`），应用内实时展示节点名、下载进度与速度；配置 `FileProvider` 与 `REQUEST_INSTALL_PACKAGES` 权限，下载完成后自动拉起系统安装器直接覆盖升级（保留同一正式签名密钥与全部关注/设置），亦支持随时切换「去 GitHub」下载。

---

## [2026-12-27] — PC `v2.3.3` — 修复拖拽松手画面卡住、纯 Rust 无损 FLV 录屏与未开播房头信息

### Windows PC 桌面端（`v2.3.3`）
- **修复拖拽边框松手后直播间画面卡住**：重构 `hud.rs` 与 `viewport.rs` 的缩放与 MPV 子窗同步机制——拖拽期间界面保持 60fps 实时自适应，但屏蔽对跨进程 `mpv.exe` 的高频 `ResizeBuffers` 调用，松手后通过 `LAST_MPV_SIZE` 去重执行严格单次精准贴合；经实机嵌入 `mpv.exe` 连续 3 轮快速拖拽验证，松手后播放时间与帧率持续推进零卡死。
- **彻底修复录屏生成空文件夹无视频文件的 Bug**：
  - 将无损录屏重构为内置在 `relay.rs` 中的 **纯 Rust 零转码 FLV 流直采录屏器（`FlvStreamTap`）**，实时缓存 FLV 头与音视频序列头、自动等待关键帧起录并将时间戳归零写入 `.flv`（文件名含本地日期时间），停止后校验磁盘真实字节并在顶部提醒显示文件大小与「打开所在目录」按钮；经实机拉取虎牙直播流录制验证，3.5 秒即可无损落盘 3.36 MB 标准 FLV 文件；
  - 修复 `open_in_explorer` 对不存在的文件路径误调 `create_dir_all` 生成同名空文件夹的问题。
- **搜索主播体验升级**：
  - 搜索结果卡片的 `+ 关注` 按钮升级为左侧带小红心的动画关注按钮（与发现卡片/房头同款跳动与光环动效）；
  - 点击未开播主播进入直播间（含搜索结果、我的关注与手动房号）时，完整保留并展示主播头像、昵称、平台图标、房间号、「暂未开播」徽标与关注按钮。
- **文案与工程结构统一**：PC 偏好设置关于页按钮精简为 **「GitHub主页」**；GitHub 仓库 PC 端源码目录正式由 `LiveFlow/` 重命名为 `VeloLive/`，与 `VeloAndroid/` 保持对称统一。

---

## [2026-12-26] — PC `v2.3.2` & Android `v1.5.1` (`versionCode 151`) — 实时自适应缩放、双端主播搜索、自定义录屏目录与 GitHub 反馈直达

### Windows PC 桌面端（`v2.3.2`）
- **恢复实时自适应窗口缩放体验**：重构 `hud.rs` 与 `viewport.rs` 的 Win32 `WM_SIZE` 拖拽缩放管线——按 ~60fps (`16ms`) 节流转发 `WM_SIZE` 给 WebView2 并配合 `SWP_ASYNCWINDOWPOS` (~50ms) 异步节流同步 MPV 子窗口，拖拽窗口边框时界面与视频画面实时流畅跟随适配，同时彻底杜绝高回报率鼠标引发的卡顿堆积，松手瞬间再执行一次精准落位。
- **新增「搜主播名字找直播间」功能**：纯 Rust 并发接入虎牙 / 斗鱼 / B站（WBI 签名）三平台官方直播搜索接口（`GET /api/search`）；顶部搜索栏自动识别链接/纯数字房间号（直达）与主播昵称/关键词（打开搜索结果画廊），支持「全平台三端同搜」与单平台筛选、直播状态红绿点展示、一键关注与「当作房间号直达」。
- **自定义录屏保存目录 + 修复录屏提醒被视频层遮挡**：
  - 在「偏好设置 → 播放与补帧」新增「无损录屏保存路径」卡片，支持浏览选择任意目录、一键打开文件夹与恢复默认目录（持久化至 `config.json` 的 `record_dir`）；
  - 修复直播间内右下角 Toast 被原生 Win32 MPV 视频层遮挡的 Bug：直播间模式下全局提醒自动停靠至顶部 54px 房头条安全区，并附带可点击的 **「打开所在目录」** 快捷按钮；录屏进行中时房头新增呼吸红点 **「录制中」** 徽标，同时向全屏/小窗推送 MPV OSD 提示。
- **关于页新增开源与反馈直达入口**：在「偏好设置 → 关于流帧直播」新增 **「访问 GitHub 开源主页」** 与 **「反馈问题 / 提交建议 (Issues)」** 按钮，通过原生系统浏览器一键跳转。

### Android 移动端（`v1.5.1` · `versionCode 151`）
- **新增「搜主播名字找直播间」功能**：在 `HuyaRepository` / `DouyuRepository` / `BilibiliRepository` / `LiveRepository` 接入三平台官方搜索并支持并发「全平台」同搜；直播广场顶部搜索抽屉自动区分房间号/链接（直达）与主播名称（列表检索），展示主播头像、开播状态点、房间标题与人气，点击即看。
- **偏好设置新增 GitHub 主页与 Issues 反馈入口**：在「偏好设置 → 关于」卡片底部新增 **「GitHub 主页」** 与 **「反馈 Issues」** 快捷按钮。

### 开源仓库视觉与文档升级
- **全新高清实拍展示图集**：将 PC 直播间与 Android 竖屏/横屏直播间统一升级为温润暗琥珀影院柔和舞台（规避真实直播流版权与肖像风险，突出 120fps 补帧与高刷弹幕界面），脱敏 Android 偏好设置中的个人登录昵称，合成两套超清多机联展图（`android-showcase-main.png` 与 `android-showcase-player.png`）并配套详尽页面功能导览。

---

## [2026-12-26] — PC `v2.3.1` — 窄窗布局防重叠、监控浮窗修复与「不安装补帧」纯净模式

### Windows 引擎安装向导与全流程增强（PC `v2.3.1`）
- **新增「纯净聚合直播版（不安装补帧，约 47 MB）」选项**：在引擎安装向导第 1 步新增「仅看直播（不装补帧）」快捷入口，第 2 步明确标注「纯净聚合直播版（不安装补帧）」，安装完成后自动设为「原画直出」纯净播放模式，后续随时可在偏好设置中一键升级补帧引擎。
- **内置 7-Zip 26.04 全包静默解压**：标准补帧版（`.exe` SFX 自解压包）现优先由内嵌官方 `7zr.exe` 直接多线程解包，既提供 83%→96% 实时解压百分比进度，也避免 Windows SmartScreen 拦截直接执行下载的 `.exe`。

### PC 端 UI 与体验修复（PC `v2.3.1`）
- **修复窄窗口顶栏与底栏按钮重叠**：
  - `TitleBar.vue` 由固定三列 Grid 升级为弹性 Flex 布局，缩短窗口宽度时自动收缩中央搜索框宽度并隐藏宽屏英文副标，彻底消除顶栏导航字样与搜索框重叠；
  - `PlayerControls.vue` 与 `main.css` 校准底部控制栏 `@container` 分阶断点，给清晰度胶囊设置可读最小宽度（不再压扁成孤立箭头），中间胶囊严格防溢出，窄窗下自动把音量条切换为悬停弹出竖向滑条。
- **根治点击顶栏视频信息弹出监控框时主窗口沉底/最小化**：
  - 定位 `hud.rs` 中 `position_owned_overlay` 未使用 `SWP_NOOWNERZORDER` 且遍历 `GetWindow(GW_HWNDPREV)` 误撞隐藏系统窗导致反向拖低主窗口 Z-order 的根因；重构为严格携带 `SWP_NOOWNERZORDER` 的 Win32 Owned 定位逻辑，并在关闭悬浮窗时安全交还主窗焦点。
- **提升视频画质监控浮窗通透度**：将监控底板透明度提升至更轻盈的半透明磨砂玻璃（`bg-[#151310]/58` + 文字清晰微阴影），查看帧率参数时不遮挡直播画面。
- **补帧 / 超分模式补充通俗说明与「3 秒速选指南」**：为所有补帧与超分模式编写面向普通用户的直白说明和适用场景标签，同步呈现在窗口底栏菜单、全屏 HUD 菜单、右侧画面抽屉及偏好设置页。

### 开源仓库文档优化
- **彻底解决 GitHub README 图片加载不全并恢复无损高清原图**：定位相对路径触发 `github.com/*/raw/*` 并发 302 限流问题，全面切换为 `raw.githubusercontent.com` 直链并恢复全套无损原图；同步保留用户手动修订的文案，将双端对比表头统一为「Windows PC 桌面端 · Velo Live / Android 移动端 · Velo Live」并补充清晰视觉图标。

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
