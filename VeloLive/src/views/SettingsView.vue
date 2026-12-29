<script setup lang="ts">
import { ref, watch, onMounted, onBeforeUnmount, computed } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import {
  FolderOpen,
  Save,
  RefreshCw,
  CheckCircle2,
  AlertTriangle,
  XCircle,
  QrCode,
  LogOut,
  Loader2,
  Sliders,
  KeyRound,
  Cpu,
  Palette,
  Keyboard,
  Eye,
  EyeOff,
  Sparkles,
  Info,
  Copy,
  Check,
  Globe,
  ShieldCheck,
  Wifi,
  ExternalLink,
  MessageSquareWarning,
  RotateCcw,
  Film,
} from "lucide-vue-next";
import { useAppStore } from "../stores/app";
import { useTheme } from "../composables/useTheme";
import { api, tauriBridge } from "../api/client";
import PlatformIcon from "../components/PlatformIcon.vue";
import VeloLogo from "../components/VeloLogo.vue";
import DouyuCookieGuide from "../components/DouyuCookieGuide.vue";
import {
  APP_META,
  GPU_BACKEND_OPTIONS,
  PLATFORM_LIST,
  type AppConfig,
  type BiliLoginUser,
  type BiliQrSession,
  type CloseBehavior,
  type PlatformType,
  type ProxyMode,
} from "../types";

type SettingsSection = "general" | "accounts" | "playback" | "hardware" | "about";

const store = useAppStore();
const { preference, systemScheme, setThemeMode } = useTheme();
const draft = ref<AppConfig>(JSON.parse(JSON.stringify(store.config)));
const section = ref<SettingsSection>("general");

// B站账号登录态与扫码轮询
const biliUser = ref<BiliLoginUser | null>(null);
const biliUserLoading = ref(false);
const biliQr = ref<BiliQrSession | null>(null);
const biliQrStatus = ref("");
const biliQrLoading = ref(false);
const showDouyuCookie = ref(false);
let qrPollTimer: number | null = null;

const navSections: Array<{ id: SettingsSection; label: string }> = [
  { id: "general", label: "常规与外观" },
  { id: "accounts", label: "账号与高画质" },
  { id: "playback", label: "播放与补帧" },
  { id: "hardware", label: "快捷键与硬件" },
  { id: "about", label: "关于流帧直播" },
];
const copiedDiag = ref(false);
const defaultRecordDir = ref("D:\\VeloRecordings");

const closeBehaviorOptions: Array<{ id: CloseBehavior; label: string }> = [
  { id: "ask", label: "每次询问" },
  { id: "minimize", label: "最小化窗口" },
  { id: "exit", label: "直接关闭软件" },
];

const proxyModeOptions: Array<{ id: ProxyMode; label: string; desc: string }> = [
  {
    id: "direct",
    label: "强制直连",
    desc: "绕过系统代理与环境变量，避免开启代理工具导致国内直播流卡顿、掉速或被 CDN 拒连（推荐）",
  },
  {
    id: "system",
    label: "跟随系统代理",
    desc: "自动读取 Windows 系统代理设置，适合公司内网或需全局代理的网络环境",
  },
  {
    id: "custom",
    label: "自定义代理",
    desc: "手动指定 HTTP / HTTPS / SOCKS5 代理地址（例如 http://127.0.0.1:7890 或 socks5://127.0.0.1:7890）",
  },
];

const proxyTesting = ref(false);
const proxyTestResult = ref<{ ok: boolean; message: string } | null>(null);

const shortcutsList: Array<{ keys: string; desc: string }> = [
  { keys: "F / F11 / 双击画面", desc: "切换或退出全屏播放" },
  { keys: "T", desc: "切换窗口内全屏（隐藏侧边栏与标题栏）" },
  { keys: "P", desc: "切换迷你置顶小窗模式" },
  { keys: "Space", desc: "暂停 / 恢复画面播放" },
  { keys: "M", desc: "静音 / 取消静音" },
  { keys: "D", desc: "显示 / 隐藏滚动弹幕" },
  { keys: "I", desc: "显示 / 隐藏实时视频画质监控" },
  { keys: "Esc", desc: "退出全屏或窗口全屏" },
  { keys: "鼠标右键画面", desc: "打开快捷菜单（比例 / 监控 / 小窗 / 刷新）" },
];

const activeCloseIdx = computed(() =>
  Math.max(
    0,
    closeBehaviorOptions.findIndex((o) => o.id === (draft.value.close_behavior || "ask"))
  )
);

const activeDefaultPlatIdx = computed(() =>
  Math.max(
    0,
    PLATFORM_LIST.findIndex((p) => p.id === (draft.value.default_platform || "huya"))
  )
);

const activeHomeTabIdx = computed(() =>
  (draft.value.default_home_tab || "favorites") === "discover" ? 1 : 0
);

const activeProxyMode = computed<ProxyMode>(() => draft.value.proxy_mode || "direct");

const activeProxyIdx = computed(() =>
  Math.max(
    0,
    proxyModeOptions.findIndex((o) => o.id === activeProxyMode.value)
  )
);

const activeProxyDesc = computed(
  () => proxyModeOptions[activeProxyIdx.value]?.desc || proxyModeOptions[0].desc
);

watch(
  () => store.config,
  (val) => {
    draft.value = JSON.parse(JSON.stringify(val));
  },
  { deep: true }
);

watch(section, (next) => {
  if (next === "accounts") {
    refreshBiliUser();
  } else {
    stopQrPolling();
  }
});

onMounted(async () => {
  if (!store.doctor) store.runDoctor();
  refreshBiliUser();
  try {
    const rec = await api.getRecordingDefaultDir();
    if (rec?.default_dir) defaultRecordDir.value = rec.default_dir;
  } catch {
    // ignore
  }
});

onBeforeUnmount(() => {
  stopQrPolling();
});

function stopQrPolling() {
  if (qrPollTimer !== null) {
    window.clearInterval(qrPollTimer);
    qrPollTimer = null;
  }
}

async function refreshBiliUser() {
  biliUserLoading.value = true;
  try {
    biliUser.value = await api.getBiliAuthStatus();
  } catch {
    biliUser.value = null;
  } finally {
    biliUserLoading.value = false;
  }
}

async function startBiliQrLogin() {
  stopQrPolling();
  biliQrLoading.value = true;
  biliQrStatus.value = "正在向 B站申请登录二维码...";
  try {
    biliQr.value = await api.createBiliQr();
    biliQrStatus.value = "请打开哔哩哔哩 App 扫描二维码";
    const key = biliQr.value.qrcode_key;
    qrPollTimer = window.setInterval(async () => {
      try {
        const res = await api.pollBiliQr(key);
        biliQrStatus.value = res.message;
        if (res.status === "confirmed") {
          stopQrPolling();
          biliQr.value = null;
          store.config = await api.getConfig();
          biliUser.value = res.user || (await api.getBiliAuthStatus());
          store.showToast("B站账号已登录，已解锁 1080P60 原画！", 3000);
        } else if (res.status === "expired") {
          stopQrPolling();
        }
      } catch {
        // ignore transient poll error
      }
    }, 2000);
  } catch (err) {
    biliQrStatus.value = err instanceof Error ? err.message : String(err);
  } finally {
    biliQrLoading.value = false;
  }
}

async function logoutBili() {
  stopQrPolling();
  biliQr.value = null;
  await api.logoutBili();
  store.config = await api.getConfig();
  biliUser.value = { logged_in: false, uname: "", face: "", mid: 0 };
  store.showToast("已退出 B站账号登录");
}

async function setCloseBehavior(val: CloseBehavior) {
  draft.value.close_behavior = val;
  await store.saveGlobalConfig({ ...store.config, close_behavior: val });
}

async function setDefaultPlatform(val: PlatformType) {
  draft.value.default_platform = val;
  await store.saveGlobalConfig({ ...store.config, default_platform: val });
}

async function setDefaultHomeTab(val: "favorites" | "discover") {
  draft.value.default_home_tab = val;
  await store.saveGlobalConfig({ ...store.config, default_home_tab: val });
}

async function setProxyMode(val: ProxyMode) {
  draft.value.proxy_mode = val;
  proxyTestResult.value = null;
  if (val !== "custom") {
    await store.saveGlobalConfig({
      ...store.config,
      proxy_mode: val,
      proxy_url: (draft.value.proxy_url || "").trim(),
    });
  } else if ((draft.value.proxy_url || "").trim()) {
    await store.saveGlobalConfig({
      ...store.config,
      proxy_mode: val,
      proxy_url: (draft.value.proxy_url || "").trim(),
    });
  }
}

async function saveCustomProxy() {
  const url = (draft.value.proxy_url || "").trim();
  if (!url) {
    store.showToast("请先输入代理服务器地址");
    return;
  }
  draft.value.proxy_mode = "custom";
  draft.value.proxy_url = url;
  proxyTestResult.value = null;
  await store.saveGlobalConfig({
    ...store.config,
    proxy_mode: "custom",
    proxy_url: url,
  });
}

async function testProxyConnection() {
  const mode = draft.value.proxy_mode || "direct";
  const url = (draft.value.proxy_url || "").trim();
  if (mode === "custom" && !url) {
    proxyTestResult.value = { ok: false, message: "请先填写代理地址再测试连通性" };
    return;
  }
  proxyTesting.value = true;
  proxyTestResult.value = null;
  try {
    const res = await api.testProxy(mode, url);
    proxyTestResult.value = { ok: true, message: res.message };
  } catch (err) {
    proxyTestResult.value = {
      ok: false,
      message: err instanceof Error ? err.message : String(err),
    };
  } finally {
    proxyTesting.value = false;
  }
}

function isDiscoverPlatformEnabled(id: PlatformType): boolean {
  const list = draft.value.discover_platforms;
  if (!list || !list.length) return true;
  return list.includes(id);
}

async function toggleDiscoverPlatform(id: PlatformType) {
  const cur = new Set<PlatformType>(
    draft.value.discover_platforms?.length
      ? draft.value.discover_platforms
      : PLATFORM_LIST.map((p) => p.id)
  );
  if (cur.has(id)) {
    if (cur.size <= 1) {
      store.showToast("直播广场至少需要保留 1 个显示平台");
      return;
    }
    cur.delete(id);
  } else {
    cur.add(id);
  }
  const ordered = PLATFORM_LIST.map((p) => p.id).filter((pid) => cur.has(pid));
  let nextDefault = draft.value.default_platform || "huya";
  if (!cur.has(nextDefault) && ordered.length) {
    nextDefault = ordered[0];
  }
  draft.value.discover_platforms = ordered;
  draft.value.default_platform = nextDefault;
  await store.saveGlobalConfig({
    ...store.config,
    discover_platforms: ordered,
    default_platform: nextDefault,
  });
}

async function copyDiagnosticInfo() {
  const d = store.doctor;
  const gpus = d?.gpus?.map((g) => `#${g.index} ${g.name} (${g.vram_mb} MiB)`).join("; ") || "未知";
  const text = [
    `${APP_META.name} v${APP_META.version} (Build ${APP_META.build})`,
    `架构: ${APP_META.arch}`,
    `首选显卡: ${d?.gpu_name || "未检测"} | 刷新率: ${d?.display_hz || 0}Hz`,
    `全部显卡: ${gpus}`,
    `生效补帧后端: ${d?.active_backend_label || "未知"} (${d?.active_backend || "-"})`,
    `MPV 核心: ${d?.runtime?.mpv_version || "未安装"}`,
  ].join("\n");
  try {
    await navigator.clipboard.writeText(text);
    copiedDiag.value = true;
    store.showToast("已复制版本与硬件诊断信息");
    window.setTimeout(() => {
      copiedDiag.value = false;
    }, 1800);
  } catch {
    store.showToast("复制失败，请手动查看信息");
  }
}

async function toggleAutoRefreshFavs() {
  const next = !(draft.value.auto_refresh_favorites ?? true);
  draft.value.auto_refresh_favorites = next;
  await store.saveGlobalConfig({ ...store.config, auto_refresh_favorites: next });
}

async function toggleMiniDefaultTop() {
  const next = !draft.value.mini_always_on_top;
  draft.value.mini_always_on_top = next;
  await store.saveGlobalConfig({ ...store.config, mini_always_on_top: next });
}

async function toggleMiniDefaultLockAspect() {
  const next = !draft.value.mini_lock_aspect;
  draft.value.mini_lock_aspect = next;
  await store.saveGlobalConfig({ ...store.config, mini_lock_aspect: next });
}

async function pickMpvExe() {
  if (!tauriBridge.isTauri()) return;
  const selected = await open({
    multiple: false,
    filters: [{ name: "MPV 可执行文件", extensions: ["exe"] }],
  });
  if (typeof selected === "string" && selected) {
    draft.value.mpv_path = selected;
  }
}

async function pickRecordDir() {
  if (!tauriBridge.isTauri()) return;
  const selected = await open({
    directory: true,
    multiple: false,
    title: "选择直播录屏视频保存文件夹",
  });
  if (typeof selected === "string" && selected) {
    draft.value.record_dir = selected;
    await store.saveGlobalConfig({ ...store.config, record_dir: selected });
  }
}

async function resetRecordDir() {
  draft.value.record_dir = "";
  await store.saveGlobalConfig({ ...store.config, record_dir: "" });
}

async function openCurrentRecordDir() {
  const target = (draft.value.record_dir || "").trim() || defaultRecordDir.value;
  await tauriBridge.openInExplorer(target);
}

async function openExternal(url: string) {
  try {
    await tauriBridge.openExternalUrl(url);
  } catch {
    store.showToast("打开外部网页失败");
  }
}

async function save() {
  await store.saveGlobalConfig(draft.value);
  await store.runDoctor();
  if (section.value === "accounts") {
    refreshBiliUser();
  }
}

function gpuVendorBadge(vendor: string): string {
  if (vendor === "nvidia") return "bg-emerald-500/15 text-emerald-500 border-emerald-500/25";
  if (vendor === "amd") return "bg-orange-500/15 text-orange-500 border-orange-500/25";
  if (vendor === "intel") return "bg-sky-500/15 text-sky-500 border-sky-500/25";
  return "bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] border-[var(--border-subtle)]";
}

function gpuVendorLabel(vendor: string): string {
  if (vendor === "nvidia") return "NVIDIA";
  if (vendor === "amd") return "AMD";
  if (vendor === "intel") return "Intel";
  return "通用";
}

const capabilityChips = computed(() => {
  const rt = store.doctor?.runtime;
  if (!rt) return [];
  return [
    { label: "TensorRT", ok: rt.has_trt },
    { label: "DirectML", ok: rt.has_dml },
    { label: "MVTools", ok: rt.has_mvtools },
    { label: "SVPflow", ok: rt.has_svp },
    { label: "DRBA 模型", ok: rt.has_drba_models },
    { label: "RIFE 模型", ok: rt.has_rife_models },
    { label: "RCAS 锐化", ok: true },
  ];
});
</script>

<template>
  <div class="theme-surface flex-1 flex overflow-hidden bg-[var(--bg-canvas)]">
    <div class="settings-editorial-shell flex-1 min-h-0 flex overflow-hidden max-w-[1140px] w-full mx-auto px-8 pt-6 gap-9">
      <!-- 方案 B 左侧温润编排分组导航（保留用户指定图二左边方案 B 导航样式） -->
      <aside class="w-[216px] shrink-0 pt-1 select-none" aria-label="设置分组">
        <div class="mb-6">
          <p class="font-serif-editorial text-[11px] tracking-[0.1em] uppercase text-[var(--accent-text)] m-0 mb-1">
            PREFERENCES
          </p>
          <h1 class="font-display text-[23px] font-bold tracking-[-0.02em] text-[var(--text-primary)] m-0">
            偏好设置
          </h1>
          <p class="text-[12.5px] leading-relaxed text-[var(--text-secondary)] mt-1.5 mb-0">
            为你的桌面影院调校材质、算力与网络。
          </p>
        </div>

        <nav class="space-y-1">
          <button
            v-for="item in navSections"
            :key="item.id"
            type="button"
            class="w-full h-9 px-3.5 rounded-[10px] text-left text-[13px] flex items-center gap-2.5 transition-all cursor-pointer"
            :class="
              section === item.id
                ? 'bg-[var(--accent-soft)] text-[var(--accent-text)] font-semibold'
                : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-surface-alt)] font-medium'
            "
            @click="section = item.id"
          >
            <Palette v-if="item.id === 'general'" class="w-4 h-4 shrink-0" />
            <KeyRound v-else-if="item.id === 'accounts'" class="w-4 h-4 shrink-0" />
            <Sliders v-else-if="item.id === 'playback'" class="w-4 h-4 shrink-0" />
            <Cpu v-else-if="item.id === 'hardware'" class="w-4 h-4 shrink-0" />
            <Info v-else class="w-4 h-4 shrink-0" />
            <span>{{ item.label }}</span>
          </button>
        </nav>
      </aside>

      <!-- 右侧内容区 -->
      <div class="velo-scroll-region flex-1 min-w-0 overflow-y-auto pr-2 pb-12">
      <Transition name="subpanel" mode="out-in">
        <!-- 1. 常规与外观 -->
        <div v-if="section === 'general'" key="general" class="space-y-6">
          <div class="pb-3.5 border-b border-[var(--border-subtle)]">
            <h2 class="font-display text-[17px] font-bold text-[var(--text-primary)] m-0">
              常规与外观
            </h2>
            <p class="text-[12.5px] text-[var(--text-secondary)] mt-1 mb-0">
              在温润亚麻浅色与丝绒暗影院间自由切换，定制首页默认平台与网络策略（改动实时保存）
            </p>
          </div>

          <!-- 方案 B 标志性三卡片可视化主题材质预览 -->
          <section class="p-5 rounded-[16px] bg-[var(--bg-surface)] space-y-3.5" style="box-shadow: var(--card-shadow);">
            <div>
              <div class="text-[13.5px] font-semibold text-[var(--text-primary)]">主题材质</div>
              <div class="text-[11.5px] text-[var(--text-muted)] mt-0.5">
                当前系统外观为「{{ systemScheme === "dark" ? "深色" : "浅色" }}」；视频舞台保持深邃影院黑，全屏控制坞自动同步明暗
              </div>
            </div>
            <div class="grid grid-cols-3 gap-3">
              <button
                type="button"
                class="theme-swatch-card"
                :class="preference === 'light' ? 'is-active' : ''"
                @click="setThemeMode('light')"
              >
                <div class="swatch-preview swatch-light">
                  <span class="sw-bar" />
                  <span class="sw-card" />
                  <span class="sw-dot" />
                </div>
                <div class="flex flex-col text-left">
                  <strong class="text-[12.5px] font-semibold text-[var(--text-primary)]">温润亚麻陶瓷</strong>
                  <span class="text-[11px] text-[var(--text-secondary)]">浅色 · #FAF8F4</span>
                </div>
              </button>

              <button
                type="button"
                class="theme-swatch-card"
                :class="preference === 'dark' ? 'is-active' : ''"
                @click="setThemeMode('dark')"
              >
                <div class="swatch-preview swatch-dark">
                  <span class="sw-bar" />
                  <span class="sw-card" />
                  <span class="sw-dot" />
                </div>
                <div class="flex flex-col text-left">
                  <strong class="text-[12.5px] font-semibold text-[var(--text-primary)]">丝绒暗影院</strong>
                  <span class="text-[11px] text-[var(--text-secondary)]">深色 · #11100E</span>
                </div>
              </button>

              <button
                type="button"
                class="theme-swatch-card"
                :class="preference === 'system' ? 'is-active' : ''"
                @click="setThemeMode('system')"
              >
                <div class="swatch-preview swatch-system">
                  <span class="sw-half-l" />
                  <span class="sw-half-d" />
                </div>
                <div class="flex flex-col text-left">
                  <strong class="text-[12.5px] font-semibold text-[var(--text-primary)]">跟随系统外观</strong>
                  <span class="text-[11px] text-[var(--text-secondary)]">日出亚麻 · 日落影院</span>
                </div>
              </button>
            </div>
          </section>

          <!-- 启动与首页默认偏好 -->
          <section class="p-4 rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-4">
            <div>
              <div class="text-[13px] font-medium text-[var(--text-primary)]">启动与默认平台</div>
              <div class="text-[11.5px] text-[var(--text-muted)] mt-0.5">
                决定打开软件后默认展示的首页视图与顶部搜索栏的默认平台
              </div>
            </div>

            <div class="space-y-2">
              <div class="text-[12px] text-[var(--text-secondary)]">启动默认进入</div>
              <div class="relative grid grid-cols-2 p-1 rounded-xl bg-[var(--nav-track)]">
                <span
                  aria-hidden="true"
                  class="theme-seg-pill absolute top-1 bottom-1 left-1 rounded-lg bg-[var(--nav-pill)] pointer-events-none"
                  :style="{
                    width: 'calc((100% - 8px) / 2)',
                    transform: `translate3d(${activeHomeTabIdx * 100}%, 0, 0)`,
                    boxShadow: 'var(--nav-pill-shadow)',
                  }"
                />
                <button
                  type="button"
                  class="relative z-10 h-8 rounded-lg text-[12px] font-medium transition-colors cursor-pointer"
                  :class="
                    (draft.default_home_tab || 'favorites') === 'favorites'
                      ? 'text-[var(--text-primary)]'
                      : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                  "
                  @click="setDefaultHomeTab('favorites')"
                >
                  我的关注
                </button>
                <button
                  type="button"
                  class="relative z-10 h-8 rounded-lg text-[12px] font-medium transition-colors cursor-pointer"
                  :class="
                    draft.default_home_tab === 'discover'
                      ? 'text-[var(--text-primary)]'
                      : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                  "
                  @click="setDefaultHomeTab('discover')"
                >
                  直播广场
                </button>
              </div>
            </div>

            <div class="space-y-2">
              <div class="text-[12px] text-[var(--text-secondary)]">默认搜索与广场平台</div>
              <div class="relative grid grid-cols-3 p-1 rounded-xl bg-[var(--nav-track)]">
                <span
                  aria-hidden="true"
                  class="theme-seg-pill absolute top-1 bottom-1 left-1 rounded-lg bg-[var(--nav-pill)] pointer-events-none"
                  :style="{
                    width: 'calc((100% - 8px) / 3)',
                    transform: `translate3d(${activeDefaultPlatIdx * 100}%, 0, 0)`,
                    boxShadow: 'var(--nav-pill-shadow)',
                  }"
                />
                <button
                  v-for="p in PLATFORM_LIST"
                  :key="p.id"
                  type="button"
                  class="relative z-10 h-8 rounded-lg text-[12px] font-medium flex items-center justify-center gap-1.5 transition-colors cursor-pointer"
                  :class="
                    (draft.default_platform || 'huya') === p.id
                      ? 'text-[var(--text-primary)]'
                      : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                  "
                  @click="setDefaultPlatform(p.id)"
                >
                  <PlatformIcon :platform="p.id" :size="14" />
                  <span>{{ p.name }}</span>
                </button>
              </div>
            </div>

            <!-- 直播广场显示平台管理 -->
            <div class="pt-3 border-t border-[var(--border-subtle)] space-y-2.5">
              <div class="flex items-center justify-between gap-2">
                <div>
                  <div class="text-[12.5px] font-medium text-[var(--text-primary)]">直播广场显示平台</div>
                  <div class="text-[11px] text-[var(--text-muted)] mt-0.5">
                    关闭不常看的平台后，将不再显示在首页「直播广场」标签栏中（顶部搜索与已关注房间仍可正常观看）
                  </div>
                </div>
                <span class="text-[11px] font-mono-tech text-[var(--text-muted)] shrink-0">
                  已启用 {{ store.enabledDiscoverPlatforms.length }}/{{ PLATFORM_LIST.length }}
                </span>
              </div>

              <div class="grid grid-cols-1 sm:grid-cols-3 gap-2">
                <div
                  v-for="p in PLATFORM_LIST"
                  :key="p.id"
                  class="px-3 py-2.5 rounded-xl border flex items-center justify-between gap-2 transition-colors"
                  :class="
                    isDiscoverPlatformEnabled(p.id)
                      ? 'bg-[var(--bg-canvas)] border-[var(--border-strong)]'
                      : 'bg-[var(--bg-canvas)]/45 border-[var(--border-subtle)] opacity-70'
                  "
                >
                  <div class="flex items-center gap-2 min-w-0">
                    <PlatformIcon :platform="p.id" :size="18" />
                    <div class="min-w-0">
                      <div class="text-[12px] font-medium text-[var(--text-primary)] truncate">
                        {{ p.name }}
                      </div>
                      <div class="text-[10.5px] text-[var(--text-muted)] truncate">{{ p.hint }}</div>
                    </div>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    :aria-checked="isDiscoverPlatformEnabled(p.id)"
                    :aria-label="`在直播广场显示${p.name}`"
                    class="velo-switch"
                    @click="toggleDiscoverPlatform(p.id)"
                  />
                </div>
              </div>
            </div>

            <div class="flex items-center justify-between pt-2.5 border-t border-[var(--border-subtle)] text-[12.5px] text-[var(--text-primary)]">
              <div>
                <div>启动时自动刷新关注开播状态</div>
                <div class="text-[11px] text-[var(--text-muted)]">关闭后需在「我的关注」手动点击刷新，进一步减少冷启动网络请求</div>
              </div>
              <button
                type="button"
                role="switch"
                :aria-checked="draft.auto_refresh_favorites ?? true"
                aria-label="启动时自动刷新关注状态"
                class="velo-switch"
                @click="toggleAutoRefreshFavs"
              />
            </div>
          </section>

          <!-- 网络与代理模式 -->
          <section class="p-4 rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-3.5">
            <div class="flex items-start justify-between gap-3">
              <div>
                <div class="text-[13px] font-medium text-[var(--text-primary)] flex items-center gap-1.5">
                  <Globe class="w-3.5 h-3.5 text-[var(--accent)]" />
                  <span>网络与代理模式</span>
                </div>
                <div class="text-[11.5px] text-[var(--text-muted)] mt-0.5">
                  {{ activeProxyDesc }}
                </div>
              </div>
              <button
                type="button"
                :disabled="proxyTesting"
                class="velo-press h-7 px-2.5 rounded-lg bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-hover)] border border-[var(--border-subtle)] text-[11.5px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] inline-flex items-center gap-1.5 transition-colors cursor-pointer shrink-0 disabled:opacity-50"
                @click="testProxyConnection"
              >
                <Loader2 v-if="proxyTesting" class="w-3 h-3 animate-spin text-[var(--accent)]" />
                <Wifi v-else class="w-3 h-3" />
                <span>{{ proxyTesting ? "测速中..." : "测试连通性" }}</span>
              </button>
            </div>

            <div class="relative grid grid-cols-3 p-1 rounded-xl bg-[var(--nav-track)]">
              <span
                aria-hidden="true"
                class="theme-seg-pill absolute top-1 bottom-1 left-1 rounded-lg bg-[var(--nav-pill)] pointer-events-none"
                :style="{
                  width: 'calc((100% - 8px) / 3)',
                  transform: `translate3d(${activeProxyIdx * 100}%, 0, 0)`,
                  boxShadow: 'var(--nav-pill-shadow)',
                }"
              />
              <button
                v-for="opt in proxyModeOptions"
                :key="opt.id"
                type="button"
                class="relative z-10 h-8 rounded-lg text-[12px] font-medium flex items-center justify-center gap-1.5 transition-colors cursor-pointer"
                :class="
                  activeProxyMode === opt.id
                    ? 'text-[var(--text-primary)]'
                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                "
                @click="setProxyMode(opt.id)"
              >
                <ShieldCheck v-if="opt.id === 'direct'" class="w-3.5 h-3.5" />
                <span>{{ opt.label }}</span>
              </button>
            </div>

            <div
              v-if="activeProxyMode === 'custom'"
              class="flex items-center gap-2 pt-1"
            >
              <input
                v-model="draft.proxy_url"
                type="text"
                placeholder="例如 http://127.0.0.1:7890 或 socks5://127.0.0.1:7890"
                class="flex-1 h-9 px-3 rounded-xl bg-[var(--bg-input)] border border-[var(--border-subtle)] text-[12px] font-mono-tech text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
                @keydown.enter.prevent="saveCustomProxy"
              />
              <button
                type="button"
                class="velo-press h-9 px-4 rounded-xl bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white text-[12px] font-medium inline-flex items-center gap-1.5 transition-colors cursor-pointer shrink-0"
                @click="saveCustomProxy"
              >
                <Save class="w-3.5 h-3.5" />
                <span>应用</span>
              </button>
            </div>

            <div
              v-if="proxyTestResult"
              role="status"
              class="px-3 py-2 rounded-xl border text-[11.5px] flex items-center gap-2"
              :class="
                proxyTestResult.ok
                  ? 'bg-emerald-500/10 border-emerald-500/25 text-emerald-500'
                  : 'bg-red-500/10 border-red-500/25 text-red-400'
              "
            >
              <CheckCircle2 v-if="proxyTestResult.ok" class="w-3.5 h-3.5 shrink-0" />
              <AlertTriangle v-else class="w-3.5 h-3.5 shrink-0" />
              <span class="break-all">{{ proxyTestResult.message }}</span>
            </div>

            <div class="text-[11px] text-[var(--text-muted)]">
              切换代理模式立即对直播解析、FLV 拉流与引擎下载生效，无需重启软件。
            </div>
          </section>

          <!-- 窗口与小窗行为 -->
          <section class="p-4 rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-3.5">
            <div>
              <div class="text-[13px] font-medium text-[var(--text-primary)]">点击右上角关闭按钮时</div>
              <div class="text-[11.5px] text-[var(--text-muted)] mt-0.5">
                勾选“不再询问”后，仍可随时在此恢复为每次弹窗询问
              </div>
            </div>

            <div class="relative grid grid-cols-3 p-1 rounded-xl bg-[var(--nav-track)]">
              <span
                aria-hidden="true"
                class="theme-seg-pill absolute top-1 bottom-1 left-1 rounded-lg bg-[var(--nav-pill)] pointer-events-none"
                :style="{
                  width: 'calc((100% - 8px) / 3)',
                  transform: `translate3d(${activeCloseIdx * 100}%, 0, 0)`,
                  boxShadow: 'var(--nav-pill-shadow)',
                }"
              />
              <button
                v-for="opt in closeBehaviorOptions"
                :key="opt.id"
                type="button"
                class="relative z-10 h-8 rounded-lg text-[12px] font-medium flex items-center justify-center transition-colors cursor-pointer"
                :class="
                  (draft.close_behavior || 'ask') === opt.id
                    ? 'text-[var(--text-primary)]'
                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                "
                @click="setCloseBehavior(opt.id)"
              >
                {{ opt.label }}
              </button>
            </div>

            <div class="flex items-center justify-between pt-2.5 border-t border-[var(--border-subtle)] text-[12.5px] text-[var(--text-primary)]">
              <div>
                <div>小窗播放默认固定在屏幕最前端</div>
                <div class="text-[11px] text-[var(--text-muted)]">进入小窗后也可随时在小窗右上角一键切换置顶 / 默认</div>
              </div>
              <button
                type="button"
                role="switch"
                :aria-checked="draft.mini_always_on_top"
                aria-label="小窗播放默认置顶"
                class="velo-switch"
                @click="toggleMiniDefaultTop"
              />
            </div>

            <div class="flex items-center justify-between pt-2.5 border-t border-[var(--border-subtle)] text-[12.5px] text-[var(--text-primary)]">
              <div>
                <div>小窗缩放默认锁定视频纵横比</div>
                <div class="text-[11px] text-[var(--text-muted)]">开启后拖动小窗任意边缘按画面原比例缩放，彻底无黑边</div>
              </div>
              <button
                type="button"
                role="switch"
                :aria-checked="draft.mini_lock_aspect"
                aria-label="小窗缩放默认锁定纵横比"
                class="velo-switch"
                @click="toggleMiniDefaultLockAspect"
              />
            </div>
          </section>
        </div>

        <!-- 2. 账号与高画质解锁 -->
        <div v-else-if="section === 'accounts'" key="accounts" class="space-y-6">
          <div class="flex items-center justify-between pb-4 border-b border-[var(--border-subtle)]">
            <div>
              <h1 class="font-display text-[17px] font-semibold text-[var(--text-primary)]">
                账号与高画质解锁
              </h1>
              <p class="text-[12px] text-[var(--text-muted)] mt-0.5">
                所有凭据仅保存在本机 <code class="font-mono-tech">%APPDATA%\Velo\config.json</code>，绝不上传第三方服务器
              </p>
            </div>
            <button
              type="button"
              class="h-8 px-4 rounded-xl bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-fg)] font-medium text-xs flex items-center gap-1.5 cursor-pointer transition-colors"
              @click="save"
            >
              <Save class="w-3.5 h-3.5" />
              保存
            </button>
          </div>

          <!-- B站扫码登录卡片 -->
          <section class="p-5 rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-4">
            <div class="flex items-start justify-between gap-4">
              <div>
                <div class="flex items-center gap-2">
                  <PlatformIcon platform="bilibili" :size="18" />
                  <h2 class="text-[13.5px] font-semibold text-[var(--text-primary)]">
                    B站直播账号（解锁 1080P60 原画与 120fps 补帧）
                  </h2>
                </div>
                <p class="text-[11.5px] text-[var(--text-muted)] mt-1 leading-relaxed">
                  B站未登录状态由官方限制最高仅下发 720P 30fps（补帧后为 60fps）；使用哔哩哔哩 App 扫码登录后，即可直接拉取 1080P 原画（高帧率 60fps）/ 2K / 4K，补帧直达 120fps，同时恢复完整弹幕用户名。
                </p>
              </div>
            </div>

            <!-- 已登录状态 -->
            <div
              v-if="biliUser?.logged_in"
              class="flex items-center justify-between p-3.5 rounded-xl bg-[var(--bg-surface-alt)] border border-[var(--border-subtle)]"
            >
              <div class="flex items-center gap-3 min-w-0">
                <img
                  v-if="biliUser.face"
                  :src="biliUser.face"
                  alt=""
                  class="w-10 h-10 rounded-full object-cover ring-1 ring-[var(--border-subtle)]"
                  referrerpolicy="no-referrer"
                />
                <div class="min-w-0">
                  <div class="flex items-center gap-2">
                    <span class="text-[13px] font-semibold text-[var(--text-primary)] truncate">
                      {{ biliUser.uname }}
                    </span>
                    <span class="px-1.5 py-0.5 rounded-md bg-emerald-500/15 text-emerald-500 text-[10.5px] font-medium">
                      已解锁高画质
                    </span>
                  </div>
                  <div class="text-[11px] text-[var(--text-muted)] font-mono-tech mt-0.5">
                    UID {{ biliUser.mid }}
                  </div>
                </div>
              </div>
              <button
                type="button"
                class="velo-press h-8 px-3 rounded-lg bg-[var(--bg-surface)] hover:bg-red-500/10 border border-[var(--border-subtle)] hover:border-red-500/30 text-[12px] text-[var(--text-secondary)] hover:text-red-500 flex items-center gap-1.5 transition-all cursor-pointer"
                @click="logoutBili"
              >
                <LogOut class="w-3.5 h-3.5" />
                <span>退出登录</span>
              </button>
            </div>

            <!-- 未登录：一键扫码 -->
            <div v-else class="space-y-3">
              <div class="flex flex-wrap items-center gap-2.5">
                <button
                  type="button"
                  :disabled="biliQrLoading"
                  class="velo-press h-9 px-4 rounded-xl bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white text-[12.5px] font-medium flex items-center gap-2 transition-colors cursor-pointer disabled:opacity-50"
                  @click="startBiliQrLogin"
                >
                  <Loader2 v-if="biliQrLoading" class="w-4 h-4 animate-spin" />
                  <QrCode v-else class="w-4 h-4" />
                  <span>{{ biliQr ? "刷新登录二维码" : "使用哔哩哔哩 App 扫码登录" }}</span>
                </button>
                <span v-if="biliUserLoading" class="text-[11.5px] text-[var(--text-muted)]">
                  正在检查登录状态...
                </span>
              </div>

              <!-- 内嵌官方二维码 -->
              <div
                v-if="biliQr"
                class="flex flex-col sm:flex-row items-center gap-4 p-4 rounded-xl bg-[var(--bg-surface-alt)] border border-[var(--border-subtle)]"
              >
                <div
                  class="w-[152px] h-[152px] p-2 rounded-xl bg-white shadow-sm shrink-0 [&>svg]:w-full [&>svg]:h-full"
                  v-html="biliQr.svg"
                />
                <div class="space-y-1.5 text-center sm:text-left">
                  <div class="text-[13px] font-medium text-[var(--text-primary)]">
                    {{ biliQrStatus || "请扫码确认登录" }}
                  </div>
                  <p class="text-[11.5px] text-[var(--text-muted)] leading-relaxed">
                    直连 B站官方 <code class="font-mono-tech">passport.bilibili.com</code> 鉴权，扫码确认后自动获取 <code class="font-mono-tech">SESSDATA</code> 并保存至本地。
                  </p>
                </div>
              </div>
            </div>

            <!-- 手动 Cookie 兜底 -->
            <details class="pt-2 border-t border-[var(--border-subtle)] text-xs">
              <summary class="cursor-pointer select-none text-[11.5px] text-[var(--text-muted)] hover:text-[var(--text-primary)] transition-colors">
                高级选项：手动填写 B站 Cookie / SESSDATA
              </summary>
              <div class="mt-2.5">
                <input
                  v-model="draft.bilibili_cookie"
                  type="password"
                  autocomplete="off"
                  placeholder="粘贴 SESSDATA=... 或完整 Cookie，点击右上角「保存」生效"
                  class="w-full h-9 px-3 rounded-xl bg-[var(--bg-input)] border border-[var(--border-subtle)] text-xs font-mono-tech text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
                />
              </div>
            </details>
          </section>

          <!-- 斗鱼高码率 Cookie 卡片 -->
          <section class="p-5 rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-3.5">
            <div class="flex items-center justify-between">
              <div class="flex items-center gap-2">
                <PlatformIcon platform="douyu" :size="18" />
                <h2 class="text-[13.5px] font-semibold text-[var(--text-primary)]">
                  斗鱼高码率 Cookie（可选）
                </h2>
                <span
                  v-if="draft.douyu_cookie?.trim()"
                  class="px-1.5 py-0.5 rounded-md bg-emerald-500/15 text-emerald-500 text-[10.5px] font-medium"
                >
                  已配置
                </span>
              </div>
              <button
                v-if="draft.douyu_cookie?.trim()"
                type="button"
                class="text-[11px] text-[var(--text-muted)] hover:text-red-500 transition-colors cursor-pointer"
                @click="draft.douyu_cookie = ''; save()"
              >
                清空 Cookie
              </button>
            </div>
            <p class="text-[11.5px] text-[var(--text-muted)] leading-relaxed">
              斗鱼普通原画房间免登录即可观看；但部分开启 8M~15M 超高码率「原画1080P60」的大主播房间，斗鱼服务端会对未登录访客自动回退到「蓝光4M（30fps）」。粘贴浏览器登录斗鱼后的完整 Cookie 即可解锁真 60fps 原画（补帧直达 120fps）。
            </p>
            <div class="relative flex items-center">
              <input
                v-model="draft.douyu_cookie"
                :type="showDouyuCookie ? 'text' : 'password'"
                autocomplete="off"
                placeholder="粘贴浏览器斗鱼完整 Cookie，点击右上角「保存」生效"
                class="w-full h-9 pl-3 pr-9 rounded-xl bg-[var(--bg-input)] border border-[var(--border-subtle)] text-xs font-mono-tech text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
              />
              <button
                type="button"
                :aria-label="showDouyuCookie ? '隐藏 Cookie' : '显示 Cookie'"
                class="absolute right-2 w-6 h-6 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-muted)] hover:text-[var(--text-primary)] flex items-center justify-center cursor-pointer"
                @click="showDouyuCookie = !showDouyuCookie"
              >
                <EyeOff v-if="showDouyuCookie" class="w-3.5 h-3.5" />
                <Eye v-else class="w-3.5 h-3.5" />
              </button>
            </div>
            <DouyuCookieGuide />
          </section>
        </div>

        <!-- 3. 播放与补帧 -->
        <div v-else-if="section === 'playback'" key="playback" class="space-y-6">
          <div class="flex items-center justify-between pb-4 border-b border-[var(--border-subtle)]">
            <div>
              <h1 class="font-display text-[17px] font-semibold text-[var(--text-primary)]">
                播放与补帧
              </h1>
              <p class="text-[12px] text-[var(--text-muted)] mt-0.5">
                仅通过命令行临时参数生效，绝不改动 mpv_PlayKit 原始配置
              </p>
            </div>
            <button
              type="button"
              class="h-8 px-4 rounded-xl bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-fg)] font-medium text-xs flex items-center gap-1.5 cursor-pointer transition-colors"
              @click="save"
            >
              <Save class="w-3.5 h-3.5" />
              保存
            </button>
          </div>

          <section class="space-y-2">
            <div class="flex items-center justify-between gap-2">
              <label class="block text-[12.5px] font-medium text-[var(--text-primary)]">MPV 可执行文件路径</label>
              <button
                type="button"
                class="velo-press h-7 px-2.5 rounded-lg bg-[var(--accent-soft)] hover:bg-[var(--accent)] text-[var(--accent)] hover:text-white border border-[var(--accent-border)] text-[11.5px] font-medium flex items-center gap-1.5 transition-colors cursor-pointer"
                @click="store.setupWizardOpen = true"
              >
                <Sparkles class="w-3.5 h-3.5" />
                <span>打开引擎安装向导</span>
              </button>
            </div>
            <div class="flex gap-2">
              <input
                v-model="draft.mpv_path"
                type="text"
                class="flex-1 h-9 px-3 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-xs font-mono-tech text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)]"
              />
              <button
                type="button"
                class="h-9 px-3.5 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-active)] border border-[var(--border-subtle)] text-xs font-medium text-[var(--text-primary)] flex items-center gap-1.5 cursor-pointer transition-colors"
                @click="pickMpvExe"
              >
                <FolderOpen class="w-3.5 h-3.5" />
                选择
              </button>
            </div>
          </section>

          <!-- 直播录屏保存路径 -->
          <section class="p-4 rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-2.5">
            <div class="flex items-center justify-between gap-2 flex-wrap">
              <div class="flex items-center gap-2">
                <Film class="w-4 h-4 text-[var(--accent)]" />
                <span class="text-[12.5px] font-medium text-[var(--text-primary)]">无损录屏保存路径</span>
              </div>
              <div class="flex items-center gap-1.5">
                <button
                  type="button"
                  class="velo-press h-7 px-2.5 rounded-lg bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-hover)] border border-[var(--border-subtle)] text-[11.5px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] inline-flex items-center gap-1 transition-colors cursor-pointer"
                  @click="openCurrentRecordDir"
                >
                  <ExternalLink class="w-3 h-3" />
                  <span>打开目录</span>
                </button>
                <button
                  v-if="(draft.record_dir || '').trim()"
                  type="button"
                  class="velo-press h-7 px-2.5 rounded-lg bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-hover)] border border-[var(--border-subtle)] text-[11.5px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] inline-flex items-center gap-1 transition-colors cursor-pointer"
                  @click="resetRecordDir"
                >
                  <RotateCcw class="w-3 h-3" />
                  <span>恢复默认</span>
                </button>
              </div>
            </div>
            <div class="flex gap-2">
              <input
                v-model="draft.record_dir"
                type="text"
                :placeholder="`默认保存至：${defaultRecordDir}`"
                class="flex-1 h-9 px-3 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] text-xs font-mono-tech text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
              />
              <button
                type="button"
                class="velo-press h-9 px-3.5 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-active)] border border-[var(--border-subtle)] text-xs font-medium text-[var(--text-primary)] flex items-center gap-1.5 cursor-pointer transition-colors shrink-0"
                @click="pickRecordDir"
              >
                <FolderOpen class="w-3.5 h-3.5" />
                <span>选择文件夹</span>
              </button>
            </div>
            <p class="text-[11px] text-[var(--text-muted)] m-0">
              在直播间底栏点击录制按钮时，原画流将以无损原流直写（<code class="font-mono-tech">.flv</code>，零转码零画质损失、时间戳自动归零）直接保存到此目录。
            </p>
          </section>

          <section class="p-4 rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] grid grid-cols-1 sm:grid-cols-2 gap-4 text-xs">
            <div>
              <label class="block text-[var(--text-primary)] font-medium mb-1.5">补帧加速后端（A/N/I 显卡自适应）</label>
              <select
                v-model="draft.engine.gpu_backend"
                class="velo-select w-full h-9 px-3 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] text-[var(--text-primary)]"
              >
                <option v-for="b in GPU_BACKEND_OPTIONS" :key="b.id" :value="b.id">
                  {{ b.label }}
                </option>
              </select>
              <p class="text-[11px] text-[var(--text-muted)] mt-1">
                当前激活后端：<span class="font-mono-tech text-[var(--text-secondary)]">{{ store.doctor?.active_backend_label || "自动探测中" }}</span>
              </p>
            </div>

            <div>
              <label class="block text-[var(--text-primary)] font-medium mb-1.5">推理显卡选择</label>
              <select
                v-model.number="draft.engine.gpu_device_id"
                class="velo-select w-full h-9 px-3 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] text-[var(--text-primary)]"
              >
                <option :value="-1">
                  自动选择高性能显卡（{{ store.doctor?.gpu_name || "主卡" }}）
                </option>
                <option
                  v-for="g in store.doctor?.gpus || []"
                  :key="`${g.index}-${g.device_id}`"
                  :value="g.index"
                >
                  GPU #{{ g.index }} · {{ g.name }} ({{ g.vram_mb }} MiB)
                </option>
              </select>
              <p class="text-[11px] text-[var(--text-muted)] mt-1">
                双显卡笔记本保持「自动选择」即可绕过核显直连独显
              </p>
            </div>
          </section>

          <section class="space-y-2.5">
            <div class="flex items-center justify-between">
              <div class="text-[12.5px] font-medium text-[var(--text-primary)]">默认补帧 / 超分模式</div>
              <span v-if="store.doctor" class="text-[11px] text-[var(--text-muted)]">
                已按 {{ gpuVendorLabel(store.doctor.gpu_vendor) }} 显卡自动标记适配状态
              </span>
            </div>

            <!-- 面向普通用户的 3 秒速选指南 -->
            <div class="p-3 rounded-xl bg-[var(--bg-surface-alt)]/75 border border-[var(--border-subtle)] text-[11.5px] text-[var(--text-secondary)] leading-relaxed space-y-1">
              <div class="font-medium text-[var(--text-primary)]">不知道怎么选？3 秒速选指南：</div>
              <div class="grid grid-cols-1 sm:grid-cols-2 gap-x-4 gap-y-0.5 text-[11px]">
                <span>· <strong>RTX / 高端独显</strong>：选「DRBA 清晰倍帧」，画质最顺滑清晰</span>
                <span>· <strong>AMD / Intel / 边玩游戏边看</strong>：选「DRBA 轻量倍帧」更省显卡</span>
                <span>· <strong>核显 / 轻薄本</strong>：选「MVTools 通用光流」或「原画直出」</span>
                <span>· <strong>只想要更清晰的画质、不倍帧</strong>：RTX 显卡选「NVIDIA RTX 超分」（需在 NVIDIA App 开启超分辨率）</span>
                <span v-if="store.supportsRtxVsr" class="sm:col-span-2">
                  · <strong>720p / 低码率糊流同时要倍帧 + 高清</strong>：选「MVT 2×」或「DRBA 轻量」并开启下方「叠加 RTX VSR 超分」
                </span>
              </div>
            </div>

            <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
              <label
                v-for="opt in store.adaptiveEngineOptions"
                :key="opt.id"
                class="p-3.5 rounded-xl border transition-all flex items-start gap-2.5"
                :class="
                  !opt.available
                    ? 'bg-[var(--bg-surface)]/50 border-[var(--border-subtle)] opacity-55 cursor-not-allowed'
                    : draft.engine.engine === opt.id
                      ? 'bg-[var(--accent-soft)] border-[var(--accent)] cursor-pointer'
                      : 'bg-[var(--bg-surface)] border-[var(--border-subtle)] hover:border-[var(--border-strong)] cursor-pointer'
                "
              >
                <input
                  v-model="draft.engine.engine"
                  type="radio"
                  :value="opt.id"
                  :disabled="!opt.available"
                  class="mt-0.5"
                />
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-1.5 flex-wrap">
                    <span class="text-[12.5px] font-medium text-[var(--text-primary)]">{{ opt.name }}</span>
                    <span
                      v-if="opt.recommended"
                      class="px-1.5 py-0.5 rounded-md bg-[var(--accent)] text-white text-[10px] font-medium"
                    >
                      推荐
                    </span>
                    <span
                      v-else-if="opt.backend_label"
                      class="px-1.5 py-0.5 rounded-md bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] text-[10px] font-mono-tech"
                    >
                      {{ opt.backend_label }}
                    </span>
                  </div>
                  <div class="text-[10.5px] font-medium text-[var(--accent-text)] mt-0.5">
                    {{ opt.bestFor }}
                  </div>
                  <div class="text-[11px] text-[var(--text-muted)] mt-0.5 leading-snug">
                    {{ !opt.available && opt.reason ? opt.reason : opt.desc }}
                  </div>
                </div>
              </label>
            </div>
          </section>

          <section class="p-4 rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-3 text-[12.5px]">
            <div class="flex items-center justify-between text-[var(--text-primary)]">
              <span>静态准星 / HUD 防抖锁定</span>
              <button
                type="button"
                role="switch"
                :aria-checked="draft.engine.hud_lock"
                aria-label="静态准星防抖锁定"
                class="velo-switch"
                @click="draft.engine.hud_lock = !draft.engine.hud_lock"
              />
            </div>
            <div class="flex items-center justify-between pt-2.5 border-t border-[var(--border-subtle)] text-[var(--text-primary)]">
              <span>奇数插值帧 AVX2 锐度补偿</span>
              <button
                type="button"
                role="switch"
                :aria-checked="draft.engine.odd_sharpness"
                aria-label="奇数插值帧锐度补偿"
                class="velo-switch"
                @click="draft.engine.odd_sharpness = !draft.engine.odd_sharpness"
              />
            </div>
            <div
              v-if="store.supportsRtxVsr || draft.engine.vsr_stack"
              class="flex items-center justify-between gap-4 pt-2.5 border-t border-[var(--border-subtle)] text-[var(--text-primary)]"
            >
              <div class="min-w-0">
                <div class="flex items-center gap-1.5">
                  <span>补帧同时叠加 NVIDIA RTX VSR 超分</span>
                  <span class="px-1.5 py-0.5 rounded-md bg-emerald-500/15 text-emerald-500 text-[10px] font-medium">
                    RTX 专属
                  </span>
                </div>
                <div class="text-[11px] text-[var(--text-muted)] mt-0.5 leading-relaxed">
                  仅在补帧模式下生效（自动停用 RCAS 避免双重锐化白边）。720p / 低码率源提升明显，推荐搭配「MVT 2×」（零算力争抢最稳）或「DRBA 轻量」；原画 1440p 流提升有限且功耗偏高，日常建议关闭。需先在 NVIDIA App 开启「RTX 视频增强 → 超分辨率」。
                </div>
              </div>
              <button
                type="button"
                role="switch"
                :aria-checked="Boolean(draft.engine.vsr_stack)"
                aria-label="补帧同时叠加 NVIDIA RTX VSR 超分"
                class="velo-switch shrink-0"
                @click="draft.engine.vsr_stack = !draft.engine.vsr_stack"
              />
            </div>
            <div class="flex items-center justify-between pt-2.5 border-t border-[var(--border-subtle)] text-[var(--text-primary)]">
              <span>开启 sRGB 与 FidelityFX RCAS 画质增强</span>
              <button
                type="button"
                role="switch"
                :aria-checked="draft.visual.cs_tune"
                aria-label="开启画质增强"
                class="velo-switch"
                @click="draft.visual.cs_tune = !draft.visual.cs_tune"
              />
            </div>
          </section>

          <section class="pt-3 border-t border-[var(--border-subtle)] grid grid-cols-2 gap-4 text-xs">
            <div>
              <label class="block text-[var(--text-secondary)] mb-1.5">默认画质策略</label>
              <select
                v-model="draft.default_quality"
                class="velo-select w-full h-9 px-3 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-[var(--text-primary)]"
              >
                <option value="best">原画（各平台自动最优）</option>
                <option value="hs_source">虎牙原画直连 (hs_source)</option>
              </select>
            </div>
            <div>
              <label class="block text-[var(--text-secondary)] mb-1.5">弹幕字体</label>
              <input
                v-model="draft.danmaku.font_name"
                type="text"
                class="w-full h-9 px-3 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-[var(--text-primary)]"
              />
            </div>
          </section>
        </div>

        <!-- 4. 快捷键与硬件状态 -->
        <div v-else-if="section === 'hardware'" key="hardware" class="space-y-6">
          <div class="flex items-center justify-between pb-4 border-b border-[var(--border-subtle)]">
            <div>
              <h1 class="font-display text-[17px] font-semibold text-[var(--text-primary)]">
                快捷键与硬件状态
              </h1>
              <p class="text-[12px] text-[var(--text-muted)] mt-0.5 font-mono-tech">
                {{ store.doctor?.gpu_name }} · {{ store.doctor?.gpu_vram_mb }} MiB VRAM
              </p>
            </div>
            <div class="flex items-center gap-2">
              <button
                type="button"
                class="h-8 px-3.5 rounded-xl bg-[var(--accent-soft)] hover:bg-[var(--accent)] text-[var(--accent)] hover:text-white border border-[var(--accent-border)] text-xs font-medium flex items-center gap-1.5 cursor-pointer transition-colors"
                @click="store.setupWizardOpen = true"
              >
                <Sparkles class="w-3.5 h-3.5" />
                引擎安装向导
              </button>
              <button
                type="button"
                :disabled="store.doctorLoading"
                class="h-8 px-3.5 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-active)] border border-[var(--border-subtle)] text-xs font-medium text-[var(--text-primary)] flex items-center gap-1.5 cursor-pointer transition-colors"
                @click="store.runDoctor()"
              >
                <RefreshCw class="w-3.5 h-3.5" :class="store.doctorLoading ? 'animate-spin' : ''" />
                重新检测
              </button>
            </div>
          </div>

          <!-- 多显卡 DXGI 清单与运行库能力矩阵 -->
          <section
            v-if="store.doctor"
            class="p-4 rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-3"
          >
            <div class="flex items-center justify-between gap-2">
              <div class="text-[12.5px] font-medium text-[var(--text-primary)]">
                本机显卡清单与补帧能力矩阵
              </div>
              <span class="text-[11px] font-mono-tech text-[var(--text-muted)]">
                主屏 {{ store.doctor.display_hz }} Hz · 激活后端 {{ store.doctor.active_backend_label }}
              </span>
            </div>

            <div v-if="store.doctor.gpus.length" class="space-y-1.5">
              <div
                v-for="g in store.doctor.gpus"
                :key="`${g.index}-${g.device_id}`"
                class="px-3 py-2 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex items-center justify-between gap-2 text-xs"
              >
                <div class="flex items-center gap-2 min-w-0">
                  <span
                    class="px-1.5 py-0.5 rounded-md border text-[10.5px] font-semibold shrink-0"
                    :class="gpuVendorBadge(g.vendor)"
                  >
                    {{ gpuVendorLabel(g.vendor) }}
                  </span>
                  <span class="font-medium text-[var(--text-primary)] truncate">{{ g.name }}</span>
                  <span
                    v-if="g.index === store.doctor.gpu_index"
                    class="px-1.5 py-0.5 rounded-md bg-[var(--accent-soft)] text-[var(--accent)] text-[10px] font-medium shrink-0"
                  >
                    首选
                  </span>
                </div>
                <span class="font-mono-tech text-[11px] text-[var(--text-muted)] shrink-0">
                  {{ g.vram_mb }} MiB
                </span>
              </div>
            </div>

            <div class="flex flex-wrap gap-1.5 pt-1">
              <span
                v-for="chip in capabilityChips"
                :key="chip.label"
                class="px-2 py-0.5 rounded-lg border text-[11px] font-medium inline-flex items-center gap-1"
                :class="
                  chip.ok
                    ? 'bg-emerald-500/10 border-emerald-500/25 text-emerald-500'
                    : 'bg-[var(--bg-canvas)] border-[var(--border-subtle)] text-[var(--text-muted)]'
                "
              >
                <span
                  class="w-1.5 h-1.5 rounded-full"
                  :class="chip.ok ? 'bg-emerald-500' : 'bg-[var(--text-muted)]/40'"
                />
                {{ chip.label }}
              </span>
            </div>
          </section>

          <!-- 快捷键速查表 -->
          <section class="rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] overflow-hidden">
            <div class="px-4 py-3 border-b border-[var(--border-subtle)] flex items-center gap-2 text-[12.5px] font-medium text-[var(--text-primary)]">
              <Keyboard class="w-4 h-4 text-[var(--accent)]" />
              <span>播放快捷键一览</span>
            </div>
            <div class="divide-y divide-[var(--border-subtle)]">
              <div
                v-for="item in shortcutsList"
                :key="item.keys"
                class="px-4 py-2.5 flex items-center justify-between gap-4 text-[12px]"
              >
                <span class="text-[var(--text-secondary)]">{{ item.desc }}</span>
                <kbd
                  class="px-2 py-0.5 rounded-md bg-[var(--bg-surface-alt)] border border-[var(--border-subtle)] font-mono-tech text-[11px] text-[var(--text-primary)] shrink-0"
                >
                  {{ item.keys }}
                </kbd>
              </div>
            </div>
          </section>

          <!-- 硬件体检 -->
          <div
            v-if="store.doctor"
            class="divide-y divide-[var(--border-subtle)] rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)]"
          >
            <div
              v-for="item in store.doctor.checks"
              :key="item.id"
              class="p-4 flex items-start gap-3"
            >
              <CheckCircle2 v-if="item.status === 'ok'" class="w-4 h-4 text-emerald-500 shrink-0 mt-0.5" />
              <AlertTriangle v-else-if="item.status === 'warn'" class="w-4 h-4 text-amber-500 shrink-0 mt-0.5" />
              <XCircle v-else class="w-4 h-4 text-red-500 shrink-0 mt-0.5" />
              <div class="min-w-0">
                <div class="text-[12.5px] font-medium text-[var(--text-primary)]">{{ item.name }}</div>
                <div class="text-xs text-[var(--text-secondary)] mt-0.5 break-all font-mono-tech">{{ item.detail }}</div>
                <div v-if="item.hint" class="text-[11px] text-[var(--text-muted)] mt-1">{{ item.hint }}</div>
              </div>
            </div>
          </div>
        </div>

        <!-- 5. 关于流帧 -->
        <div v-else key="about" class="space-y-6">
          <div class="pb-4 border-b border-[var(--border-subtle)]">
            <h1 class="font-display text-[17px] font-semibold text-[var(--text-primary)]">
              关于流帧直播 · Velo Live
            </h1>
            <p class="text-[12px] text-[var(--text-muted)] mt-0.5">
              版本信息、架构说明、近期更新记录与开源组件致谢
            </p>
          </div>

          <!-- 品牌与版本卡片 -->
          <section class="p-5 rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)]">
            <div class="flex flex-wrap items-center justify-between gap-4">
              <div class="flex items-center gap-4 min-w-0">
                <div
                  class="w-14 h-14 rounded-2xl bg-[var(--bg-surface-alt)] border border-[var(--border-subtle)] flex items-center justify-center shrink-0 shadow-sm"
                >
                  <VeloLogo :size="36" />
                </div>
                <div class="min-w-0">
                  <div class="flex flex-wrap items-center gap-2">
                    <h2 class="font-display text-[18px] font-semibold text-[var(--text-primary)]">
                      {{ APP_META.name }}
                    </h2>
                    <span
                      class="px-2 py-0.5 rounded-full bg-[var(--accent-soft)] border border-[var(--accent-border)] text-[var(--accent)] font-mono-tech text-[11px] font-semibold"
                    >
                      v{{ APP_META.version }}
                    </span>
                    <span
                      class="px-2 py-0.5 rounded-full bg-[var(--bg-surface-alt)] border border-[var(--border-subtle)] text-[var(--text-muted)] font-mono-tech text-[10.5px]"
                    >
                      Build {{ APP_META.build }}
                    </span>
                  </div>
                  <p class="text-[12px] text-[var(--text-secondary)] mt-1 leading-relaxed">
                    纯 Rust 轻量多平台直播桌面客户端 · 多显卡实时 120fps AI/光流补帧、电竞锐化与高刷原生弹幕
                  </p>
                </div>
              </div>

              <button
                type="button"
                class="velo-press h-8 px-3.5 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-hover)] border border-[var(--border-subtle)] text-[12px] font-medium text-[var(--text-primary)] inline-flex items-center gap-1.5 transition-colors cursor-pointer shrink-0"
                @click="copyDiagnosticInfo"
              >
                <Check v-if="copiedDiag" class="w-3.5 h-3.5 text-emerald-500" />
                <Copy v-else class="w-3.5 h-3.5 text-[var(--text-secondary)]" />
                <span>{{ copiedDiag ? "已复制环境信息" : "复制版本与环境信息" }}</span>
              </button>
            </div>

            <!-- 开源项目主页、检查更新与问题反馈入口 -->
            <div class="flex flex-wrap items-center gap-2.5 mt-4">
              <button
                type="button"
                :disabled="store.updateChecking"
                class="velo-press relative h-9 px-4 rounded-xl bg-[var(--accent)] hover:bg-[var(--accent-hover)] disabled:opacity-65 text-[var(--accent-fg)] text-[12.5px] font-semibold inline-flex items-center gap-2 transition-colors cursor-pointer"
                @click="store.checkForUpdates(true)"
              >
                <Loader2 v-if="store.updateChecking" class="w-3.5 h-3.5 animate-spin" />
                <RefreshCw v-else class="w-3.5 h-3.5" />
                <span>
                  {{
                    store.updateChecking
                      ? "正在检查更新..."
                      : store.updateInfo?.has_update
                        ? `立即更新 (v${store.updateInfo.latest_version})`
                        : "检查更新"
                  }}
                </span>
                <span
                  v-if="store.updateInfo?.has_update && !store.updateChecking"
                  class="w-2 h-2 rounded-full bg-white animate-pulse"
                />
              </button>
              <button
                type="button"
                class="velo-press h-9 px-4 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-hover)] border border-[var(--border-subtle)] text-[12.5px] font-medium text-[var(--text-primary)] inline-flex items-center gap-2 transition-colors cursor-pointer"
                @click="openExternal(APP_META.githubRepo)"
              >
                <ExternalLink class="w-3.5 h-3.5 text-[var(--accent)]" />
                <span>GitHub主页</span>
              </button>
              <button
                type="button"
                class="velo-press h-9 px-4 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-hover)] border border-[var(--border-subtle)] text-[12.5px] font-medium text-[var(--text-primary)] inline-flex items-center gap-2 transition-colors cursor-pointer"
                @click="openExternal(APP_META.githubIssues)"
              >
                <MessageSquareWarning class="w-3.5 h-3.5 text-[var(--accent)]" />
                <span>反馈问题 / 提交建议 (Issues)</span>
              </button>
            </div>

            <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5 mt-5 pt-4 border-t border-[var(--border-subtle)] text-[12px]">
              <div class="px-3 py-2 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex items-center justify-between gap-2">
                <span class="text-[var(--text-muted)]">发行版本</span>
                <span class="font-mono-tech text-[var(--text-primary)]">v{{ APP_META.version }} · {{ APP_META.channel }}</span>
              </div>
              <div class="px-3 py-2 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex items-center justify-between gap-2">
                <span class="text-[var(--text-muted)]">应用架构</span>
                <span class="font-mono-tech text-[var(--text-primary)]">{{ APP_META.arch }}</span>
              </div>
              <div class="px-3 py-2 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex items-center justify-between gap-2">
                <span class="text-[var(--text-muted)]">当前识别显卡</span>
                <span class="font-mono-tech text-[var(--text-primary)] truncate">
                  {{ store.doctor?.gpu_name || "待检测" }}
                </span>
              </div>
              <div class="px-3 py-2 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex items-center justify-between gap-2">
                <span class="text-[var(--text-muted)]">生效补帧管线</span>
                <span class="font-mono-tech text-[var(--text-primary)] truncate">
                  {{ store.doctor?.active_backend_label || "未知" }}
                  <template v-if="store.doctor?.display_hz"> · {{ store.doctor.display_hz }}Hz</template>
                </span>
              </div>
              <div class="sm:col-span-2 px-3 py-2 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex items-center justify-between gap-3">
                <span class="text-[var(--text-muted)] shrink-0">MPV 播放内核</span>
                <span class="font-mono-tech text-[11px] text-[var(--text-primary)] truncate">
                  {{ store.doctor?.runtime?.mpv_version || "尚未安装或关联 mpv.exe" }}
                </span>
              </div>
            </div>
          </section>

          <!-- 版本迭代历程 -->
          <section class="p-4 rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-3">
            <div class="text-[13px] font-medium text-[var(--text-primary)]">版本迭代记录</div>
            <div class="space-y-2.5 text-[12px]">
              <div class="pl-3 border-l-2 border-[var(--accent)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.3.12</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · 根治 GTX 1650 / 4GB 入门卡与 4 核 CPU 全线补帧卡顿</span>
                </div>
                <p class="text-[12px] text-[var(--text-secondary)] leading-relaxed">
                  针对 GTX 1650 等 4GB 显存无 Tensor Core 入门卡、4核/6核 CPU 与核显全面重塑低负载补帧管线：自动路由中无 Tensor Core 的 GTX 卡即使曾装过 vs_nv 也优先走免编译 DirectML；入门卡/核显统一启用单流 Gpu_T=1 与受控 concurrent-frames（防 4GB 爆显存与核显瞬态复位）；MVT 2× 在 4/6 核 CPU 上升级「100% 原生 1080p 偶数帧 + 720p 快速 FlowFPS 奇数帧 + 原画静态文字锁」（提速 4~5 倍）；DRBA/RIFE DirectML 按清晰/轻量细化 480p/432p/384p 混合档位；同时在入门卡 120fps 呈帧阶段自动切换轻量化 bilinear 渲染释放显卡余量。高阶 RTX 独显画质与性能完全不变。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.3.11</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · 补帧模式统一「直白倍帧」命名、小窗支持叠加 RTX 超分与选单全量展开</span>
                </div>
                <p class="text-[12px] text-[var(--text-secondary)] leading-relaxed">
                  补帧与超分模式全端统一升级为更准确的「直白倍帧」命名体系（DRBA 2× / DRBA 轻量 / RIFE 2× / MVT 2× / RTX VSR / 原画直出），贴合 60→120 与 30→60 双倍帧率机制；小窗模式（Mini HUD）引擎选单新增 RTX 显卡专属「叠加 RTX VSR 超分」开关并同步底部「+ VSR」徽标，优化默认小窗宽度下按钮自适应显示；窗口与全屏模式下的「官方线路」与「画面比例」弹出选单去除上下滚动条，全部选项一览展开。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.3.10</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · 全屏顶栏浮岛重塑、小窗精准贴合与窗口/小窗弹幕清晰度放大</span>
                </div>
                <p class="text-[12px] text-[var(--text-secondary)] leading-relaxed">
                  重构全屏/窗口全屏顶部悬停栏为与底栏对称的通透磨砂浮岛（彻底告别浅色模式顶部发白雾面与画面文字重叠）；修复小窗悬停操控层比实际视频画面大一圈及窄小窗下「弹幕」按钮贴边溢出的问题（精准贴合视频视口物理像素并支持全宽度自适应）；升级弹幕跨 DPI 占屏比自适应放大算法，同一字号设置在普通窗口与小窗模式下更清晰易读、全屏保持原比例不变。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.3.9</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · 真实有效帧率监测、户外 30→60 帧源校正与模式说明精简</span>
                </div>
                <p class="text-[12px] text-[var(--text-secondary)] leading-relaxed">
                  修复算力不足严重丢帧时实时帧率仍虚标 120fps 的问题（改为扣除每秒渲染/解码丢帧后的真实有效输出帧率）；修复部分户外/手机直播间因 FLV 容器头虚标 60fps（实际仅 30fps）导致 2 倍补帧后误显「60→60fps」的问题，现如实显示「30→60fps」；优化各补帧模式说明文案，移除依赖特定机器的帧率跑分表述并细化 VSR 叠加负载预警。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.3.8</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · 新增可选「叠加 RTX VSR 超分」开关（RTX 显卡专属）</span>
                </div>
                <p class="text-[12px] text-[var(--text-secondary)] leading-relaxed">
                  面向 NVIDIA RTX 显卡新增可选「叠加 RTX VSR 超分」开关（同步接入底部补帧选单、全屏 HUD、右侧画面抽屉与偏好设置，非 RTX 显卡自动隐藏）：开启后在 VapourSynth 补帧管线后自动串联 D3D11 RTX VSR 超分并停用 RCAS 避免双重锐化白边，画质监控与状态胶囊实时显示「+ RTX VSR」，让 720p/低码率源同时享受 120 帧与高清超分（推荐搭配 MVT 120 或 DRBA 轻量）。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.3.7</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · 根治 RIFE 120 冻屏卡死、全系补帧升级与模式选单零闪烁</span>
                </div>
                <p class="text-[12px] text-[var(--text-secondary)] leading-relaxed">
                  RIFE 120 升级 RIFE v4.6 混合全分辨率管线（吞吐由 58fps 跃升至 200+fps，彻底根治冻屏）；全系四档补帧改用 AVX2 原生 MaskedMerge 静态原画锁，DRBA 轻量 TRT 提速 33.5%，MVT 120 升级逐像素 FlowFPS 光流消除块状撕裂；补帧选单全量展示无滚动条、悬停「模式说明」彻底零闪烁，并补充 NVIDIA App RTX VSR 开启指引。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.3.6</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · 修复 RIFE/MVT 补帧、RTX VSR 紫屏、掉帧误报并新增直播间模式详解浮层</span>
                </div>
                <p class="text-[12px] text-[var(--text-secondary)] leading-relaxed">
                  彻底修复 MVT 120 在直播流 VFR 下的帧率不匹配报错与 RIFE 120 在 TensorRT 下的参数异常，全部 4 套补帧模式在 1440p60 实机真流下均稳跑 120fps；修复 NVIDIA RTX VSR 在 gpu-next 下因 format=bgra 导致的 D3D11 纯紫屏（切换 format=nv12 实现无报错真超分）；修复从底栏切换引擎未重置预热导致的掉帧误报，并在直播间补帧选单新增「? 模式说明」按钮，悬停或点击可在隔壁展开与偏好设置一致的模式详解卡片。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.3.5</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · 多显卡自适应高画质补帧全面升级与运行期掉帧守护</span>
                </div>
                <p class="text-[12px] text-[var(--text-secondary)] leading-relaxed">
                  重塑全档位显卡分级策略（精准识别 RTX Tensor Core 与 GTX 1650 等无 Tensor Core 入门卡，并绑定原生 DXGI 显卡索引）；DirectML 创新升级「100% 原生 1080p 偶数原画帧 + 自适应缩放奇数 AI 帧」混合管线，兼顾原画锐度与 120fps 稳帧（核显 780M 实测从 48fps 暴涨至 161fps）；MVTools 升级至 MVT_MQ 半像素高精光流 + 清晰原帧静态锁，让 GTX 1650/核显用户在 100% 原画清晰度下稳跑 120 帧；启用 mpv 官方推荐 auto-copy 硬解回拷、60Hz/75Hz 屏幕智能原画直出护栏及运行期实时掉帧一键降档提醒。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.3.4</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · 应用内自动更新检测与国内镜像加速直下升级</span>
                </div>
                <p class="text-[12px] text-[var(--text-secondary)] leading-relaxed">
                  新增双源应用内自动更新检测（GitHub Releases API + 国内 CDN 零限流兜底），启动静默检查并支持在关于页随时手动检查；更新弹窗清晰呈现更新日志，支持「国内加速节点并发测速直下并一键安装」与「前往 GitHub 更新」双通道选择。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.3.3</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · 修复拖拽松手卡顿、纯 Rust 无损录屏与未开播房头信息</span>
                </div>
                <p class="text-[12px] text-[var(--text-secondary)] leading-relaxed">
                  修复拖拽缩放松手后直播间画面卡住的问题（拖拽时 60fps 实时重排界面，松手单次同步 MPV 渲染窗）；无损录屏重构为纯 Rust 流中继直写无损 FLV（自动补齐序列头、等待关键帧起录并归零时间戳，彻底解决空目录无文件问题）；搜索主播结果卡片升级为红心动画关注按钮，点进未开播直播间完整保留主播头像、房间号与关注按钮。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.3.2</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · 实时窗口缩放、主播名搜索、自定义录屏目录与 GitHub 反馈入口</span>
                </div>
                <p class="text-[12px] text-[var(--text-secondary)] leading-relaxed">
                  恢复拖拽窗口边框时的 60fps 实时自适应缩放体验（兼顾防卡顿节流）；新增三平台主播名称搜索与全平台同搜；支持自定义录屏保存目录并修复录屏提醒被视频层遮挡的问题（新增一键打开所在目录与录制中徽标）；关于页新增 GitHub 仓库与 Issues 反馈直达按钮。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.3.1</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · 窄窗布局、监控浮窗与轻量无补帧安装优化</span>
                </div>
                <p class="text-[12px] text-[var(--text-secondary)] leading-relaxed">
                  安装向导新增「纯净聚合直播版（不安装补帧，约 47 MB）」与内置 7-Zip 全包静默解压；修复窄窗口顶栏与底栏按钮重叠、点击监控浮窗主窗沉底问题；视频监控底板更通透，并为所有补帧与超分模式补充通俗易懂的选型说明。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.3.0</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · 正式更名「流帧直播 · Velo Live」与开源发布</span>
                </div>
                <p class="text-[12px] text-[var(--text-secondary)] leading-relaxed">
                  统一品牌为「流帧直播 · Velo Live」并升级全新六边形光圈视觉图标，内置一键无损录屏、直播间右下弹幕发送栏、6 线程断点续传引擎安装器（内嵌 7-Zip 26.04）及全平台拉流稳定性增强。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.2.0</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · Atelier Cinema 温润影院界面重构</span>
                </div>
                <p class="text-[12px] text-[var(--text-secondary)] leading-relaxed">
                  全新温润亚麻陶瓷（浅色）与丝绒暗影院（深色）双主题材质、可折叠暖调左侧 Source List 导航栏（含多平台直切与迷你正在播放监视卡）、首页焦点赛事画报、直播间双层顶栏 + 悬浮感播控坞以及三卡片可视化主题设置页。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.1.0</span>
                  <span class="text-[11px] text-[var(--text-muted)]">2026.12 · 体验精修与多平台可定制</span>
                </div>
                <p class="text-[var(--text-secondary)] leading-relaxed">
                  竖屏高清流无损转置补帧与语音厅低帧直通、分段胶囊滑动指示器与方向性切换动画、官方风格平台图标、直播广场自定义显示平台管理与「关于」诊断面板。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-strong)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v2.0.0</span>
                  <span class="text-[11px] text-[var(--text-muted)]">多显卡自适应与开箱即用安装向导</span>
                </div>
                <p class="text-[var(--text-secondary)] leading-relaxed">
                  Windows DXGI 硬件多卡识别（NVIDIA / AMD / Intel）、TensorRT / DirectML / Vulkan / MVTools 多后端自适应路由、内置纯 Rust 引擎自动安装向导与 NSIS 中文安装包。
                </p>
              </div>
              <div class="pl-3 border-l-2 border-[var(--border-subtle)] space-y-0.5">
                <div class="flex items-center gap-2">
                  <span class="font-mono-tech font-semibold text-[var(--text-primary)]">v1.0.0</span>
                  <span class="text-[11px] text-[var(--text-muted)]">纯 Rust 三平台桌面一体化架构</span>
                </div>
                <p class="text-[var(--text-secondary)] leading-relaxed">
                  纯 Rust 接入虎牙 / 斗鱼 / B站 直播与实时弹幕、Win32 嵌入式零延迟窗口托管、DRBA/RIFE 静态准星锁补帧、小窗/窗口全屏/全屏与实时画质监控浮窗。
                </p>
              </div>
            </div>
          </section>

          <!-- 开源组件与免责声明 -->
          <section class="p-4 rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-2.5">
            <div class="text-[13px] font-medium text-[var(--text-primary)]">开源技术栈与致谢</div>
            <div class="flex flex-wrap gap-1.5 text-[11px] font-mono-tech text-[var(--text-secondary)]">
              <span class="px-2.5 py-1 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">mpv</span>
              <span class="px-2.5 py-1 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">hooke007/mpv_PlayKit</span>
              <span class="px-2.5 py-1 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">VapourSynth · k7sfunc</span>
              <span class="px-2.5 py-1 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">DRBA · RIFE · MVTools</span>
              <span class="px-2.5 py-1 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">Tauri v2 · Rust · Tokio</span>
              <span class="px-2.5 py-1 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">Vue 3 · Tailwind CSS</span>
            </div>
            <p class="text-[11px] text-[var(--text-muted)] leading-relaxed pt-1">
              本软件为免费开源技术学习项目，仅用于本地播放画质与高帧率补帧增强；所有直播流、弹幕与账号 Cookie 均仅在本机直连官方公开接口并本地保存，不提供内容存储、不转播流媒体、不上传任何用户凭据。各平台商标与图标版权归对应平台所有，请遵守相关平台用户协议。
            </p>
          </section>
        </div>
      </Transition>
      </div>
    </div>
  </div>
</template>

<style scoped>
.theme-seg-pill {
  transition: transform 0.26s cubic-bezier(0.22, 1, 0.36, 1);
}
.theme-swatch-card {
  padding: 10px;
  border-radius: 13px;
  background: var(--bg-surface-alt);
  border: 1.5px solid transparent;
  transition: border-color 0.18s ease, transform 0.18s ease, background-color 0.18s ease;
  cursor: pointer;
}
.theme-swatch-card:hover {
  transform: translateY(-1px);
}
.theme-swatch-card.is-active {
  border-color: var(--accent);
  background: var(--accent-soft);
}
.swatch-preview {
  height: 52px;
  border-radius: 8px;
  margin-bottom: 9px;
  position: relative;
  overflow: hidden;
}
.swatch-light {
  background: #faf8f4;
  border: 1px solid rgba(28, 25, 23, 0.08);
}
.swatch-light .sw-bar {
  position: absolute;
  top: 8px;
  left: 10px;
  width: 40px;
  height: 5px;
  border-radius: 3px;
  background: #1c1917;
  opacity: 0.7;
}
.swatch-light .sw-card {
  position: absolute;
  left: 10px;
  right: 10px;
  bottom: 8px;
  height: 24px;
  border-radius: 5px;
  background: #ffffff;
  box-shadow: 0 2px 6px rgba(28, 25, 23, 0.08);
}
.swatch-light .sw-dot {
  position: absolute;
  top: 8px;
  right: 10px;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: #c4622d;
}
.swatch-dark {
  background: #11100e;
  border: 1px solid rgba(244, 240, 232, 0.08);
}
.swatch-dark .sw-bar {
  position: absolute;
  top: 8px;
  left: 10px;
  width: 40px;
  height: 5px;
  border-radius: 3px;
  background: #f4f0e8;
  opacity: 0.75;
}
.swatch-dark .sw-card {
  position: absolute;
  left: 10px;
  right: 10px;
  bottom: 8px;
  height: 24px;
  border-radius: 5px;
  background: #1e1c18;
}
.swatch-dark .sw-dot {
  position: absolute;
  top: 8px;
  right: 10px;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: #e59a4b;
}
.swatch-system {
  display: flex;
  border: 1px solid var(--border-subtle);
}
.sw-half-l {
  flex: 1;
  background: #faf8f4;
}
.sw-half-d {
  flex: 1;
  background: #161411;
}
@media (prefers-reduced-motion: reduce) {
  .theme-seg-pill,
  .theme-swatch-card {
    transition-duration: 0.06s;
  }
}
</style>
