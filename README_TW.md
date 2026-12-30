<p align="center">
  <img src="https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@de07d50/docs/screenshots/hero-banner.png" alt="流幀直播 · Velo Live" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/Nuanyouyou/Velo-Live/releases"><img src="https://img.shields.io/badge/Windows-v2.3.13-C4622D?style=flat-square&logo=windows11&logoColor=white" alt="Windows v2.3.13" /></a>
  <a href="https://github.com/Nuanyouyou/Velo-Live/releases"><img src="https://img.shields.io/badge/Android-v1.5.2-3DDC84?style=flat-square&logo=android&logoColor=white" alt="Android v1.5.2" /></a>
  <img src="https://img.shields.io/badge/PC-Tauri%20v2%20%2B%20Rust%20%2B%20Vue%203-1C1917?style=flat-square" alt="PC Stack" />
  <img src="https://img.shields.io/badge/Mobile-Kotlin%20%2B%20Compose%20%2B%20Media3-1C1917?style=flat-square" alt="Android Stack" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue?style=flat-square" alt="MIT License" /></a>
</p>

<p align="center">
  <strong>🌐 語言 / Language：</strong> <a href="README.md">简体中文</a> · <b>繁體中文</b> · <a href="README_EN.md">English</a>
</p>

<p align="center">
  <strong>流幀直播（Velo Live）</strong> 是一款免費開源、跨平台（Windows + Android）的多平台聚合直播與畫質增強播放器。<br/>
  雙端統一採用溫潤克制的 <strong>Atelier Cinema 影院美學</strong>，告別雜亂網頁與廣告干擾，專注直播畫面本身。
</p>

---

## 🎬 PC 端多顯示卡自適應 120fps AI 即時補幀

市面上大多數聚合直播工具僅負責「把串流放出來」，而 **流幀直播 · Velo Live（Windows PC 桌面端）** 圍繞高更新率螢幕使用者深度打造了開箱即用的 **即時 AI / 光流補幀管線**，同時也為只想觀看原畫的使用者提供 **輕量無補幀模式**：

- 🚀 **60fps → 120fps 肉眼可見的滑順提升**：內建 **DRBA（清晰 / 輕量）**、**RIFE v4.6**、**MVTools**、**RTX VSR 超解析度** 與 **電競 RCAS 銳化**，在 CS2、英雄聯盟、特戰英豪（無畏契約）、三角洲行動、3A 主機遊戲等高速動態畫面中大幅消除拖影與卡頓感，搭配 **120Hz 亞像素 ASS 彈幕** 同步滑順滾動。
- 🖥️ **NVIDIA / AMD / Intel 全顯示卡自適應分級**：軟體啟動時透過 Windows DXGI 原生偵測顯示卡型號、真實實體索引與主螢幕更新率，高階卡享受滿血畫質、入門卡同樣穩幀不卡頓：
  - 🟢 **NVIDIA RTX 顯示卡（含 Tensor Core）**：高階 RTX 自動匹配 `TensorRT FP16` 全解析度 `DRBA 2×` 倍幀，支援獨立 `RTX VSR` 超分與可選 **「補幀疊加 RTX VSR 超分」** 進階開關（720p／低位元率來源推薦搭配 `MVT 2×` 或 `DRBA 輕量`），中階 RTX 推薦 `TensorRT DRBA 輕量`；
  - 🟠 **AMD Radeon / Intel Arc / 中階 GTX 獨顯**：自動路由至免編譯 `DirectML GPU` 混合全解析度管線（偶數幀與靜態文字／HUD 100% 保留原生 1080p 銳度，奇數 AI 幀自適應縮放穩幀）；
  - 🔵 **GTX 1650 等入門獨顯 / 內顯 / 輕薄筆電**：預設啟用升級版 `MVTools MVT_MQ` 半像素高精光流（100% 原生 1080p、零顯示卡算力瓶頸），亦可體驗低負載混合高畫質 `DRBA 輕量`，或直接選擇 **「純淨聚合直播版（不安裝補幀，約 47 MB）」** 極速安裝、原畫直出；
  - 🛡️ **智慧防卡頓護欄**：60Hz／75Hz 螢幕觀看 60fps 直播自動原畫直出省電零掉幀（30fps 來源仍補幀至 60fps），並內建執行期即時掉幀守護，算力不足時頂部一鍵平順降檔。
- ⚙️ **零侵入架構 + 三步驟自動部署精靈**：透過執行期命令列與獨立暫存目錄託管 `mpv`；首次啟動內建三步驟精靈（多鏡像併發測速 + 6 執行緒分片斷點續傳 + 內嵌 Public Domain 7-Zip 26.04 解壓），無需手動折騰 Python 或外掛環境。

> [!IMPORTANT]
> **📌 關於 Windows 桌面端與 Android 行動端的定位說明**  
> - 🖥️ **Windows PC 桌面端**：支援 **多平台聚合 + 120fps AI / 光流即時補幀（可按需選擇不安裝補幀）+ 一鍵無損錄影**，充分發揮桌面顯示卡算力與高更新率螢幕優勢。  
> - 📱 **Android 行動端**：**不包含補幀功能**，專注於 **純淨、輕量、低功耗、無廣告的多平台原生硬體解碼聚合觀影**，兼顧橫直螢幕操作手感、持續高併發彈幕與行動弱網穩定性。

---

## 📸 實機介面與核心功能導覽

### ☀️ 1. Windows PC · 直播廣場（溫潤亞麻淺色）

![Windows PC 直播廣場淺色](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@859cda4/docs/screenshots/pc-discover-light.jpg)

- 🧭 **可折疊暖調左側導覽列**：一鍵切換「直播廣場」「我的關注」「正在播放」，支援虎牙、鬥魚、B站快速直達；底部整合「偏好設定」與淺／深外觀滑塊切換。
- 🔎 **頂部跨平台膠囊搜尋**：支援輸入實況主名稱、房間號或直接貼上三平台直播間連結秒進，一眼查看開播狀態並直達直播間。
- 🎞️ **焦點賽事畫報 + 分區精選網格**：頂部焦點大卡突顯熱門藍光賽事與目前生效的補幀模式（如 `藍光 50M` · `DRBA 2×`）；下方支援按熱門分區流暢切換，卡片呈現即時熱度、藍光位元率標籤、所屬分區與一鍵關注。
- 📟 **底部即時硬體狀態列**：清晰展示目前識別的顯示卡、生效推論後端與螢幕更新率。

---

### 🌙 2. Windows PC · 直播廣場（絲絨暗影院深色）

![Windows PC 直播廣場深色](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@859cda4/docs/screenshots/pc-discover-dark.jpg)

- 🖤 **低眩光暖炭暗黑配色**：針對夜間觀賽與長時間看直播專門調校的「絲絨暗影院」深色材質，搭配溫潤琥珀金高亮，告別生硬刺眼的純黑高對比。
- 🎨 **滑順主題過渡**：支援於左下角、頂欄快捷圖示或偏好設定中無縫切換淺色、深色或跟隨 Windows 系統自動切換。

---

### 🎥 3. Windows PC · 120fps AI 補幀直播間（實機介面）

![Windows PC 120fps 補幀直播間](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@859cda4/docs/screenshots/pc-liveroom.png)

> *註：為避免公開儲存庫展示第三方即時直播版權畫面，下方展示圖已將視訊串流區域替換為柔和影院漸層舞台，外圍介面、幀率遙測、播控列與即時聊天室均為實機介面。*

- 📊 **即時畫質與補幀幀率遙測**：直播間頂欄即時顯示來源解析度、補幀前後幀率與位元率（如圖中 `1440p · 60→120fps · 2.1 Mbps`），點擊或按 `I` 鍵呼出通透半透明視訊監控浮窗。
- 🎛️ **底部一體化懸浮播控列**：整合暫停／恢復、重新整理、🔴 **一鍵無損錄影**（純 Rust 串流中繼直採無損 `.flv`，零轉碼、時間戳自動歸零，支援在設定中自訂儲存路徑並一鍵開啟所在資料夾）、音量控制、**線路與清晰度獨立切換**、**`DRBA 2× / MVT 2× / RTX VSR` 補幀模式熱切**、畫面比例切換（自動／填滿／拉伸／16:9／4:3）、彈幕開關與樣式精調。
- 🪟 **多形態觀影模式**：右下角快速切換 **視窗全螢幕 (`T`)**、**置頂鎖比例迷你小窗 (`P`)**、**真全螢幕懸浮 HUD (`F`)**，拖曳邊框即時自適應縮放且滑順零卡頓。
- 💬 **右側三合一抽屜 + 底部彈幕發送列**：支援「聊天」「彈幕設定（字號／透明度／螢幕佔比／粗體／描邊／屏蔽詞）」「畫面調校（RCAS 銳化／色彩）」隨時調整；右下角配備與左側播控列等高齊平的彈幕發送列，發出的彈幕同步上屏 120Hz 飄屏與聊天串流。

---

### ⚙️ 4. Windows PC · 偏好設定與硬體調校

![Windows PC 偏好設定](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@859cda4/docs/screenshots/pc-settings.jpg)

- 🗂️ **清晰分類的左側設定導覽**：涵蓋「一般與外觀」「帳號與高畫質」「播放與補幀」「快捷鍵與硬體」「關於流幀直播」五大板塊。
- 🖼️ **視覺化三卡片主題切換**：直觀預覽並切換「溫潤亞麻陶瓷」「絲絨暗影院」「跟隨系統外觀」。
- 🔧 **高度可自訂體驗**：自由設定啟動預設頁、預設平台、直播廣場顯示平台與 **自訂無損錄影儲存路徑**；內建 **B站掃碼登入**、**鬥魚 Cookie 指引**、**直連／系統／自訂代理切換**、**補幀 3 秒速選指南**、一鍵硬體環境診斷複製以及 **GitHub 主頁 / Issues 回報直達入口**。

---

### 📱 5. Android 行動端 · 直播廣場 / 我的關注 / 偏好設定（雙主題實拍）

![Android 行動端四屏聯展](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@35de4a7/docs/screenshots/android-showcase-main.png)

- ☀️🌙 **直播廣場（左一、左二 · 亞麻淺色 & 絲絨深色）**：延續桌面端溫潤影院美學，頂部整合 **實況主名稱／房間號全平台搜尋** 與一鍵主題切換；支援虎牙／鬥魚／B站彈簧滑塊平滑切台、下拉重新整理即時剔除已下播房間、焦點賽事大卡與橫向黃金比例雙列小卡（左上藍光位元率、左下即時熱度、右上跳動愛心一鍵關注）。
- ❤️ **我的關注（右二 · 絲絨深色）**：即時同步全平台開播狀態，頂部一眼掌握開播人數並透過橫向頭像光環一鍵進房，清晰區分「正在熱播（🟢 綠點）」與「暫未開播（🔴 紅點）」，支援全部／直播中／未開播快速篩選。
- ⚙️ **偏好設定（右一 · 亞麻淺色）**：提供三態視覺化主題卡片、啟動預設平台、**B站官方掃碼（單機存圖相簿掃碼）& 網頁登入**、**鬥魚手機網頁一鍵登入**、預設畫質與背景自動子母畫面（PiP）、彈幕不透明度（低至 10%）與關鍵字屏蔽管理，以及關於卡片內的 **GitHub 主頁與 Issues 回報入口**。

---

### 🎬 6. Android 行動端 · 直式聊天與橫式沉浸觀賽

![Android 直式與橫式直播間](https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@35de4a7/docs/screenshots/android-showcase-player.png)

- 📐 **直式直播間（左）**：上方 16:9 原生硬解舞台支援右上角 **線路與畫質獨立選單**、左下即時人氣、右下快速切換 **系統子母畫面小窗（支援小窗顯示彈幕）** 與橫式全螢幕；下方展示實況主資訊卡片、高併發持續滾動聊天串流，底部配備「彈幕設定」（字號／速度／區域／不透明度／關鍵字屏蔽）與快捷發彈幕列。
- 📺 **橫式沉浸觀賽（右）**：極簡透明頂部資訊列（標題、實況主人氣、即時時間與電量）；畫面左側上下滑動平滑調整 **螢幕亮度**、右側上下滑動調整 **媒體音量**（通透磨砂直向膠囊條，鬆手自動隱藏）；右下角集齊畫質切換、畫面比例、彈幕設定、**「我的關注」右側常駐快切列表**、子母畫面小窗與退出橫式。
- 🔊 **底層穩定性保障**：內建 **虎牙 FLV 音訊標頭 0ms 自動修復**（根治部分線路進房無聲）、純 Kotlin 無壓縮 RFC 6455 TLS 彈幕長連線，以及 **IPv4 優先 + 弱網斷線自癒連線池**。

---

## 🎯 雙端核心能力對比

| 功能模組 | 🖥️ Windows PC 桌面端 · Velo Live | 📱 Android 行動端 · Velo Live |
| :--- | :--- | :--- |
| 🌐 **聚合平台** | 虎牙 / 鬥魚 / B站（廣場分區、**搜實況主名／房號／連結**、我的關注） | 虎牙 / 鬥魚 / B站（廣場下拉刷新、**全平台搜實況主名／房號**、我的關注） |
| 🎞️ **播放核心** | 原生 Win32 託管 `mpv --wid` + 純 Rust 零拷貝本機串流中繼 | Media3 ExoPlayer + MediaCodec 原生硬解 + FLV 音訊標頭 0ms 自動修復 |
| ⚡ **AI 120fps 補幀** | **支援**：DRBA 清晰／輕量、RIFE v4.6、MVTools、RTX VSR（可選不安裝補幀的 47MB 輕量版） | **不含補幀**（專注輕量、低功耗、純淨原生硬解觀影） |
| 💬 **即時彈幕** | 純 Rust 原生 WebSocket + 120Hz ASS 亞像素彈幕 + 右側聊天室與發送列 | 純 Kotlin RFC 6455 TLS WebSocket 持續彈幕、10%–100% 不透明度、**關鍵字屏蔽** |
| 🪟 **觀影模式** | 60fps 即時縮放視窗 / 視窗全螢幕 (`T`) / 真全螢幕 (`F`) / 置頂小窗 (`P`) / 透明畫質監控 (`I`) / **自訂路徑無損錄影** | 直式 / 橫式全螢幕（滑動亮度音量條 + **右側常駐關注快切列表**）/ 系統 PiP 小窗彈幕 |
| 🔐 **帳號與回饋** | B站掃碼登入 / 鬥魚 Cookie 指引（僅本機使用）、直連／系統／自訂代理、內建 GitHub / Issues 回報 | B站掃碼（支援單機存圖相簿掃碼）& 手機網頁登入、鬥魚網頁登入、IPv4 優先弱網自癒、內建 GitHub / Issues 回報 |

---

## 📦 下載與快速上手

前往本儲存庫右側 **[Releases](https://github.com/Nuanyouyou/Velo-Live/releases)** 頁面下載最新預編譯安裝包：

| 平台 | 檔案名稱 | 說明 |
| :--- | :--- | :--- |
| 🖥️ **Windows x64（安裝版 · 推薦）** | `Velo-Live-2.3.13-win-x64-setup.exe` | 標準安裝精靈，首次啟動可一鍵安裝補幀引擎或選擇「不裝補幀（47MB 輕量版）」，內建鏡像加速自動更新 |
| 📁 **Windows x64（綠色可攜版）** | `Velo-Live-2.3.13-win-x64-portable.zip` | 解壓縮後雙擊 `Velo.exe` 直接執行，免安裝 |
| 📱 **Android 8.0+（正式簽章 APK）** | `Velo-Live-1.5.2-android.apk` | 獨立正式簽章全架構通用安裝包，內建加速直下覆蓋更新 |

### ⌨️ PC 端常用快捷鍵
- `F` / `F11` / 雙擊畫面：切換或退出全螢幕　｜　`T`：視窗內全螢幕　｜　`P`：迷你置頂小窗
- `Space`：暫停 / 恢復　｜　`M`：靜音　｜　`D`：彈幕開關　｜　`I`：即時視訊畫質監控　｜　`Esc`：退出全螢幕

---

## 🛠️ 從原始碼自行建置

本儲存庫採用 Monorepo 統一管理雙端原始碼：

```text
Velo-Live/
├── VeloLive/        # Windows PC 桌面端（Tauri v2 + Pure Rust + Vue 3 + TypeScript + Tailwind v4）
├── VeloAndroid/     # Android 行動端（Kotlin + Jetpack Compose + Material 3 + Media3 ExoPlayer）
├── docs/            # 專案展示截圖與文件資源
├── version.json     # 雙端應用程式內更新清單（經由 jsDelivr / gh-proxy 零限流分發）
├── CHANGELOG.md     # 雙端統一更新日誌
└── LICENSE          # MIT 開源授權條款
```

### 🖥️ 1. 建置 Windows PC 桌面端
前置依賴：Node.js 20+、Rust 工具鏈（stable）、Windows WebView2。

```bash
cd VeloLive
npm install
npm run tauri build
```
> 註：Release 建置請務必使用 `npm run tauri build`（或 `cargo build --release --features custom-protocol`）以啟用內嵌前端資源。

### 📱 2. 建置 Android 行動端
前置依賴：JDK 17、Android SDK（API 35/36）、Gradle 8.13+。

```bash
cd VeloAndroid
gradle assembleRelease --no-daemon
```
> 註：若未設定本機 `keystore.properties`，Gradle 會自動回退為 debug 簽章以便開箱即編；正式分發可自行設定 `keystore.properties`（已被 `.gitignore` 排除，切勿提交私鑰）。

---

## 🙏 開源元件與致謝

- 🎬 [mpv](https://mpv.io/) & [hooke007/mpv_PlayKit](https://github.com/hooke007/mpv_PlayKit) — 強大的本機播放核心與 VapourSynth 補幀生態
- ✨ [VapourSynth](https://www.vapoursynth.com/) / k7sfunc / DRBA / RIFE / MVTools — 即時光流與 AI 補幀演算法
- 📦 [7-Zip](https://www.7-zip.org/) (`7zr.exe`, Public Domain) — PC 端引擎精靈多演算法 7z 解壓支援
- 🦀 [Tauri v2](https://tauri.app/) / [Rust](https://www.rust-lang.org/) / [Vue 3](https://vuejs.org/) / [Tailwind CSS](https://tailwindcss.com/)
- 🤖 [Jetpack Compose](https://developer.android.com/compose) / [AndroidX Media3](https://developer.android.com/media/media3) / [OkHttp](https://square.github.io/okhttp/) / [ZXing](https://github.com/zxing/zxing)

---

## ⚖️ 免責聲明與合規說明（Disclaimer）

1. **非商業開源學習性質**：本專案（流幀直播 / Velo Live）為完全免費、無廣告、無商業盈利的開源技術學習與本機播放畫質增強工具，僅用於程式設計學習（Rust / Tauri / VapourSynth / Jetpack Compose）與個人觀影體驗探索。
2. **不提供、不儲存、不轉播任何內容**：本軟體僅在使用者本機裝置直接存取各平台公開的網頁與播放介面，**不架設任何中轉或分發伺服器，不儲存、不快取、不轉播任何影音串流、封面或彈幕資料**。
3. **憑證隱私與帳號安全**：使用者可選擇登入本人平台帳號以解鎖平台向登入使用者提供的清晰度或功能；相關 Cookie／登入憑證**僅儲存在使用者本機裝置**，絕不上傳至任何第三方伺服器。本軟體不提供任何破解付費內容、繞過付費訂閱或破壞平台正常計費機制的功能。
4. **商標與智慧財產權歸屬**：軟體中涉及的各直播平台名稱、平台圖示及直播內容版權均歸其各自官方或內容創作者所有，本軟體展示對應平台圖示僅用於明確內容來源。請使用者在遵守當地法律法規及對應直播平台《使用者條款》的前提下合法使用本軟體。
5. **權利人回應機制**：如任何直播平台方、內容創作者或相關權利人認為本專案的任何程式碼、介面適配或展示內容存在不妥之處，請透過本儲存庫 **Issues** 聯繫作者，作者將在核實後第一時間配合修改或下架對應模組。
6. **開源授權條款**：本專案原始碼基於 [MIT License](LICENSE) 釋出，使用本專案即代表您已閱讀並同意上述全部聲明，因違規使用或二次商業分發產生的一切後果由使用者自行承擔。
