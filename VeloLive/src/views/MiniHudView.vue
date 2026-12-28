<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import {
  Play,
  Pause,
  RotateCw,
  Volume2,
  VolumeX,
  MessageSquareText,
  Pin,
  PinOff,
  Ratio,
  X,
  Maximize2,
  MonitorUp,
  ChevronUp,
  Check,
  Lock,
} from "lucide-vue-next";
import { api, tauriBridge, waitForBackend } from "../api/client";
import {
  ASPECT_OPTIONS,
  ENGINE_OPTIONS,
  type AppConfig,
  type AspectMode,
  type EngineAvailability,
  type EngineType,
  type PlatformType,
  type PlayerTelemetry,
  type QualityOption,
  type StreamLineGroup,
} from "../types";
import { pickQualityForLine, resolveActiveLine } from "../utils/quality";

type MiniMenu = "line" | "quality" | "engine" | "aspect" | "danmaku" | null;

const title = ref("流帧直播 · Velo Live");
const streamer = ref("");
const fpsBadge = ref("");
const pinned = ref(true);
const lockAspect = ref(true);

const paused = ref(false);
const muted = ref(false);
const volume = ref(100);
const dmEnabled = ref(true);
const dmSize = ref(34);
const dmOpacity = ref(0.47);
const dmArea = ref(0.27);
const dmBold = ref(true);
const dmOutline = ref(1.0);

const streamLines = ref<StreamLineGroup[]>([]);
const currentPlatform = ref<PlatformType>("huya");
const reloading = ref(false);
const selectedQuality = ref("best");
const selectedEngine = ref<EngineType>("drba");
const vsrStack = ref(false);
const selectedAspect = ref<AspectMode>("auto");
const engineAvail = ref<EngineAvailability[]>([]);
const activeMenu = ref<MiniMenu>(null);

let fullCfg: AppConfig | null = null;
let dmDebounce: number | null = null;

const activeLine = computed(() =>
  resolveActiveLine(streamLines.value, selectedQuality.value)
);
const activeLineQualities = computed(() => activeLine.value?.qualities || []);
const activeQualityShort = computed(() => {
  const found = activeLineQualities.value.find((q) => q.code === selectedQuality.value);
  if (!found) return "画质";
  return found.label.replace(/（自动最优.*?）/, "").trim() || found.label;
});
const supportsRtxVsr = computed(() =>
  Boolean(engineAvail.value.find((a) => a.id === "vsr")?.available || vsrStack.value)
);
const isInterpSelected = computed(() =>
  ["drba", "drba_lite", "rife", "mvt", "svp"].includes(selectedEngine.value)
);
const isHeavyVsrCombo = computed(
  () => vsrStack.value && (selectedEngine.value === "drba" || selectedEngine.value === "rife")
);
const vsrStackHint = computed(() => {
  if (!isInterpSelected.value) return "仅补帧模式生效";
  if (selectedEngine.value === "mvt") return "CPU 补帧 + GPU 超分，最稳组合";
  if (selectedEngine.value === "drba_lite") return "均衡流畅 · 推荐驱动「质量：低/中」";
  if (selectedEngine.value === "drba" || selectedEngine.value === "rife") {
    return "高负载易卡顿 · 建议改用 MVT 2× / DRBA 轻量";
  }
  return "补帧后叠加 RTX AI 超分";
});
const activeEngineShort = computed(() => {
  const base = ENGINE_OPTIONS.find((e) => e.id === selectedEngine.value)?.short || "DRBA 2×";
  if (isInterpSelected.value && vsrStack.value && supportsRtxVsr.value) {
    return `${base} + VSR`;
  }
  return base;
});
const visibleEngines = computed(() => {
  const byId = new Map(engineAvail.value.map((a) => [a.id, a]));
  return ENGINE_OPTIONS.filter((opt) => {
    const m = byId.get(opt.id);
    if (!m) return opt.id !== "svp";
    if (opt.id === "svp" && !m.available && selectedEngine.value !== "svp") return false;
    if (opt.id === "vsr" && !m.available && selectedEngine.value !== "vsr") return false;
    return true;
  }).map((opt) => {
    const m = byId.get(opt.id);
    return {
      ...opt,
      available: m ? m.available : true,
    };
  });
});
const activeAspectShort = computed(() => {
  const map: Record<AspectMode, string> = {
    auto: "自动",
    fill: "填充",
    stretch: "拉伸",
    "16:9": "16:9",
    "4:3": "4:3",
  };
  return map[selectedAspect.value] || "自动";
});

async function syncAll() {
  try {
    pinned.value = await tauriBridge.getMiniPinned();
    lockAspect.value = await tauriBridge.getMiniLockAspect();
    fullCfg = await api.getConfig();
    volume.value = Math.max(0, Math.min(100, fullCfg.visual.volume));
    muted.value = fullCfg.visual.muted;
    selectedAspect.value = fullCfg.visual.aspect_mode || "auto";
    dmEnabled.value = fullCfg.danmaku.enabled;
    dmSize.value = fullCfg.danmaku.font_size;
    dmOpacity.value = fullCfg.danmaku.opacity;
    dmArea.value = fullCfg.danmaku.area_ratio;
    dmBold.value = fullCfg.danmaku.bold;
    dmOutline.value = fullCfg.danmaku.outline;
    selectedEngine.value = fullCfg.engine.engine;
    vsrStack.value = Boolean(fullCfg.engine.vsr_stack);

    const st = await api.getPlayerStatus();
    if (st.platform) currentPlatform.value = st.platform;
    if (st.title) title.value = st.title;
    if (st.streamer) streamer.value = st.streamer;
    if (st.stream_lines?.length) streamLines.value = st.stream_lines;
    if (st.selected_quality) selectedQuality.value = st.selected_quality;
    if (st.engine?.engine) {
      selectedEngine.value = st.engine.engine;
      vsrStack.value = Boolean(st.engine.vsr_stack);
    }
    if (!engineAvail.value.length) {
      api.getDoctor().then((d) => {
        engineAvail.value = d.available_engines || [];
      }).catch(() => {});
    }
  } catch {
    // ignore
  }
}

onMounted(async () => {
  document.documentElement.classList.add("hud-mode");
  if (tauriBridge.isTauri()) {
    await listen("velo://mini-hud-collapsed", () => {
      activeMenu.value = null;
    });
    await listen<boolean>("velo://mini-pinned-changed", (ev) => {
      pinned.value = Boolean(ev.payload);
    });
    await listen<boolean>("velo://mini-lock-aspect-changed", (ev) => {
      lockAspect.value = Boolean(ev.payload);
    });
    await listen<boolean>("velo://mini-changed", (ev) => {
      if (ev.payload) {
        activeMenu.value = null;
        syncAll();
      }
    });
  }

  try {
    const info = await waitForBackend();
    await syncAll();
    const ws = new WebSocket(info.wsUrl);
    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(ev.data);
        if (msg.type === "player.telemetry") {
          const t = msg.data as PlayerTelemetry;
          paused.value = t.paused;
          muted.value = t.muted;
          volume.value = Math.max(0, Math.min(100, t.volume));
          if (t.platform) currentPlatform.value = t.platform as PlatformType;
          if (t.quality) selectedQuality.value = t.quality;
          if (t.engine) selectedEngine.value = t.engine as EngineType;
          fpsBadge.value = t.out_fps > 1 ? `${Math.round(t.out_fps)} fps` : "";
        } else if (msg.type === "player.state" && msg.data?.state === "playing") {
          syncAll();
        }
      } catch {
        // ignore
      }
    };
  } catch {
    // ignore
  }
});

function toggleMenu(menu: Exclude<MiniMenu, null>) {
  if (activeMenu.value === menu) {
    activeMenu.value = null;
    tauriBridge.setMiniHudMenuOpen(false);
  } else {
    activeMenu.value = menu;
    tauriBridge.setMiniHudMenuOpen(true);
  }
}

function closeMenu() {
  if (activeMenu.value !== null) {
    activeMenu.value = null;
    tauriBridge.setMiniHudMenuOpen(false);
  }
}

function pushDanmakuPatch(immediate = false) {
  const send = async () => {
    if (!fullCfg) fullCfg = await api.getConfig();
    fullCfg.danmaku.enabled = dmEnabled.value;
    fullCfg.danmaku.font_size = dmSize.value;
    fullCfg.danmaku.opacity = dmOpacity.value;
    fullCfg.danmaku.area_ratio = dmArea.value;
    fullCfg.danmaku.bold = dmBold.value;
    fullCfg.danmaku.outline = dmOutline.value;
    await api.patchDanmaku(fullCfg.danmaku);
  };
  if (dmDebounce) window.clearTimeout(dmDebounce);
  if (immediate) {
    send();
  } else {
    dmDebounce = window.setTimeout(send, 40);
  }
}

async function togglePin() {
  const next = !pinned.value;
  pinned.value = next;
  await tauriBridge.setMiniPinned(next);
  try {
    if (!fullCfg) fullCfg = await api.getConfig();
    fullCfg.mini_always_on_top = next;
    await api.saveConfig(fullCfg);
    await tauriBridge.dispatchPlayerAction("sync_config");
  } catch {
    // ignore
  }
}

async function toggleLockAspect() {
  const next = !lockAspect.value;
  lockAspect.value = next;
  await tauriBridge.setMiniLockAspect(next);
  try {
    if (!fullCfg) fullCfg = await api.getConfig();
    fullCfg.mini_lock_aspect = next;
    await api.saveConfig(fullCfg);
    await tauriBridge.dispatchPlayerAction("sync_config");
  } catch {
    // ignore
  }
}

async function restoreMainWindow() {
  closeMenu();
  await tauriBridge.setMiniMode(false, pinned.value, lockAspect.value);
}

async function enterFullscreenFromMini() {
  closeMenu();
  await tauriBridge.setFullscreen(true);
}

async function closeMiniWindow() {
  closeMenu();
  await tauriBridge.dispatchPlayerAction("stop_and_home");
}

function startDrag(e: MouseEvent) {
  if (e.button !== 0) return;
  closeMenu();
  tauriBridge.startMiniDrag();
}

function startResize(dir: string, e: MouseEvent) {
  if (e.button !== 0) return;
  closeMenu();
  tauriBridge.startMiniResize(dir);
}

async function togglePause() {
  paused.value = !paused.value;
  await api.patchVisual({ paused: paused.value });
}

async function reloadStream() {
  if (reloading.value) return;
  reloading.value = true;
  closeMenu();
  await tauriBridge.dispatchPlayerAction("reload_stream");
  window.setTimeout(() => {
    reloading.value = false;
  }, 900);
}

async function toggleMute() {
  muted.value = !muted.value;
  await api.patchVisual({ muted: muted.value });
}

async function onVol(e: Event) {
  volume.value = Math.max(0, Math.min(100, Number((e.target as HTMLInputElement).value)));
  muted.value = volume.value === 0;
  await api.patchVisual({ volume: volume.value, muted: muted.value });
}

async function chooseLine(line: StreamLineGroup) {
  closeMenu();
  if (!fullCfg) fullCfg = await api.getConfig();
  const nextCode = pickQualityForLine(line, selectedQuality.value, streamLines.value);
  selectedQuality.value = nextCode;
  const res = await api.reloadEngine({ engine: fullCfg.engine, quality: nextCode });
  if (res.stream_lines?.length) streamLines.value = res.stream_lines;
  await tauriBridge.dispatchPlayerAction("sync_player");
}

async function chooseQuality(opt: QualityOption) {
  closeMenu();
  if (opt.requires_auth) {
    const plat: PlatformType = opt.code.startsWith("cdn:")
      ? "douyu"
      : opt.code.startsWith("line:")
        ? "bilibili"
        : currentPlatform.value;
    await tauriBridge.showAuthDialog(plat, opt.code, opt.label);
    return;
  }
  if (!fullCfg) fullCfg = await api.getConfig();
  selectedQuality.value = opt.code;
  const res = await api.reloadEngine({ engine: fullCfg.engine, quality: opt.code });
  if (res.stream_lines?.length) streamLines.value = res.stream_lines;
  await tauriBridge.dispatchPlayerAction("sync_player");
}

async function chooseEngine(eng: EngineType) {
  closeMenu();
  if (!fullCfg) fullCfg = await api.getConfig();
  selectedEngine.value = eng;
  fullCfg.engine.engine = eng;
  await api.reloadEngine({ engine: fullCfg.engine, quality: selectedQuality.value });
  await tauriBridge.dispatchPlayerAction("sync_player");
}

async function toggleVsrStack() {
  if (!isInterpSelected.value) return;
  closeMenu();
  if (!fullCfg) fullCfg = await api.getConfig();
  const next = !vsrStack.value;
  vsrStack.value = next;
  fullCfg.engine.vsr_stack = next;
  await api.reloadEngine({ engine: fullCfg.engine, quality: selectedQuality.value });
  await tauriBridge.dispatchPlayerAction("sync_player");
}

async function chooseAspect(mode: AspectMode) {
  closeMenu();
  selectedAspect.value = mode;
  await api.patchVisual({ aspect_mode: mode });
  await tauriBridge.dispatchPlayerAction("sync_config");
}

function onContextMenu(e: MouseEvent) {
  const dpr = window.devicePixelRatio || 1;
  tauriBridge.showContextMenu(e.screenX * dpr, e.screenY * dpr);
}
</script>

<template>
  <div
    class="relative w-full h-full flex flex-col justify-between bg-transparent select-none overflow-hidden ring-1 ring-inset ring-white/15"
    style="color-scheme: only dark; color: #f4f0e8; accent-color: #e59a4b;"
    @contextmenu.prevent="onContextMenu"
  >
    <!-- 8 方向原生流畅缩放热区 -->
    <div class="absolute top-0 inset-x-3 h-[6px] z-40 cursor-ns-resize" @mousedown.prevent="startResize('n', $event)" />
    <div class="absolute bottom-0 inset-x-3 h-[6px] z-40 cursor-ns-resize" @mousedown.prevent="startResize('s', $event)" />
    <div class="absolute left-0 inset-y-3 w-[6px] z-40 cursor-ew-resize" @mousedown.prevent="startResize('w', $event)" />
    <div class="absolute right-0 inset-y-3 w-[6px] z-40 cursor-ew-resize" @mousedown.prevent="startResize('e', $event)" />
    <div class="absolute top-0 left-0 w-3.5 h-3.5 z-50 cursor-nwse-resize" @mousedown.prevent="startResize('nw', $event)" />
    <div class="absolute top-0 right-0 w-3.5 h-3.5 z-50 cursor-nesw-resize" @mousedown.prevent="startResize('ne', $event)" />
    <div class="absolute bottom-0 left-0 w-3.5 h-3.5 z-50 cursor-nesw-resize" @mousedown.prevent="startResize('sw', $event)" />
    <div class="absolute bottom-0 right-0 w-3.5 h-3.5 z-50 cursor-nwse-resize" @mousedown.prevent="startResize('se', $event)" />

    <!-- 顶部栏：紧贴小窗视频画面尺寸，按住空白可拖动小窗 -->
    <header
      class="relative z-20 h-9 shrink-0 bg-gradient-to-b from-black/80 via-black/45 to-transparent px-2.5 flex items-center justify-between gap-1.5 overflow-hidden cursor-move"
      @mousedown.self="startDrag"
    >
      <div class="flex items-center gap-1.5 min-w-0 pointer-events-none">
        <span class="w-1.5 h-1.5 rounded-full bg-emerald-400 shadow-[0_0_6px_rgba(52,211,153,0.85)] shrink-0" />
        <span class="text-[11px] font-medium text-white truncate drop-shadow">
          {{ streamer || title }}
        </span>
        <span
          v-if="fpsBadge"
          class="hidden min-[360px]:inline-flex px-1.5 py-[1px] rounded-full bg-black/50 border border-white/[0.08] text-[9.5px] font-mono-tech text-emerald-300 shrink-0"
        >
          {{ fpsBadge }}
        </span>
      </div>

      <div class="flex items-center gap-1 shrink-0">
        <button
          type="button"
          :aria-pressed="lockAspect"
          :title="lockAspect ? '纵横比已锁定（等比缩放无黑边 · 点击切换自由缩放）' : '自由缩放（点击锁定视频纵横比）'"
          class="velo-press h-6 px-1.5 rounded-md text-[10.5px] font-medium flex items-center gap-1 border transition-all cursor-pointer backdrop-blur-md"
          :class="
            lockAspect
              ? 'bg-[#e59a4b]/25 border-[#e59a4b]/55 text-[#f6d3a5] hover:bg-[#e59a4b]/35'
              : 'bg-black/48 border-white/[0.15] text-zinc-200 hover:bg-white/[0.15]'
          "
          @click.stop="toggleLockAspect"
        >
          <Ratio class="w-3 h-3 shrink-0" />
          <span class="hidden min-[420px]:inline">{{ lockAspect ? "锁比例" : "自由" }}</span>
        </button>

        <button
          type="button"
          :aria-pressed="pinned"
          :title="pinned ? '当前：固定在屏幕最前端（点击取消置顶）' : '当前：默认层级（点击固定在最前端）'"
          class="velo-press h-6 px-1.5 rounded-md text-[10.5px] font-medium flex items-center gap-1 transition-all cursor-pointer backdrop-blur-md"
          :class="
            pinned
              ? 'bg-[#e59a4b] hover:bg-[#eea85e] text-[#19130c] font-semibold shadow-[0_2px_10px_rgba(229,154,75,0.40)]'
              : 'bg-black/48 hover:bg-white/[0.15] text-zinc-200 border border-white/[0.15]'
          "
          @click.stop="togglePin"
        >
          <Pin v-if="pinned" class="w-3 h-3 shrink-0" />
          <PinOff v-else class="w-3 h-3 shrink-0" />
          <span class="hidden min-[380px]:inline">{{ pinned ? "已置顶" : "置顶" }}</span>
        </button>

        <button
          type="button"
          title="关闭小窗（停止播放并返回首页）"
          class="velo-press w-6 h-6 rounded-md bg-black/48 hover:bg-red-500 border border-white/[0.12] hover:border-transparent text-zinc-200 hover:text-white flex items-center justify-center transition-all cursor-pointer backdrop-blur-md"
          @click.stop="closeMiniWindow"
        >
          <X class="w-3 h-3" />
        </button>
      </div>
    </header>

    <!-- 中间区域：精致紧凑胶囊「恢复窗口 + 恢复全屏」 -->
    <div
      class="relative z-20 flex-1 min-h-0 flex items-center justify-center px-2.5 cursor-move"
      @mousedown.self="startDrag"
      @click.self="closeMenu"
    >
      <div
        v-if="!activeMenu"
        class="popover-enter flex items-center gap-1 p-1 rounded-xl bg-[#161411]/86 backdrop-blur-xl border border-[#f4f0e8]/[0.14] shadow-[0_10px_28px_rgba(0,0,0,0.52)] cursor-default"
      >
        <button
          type="button"
          title="退出小窗并恢复主窗口"
          class="velo-press h-7 px-2.5 rounded-lg bg-white/[0.1] hover:bg-white/[0.18] text-white text-[11.5px] font-medium flex items-center gap-1 transition-all cursor-pointer whitespace-nowrap"
          @click.stop="restoreMainWindow"
        >
          <MonitorUp class="w-3 h-3 shrink-0" />
          <span>恢复窗口</span>
        </button>
        <button
          type="button"
          title="直接恢复软件全屏播放"
          class="velo-press h-7 px-2.5 rounded-lg bg-[#e59a4b] hover:bg-[#eea85e] text-[#19130c] text-[11.5px] font-semibold flex items-center gap-1 shadow-[0_4px_12px_rgba(229,154,75,0.35)] transition-all cursor-pointer whitespace-nowrap"
          @click.stop="enterFullscreenFromMini"
        >
          <Maximize2 class="w-3 h-3 shrink-0" />
          <span>恢复全屏</span>
        </button>
      </div>

      <!-- 弹出菜单区 -->
      <div
        v-else
        class="popover-enter self-end mb-1 w-full max-w-[304px] max-h-full overflow-y-auto rounded-2xl bg-[#161411]/95 backdrop-blur-xl border border-[#f4f0e8]/[0.12] shadow-2xl p-2 text-[11.5px] cursor-default"
      >
        <template v-if="activeMenu === 'line'">
          <div class="px-2 py-1 text-[10.5px] text-zinc-400">切换官方线路</div>
          <button
            v-for="line in streamLines"
            :key="line.id"
            type="button"
            class="w-full px-2.5 py-1.5 rounded-lg flex items-center justify-between text-left transition-colors cursor-pointer"
            :class="
              activeLine?.id === line.id
                ? 'bg-[#e59a4b]/22 text-[#f4f0e8] font-medium'
                : 'text-zinc-300 hover:bg-white/[0.07]'
            "
            @click="chooseLine(line)"
          >
            <span>{{ line.name }}</span>
            <Check v-if="activeLine?.id === line.id" class="w-3.5 h-3.5 text-[#e59a4b]" />
          </button>
        </template>

        <template v-else-if="activeMenu === 'quality'">
          <div class="px-2 py-1 text-[10.5px] text-zinc-400">
            {{ activeLine?.name || "当前线路" }} · 清晰度
          </div>
          <button
            v-for="opt in activeLineQualities"
            :key="opt.code"
            type="button"
            class="w-full px-2.5 py-1.5 rounded-lg flex items-center justify-between text-left transition-colors cursor-pointer"
            :class="
              selectedQuality === opt.code
                ? 'bg-[#e59a4b]/22 text-[#f4f0e8] font-medium'
                : 'text-zinc-300 hover:bg-white/[0.07]'
            "
            @click="chooseQuality(opt)"
          >
            <span class="truncate">{{ opt.label }}</span>
            <Check v-if="selectedQuality === opt.code" class="w-3.5 h-3.5 text-[#e59a4b] shrink-0 ml-1" />
            <Lock v-else-if="opt.requires_auth" class="w-3 h-3 text-amber-400 shrink-0 ml-1" />
          </button>
        </template>

        <template v-else-if="activeMenu === 'engine'">
          <div class="px-2 py-0.5 text-[10px] text-zinc-400">补帧 / 超分模式</div>
          <button
            v-for="opt in visibleEngines"
            :key="opt.id"
            type="button"
            :disabled="!opt.available"
            class="w-full px-2.5 py-1 rounded-lg flex items-center justify-between text-left transition-colors"
            :class="
              !opt.available
                ? 'text-zinc-500 opacity-45 cursor-not-allowed'
                : selectedEngine === opt.id
                  ? 'bg-[#e59a4b]/22 text-[#f4f0e8] font-medium cursor-pointer'
                  : 'text-zinc-300 hover:bg-white/[0.07] cursor-pointer'
            "
            @click="opt.available && chooseEngine(opt.id)"
          >
            <span>{{ opt.name }}</span>
            <Check v-if="selectedEngine === opt.id" class="w-3.5 h-3.5 text-[#e59a4b]" />
          </button>

          <!-- RTX 专属：小窗补帧叠加 RTX VSR 超分开关 -->
          <div
            v-if="supportsRtxVsr"
            class="mt-1 pt-1.5 px-2 pb-0.5 border-t border-white/[0.08] flex items-center justify-between gap-2"
            :class="!isInterpSelected ? 'opacity-50' : ''"
          >
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-1.5">
                <span class="font-medium text-[11px] text-[#f4f0e8] truncate">
                  叠加 RTX VSR 超分
                </span>
                <span
                  v-if="vsrStack && isInterpSelected"
                  class="text-[9px] font-medium px-1.5 py-[0.5px] rounded-full bg-emerald-500/20 text-emerald-300 shrink-0"
                >
                  已叠加
                </span>
                <span
                  v-else
                  class="text-[9px] font-medium px-1.5 py-[0.5px] rounded-full bg-white/[0.08] text-zinc-400 shrink-0"
                >
                  可选
                </span>
              </div>
              <div
                class="text-[9.5px] mt-0.5 leading-snug truncate"
                :class="isHeavyVsrCombo ? 'text-amber-300 font-medium' : 'text-zinc-400'"
              >
                {{ vsrStackHint }}
              </div>
            </div>
            <button
              type="button"
              role="switch"
              :disabled="!isInterpSelected"
              :aria-checked="vsrStack && isInterpSelected"
              aria-label="叠加 RTX VSR 超分"
              class="velo-switch velo-switch-hud shrink-0"
              @click.stop="toggleVsrStack"
            />
          </div>
        </template>

        <template v-else-if="activeMenu === 'aspect'">
          <div class="px-2 py-1 text-[10.5px] text-zinc-400">画面比例与填充</div>
          <button
            v-for="opt in ASPECT_OPTIONS"
            :key="opt.id"
            type="button"
            class="w-full px-2.5 py-1.5 rounded-lg flex items-center justify-between text-left transition-colors cursor-pointer"
            :class="
              selectedAspect === opt.id
                ? 'bg-[#e59a4b]/22 text-[#f4f0e8] font-medium'
                : 'text-zinc-300 hover:bg-white/[0.07]'
            "
            @click="chooseAspect(opt.id)"
          >
            <span>{{ opt.label }}</span>
            <Check v-if="selectedAspect === opt.id" class="w-3.5 h-3.5 text-[#e59a4b]" />
          </button>
        </template>

        <div v-else-if="activeMenu === 'danmaku'" class="p-1.5 space-y-2.5">
          <div class="flex items-center justify-between pb-1.5 border-b border-white/[0.08]">
            <span class="font-medium text-zinc-100">弹幕设置</span>
            <button
              type="button"
              role="switch"
              :aria-checked="dmEnabled"
              aria-label="显示弹幕"
              class="velo-switch velo-switch-hud"
              @click="
                dmEnabled = !dmEnabled;
                pushDanmakuPatch(true);
              "
            />
          </div>

          <div>
            <div class="flex justify-between mb-0.5 text-[11px] text-zinc-400">
              <span>字号</span>
              <span class="font-mono-tech text-zinc-100">{{ dmSize }} px</span>
            </div>
            <input
              type="range"
              min="20"
              max="56"
              step="1"
              :value="dmSize"
              class="hud-slider w-full h-1"
              @input="
                dmSize = Number(($event.target as HTMLInputElement).value);
                pushDanmakuPatch(false);
              "
            />
          </div>

          <div>
            <div class="flex justify-between mb-0.5 text-[11px] text-zinc-400">
              <span>透明度</span>
              <span class="font-mono-tech text-zinc-100">{{ Math.round(dmOpacity * 100) }}%</span>
            </div>
            <input
              type="range"
              min="15"
              max="100"
              step="1"
              :value="Math.round(dmOpacity * 100)"
              class="hud-slider w-full h-1"
              @input="
                dmOpacity = Number(($event.target as HTMLInputElement).value) / 100;
                pushDanmakuPatch(false);
              "
            />
          </div>

          <div>
            <div class="flex justify-between mb-0.5 text-[11px] text-zinc-400">
              <span>屏幕占比</span>
              <span class="font-mono-tech text-zinc-100">{{ Math.round(dmArea * 100) }}%</span>
            </div>
            <input
              type="range"
              min="15"
              max="85"
              step="1"
              :value="Math.round(dmArea * 100)"
              class="hud-slider w-full h-1"
              @input="
                dmArea = Number(($event.target as HTMLInputElement).value) / 100;
                pushDanmakuPatch(false);
              "
            />
          </div>

          <div class="flex items-center justify-between pt-1.5 border-t border-white/[0.08] gap-2">
            <div class="flex items-center gap-2 shrink-0">
              <span class="text-[11px] text-zinc-300">粗体</span>
              <button
                type="button"
                role="switch"
                :aria-checked="dmBold"
                aria-label="弹幕粗体"
                class="velo-switch velo-switch-hud"
                @click="
                  dmBold = !dmBold;
                  pushDanmakuPatch(true);
                "
              />
            </div>
            <div class="flex items-center gap-1.5 flex-1 justify-end">
              <span class="text-[11px] text-zinc-400 shrink-0">描边</span>
              <input
                type="range"
                min="0"
                max="2.5"
                step="0.1"
                :value="dmOutline"
                class="hud-slider w-14 h-1"
                @input="
                  dmOutline = Number(($event.target as HTMLInputElement).value);
                  pushDanmakuPatch(false);
                "
              />
              <span class="font-mono-tech text-[10.5px] text-zinc-300 w-5 text-right">{{ dmOutline.toFixed(1) }}</span>
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- 底部控制栏：自适应小窗宽度，彻底杜绝按钮溢出或贴边裁切 -->
    <footer
      class="relative z-20 h-9 shrink-0 bg-gradient-to-t from-black/86 via-black/52 to-transparent px-2 flex items-center justify-between gap-1 overflow-hidden"
    >
      <div class="flex items-center gap-0.5 shrink-0">
        <button
          type="button"
          :title="paused ? '继续 (空格)' : '暂停 (空格)'"
          class="velo-press w-6 h-6 rounded-md bg-white/[0.12] hover:bg-white/[0.22] text-white flex items-center justify-center transition-all cursor-pointer"
          @click="togglePause"
        >
          <Play v-if="paused" class="w-3 h-3 fill-current ml-0.5" />
          <Pause v-else class="w-3 h-3 fill-current" />
        </button>

        <button
          type="button"
          title="刷新重连直播流"
          aria-label="刷新直播流"
          class="velo-press w-6 h-6 rounded-md hover:bg-white/[0.14] text-zinc-200 hover:text-white flex items-center justify-center transition-all cursor-pointer"
          @click="reloadStream"
        >
          <RotateCw class="w-3 h-3" :class="reloading ? 'animate-spin' : ''" />
        </button>

        <button
          type="button"
          :title="muted ? '取消静音 (M)' : '静音 (M)'"
          class="velo-press w-6 h-6 rounded-md hover:bg-white/[0.14] text-zinc-200 flex items-center justify-center transition-all cursor-pointer"
          @click="toggleMute"
        >
          <VolumeX v-if="muted || volume === 0" class="w-3 h-3 text-zinc-400" />
          <Volume2 v-else class="w-3 h-3" />
        </button>

        <input
          type="range"
          min="0"
          max="100"
          :value="muted ? 0 : volume"
          class="hud-slider w-12 h-1 ml-0.5 hidden min-[590px]:block"
          aria-label="小窗音量"
          @input="onVol"
        />
      </div>

      <div class="flex items-center gap-1 min-w-0 overflow-hidden">
        <button
          v-if="streamLines.length"
          type="button"
          class="velo-press h-6 px-1.5 rounded-md border text-[10px] hidden min-[440px]:flex items-center gap-0.5 transition-all cursor-pointer shrink-0 backdrop-blur-sm whitespace-nowrap"
          :class="
            activeMenu === 'line'
              ? 'bg-white/[0.2] border-white/30 text-white'
              : 'bg-black/45 border-white/[0.14] text-zinc-200 hover:bg-white/[0.15]'
          "
          @click="toggleMenu('line')"
        >
          <span>{{ activeLine?.name || "线路" }}</span>
          <ChevronUp class="w-2.5 h-2.5 opacity-70" />
        </button>

        <button
          v-if="activeLineQualities.length"
          type="button"
          class="velo-press h-6 px-1.5 rounded-md border text-[10px] flex items-center gap-0.5 transition-all cursor-pointer max-w-[74px] backdrop-blur-sm min-w-0"
          :class="
            activeMenu === 'quality'
              ? 'bg-white/[0.2] border-white/30 text-white'
              : 'bg-black/45 border-white/[0.14] text-zinc-100 hover:bg-white/[0.15]'
          "
          @click="toggleMenu('quality')"
        >
          <span class="truncate">{{ activeQualityShort }}</span>
          <ChevronUp class="w-2.5 h-2.5 opacity-70 shrink-0" />
        </button>

        <button
          type="button"
          class="velo-press h-6 px-1.5 rounded-md border text-[10px] hidden min-[370px]:flex items-center gap-0.5 transition-all cursor-pointer shrink-0 backdrop-blur-sm whitespace-nowrap"
          :class="
            activeMenu === 'engine'
              ? 'bg-white/[0.2] border-white/30 text-white'
              : 'bg-black/45 border-white/[0.14] text-zinc-100 hover:bg-white/[0.15]'
          "
          @click="toggleMenu('engine')"
        >
          <span>{{ activeEngineShort }}</span>
          <ChevronUp class="w-2.5 h-2.5 opacity-70" />
        </button>

        <button
          type="button"
          title="切换画面比例（自动 / 填充 / 拉伸 / 16:9 / 4:3）"
          class="velo-press h-6 px-1.5 rounded-md border text-[10px] hidden min-[500px]:flex items-center gap-0.5 transition-all cursor-pointer shrink-0 backdrop-blur-sm whitespace-nowrap"
          :class="
            activeMenu === 'aspect'
              ? 'bg-white/[0.2] border-white/30 text-white'
              : 'bg-black/45 border-white/[0.14] text-zinc-100 hover:bg-white/[0.15]'
          "
          @click="toggleMenu('aspect')"
        >
          <span>{{ activeAspectShort }}</span>
          <ChevronUp class="w-2.5 h-2.5 opacity-70" />
        </button>

        <button
          type="button"
          title="调整弹幕开关与样式"
          class="velo-press h-6 px-1.5 rounded-md text-[10px] font-medium flex items-center gap-1 transition-all cursor-pointer shrink-0 whitespace-nowrap"
          :class="
            activeMenu === 'danmaku' || dmEnabled
              ? 'bg-[#e59a4b] hover:bg-[#eea85e] text-[#19130c] font-semibold shadow-[0_2px_8px_rgba(229,154,75,0.35)]'
              : 'bg-black/45 border border-white/[0.14] text-zinc-300 hover:bg-white/[0.15]'
          "
          @click="toggleMenu('danmaku')"
        >
          <MessageSquareText class="w-3 h-3 shrink-0" />
          <span>弹幕</span>
        </button>
      </div>
    </footer>
  </div>
</template>
