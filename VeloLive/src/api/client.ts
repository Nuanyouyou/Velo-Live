import { invoke } from "@tauri-apps/api/core";
import type {
  AppConfig,
  BackendInfo,
  BiliLoginUser,
  BiliQrPollResult,
  BiliQrSession,
  CategoryGroup,
  DanmakuConfig,
  DiscoverPage,
  DoctorReport,
  EngineConfig,
  FavoriteRoom,
  InstallProgress,
  PlatformType,
  ReleaseManifest,
  RoomInfo,
  SearchRoomResult,
  SetupScanResponse,
  StreamLineGroup,
  UpdateDownloadProgress,
  UpdateInfo,
  VisualConfig,
} from "../types";

let cachedInfo: BackendInfo | null = null;

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function getBackendInfo(): Promise<BackendInfo> {
  if (cachedInfo) return cachedInfo;
  if (isTauriRuntime()) {
    cachedInfo = await invoke<BackendInfo>("get_backend_info");
  } else {
    // 浏览器纯前端预览模式兜底
    cachedInfo = {
      baseUrl: "http://127.0.0.1:18765",
      wsUrl: "ws://127.0.0.1:18765/ws/events",
      token: "",
      port: 18765,
    };
  }
  return cachedInfo;
}

export async function waitForBackend(maxWaitMs = 15000): Promise<BackendInfo> {
  const info = await getBackendInfo();
  const start = Date.now();
  while (Date.now() - start < maxWaitMs) {
    try {
      const res = await fetch(`${info.baseUrl}/api/health`);
      if (res.ok) return info;
    } catch {
      // 等待内嵌 Rust 引擎端口就绪
    }
    await new Promise((r) => setTimeout(r, 120));
  }
  throw new Error("流帧直播 · Velo Live 本地引擎启动超时，请重试");
}

async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  const info = await getBackendInfo();
  const headers: Record<string, string> = {
    "Content-Type": "application/json",
    ...(init.headers as Record<string, string> | undefined),
  };
  if (info.token) {
    headers["Authorization"] = `Bearer ${info.token}`;
  }
  const res = await fetch(`${info.baseUrl}${path}`, {
    ...init,
    headers,
  });
  if (!res.ok) {
    let msg = `请求失败 (${res.status})`;
    try {
      const body = await res.json();
      if (body?.detail) msg = String(body.detail);
    } catch {
      // ignore
    }
    throw new Error(msg);
  }
  return (await res.json()) as T;
}

export const api = {
  getConfig: () => request<AppConfig>("/api/config"),
  saveConfig: (cfg: AppConfig) =>
    request<AppConfig>("/api/config", { method: "PUT", body: JSON.stringify(cfg) }),
  getDoctor: () => request<DoctorReport>("/api/env/doctor"),
  testProxy: (proxy_mode: string, proxy_url = "") =>
    request<{ ok: boolean; latency_ms: number; message: string }>("/api/network/test-proxy", {
      method: "POST",
      body: JSON.stringify({ proxy_mode, proxy_url }),
    }),
  setupScan: () => request<SetupScanResponse>("/api/setup/scan"),
  setupReleases: () => request<ReleaseManifest>("/api/setup/releases"),
  setupDiskSpace: (path: string) =>
    request<{ path: string; free_mb: number }>(
      `/api/setup/disk-space?path=${encodeURIComponent(path)}`
    ),
  setupStatus: () => request<InstallProgress>("/api/setup/status"),
  setupStartInstall: (payload: {
    pack_id: string;
    target_dir: string;
    use_mirror: boolean;
    apply_recommended_engine: boolean;
  }) =>
    request<{ ok: boolean; started: boolean }>("/api/setup/install", {
      method: "POST",
      body: JSON.stringify(payload),
    }),
  setupCancel: () => request<{ ok: boolean; cancelled: boolean }>("/api/setup/cancel", { method: "POST" }),
  setupLinkMpv: (mpv_path: string, apply_recommended_engine = true) =>
    request<{ ok: boolean; config: AppConfig; doctor: DoctorReport }>("/api/setup/link", {
      method: "POST",
      body: JSON.stringify({ mpv_path, apply_recommended_engine }),
    }),
  getBiliAuthStatus: () => request<BiliLoginUser>("/api/auth/bilibili/status"),
  createBiliQr: () => request<BiliQrSession>("/api/auth/bilibili/qr"),
  pollBiliQr: (qrcodeKey: string) =>
    request<BiliQrPollResult>(
      `/api/auth/bilibili/poll?qrcode_key=${encodeURIComponent(qrcodeKey)}`
    ),
  logoutBili: () => request<{ ok: boolean }>("/api/auth/bilibili/logout", { method: "POST" }),
  getDiscoverCategories: (platform: PlatformType = "huya", force = false) =>
    request<CategoryGroup[]>(
      `/api/discover/categories?platform=${encodeURIComponent(platform)}&force=${force}`
    ),
  getDiscoverRooms: (
    platform: PlatformType = "huya",
    categoryId = "0",
    page = 1,
    force = false
  ) =>
    request<DiscoverPage>(
      `/api/discover/rooms?platform=${encodeURIComponent(platform)}&category_id=${encodeURIComponent(categoryId)}&page=${encodeURIComponent(page)}&force=${force}`
    ),
  searchRooms: (q: string, platform: PlatformType | "all" = "all") =>
    request<{ keyword: string; platform: string; results: SearchRoomResult[] }>(
      `/api/search?q=${encodeURIComponent(q)}&platform=${encodeURIComponent(platform)}`
    ),
  getRecordingDefaultDir: () =>
    request<{ default_dir: string; effective_dir: string }>("/api/recording/default-dir"),
  getRoomInfo: (roomId: string, qualities = false, platform: PlatformType = "huya") =>
    request<RoomInfo>(
      `/api/rooms/${encodeURIComponent(platform)}/${encodeURIComponent(roomId)}?qualities=${qualities}`
    ),
  listFavorites: (refresh = false) =>
    request<FavoriteRoom[]>(`/api/favorites?refresh=${refresh}`),
  addFavorite: (fav: Partial<FavoriteRoom> & { room_id: string }) =>
    request<FavoriteRoom[]>("/api/favorites", {
      method: "POST",
      body: JSON.stringify({ platform: "huya", alias: "", streamer: "", avatar: "", added_at: 0, ...fav }),
    }),
  removeFavorite: (roomId: string, platform: PlatformType = "huya") =>
    request<FavoriteRoom[]>(
      `/api/favorites/${encodeURIComponent(platform)}/${encodeURIComponent(roomId)}`,
      {
        method: "DELETE",
      }
    ),
  getPlayerStatus: () =>
    request<{
      state: string;
      platform?: PlatformType;
      room_id: string;
      title: string;
      streamer: string;
      selected_quality: string;
      qualities: string[];
      stream_lines: StreamLineGroup[];
      engine: EngineConfig;
    }>("/api/player/status"),
  startPlayer: (payload: {
    platform?: PlatformType;
    room_id: string;
    quality: string;
    hwnd: number;
    engine?: EngineConfig;
    visual?: VisualConfig;
    danmaku?: DanmakuConfig;
  }) =>
    request<{ room: RoomInfo; selected_quality: string; engine: EngineConfig; warning?: string | null }>(
      "/api/player/start",
      { method: "POST", body: JSON.stringify({ platform: "huya", ...payload }) }
    ),
  stopPlayer: () => request<{ ok: boolean }>("/api/player/stop", { method: "POST" }),
  toggleRecord: () =>
    request<{ ok: boolean; recording: boolean; path: string; size_bytes?: number; media_tags?: number }>(
      "/api/player/record",
      {
        method: "POST",
      }
    ),
  reloadEngine: (payload: { engine: EngineConfig; quality?: string; hwnd?: number }) =>
    request<{
      selected_quality: string;
      qualities: string[];
      stream_lines: StreamLineGroup[];
      engine: EngineConfig;
    }>(
      "/api/player/engine",
      { method: "POST", body: JSON.stringify(payload) }
    ),
  patchDanmaku: (cfg: DanmakuConfig) =>
    request<DanmakuConfig>("/api/player/danmaku", {
      method: "PATCH",
      body: JSON.stringify(cfg),
    }),
  clearDanmaku: () => request<{ ok: boolean }>("/api/player/danmaku/clear", { method: "POST" }),
  sendLocalDanmaku: (text: string) =>
    request<{ ok: boolean }>("/api/player/danmaku/local", {
      method: "POST",
      body: JSON.stringify({ text }),
    }),
  patchVisual: (patch: {
    volume?: number;
    muted?: boolean;
    paused?: boolean;
    saturation?: number;
    contrast?: number;
    brightness?: number;
    rcas_sharpness?: number;
    qcom_strength?: number;
    aspect_mode?: string;
  }) =>
    request<VisualConfig>("/api/player/visual", {
      method: "PATCH",
      body: JSON.stringify(patch),
    }),
  checkUpdate: () => request<UpdateInfo>("/api/update/check"),
  startUpdateDownload: (payload: {
    version: string;
    asset_name: string;
    download_url: string;
    size_bytes?: number;
    use_mirror?: boolean;
  }) =>
    request<UpdateDownloadProgress>("/api/update/download", {
      method: "POST",
      body: JSON.stringify(payload),
    }),
  getUpdateStatus: () => request<UpdateDownloadProgress>("/api/update/status"),
  cancelUpdateDownload: () =>
    request<UpdateDownloadProgress>("/api/update/cancel", { method: "POST" }),
  installUpdate: (file_path: string) =>
    request<{ ok: boolean }>("/api/update/install", {
      method: "POST",
      body: JSON.stringify({ file_path }),
    }),
};

export const tauriBridge = {
  isTauri: isTauriRuntime,
  getViewportHwnd: async (): Promise<number> => {
    if (!isTauriRuntime()) return 0;
    return await invoke<number>("get_viewport_hwnd");
  },
  setViewportBounds: async (
    x: number,
    y: number,
    width: number,
    height: number,
    visible: boolean
  ): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("set_viewport_bounds", {
      x: Math.round(x),
      y: Math.round(y),
      width: Math.round(width),
      height: Math.round(height),
      visible,
    });
  },
  setHudVisible: async (visible: boolean): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("set_hud_visible", { visible });
  },
  setHudExpanded: async (expanded: boolean): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("set_hud_expanded", { expanded });
  },
  setFullscreen: async (fullscreen: boolean): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("set_app_fullscreen", { fullscreen });
  },
  setWindowFullscreen: async (enabled: boolean): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("set_window_fullscreen", { enabled });
  },
  getWindowFullscreen: async (): Promise<boolean> => {
    if (!isTauriRuntime()) return false;
    return await invoke<boolean>("get_window_fullscreen");
  },
  startMainDrag: async (): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("start_main_drag");
  },
  setMiniMode: async (
    mini: boolean,
    alwaysOnTop = true,
    lockAspect = true
  ): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("set_mini_mode", { mini, alwaysOnTop, lockAspect });
  },
  setMiniPinned: async (pinned: boolean): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("set_mini_pinned", { pinned });
  },
  getMiniPinned: async (): Promise<boolean> => {
    if (!isTauriRuntime()) return true;
    return await invoke<boolean>("get_mini_pinned");
  },
  setMiniLockAspect: async (locked: boolean): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("set_mini_lock_aspect", { locked });
  },
  getMiniLockAspect: async (): Promise<boolean> => {
    if (!isTauriRuntime()) return true;
    return await invoke<boolean>("get_mini_lock_aspect");
  },
  setVideoAspect: async (width: number, height: number): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("set_video_aspect", { width: Math.round(width), height: Math.round(height) });
  },
  setMiniHudMenuOpen: async (open: boolean): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("set_mini_hud_menu_open", { open });
  },
  startMiniDrag: async (): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("start_mini_drag");
  },
  startMiniResize: async (direction: string): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("start_mini_resize", { direction });
  },
  showCloseDialog: async (): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("show_close_dialog");
  },
  hideCloseDialog: async (): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("hide_close_dialog");
  },
  showAuthDialog: async (
    platform: PlatformType | string,
    qualityCode: string,
    qualityLabel: string
  ): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("show_auth_dialog", {
      platform,
      qualityCode,
      qualityLabel,
    });
  },
  hideAuthDialog: async (): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("hide_auth_dialog");
  },
  getAuthDialogPayload: async (): Promise<string> => {
    if (!isTauriRuntime()) return "{}";
    return await invoke<string>("get_auth_dialog_payload");
  },
  showContextMenu: async (x: number, y: number): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("show_context_menu", { x: Math.round(x), y: Math.round(y) });
  },
  hideContextMenu: async (): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("hide_context_menu");
  },
  showBarPopover: async (
    kind: string,
    anchorX: number,
    anchorY: number,
    width: number,
    height: number,
    triggerRect?: [number, number, number, number]
  ): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("show_bar_popover", {
      kind,
      anchorX: Math.round(anchorX),
      anchorY: Math.round(anchorY),
      width,
      height,
      triggerRect: triggerRect ? triggerRect.map((v) => Math.round(v)) : null,
    });
  },
  hideBarPopover: async (): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("hide_bar_popover");
  },
  resizeBarPopover: async (width: number, height: number): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("resize_bar_popover", { width, height });
  },
  getBarPopoverKind: async (): Promise<string> => {
    if (!isTauriRuntime()) return "quality";
    return await invoke<string>("get_bar_popover_kind");
  },
  setStatsMonitorVisible: async (visible: boolean): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("set_stats_monitor_visible", { visible });
  },
  getStatsMonitorVisible: async (): Promise<boolean> => {
    if (!isTauriRuntime()) return false;
    return await invoke<boolean>("get_stats_monitor_visible");
  },
  dispatchPlayerAction: async (action: string): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("dispatch_player_action", { action });
  },
  broadcastTheme: async (theme: string): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("broadcast_theme", { theme });
  },
  minimizeMainApp: async (): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("minimize_main_app");
  },
  openExternalUrl: async (url: string): Promise<void> => {
    if (isTauriRuntime()) {
      await invoke("open_external_url", { url });
    } else {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  },
  openInExplorer: async (path: string): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("open_in_explorer", { path });
  },
  closeApp: async (): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke("close_app");
  },
};
