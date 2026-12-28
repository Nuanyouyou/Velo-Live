import { defineStore } from "pinia";
import { ref, computed } from "vue";
import { listen } from "@tauri-apps/api/event";
import { api, tauriBridge, waitForBackend } from "../api/client";
import {
  ENGINE_OPTIONS,
  PLATFORM_LIST,
  PLATFORM_META,
  detectPlatformFromInput,
  type AppConfig,
  type AspectMode,
  type ChatMessage,
  type DanmakuConfig,
  type DoctorReport,
  type DrawerTab,
  type EngineConfig,
  type EngineType,
  type FavoriteRoom,
  type InstallProgress,
  type NavPage,
  type PlatformType,
  type PlayerTelemetry,
  type RoomInfo,
  type SearchRoomResult,
  type UpdateDownloadProgress,
  type UpdateInfo,
} from "../types";

export const useAppStore = defineStore("app", () => {
  const ready = ref(false);
  const initError = ref("");
  const activePage = ref<NavPage>("home");
  const pageDirection = ref<"forward" | "backward">("forward");
  const homeTab = ref<"favorites" | "discover">("discover");
  const discoverPlatform = ref<PlatformType>("huya");
  const discoverRoomCounts = ref<Record<PlatformType, number>>({
    huya: 0,
    douyu: 0,
    bilibili: 0,
  });
  const leftRailCollapsed = ref(false);
  const userLeftRailCollapsed = ref(false);
  const drawerOpen = ref(true);
  const drawerTab = ref<DrawerTab>("chat");
  const theaterMode = ref(false);
  const isFullscreen = ref(false);
  const isWindowFullscreen = ref(false);
  const isMiniMode = ref(false);
  const miniPinned = ref(true);
  const miniLockAspect = ref(true);
  const statsMonitorVisible = ref(false);
  const setupWizardOpen = ref(false);
  const setupProgress = ref<InstallProgress | null>(null);
  const searchPanelOpen = ref(false);
  const searchKeyword = ref("");
  const searchScope = ref<"all" | PlatformType>("all");
  const searchResults = ref<SearchRoomResult[]>([]);
  const searchLoading = ref(false);
  const searchError = ref("");
  let searchSeq = 0;

  const PAGE_ORDER: Record<NavPage, number> = { home: 0, live: 1, settings: 2 };

  function setActivePage(next: NavPage) {
    if (activePage.value === next) return;
    pageDirection.value = PAGE_ORDER[next] >= PAGE_ORDER[activePage.value] ? "forward" : "backward";
    activePage.value = next;
    // 进入直播间默认优雅收起左侧导航栏以完整保留方案 B 双层顶栏宽屏观赛视角；离开时恢复用户偏好
    if (next === "live") {
      leftRailCollapsed.value = true;
    } else {
      leftRailCollapsed.value = userLeftRailCollapsed.value;
    }
  }

  function toggleLeftRail() {
    leftRailCollapsed.value = !leftRailCollapsed.value;
    if (activePage.value !== "live") {
      userLeftRailCollapsed.value = leftRailCollapsed.value;
    }
  }

  function navigateToDiscover(plat?: PlatformType) {
    searchPanelOpen.value = false;
    if (plat) {
      discoverPlatform.value = plat;
    }
    homeTab.value = "discover";
    setActivePage("home");
  }

  function navigateToFavorites() {
    searchPanelOpen.value = false;
    homeTab.value = "favorites";
    setActivePage("home");
  }

  async function runStreamerSearch(keyword: string, scope: "all" | PlatformType = "all") {
    const q = keyword.trim();
    if (!q) return;
    const ticket = ++searchSeq;
    searchKeyword.value = q;
    searchScope.value = scope;
    searchPanelOpen.value = true;
    searchLoading.value = true;
    searchError.value = "";
    setActivePage("home");
    try {
      const res = await api.searchRooms(q, scope);
      if (ticket !== searchSeq) return;
      searchResults.value = res.results || [];
    } catch (err) {
      if (ticket !== searchSeq) return;
      searchResults.value = [];
      searchError.value = err instanceof Error ? err.message : String(err);
    } finally {
      if (ticket === searchSeq) {
        searchLoading.value = false;
      }
    }
  }

  function closeSearchPanel() {
    searchPanelOpen.value = false;
  }

  const config = ref<AppConfig>({
    mpv_path: "D:\\mpv_PlayKit\\mpv.exe",
    default_quality: "best",
    close_behavior: "ask",
    mini_always_on_top: true,
    mini_lock_aspect: true,
    default_platform: "huya",
    default_home_tab: "discover",
    discover_platforms: ["huya", "douyu", "bilibili"],
    proxy_mode: "direct",
    proxy_url: "",
    auto_refresh_favorites: true,
    bilibili_cookie: "",
    douyu_cookie: "",
    record_dir: "",
    ignored_update_version: "",
    danmaku: {
      enabled: true,
      font_size: 34,
      opacity: 0.47,
      area_ratio: 0.27,
      duration: 11.2,
      max_active: 24,
      bold: true,
      outline: 1.0,
      font_name: "Microsoft YaHei",
      block_keywords: [],
    },
    visual: {
      cs_tune: true,
      rcas_sharpness: 0.85,
      qcom_strength: 5.0,
      saturation: 5,
      contrast: 2,
      brightness: 0,
      volume: 100,
      muted: false,
      aspect_mode: "auto",
    },
    engine: {
      engine: "drba",
      gpu_backend: "auto",
      gpu_device_id: -1,
      hud_lock: true,
      pre_clean_crosshair: true,
      odd_sharpness: true,
      vsr_scale: 1.3333333,
      vsr_stack: false,
    },
  });

  const favorites = ref<FavoriteRoom[]>([]);
  const favoritesLoading = ref(false);
  const doctor = ref<DoctorReport | null>(null);
  const doctorLoading = ref(false);

  // 应用内自动更新状态（双源检测 + 国内镜像并发测速下载）
  const updateModalOpen = ref(false);
  const updateChecking = ref(false);
  const updateInfo = ref<UpdateInfo | null>(null);
  const updateProgress = ref<UpdateDownloadProgress>({
    stage: "idle",
    version: "",
    percent: 0,
    downloaded_bytes: 0,
    total_bytes: 0,
    speed_mbps: 0,
    node_name: "",
    file_path: "",
    message: "",
    error: "",
  });
  let updatePollTimer: number | null = null;

  function stopUpdatePolling() {
    if (updatePollTimer !== null) {
      window.clearInterval(updatePollTimer);
      updatePollTimer = null;
    }
  }

  async function checkForUpdates(manual = false) {
    if (updateChecking.value) return;
    updateChecking.value = true;
    try {
      const info = await api.checkUpdate();
      updateInfo.value = info;
      if (info.has_update) {
        const ignored = (config.value.ignored_update_version || "").trim();
        if (!manual && ignored && ignored === info.latest_version) {
          return;
        }
        if (manual) {
          updateModalOpen.value = true;
        } else if (activePage.value !== "live" && !setupWizardOpen.value) {
          updateModalOpen.value = true;
        } else {
          showToast(`发现新版本 v${info.latest_version}`, 5600, {
            label: "查看更新",
            onClick: () => {
              if (activePage.value === "live") {
                setActivePage("settings");
              }
              updateModalOpen.value = true;
            },
          });
        }
      } else if (manual) {
        showToast(`当前已是最新版本 v${info.current_version}`, 2600);
      }
    } catch (err) {
      if (manual) {
        showToast(
          `检查更新失败：${err instanceof Error ? err.message : String(err)}`,
          3600
        );
      }
    } finally {
      updateChecking.value = false;
    }
  }

  async function ignoreCurrentUpdate() {
    const ver = updateInfo.value?.latest_version?.trim();
    updateModalOpen.value = false;
    if (!ver) return;
    try {
      config.value = await api.saveConfig({
        ...config.value,
        ignored_update_version: ver,
      });
      showToast(`已忽略 v${ver} 更新提醒，下次发布新版将重新提醒`, 2800);
    } catch {
      // ignore
    }
  }

  async function startUpdateDownload(useMirror = true) {
    const info = updateInfo.value;
    if (!info) return;
    try {
      updateProgress.value = await api.startUpdateDownload({
        version: info.latest_version,
        asset_name: info.asset_name,
        download_url: info.download_url,
        size_bytes: info.size_bytes,
        use_mirror: useMirror,
      });
      stopUpdatePolling();
      updatePollTimer = window.setInterval(async () => {
        try {
          const st = await api.getUpdateStatus();
          updateProgress.value = st;
          if (["ready", "error", "cancelled", "idle"].includes(st.stage)) {
            stopUpdatePolling();
          }
        } catch {
          stopUpdatePolling();
        }
      }, 280);
    } catch (err) {
      showToast(err instanceof Error ? err.message : "启动更新下载失败", 3200);
    }
  }

  async function cancelUpdateDownload() {
    stopUpdatePolling();
    try {
      updateProgress.value = await api.cancelUpdateDownload();
    } catch {
      // ignore
    }
  }

  async function installDownloadedUpdate() {
    const fp = updateProgress.value.file_path;
    if (!fp) return;
    try {
      await api.installUpdate(fp);
      showToast("已启动安装向导，正在退出旧版本完成升级...", 2500);
      window.setTimeout(() => {
        tauriBridge.closeApp();
      }, 500);
    } catch (err) {
      showToast(err instanceof Error ? err.message : "启动安装向导失败", 3600);
    }
  }

  const currentRoom = ref<RoomInfo | null>(null);
  const lastAttemptedRoom = ref<{ platform: PlatformType; room_id: string } | null>(null);
  const selectedQuality = ref("best");
  const playerState = ref<string>("idle");
  const statusMessage = ref<string>("");
  const isRecording = ref(false);
  const recordingPath = ref("");
  const chatMessages = ref<ChatMessage[]>([]);
  const toastMessage = ref<string>("");
  const toastAction = ref<{ label: string; onClick: () => void } | null>(null);
  let toastTimer: number | null = null;

  const telemetry = ref<PlayerTelemetry>({
    state: "idle",
    room_id: "",
    engine: "drba",
    vsr_stacked: false,
    quality: "best",
    line_name: "",
    quality_label: "",
    src_fps: 0,
    out_fps: 0,
    display_fps: 0,
    width: 0,
    height: 0,
    bitrate_mbps: 0,
    dropped_frames: 0,
    decoder_dropped: 0,
    cache_sec: 0,
    avsync_ms: 0,
    video_codec: "",
    pixel_format: "",
    hwdec: "",
    colormatrix: "",
    audio_info: "",
    volume: 100,
    muted: false,
    paused: false,
  });

  let ws: WebSocket | null = null;
  let dmDebounce: number | null = null;
  let visualDebounce: number | null = null;

  // 运行期补帧掉帧守护：当用户手动选了超出本机算力的补帧模式（如低配卡强开高负载模式）时，
  // 预热 14 秒后若连续 8 秒明显达不到目标帧率或密集掉帧即弹出非遮挡顶部提示，支持一键平顺降档
  let frameGuardStartedAt = 0;
  let frameGuardLowStreak = 0;
  let frameGuardPrevDropped = 0;
  let frameGuardDropWindow: number[] = [];
  let frameGuardWarnedKey = "";
  let frameGuardLastEngine = "";

  function resetFrameGuard() {
    frameGuardStartedAt = 0;
    frameGuardLowStreak = 0;
    frameGuardPrevDropped = 0;
    frameGuardDropWindow = [];
  }

  function nextDowngradeEngine(cur: EngineType): { id: EngineType; label: string } | null {
    const avail = new Map((doctor.value?.available_engines || []).map((e) => [e.id, e.available]));
    const canUse = (id: EngineType) => (avail.size ? avail.get(id) !== false : true);
    if (cur === "drba" || cur === "rife") {
      if (canUse("drba_lite")) return { id: "drba_lite", label: "DRBA 轻量" };
      if (canUse("mvt")) return { id: "mvt", label: "MVT 高精光流" };
      return { id: "none", label: "原画直出" };
    }
    if (cur === "drba_lite" || cur === "svp") {
      if (canUse("mvt")) return { id: "mvt", label: "MVT 高精光流" };
      return { id: "none", label: "原画直出" };
    }
    if (cur === "mvt") {
      return { id: "none", label: "原画直出" };
    }
    return null;
  }

  function evaluateFrameHealth(t: PlayerTelemetry) {
    if (activePage.value !== "live" || playerState.value !== "playing" || t.paused) return;
    const eng = config.value.engine.engine;
    if (!["drba", "drba_lite", "rife", "mvt", "svp"].includes(eng)) return;
    // 切换引擎瞬间可能仍收到旧进程残留遥测，严格比对引擎名并在变更时重置预热窗口
    if (t.engine && t.engine !== eng) {
      resetFrameGuard();
      return;
    }
    const engKey = `${eng}:${t.vsr_stacked ? "vsr" : "base"}`;
    if (frameGuardLastEngine !== engKey) {
      frameGuardLastEngine = engKey;
      resetFrameGuard();
    }
    if (t.src_fps < 20 || t.out_fps < 1) return;

    const dispHz = t.display_fps > 20 ? t.display_fps : doctor.value?.display_hz || 120;
    // 60Hz/75Hz 显示器看 50~60fps 源时脚本会自动原画直出，不误报掉帧
    if (dispHz <= 75 && t.src_fps >= 48) {
      frameGuardLowStreak = 0;
      return;
    }

    const now = Date.now();
    if (!frameGuardStartedAt) {
      frameGuardStartedAt = now;
      frameGuardPrevDropped = t.dropped_frames;
      return;
    }
    // 留足 14 秒稳态预热窗口（含首帧拉流、TensorRT 加载与显卡升频），绝不误报
    if (now - frameGuardStartedAt < 14_000) {
      frameGuardPrevDropped = t.dropped_frames;
      return;
    }

    const sessionKey = `${t.platform || "huya"}:${t.room_id}:${eng}:${t.vsr_stacked ? "vsr" : "base"}`;
    if (frameGuardWarnedKey === sessionKey) return;

    const expectedFps = Math.min(t.src_fps * 2, dispHz);
    const deltaDrop = Math.max(0, t.dropped_frames - frameGuardPrevDropped);
    frameGuardPrevDropped = t.dropped_frames;
    frameGuardDropWindow.push(deltaDrop);
    if (frameGuardDropWindow.length > 8) frameGuardDropWindow.shift();
    const recentDrops = frameGuardDropWindow.reduce((a, b) => a + b, 0);

    const fpsTooLow = expectedFps >= 50 && t.out_fps < expectedFps * 0.76;
    const dropsTooHigh = recentDrops >= 24;

    if (fpsTooLow || dropsTooHigh) {
      frameGuardLowStreak += 1;
    } else {
      frameGuardLowStreak = Math.max(0, frameGuardLowStreak - 1);
    }

    if (frameGuardLowStreak >= 8) {
      frameGuardWarnedKey = sessionKey;
      const curShort = ENGINE_OPTIONS.find((o) => o.id === eng)?.short || eng;
      if (t.vsr_stacked) {
        showToast(
          `当前「${curShort} + RTX VSR」显卡负载偏高（实时 ${Math.round(t.out_fps)}fps），建议关闭叠加超分或改用 MVT 120 / DRBA 轻量`,
          7800,
          {
            label: "关闭叠加 VSR",
            onClick: () => {
              switchEngine({ ...config.value.engine, vsr_stack: false });
            },
          }
        );
        return;
      }
      const next = nextDowngradeEngine(eng);
      if (next) {
        showToast(
          `当前「${curShort}」算力负载偏高（实时 ${Math.round(t.out_fps)}fps），建议切至更流畅档位`,
          7500,
          {
            label: `一键切至 ${next.label}`,
            onClick: () => {
              switchEngine({ ...config.value.engine, engine: next.id });
            },
          }
        );
      }
    }
  }

  const isFavorited = computed(() => {
    if (!currentRoom.value) return false;
    return favorites.value.some(
      (f) =>
        f.platform === currentRoom.value?.platform &&
        f.room_id === currentRoom.value?.room_id
    );
  });

  const supportsRtxVsr = computed(() => {
    const gpus = doctor.value?.gpus || [];
    if (gpus.some((g) => g.supports_rtx_vsr)) return true;
    const vsrMeta = doctor.value?.available_engines?.find((e) => e.id === "vsr");
    return Boolean(vsrMeta?.available);
  });

  // 按当前显卡与运行库能力动态整理引擎选项（隐藏不支持的 RTX VSR / 未安装的 SVPflow）
  const adaptiveEngineOptions = computed(() => {
    const availList = doctor.value?.available_engines || [];
    const byId = new Map(availList.map((a) => [a.id, a]));
    const cur = config.value.engine.engine;
    return ENGINE_OPTIONS.filter((opt) => {
      const meta = byId.get(opt.id);
      if (!meta) return opt.id !== "svp";
      if (opt.id === "svp" && !meta.available && cur !== "svp") return false;
      if (opt.id === "vsr" && !meta.available && cur !== "vsr") return false;
      return true;
    }).map((opt) => {
      const meta = byId.get(opt.id);
      return {
        ...opt,
        available: meta ? meta.available : true,
        recommended: meta ? meta.recommended : false,
        backend: meta ? meta.backend : "",
        backend_label: meta ? meta.backend_label : "",
        reason: meta ? meta.reason : "",
      };
    });
  });

  // 按用户在设置中勾选的「直播广场显示平台」动态筛选展示列表（保底至少 1 个平台）
  const enabledDiscoverPlatforms = computed(() => {
    const raw = config.value.discover_platforms;
    if (!raw || !raw.length) return PLATFORM_LIST;
    const set = new Set(raw);
    const filtered = PLATFORM_LIST.filter((p) => set.has(p.id));
    return filtered.length ? filtered : PLATFORM_LIST;
  });

  function showToast(
    msg: string,
    ms = 2400,
    action?: { label: string; onClick: () => void } | null
  ) {
    toastMessage.value = msg;
    toastAction.value = action ?? null;
    if (toastTimer) window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => {
      toastMessage.value = "";
      toastAction.value = null;
    }, ms);
  }

  async function init() {
    try {
      const info = await waitForBackend();
      config.value = await api.getConfig();
      // 每次启动默认直接打开「直播广场」页面
      homeTab.value = "discover";
      const enabledPlats = enabledDiscoverPlatforms.value;
      const prefPlat = config.value.default_platform || "huya";
      discoverPlatform.value = enabledPlats.some((p) => p.id === prefPlat)
        ? prefPlat
        : enabledPlats[0]?.id || "huya";
      favorites.value = await api.listFavorites(false);
      connectWs(info.wsUrl);
      if (tauriBridge.isTauri()) {
        await listen<boolean>("liveflow://fullscreen-changed", (event) => {
          isFullscreen.value = Boolean(event.payload);
        });
        await listen<boolean>("velo://window-fs-changed", (event) => {
          isWindowFullscreen.value = Boolean(event.payload);
        });
        await listen<boolean>("velo://mini-changed", (event) => {
          isMiniMode.value = Boolean(event.payload);
        });
        await listen<boolean>("velo://mini-pinned-changed", (event) => {
          miniPinned.value = Boolean(event.payload);
        });
        await listen<boolean>("velo://mini-lock-aspect-changed", (event) => {
          miniLockAspect.value = Boolean(event.payload);
        });
        await listen<boolean>("velo://stats-visible-changed", (event) => {
          statsMonitorVisible.value = Boolean(event.payload);
        });
        await listen<string>("velo://player-action", (event) => {
          handleContextAction(event.payload);
        });
      }
      miniPinned.value = config.value.mini_always_on_top ?? true;
      miniLockAspect.value = config.value.mini_lock_aspect ?? true;
      ready.value = true;
      if (config.value.auto_refresh_favorites !== false) {
        refreshFavorites();
      }
      await runDoctor();
      // 首次启动或未检测到本地 MPV 核心时自动弹出引擎安装与配置向导；已就绪用户零打扰
      if (doctor.value && !doctor.value.mpv_found) {
        setupWizardOpen.value = true;
      } else {
        // 延迟 2.5s 后台静默检查新版本，不拖慢冷启动
        window.setTimeout(() => {
          checkForUpdates(false);
        }, 2500);
      }
    } catch (err) {
      initError.value = err instanceof Error ? err.message : String(err);
    }
  }

  function connectWs(wsUrl: string) {
    if (ws) {
      try {
        ws.close();
      } catch {
        // ignore
      }
    }
    ws = new WebSocket(wsUrl);
    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(ev.data);
        if (msg.type === "danmaku.message") {
          chatMessages.value.push(msg.data as ChatMessage);
          if (chatMessages.value.length > 260) {
            chatMessages.value.splice(0, chatMessages.value.length - 200);
          }
        } else if (msg.type === "player.state") {
          playerState.value = msg.data.state;
          statusMessage.value = msg.data.message || "";
          if (msg.data.state !== "playing") {
            resetFrameGuard();
          }
          if (["idle", "offline", "error"].includes(msg.data.state)) {
            isRecording.value = false;
            recordingPath.value = "";
          }
        } else if (msg.type === "player.recording") {
          isRecording.value = Boolean(msg.data?.recording);
          recordingPath.value = String(msg.data?.path || "");
        } else if (msg.type === "player.telemetry") {
          const prevW = telemetry.value.width;
          const prevH = telemetry.value.height;
          telemetry.value = msg.data as PlayerTelemetry;
          config.value.visual.volume = Math.max(0, Math.min(100, telemetry.value.volume));
          config.value.visual.muted = telemetry.value.muted;
          if (
            telemetry.value.width > 64 &&
            telemetry.value.height > 64 &&
            (telemetry.value.width !== prevW || telemetry.value.height !== prevH)
          ) {
            tauriBridge.setVideoAspect(telemetry.value.width, telemetry.value.height);
          }
          evaluateFrameHealth(telemetry.value);
        } else if (msg.type === "player.shortcut") {
          handleMpvShortcut(msg.data.action);
        } else if (msg.type === "setup.progress") {
          setupProgress.value = msg.data as InstallProgress;
        } else if (msg.type === "setup.completed") {
          if (msg.data?.config) {
            config.value = msg.data.config as AppConfig;
          }
          if (msg.data?.doctor) {
            doctor.value = msg.data.doctor as DoctorReport;
          }
        }
      } catch {
        // ignore
      }
    };
    ws.onclose = () => {
      window.setTimeout(() => {
        if (ready.value) connectWs(wsUrl);
      }, 2000);
    };
  }

  async function toggleStatsMonitor(force?: boolean) {
    const next = force !== undefined ? force : !statsMonitorVisible.value;
    statsMonitorVisible.value = next;
    await tauriBridge.setStatsMonitorVisible(next);
  }

  async function handleContextAction(action: string) {
    if (action === "toggle_stats") {
      await toggleStatsMonitor();
    } else if (action === "toggle_pause") {
      updateVisualLive({ paused: !telemetry.value.paused }, true);
    } else if (action === "toggle_mute") {
      updateVisualLive({ muted: !config.value.visual.muted }, true);
    } else if (action === "toggle_danmaku") {
      updateDanmakuLive({ enabled: !config.value.danmaku.enabled }, true);
    } else if (action === "toggle_fullscreen") {
      await setFullscreen(!isFullscreen.value);
    } else if (action === "toggle_window_fs") {
      await setWindowFullscreen(!isWindowFullscreen.value);
    } else if (action === "toggle_mini") {
      await setMiniMode(!isMiniMode.value);
    } else if (action === "cycle_aspect") {
      const order: AspectMode[] = ["auto", "fill", "stretch", "16:9", "4:3"];
      const cur = config.value.visual.aspect_mode || "auto";
      const next = order[(order.indexOf(cur) + 1) % order.length];
      updateVisualLive({ aspect_mode: next }, true);
      const labelMap: Record<AspectMode, string> = {
        auto: "自动（原始比例）",
        fill: "填充（等比铺满）",
        stretch: "拉伸（强制铺满）",
        "16:9": "强制 16:9",
        "4:3": "强制 4:3",
      };
      showToast(`画面比例：${labelMap[next]}`, 1500);
    } else if (action === "sync_config") {
      try {
        config.value = await api.getConfig();
        miniPinned.value = config.value.mini_always_on_top ?? true;
        miniLockAspect.value = config.value.mini_lock_aspect ?? true;
      } catch {
        // ignore
      }
    } else if (action === "sync_player") {
      try {
        resetFrameGuard();
        config.value = await api.getConfig();
        const st = await api.getPlayerStatus();
        if (st.selected_quality) selectedQuality.value = st.selected_quality;
        if (st.engine?.engine) {
          config.value.engine = st.engine;
          frameGuardLastEngine = `${st.engine.engine}:${st.engine.vsr_stack ? "vsr" : "base"}`;
        }
        if (currentRoom.value && st.stream_lines?.length) {
          currentRoom.value.stream_lines = st.stream_lines;
        }
      } catch {
        // ignore
      }
    } else if (action === "reload_stream" && currentRoom.value) {
      await openRoom(
        currentRoom.value.room_id,
        selectedQuality.value,
        currentRoom.value.platform
      );
    } else if (action === "stop_and_home") {
      await stopRoom(true);
    }
  }

  async function handleMpvShortcut(action: string) {
    if (action === "toggle_fullscreen") {
      await setFullscreen(!isFullscreen.value);
    } else if (action === "exit_fullscreen") {
      if (isFullscreen.value) {
        await setFullscreen(false);
      } else if (isWindowFullscreen.value) {
        await setWindowFullscreen(false);
      }
    } else if (action === "toggle_window_fs") {
      await setWindowFullscreen(!isWindowFullscreen.value);
    } else if (action === "toggle_stats") {
      await toggleStatsMonitor();
    } else if (action === "toggle_mini") {
      await setMiniMode(!isMiniMode.value);
    }
  }

  async function setFullscreen(val: boolean) {
    isFullscreen.value = val;
    await tauriBridge.setFullscreen(val);
  }

  async function setWindowFullscreen(val: boolean) {
    if (val && !currentRoom.value) {
      showToast("请先打开一个直播间再切换窗口全屏");
      return;
    }
    isWindowFullscreen.value = val;
    await tauriBridge.setWindowFullscreen(val);
  }

  async function setMiniMode(val: boolean) {
    if (val && !currentRoom.value) {
      showToast("请先打开一个直播间再切换小窗");
      return;
    }
    const pinned = config.value.mini_always_on_top ?? true;
    const lockAspect = config.value.mini_lock_aspect ?? true;
    isMiniMode.value = val;
    miniPinned.value = pinned;
    miniLockAspect.value = lockAspect;
    await tauriBridge.setMiniMode(val, pinned, lockAspect);
  }

  async function requestCloseApp() {
    if (!tauriBridge.isTauri()) return;
    const behavior = config.value.close_behavior || "ask";
    if (behavior === "exit") {
      await tauriBridge.closeApp();
    } else if (behavior === "minimize") {
      await tauriBridge.minimizeMainApp();
    } else {
      await tauriBridge.showCloseDialog();
    }
  }

  async function refreshFavorites() {
    favoritesLoading.value = true;
    try {
      favorites.value = await api.listFavorites(true);
    } catch {
      // ignore network flake
    } finally {
      favoritesLoading.value = false;
    }
  }

  async function runDoctor() {
    doctorLoading.value = true;
    try {
      doctor.value = await api.getDoctor();
    } catch (err) {
      showToast(`环境体检失败: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      doctorLoading.value = false;
    }
  }

  async function openRoom(
    rawInput: string,
    quality?: string,
    platformHint: PlatformType = "huya",
    initialMeta?: {
      streamer?: string;
      title?: string;
      avatar?: string;
      cover?: string;
      category?: string;
      is_live?: boolean;
      viewer_count?: number;
    }
  ) {
    const cleaned = rawInput.trim();
    if (!cleaned) return;
    if (doctor.value && !doctor.value.mpv_found) {
      setupWizardOpen.value = true;
      showToast("请先完成 MPV 播放引擎安装或关联本地 mpv.exe", 3200);
      return;
    }
    const platform = detectPlatformFromInput(cleaned, platformHint);
    const pShort = PLATFORM_META[platform].short;
    lastAttemptedRoom.value = { platform, room_id: cleaned };
    setActivePage("live");
    chatMessages.value = [];

    // 若从搜索结果/关注列表带有主播基础信息，立即填充房头（即使未开播也保留头像、名字、房间号与关注按钮）
    const fallbackRoom: RoomInfo | null = initialMeta
      ? {
          platform,
          room_id: cleaned,
          url: "",
          title: initialMeta.title || "",
          streamer: initialMeta.streamer || cleaned,
          avatar: initialMeta.avatar || "",
          cover: initialMeta.cover || "",
          category: initialMeta.category || "",
          is_live: Boolean(initialMeta.is_live),
          viewer_count: initialMeta.viewer_count || 0,
          qualities: [],
          stream_lines: [],
        }
      : null;

    currentRoom.value = fallbackRoom;
    resetFrameGuard();
    frameGuardWarnedKey = "";
    telemetry.value = {
      ...telemetry.value,
      state: "resolving",
      src_fps: 0,
      out_fps: 0,
      width: 0,
      height: 0,
      bitrate_mbps: 0,
    };
    playerState.value = "resolving";
    statusMessage.value = `正在连接${pShort}房间 ${cleaned}...`;

    try {
      const hwnd = await tauriBridge.getViewportHwnd();
      const res = await api.startPlayer({
        platform,
        room_id: cleaned,
        quality: quality || config.value.default_quality || "best",
        hwnd,
        engine: config.value.engine,
        visual: config.value.visual,
        danmaku: config.value.danmaku,
      });
      currentRoom.value = res.room;
      selectedQuality.value = res.selected_quality;
      if (res.warning) {
        showToast(res.warning, 5600);
      }
    } catch (err) {
      playerState.value = "offline";
      statusMessage.value = err instanceof Error ? err.message : String(err);
      showToast(statusMessage.value, 3500);
      if (fallbackRoom) {
        currentRoom.value = { ...fallbackRoom, is_live: false };
      } else {
        // 未携带预填信息（例如手动输入未开播房号）时，后台拉取房间元数据以展示主播头像与关注按钮
        try {
          const info = await api.getRoomInfo(cleaned, false, platform);
          if (
            lastAttemptedRoom.value?.platform === platform &&
            lastAttemptedRoom.value?.room_id === cleaned &&
            playerState.value === "offline"
          ) {
            currentRoom.value = info;
          }
        } catch {
          currentRoom.value = {
            platform,
            room_id: cleaned,
            url: "",
            title: "暂未开播",
            streamer: `${pShort}房间 ${cleaned}`,
            avatar: "",
            cover: "",
            category: "",
            is_live: false,
            viewer_count: 0,
            qualities: [],
            stream_lines: [],
          };
        }
      }
    }
  }

  async function stopRoom(returnToHome = false) {
    if (isMiniMode.value) {
      await setMiniMode(false);
    }
    if (isWindowFullscreen.value) {
      await setWindowFullscreen(false);
    }
    if (isFullscreen.value) {
      await setFullscreen(false);
    }
    if (statsMonitorVisible.value) {
      await toggleStatsMonitor(false);
    }
    await tauriBridge.hideContextMenu();
    await tauriBridge.setViewportBounds(0, 0, 0, 0, false);
    await api.stopPlayer();
    resetFrameGuard();
    frameGuardWarnedKey = "";
    isRecording.value = false;
    recordingPath.value = "";
    playerState.value = "idle";
    statusMessage.value = "";
    currentRoom.value = null;
    lastAttemptedRoom.value = null;
    chatMessages.value = [];
    telemetry.value = {
      ...telemetry.value,
      state: "idle",
      src_fps: 0,
      out_fps: 0,
      width: 0,
      height: 0,
      bitrate_mbps: 0,
    };
    if (returnToHome) {
      setActivePage("home");
      refreshFavorites();
    }
  }

  async function switchEngine(nextEngine: EngineConfig, quality?: string) {
    config.value.engine = { ...nextEngine };
    if (!currentRoom.value) {
      await api.saveConfig(config.value);
      showToast("已保存默认补帧引擎设置");
      return;
    }
    playerState.value = "resolving";
    statusMessage.value = "正在切换引擎并重载画面...";
    resetFrameGuard();
    try {
      const hwnd = await tauriBridge.getViewportHwnd();
      const res = await api.reloadEngine({
        engine: nextEngine,
        quality: quality || selectedQuality.value,
        hwnd,
      });
      selectedQuality.value = res.selected_quality;
      if (currentRoom.value) {
        if (res.qualities?.length) currentRoom.value.qualities = res.qualities;
        if (res.stream_lines?.length) currentRoom.value.stream_lines = res.stream_lines;
      }
      showToast("切换完成");
    } catch (err) {
      showToast(`切换失败: ${err instanceof Error ? err.message : String(err)}`, 3200);
    }
  }

  function updateDanmakuLive(patch: Partial<DanmakuConfig>, immediate = false) {
    config.value.danmaku = { ...config.value.danmaku, ...patch };
    const push = async () => {
      try {
        await api.patchDanmaku(config.value.danmaku);
      } catch {
        // ignore
      }
    };
    if (dmDebounce) window.clearTimeout(dmDebounce);
    if (immediate) {
      push();
    } else {
      dmDebounce = window.setTimeout(push, 45);
    }
  }

  function updateVisualLive(
    patch: {
      volume?: number;
      muted?: boolean;
      paused?: boolean;
      saturation?: number;
      contrast?: number;
      brightness?: number;
      rcas_sharpness?: number;
      qcom_strength?: number;
      aspect_mode?: AspectMode;
    },
    immediate = false
  ) {
    if (patch.volume !== undefined) {
      const clamped = Math.max(0, Math.min(100, Math.round(patch.volume)));
      patch = { ...patch, volume: clamped };
      config.value.visual.volume = clamped;
    }
    if (patch.muted !== undefined) config.value.visual.muted = patch.muted;
    if (patch.saturation !== undefined) config.value.visual.saturation = patch.saturation;
    if (patch.contrast !== undefined) config.value.visual.contrast = patch.contrast;
    if (patch.brightness !== undefined) config.value.visual.brightness = patch.brightness;
    if (patch.rcas_sharpness !== undefined) config.value.visual.rcas_sharpness = patch.rcas_sharpness;
    if (patch.qcom_strength !== undefined) config.value.visual.qcom_strength = patch.qcom_strength;
    if (patch.aspect_mode !== undefined) config.value.visual.aspect_mode = patch.aspect_mode;
    if (patch.paused !== undefined) telemetry.value.paused = patch.paused;

    const push = async () => {
      try {
        await api.patchVisual(patch);
      } catch {
        // ignore
      }
    };
    if (visualDebounce) window.clearTimeout(visualDebounce);
    if (immediate) {
      push();
    } else {
      visualDebounce = window.setTimeout(push, 45);
    }
  }

  function favKey(platform: string, roomId: string): string {
    return `${platform || "huya"}:${roomId}`;
  }

  function mergeFavoriteLiveInfo(rawList: FavoriteRoom[], overrideRoom?: RoomInfo | null): FavoriteRoom[] {
    const cache = new Map<string, RoomInfo | null | undefined>();
    for (const f of favorites.value) {
      if (f.live_info) cache.set(favKey(f.platform, f.room_id), f.live_info);
    }
    if (overrideRoom) {
      cache.set(favKey(overrideRoom.platform, overrideRoom.room_id), { ...overrideRoom });
    }
    return rawList.map((item) => ({
      ...item,
      live_info: item.live_info ?? cache.get(favKey(item.platform, item.room_id)) ?? null,
    }));
  }

  async function toggleFavoriteCurrent() {
    if (!currentRoom.value) return;
    if (isFavorited.value) {
      const raw = await api.removeFavorite(currentRoom.value.room_id, currentRoom.value.platform);
      favorites.value = mergeFavoriteLiveInfo(raw);
      showToast("已取消关注");
    } else {
      const roomSnapshot = { ...currentRoom.value, is_live: true };
      const raw = await api.addFavorite({
        platform: roomSnapshot.platform,
        room_id: roomSnapshot.room_id,
        alias: roomSnapshot.title,
        streamer: roomSnapshot.streamer,
        avatar: roomSnapshot.avatar,
      });
      favorites.value = mergeFavoriteLiveInfo(raw, roomSnapshot);
      showToast("已加入我的关注");
      refreshFavorites();
    }
  }

  async function addFavoriteById(roomId: string, platformHint: PlatformType = "huya") {
    const cleaned = roomId.trim();
    if (!cleaned) return;
    const platform = detectPlatformFromInput(cleaned, platformHint);
    const raw = await api.addFavorite({ platform, room_id: cleaned });
    favorites.value = mergeFavoriteLiveInfo(raw);
    showToast(`已关注${PLATFORM_META[platform].short}房间 ${cleaned}`);
    refreshFavorites();
  }

  async function removeFavoriteById(roomId: string, platform: PlatformType = "huya") {
    const raw = await api.removeFavorite(roomId, platform);
    favorites.value = mergeFavoriteLiveInfo(raw);
    showToast(`已取消关注房间 ${roomId}`);
  }

  async function toggleFavoriteRoom(meta: {
    platform: PlatformType;
    room_id: string;
    alias?: string;
    streamer?: string;
    avatar?: string;
  }) {
    const exists = favorites.value.some(
      (f) => f.platform === meta.platform && f.room_id === meta.room_id
    );
    if (exists) {
      await removeFavoriteById(meta.room_id, meta.platform);
    } else {
      const raw = await api.addFavorite({
        platform: meta.platform,
        room_id: meta.room_id,
        alias: meta.alias || "",
        streamer: meta.streamer || "",
        avatar: meta.avatar || "",
      });
      favorites.value = mergeFavoriteLiveInfo(raw);
      showToast(`已关注 ${meta.streamer || meta.room_id}`);
    }
  }

  async function toggleRecording() {
    if (!currentRoom.value && !isRecording.value) return;
    try {
      const res = await api.toggleRecord();
      isRecording.value = Boolean(res.recording);
      recordingPath.value = res.path || "";
      const fullPath = res.path || "";
      const fileName = fullPath.split(/[\\/]/).pop() || fullPath;
      const dirPath = fullPath.replace(/[\\/][^\\/]+$/, "");
      if (res.recording) {
        showToast(
          `开始无损录屏 · 保存至 ${dirPath || fileName}`,
          4000,
          dirPath
            ? {
                label: "打开目录",
                onClick: () => tauriBridge.openInExplorer(dirPath),
              }
            : null
        );
      } else {
        const sizeBytes = Number(res.size_bytes || 0);
        const sizeLabel =
          sizeBytes >= 1024 * 1024
            ? `（${(sizeBytes / (1024 * 1024)).toFixed(1)} MB）`
            : sizeBytes >= 1024
              ? `（${Math.round(sizeBytes / 1024)} KB）`
              : "";
        showToast(
          `录屏已保存${sizeLabel}：${fileName}`,
          5600,
          fullPath
            ? {
                label: "打开所在目录",
                onClick: () => tauriBridge.openInExplorer(fullPath),
              }
            : null
        );
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : "切换录屏失败", 3200);
    }
  }

  async function saveGlobalConfig(next: AppConfig) {
    config.value = await api.saveConfig(next);
    showToast("全局设置已保存");
  }

  return {
    ready,
    initError,
    activePage,
    pageDirection,
    homeTab,
    discoverPlatform,
    discoverRoomCounts,
    leftRailCollapsed,
    toggleLeftRail,
    navigateToDiscover,
    navigateToFavorites,
    setActivePage,
    drawerOpen,
    drawerTab,
    theaterMode,
    isFullscreen,
    isWindowFullscreen,
    isMiniMode,
    miniPinned,
    miniLockAspect,
    statsMonitorVisible,
    setupWizardOpen,
    setupProgress,
    updateModalOpen,
    updateChecking,
    updateInfo,
    updateProgress,
    checkForUpdates,
    ignoreCurrentUpdate,
    startUpdateDownload,
    cancelUpdateDownload,
    installDownloadedUpdate,
    searchPanelOpen,
    searchKeyword,
    searchScope,
    searchResults,
    searchLoading,
    searchError,
    runStreamerSearch,
    closeSearchPanel,
    adaptiveEngineOptions,
    supportsRtxVsr,
    enabledDiscoverPlatforms,
    toggleStatsMonitor,
    setMiniMode,
    setWindowFullscreen,
    requestCloseApp,
    config,
    favorites,
    favoritesLoading,
    doctor,
    doctorLoading,
    currentRoom,
    lastAttemptedRoom,
    selectedQuality,
    playerState,
    statusMessage,
    isRecording,
    recordingPath,
    toggleRecording,
    chatMessages,
    telemetry,
    toastMessage,
    toastAction,
    isFavorited,
    showToast,
    init,
    refreshFavorites,
    runDoctor,
    openRoom,
    stopRoom,
    switchEngine,
    updateDanmakuLive,
    updateVisualLive,
    toggleFavoriteCurrent,
    addFavoriteById,
    removeFavoriteById,
    toggleFavoriteRoom,
    saveGlobalConfig,
    setFullscreen,
  };
});
