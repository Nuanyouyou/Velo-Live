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
  Minimize2,
  Maximize2,
  PictureInPicture2,
  TvMinimal,
  ChevronUp,
  Check,
  HelpCircle,
  Lock,
  Sparkles,
  X,
} from "lucide-vue-next";
import { api, tauriBridge, waitForBackend } from "../api/client";
import { initThemeSync } from "../composables/useTheme";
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

type HudMenu = "line" | "quality" | "engine" | "aspect" | "danmaku" | null;

const hudRootRef = ref<HTMLElement | null>(null);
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
const gpuSummary = ref("");
const activeMenu = ref<HudMenu>(null);
const engineGuideHovered = ref(false);
const engineGuidePinned = ref(false);
const hoveredEngineId = ref<EngineType | null>(null);
const inWindowFs = ref(false);
const popoverLeftPx = ref(0);
const popoverWidthPx = ref(220);
let guideLeaveTimer: number | null = null;

const showEngineGuide = computed(
  () => activeMenu.value === "engine" && (engineGuideHovered.value || engineGuidePinned.value)
);

const guideLeftPx = computed(() => {
  const rootW = hudRootRef.value?.clientWidth || 1200;
  const guideW = 342;
  const rightCandidate = popoverLeftPx.value + popoverWidthPx.value + 8;
  if (rightCandidate + guideW <= rootW - 8) {
    return rightCandidate;
  }
  return Math.max(8, popoverLeftPx.value - guideW - 8);
});

function openGuideOnHover() {
  if (guideLeaveTimer) {
    window.clearTimeout(guideLeaveTimer);
    guideLeaveTimer = null;
  }
  engineGuideHovered.value = true;
}

function scheduleGuideClose() {
  if (engineGuidePinned.value) return;
  if (guideLeaveTimer) window.clearTimeout(guideLeaveTimer);
  guideLeaveTimer = window.setTimeout(() => {
    engineGuideHovered.value = false;
  }, 260);
}

function toggleGuidePin() {
  if (guideLeaveTimer) {
    window.clearTimeout(guideLeaveTimer);
    guideLeaveTimer = null;
  }
  engineGuidePinned.value = !engineGuidePinned.value;
  if (!engineGuidePinned.value) {
    engineGuideHovered.value = false;
  }
}

let fullCfg: AppConfig | null = null;
let dmDebounce: number | null = null;

const activeLine = computed(() =>
  resolveActiveLine(streamLines.value, selectedQuality.value)
);
const activeLineQualities = computed(() => activeLine.value?.qualities || []);
const activeQualityLabel = computed(() => {
  const found = activeLineQualities.value.find((q) => q.code === selectedQuality.value);
  return found ? found.label : "蓝光原画";
});
const supportsRtxVsr = computed(() =>
  Boolean(engineAvail.value.find((a) => a.id === "vsr")?.available || vsrStack.value)
);
const isInterpSelected = computed(() =>
  ["drba", "drba_lite", "rife", "mvt", "svp"].includes(selectedEngine.value)
);
const vsrStackHint = computed(() => {
  if (!isInterpSelected.value) return "仅在补帧模式下生效（需 NVIDIA App 开启超分辨率）";
  if (selectedEngine.value === "mvt") return "CPU 补帧 + GPU 超分零冲突，最稳组合";
  if (selectedEngine.value === "drba_lite") return "均衡流畅 · 推荐搭配驱动「质量：低/中」";
  if (selectedEngine.value === "drba" || selectedEngine.value === "rife") {
    return "高负载易卡顿 · 建议改用 MVT 2× / DRBA 轻量";
  }
  return "补帧后叠加 RTX AI 超分（需 NVIDIA App 开启超分辨率）";
});
const isHeavyVsrCombo = computed(
  () => vsrStack.value && (selectedEngine.value === "drba" || selectedEngine.value === "rife")
);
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
      recommended: m ? m.recommended : false,
      backend_label: m ? m.backend_label : "",
      reason: m ? m.reason : "",
    };
  });
});
const activeAspectShort = computed(() => {
  return ASPECT_OPTIONS.find((a) => a.id === selectedAspect.value)?.short || "自动比例";
});

function getMenuWidth(menu: Exclude<HudMenu, null>): number {
  if (menu === "line") return 180;
  if (menu === "quality") return 292;
  if (menu === "engine") return 316;
  if (menu === "aspect") return 226;
  return 296;
}

async function syncStatus() {
  try {
    fullCfg = await api.getConfig();
    volume.value = Math.max(0, Math.min(100, fullCfg.visual.volume));
    muted.value = fullCfg.visual.muted;
    dmEnabled.value = fullCfg.danmaku.enabled;
    dmSize.value = fullCfg.danmaku.font_size;
    dmOpacity.value = fullCfg.danmaku.opacity;
    dmArea.value = fullCfg.danmaku.area_ratio;
    dmBold.value = fullCfg.danmaku.bold;
    dmOutline.value = fullCfg.danmaku.outline;
    selectedEngine.value = fullCfg.engine.engine;
    vsrStack.value = Boolean(fullCfg.engine.vsr_stack);
    selectedAspect.value = fullCfg.visual.aspect_mode || "auto";

    const st = await api.getPlayerStatus();
    if (st.platform) currentPlatform.value = st.platform;
    if (st.stream_lines?.length) streamLines.value = st.stream_lines;
    if (st.selected_quality) selectedQuality.value = st.selected_quality;
    if (st.engine?.engine) {
      selectedEngine.value = st.engine.engine;
      vsrStack.value = Boolean(st.engine.vsr_stack);
    }
    if (!engineAvail.value.length) {
      api.getDoctor().then((d) => {
        engineAvail.value = d.available_engines || [];
        gpuSummary.value = [
          d.gpu_name,
          d.display_hz ? `${d.display_hz}Hz` : "",
        ].filter(Boolean).join(" · ");
      }).catch(() => {});
    }
  } catch {
    // ignore
  }
}

onMounted(async () => {
  document.documentElement.classList.add("hud-mode");
  initThemeSync();
  if (tauriBridge.isTauri()) {
    try {
      inWindowFs.value = await tauriBridge.getWindowFullscreen();
      await listen("liveflow://hud-collapsed", () => {
        activeMenu.value = null;
      });
      await listen<boolean>("velo://window-fs-changed", (ev) => {
        inWindowFs.value = Boolean(ev.payload);
      });
      await listen<boolean>("liveflow://fullscreen-changed", (ev) => {
        if (ev.payload) inWindowFs.value = false;
      });
    } catch {
      // ignore
    }
  }
  try {
    const info = await waitForBackend();
    await syncStatus();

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
        } else if (msg.type === "player.state" && msg.data?.state === "playing") {
          syncStatus();
        }
      } catch {
        // ignore
      }
    };
  } catch {
    // ignore
  }
});

function toggleMenu(menu: Exclude<HudMenu, null>, ev: MouseEvent) {
  if (activeMenu.value === menu) {
    activeMenu.value = null;
    tauriBridge.setHudExpanded(false);
    return;
  }
  const btn = ev.currentTarget as HTMLElement | null;
  const root = hudRootRef.value;
  const panelW = getMenuWidth(menu);
  popoverWidthPx.value = panelW;

  if (btn && root) {
    const btnRect = btn.getBoundingClientRect();
    const rootRect = root.getBoundingClientRect();
    const btnCenterX = btnRect.left - rootRect.left + btnRect.width / 2;
    const minLeft = 8;
    const maxLeft = Math.max(minLeft, rootRect.width - panelW - 8);
    popoverLeftPx.value = Math.round(Math.max(minLeft, Math.min(maxLeft, btnCenterX - panelW / 2)));
  }

  activeMenu.value = menu;
  tauriBridge.setHudExpanded(true);
}

function closeMenu() {
  engineGuideHovered.value = false;
  engineGuidePinned.value = false;
  hoveredEngineId.value = null;
  if (activeMenu.value !== null) {
    activeMenu.value = null;
    tauriBridge.setHudExpanded(false);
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

async function enterMiniFromFullscreen() {
  closeMenu();
  const pinned = fullCfg?.mini_always_on_top ?? true;
  const lockAspect = fullCfg?.mini_lock_aspect ?? true;
  await tauriBridge.setMiniMode(true, pinned, lockAspect);
}

async function exitCurrentFullscreen() {
  closeMenu();
  if (inWindowFs.value) {
    await tauriBridge.setWindowFullscreen(false);
  } else {
    await tauriBridge.setFullscreen(false);
  }
}

async function enterOsFullscreen() {
  closeMenu();
  await tauriBridge.setFullscreen(true);
}

async function enterWindowFullscreen() {
  closeMenu();
  await tauriBridge.setWindowFullscreen(true);
}
</script>

<template>
  <div
    ref="hudRootRef"
    class="relative w-full h-full flex flex-col justify-end p-1.5 bg-transparent select-none text-[var(--text-primary)]"
    @click.self="closeMenu"
  >
    <!-- 精准锚定在被点击按钮正上方的磨砂弹层（补帧/线路/画面比例全量展示无滚动条） -->
    <div
      v-if="activeMenu"
      :key="activeMenu"
      class="popover-enter absolute bottom-[66px] rounded-2xl bg-[var(--menu-bg)] backdrop-blur-xl text-xs text-[var(--text-primary)] z-30"
      :class="
        activeMenu === 'engine' ||
        activeMenu === 'aspect' ||
        (activeMenu === 'line' && streamLines.length <= 12)
          ? 'overflow-visible'
          : 'max-h-[462px] overflow-y-auto'
      "
      :style="{
        left: `${popoverLeftPx}px`,
        width: `${popoverWidthPx}px`,
        boxShadow: 'var(--menu-shadow)',
      }"
    >
      <div v-if="activeMenu === 'line'" class="p-1.5 space-y-0.5">
        <div class="px-2.5 py-1 text-[11px] text-[var(--text-muted)]">选择直播线路</div>
        <button
          v-for="line in streamLines"
          :key="line.id"
          type="button"
          class="w-full px-2.5 py-1.5 rounded-lg flex items-center justify-between text-left transition-colors cursor-pointer"
          :class="
            activeLine?.id === line.id
              ? 'bg-[var(--accent-soft)] text-[var(--accent)] font-medium'
              : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
          "
          @click="chooseLine(line)"
        >
          <span>{{ line.name }}</span>
          <Check v-if="activeLine?.id === line.id" class="w-3.5 h-3.5 text-[var(--accent)]" />
        </button>
      </div>

      <div v-else-if="activeMenu === 'quality'" class="p-1.5 space-y-0.5">
        <div class="px-2.5 py-1 text-[11px] text-[var(--text-muted)]">
          {{ activeLine?.name || "当前线路" }} · 清晰度
        </div>
        <button
          v-for="opt in activeLineQualities"
          :key="opt.code"
          type="button"
          class="w-full px-2.5 py-1.5 rounded-lg flex items-center justify-between text-left transition-colors cursor-pointer"
          :class="
            selectedQuality === opt.code
              ? 'bg-[var(--accent-soft)] text-[var(--accent)] font-medium'
              : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
          "
          @click="chooseQuality(opt)"
        >
          <span class="truncate">{{ opt.label }}</span>
          <Check v-if="selectedQuality === opt.code" class="w-3.5 h-3.5 text-[var(--accent)] shrink-0 ml-2" />
          <Lock v-else-if="opt.requires_auth" class="w-3 h-3 text-amber-500 shrink-0 ml-2" />
        </button>
      </div>

      <div v-else-if="activeMenu === 'engine'" class="p-1.5 space-y-0.5">
        <div class="px-2.5 py-1 flex items-center justify-between gap-2 text-[11px] text-[var(--text-muted)]">
          <span>补帧 / 超分模式</span>
          <button
            type="button"
            title="悬停或点击查看各模式详细选型说明"
            class="px-1.5 py-0.5 rounded-md border flex items-center gap-1 text-[10px] transition-colors cursor-pointer"
            :class="
              showEngineGuide
                ? 'bg-[var(--accent-soft)] border-[var(--accent)]/40 text-[var(--accent)] font-medium'
                : 'bg-[var(--bg-surface-alt)] border-[var(--border-subtle)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
            "
            @mouseenter="openGuideOnHover"
            @mouseleave="scheduleGuideClose"
            @click.stop="toggleGuidePin"
          >
            <HelpCircle class="w-3 h-3 shrink-0" />
            <span>模式说明</span>
          </button>
        </div>
        <button
          v-for="opt in visibleEngines"
          :key="opt.id"
          type="button"
          :disabled="!opt.available"
          class="w-full px-2.5 py-1.5 rounded-lg flex items-start justify-between text-left transition-colors gap-2"
          :class="
            !opt.available
              ? 'text-[var(--text-muted)] opacity-45 cursor-not-allowed'
              : selectedEngine === opt.id
                ? 'bg-[var(--accent-soft)] text-[var(--accent)] cursor-pointer'
                : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer'
          "
          @mouseenter="hoveredEngineId = opt.id"
          @mouseleave="hoveredEngineId = null"
          @click="opt.available && chooseEngine(opt.id)"
        >
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-1.5 flex-wrap">
              <span class="font-medium truncate">{{ opt.name }}</span>
              <span
                v-if="opt.recommended"
                class="text-[9.5px] font-medium px-1.5 py-[1px] rounded-full bg-amber-500/15 text-amber-500 shrink-0"
              >
                推荐
              </span>
              <span v-if="opt.backend_label" class="text-[9.5px] font-mono-tech opacity-65 shrink-0">
                {{ opt.backend_label }}
              </span>
            </div>
            <div class="text-[10.5px] text-[var(--text-muted)] mt-0.5 leading-snug truncate">
              {{ opt.summary }}
            </div>
          </div>
          <Check v-if="selectedEngine === opt.id" class="w-3.5 h-3.5 text-[var(--accent)] shrink-0 mt-0.5" />
        </button>

        <!-- RTX 专属：补帧叠加 RTX VSR 超分开关 -->
        <div
          v-if="supportsRtxVsr"
          class="mt-1 pt-1.5 px-2.5 pb-1 border-t border-[var(--border-subtle)] flex items-center justify-between gap-2.5"
          :class="!isInterpSelected ? 'opacity-50' : ''"
        >
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-1.5">
              <span class="font-medium text-[11.5px] text-[var(--text-primary)] truncate">
                叠加 RTX VSR 超分
              </span>
              <span
                v-if="vsrStack && isInterpSelected"
                class="text-[9px] font-medium px-1.5 py-[1px] rounded-full bg-emerald-500/15 text-emerald-500 shrink-0"
              >
                已叠加
              </span>
              <span
                v-else
                class="text-[9px] font-medium px-1.5 py-[1px] rounded-full bg-[var(--bg-surface-alt)] text-[var(--text-muted)] shrink-0"
              >
                可选
              </span>
            </div>
            <div
              class="text-[10px] mt-0.5 leading-snug truncate"
              :class="isHeavyVsrCombo ? 'text-amber-500 font-medium' : 'text-[var(--text-muted)]'"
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
            class="velo-switch shrink-0"
            @click.stop="toggleVsrStack"
          />
        </div>
      </div>

      <div v-else-if="activeMenu === 'aspect'" class="p-1.5 space-y-0.5">
        <div class="px-2.5 py-1 text-[11px] text-[var(--text-muted)]">画面比例与填充</div>
        <button
          v-for="opt in ASPECT_OPTIONS"
          :key="opt.id"
          type="button"
          class="w-full px-2.5 py-1.5 rounded-lg flex items-center justify-between text-left transition-colors cursor-pointer"
          :class="
            selectedAspect === opt.id
              ? 'bg-[var(--accent-soft)] text-[var(--accent)] font-medium'
              : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
          "
          @click="chooseAspect(opt.id)"
        >
          <span>{{ opt.label }}</span>
          <Check v-if="selectedAspect === opt.id" class="w-3.5 h-3.5 text-[var(--accent)] shrink-0" />
        </button>
      </div>

      <div v-else-if="activeMenu === 'danmaku'" class="p-4 space-y-3">
        <div class="flex items-center justify-between pb-2 border-b border-[var(--border-subtle)]">
          <span class="font-medium text-[var(--text-primary)]">弹幕设置</span>
          <div class="flex items-center gap-2 text-[11px] text-[var(--text-secondary)]">
            <span>显示弹幕</span>
            <button
              type="button"
              role="switch"
              :aria-checked="dmEnabled"
              aria-label="显示弹幕"
              class="velo-switch"
              @click="
                dmEnabled = !dmEnabled;
                pushDanmakuPatch(true);
              "
            />
          </div>
        </div>

        <div>
          <div class="flex justify-between mb-1 text-[var(--text-secondary)]">
            <span>字幕大小</span>
            <span class="font-mono-tech text-[var(--text-primary)]">{{ dmSize }} px</span>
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
          <div class="flex justify-between mb-1 text-[var(--text-secondary)]">
            <span>字幕透明度</span>
            <span class="font-mono-tech text-[var(--text-primary)]">{{ Math.round(dmOpacity * 100) }}%</span>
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
          <div class="flex justify-between mb-1 text-[var(--text-secondary)]">
            <span>屏幕占比</span>
            <span class="font-mono-tech text-[var(--text-primary)]">{{ Math.round(dmArea * 100) }}%</span>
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

        <div class="flex items-center justify-between pt-2 border-t border-[var(--border-subtle)] gap-3">
          <div class="flex items-center gap-2 text-[var(--text-secondary)] shrink-0">
            <span>粗体</span>
            <button
              type="button"
              role="switch"
              :aria-checked="dmBold"
              aria-label="弹幕粗体"
              class="velo-switch"
              @click="
                dmBold = !dmBold;
                pushDanmakuPatch(true);
              "
            />
          </div>
          <div class="flex items-center gap-2 flex-1 justify-end">
            <span class="text-[var(--text-secondary)] shrink-0">描边</span>
            <input
              type="range"
              min="0"
              max="2.5"
              step="0.1"
              :value="dmOutline"
              class="hud-slider w-24 h-1"
              @input="
                dmOutline = Number(($event.target as HTMLInputElement).value);
                pushDanmakuPatch(false);
              "
            />
            <span class="font-mono-tech text-[var(--text-primary)] w-6 text-right">{{ dmOutline.toFixed(1) }}</span>
          </div>
        </div>
      </div>
    </div>

    <!-- 全屏 / 窗口全屏下隔壁弹出的补帧/超分模式详细说明卡片（保留内部滑动） -->
    <div
      v-if="showEngineGuide"
      class="popover-enter absolute bottom-[66px] max-h-[462px] overflow-y-auto rounded-2xl bg-[var(--menu-bg)] backdrop-blur-xl border border-[var(--border-subtle)] p-3 text-[11.5px] text-[var(--text-primary)] space-y-2 z-30"
      :style="{
        left: `${guideLeftPx}px`,
        width: '342px',
        boxShadow: 'var(--menu-shadow)',
      }"
      @mouseenter="openGuideOnHover"
      @mouseleave="scheduleGuideClose"
    >
      <div class="flex items-start justify-between gap-2 pb-2 border-b border-[var(--border-subtle)]">
        <div class="min-w-0">
          <div class="flex items-center gap-1.5 text-[12px] font-semibold text-[var(--text-primary)]">
            <Sparkles class="w-3.5 h-3.5 text-[var(--accent)] shrink-0" />
            <span>补帧与超分模式详解</span>
          </div>
          <div v-if="gpuSummary" class="text-[10px] font-mono-tech text-[var(--text-muted)] mt-0.5 truncate">
            {{ gpuSummary }}
          </div>
        </div>
        <button
          type="button"
          title="关闭说明"
          class="w-5 h-5 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-muted)] hover:text-[var(--text-primary)] flex items-center justify-center shrink-0 cursor-pointer"
          @click="
            engineGuidePinned = false;
            engineGuideHovered = false;
          "
        >
          <X class="w-3 h-3" />
        </button>
      </div>

      <div class="space-y-1.5">
        <div
          v-for="opt in visibleEngines"
          :key="`fs-guide-${opt.id}`"
          class="p-2.5 rounded-xl border transition-colors"
          :class="
            hoveredEngineId === opt.id || selectedEngine === opt.id
              ? 'bg-[var(--accent-soft)]/70 border-[var(--accent)]/45'
              : 'bg-[var(--bg-surface)]/80 border-[var(--border-subtle)]'
          "
        >
          <div class="flex items-center justify-between gap-1.5">
            <div class="flex items-center gap-1.5 min-w-0">
              <span class="font-semibold text-[11.5px] text-[var(--text-primary)] truncate">
                {{ opt.name }}
              </span>
              <span
                v-if="opt.recommended"
                class="text-[9.5px] px-1.5 py-[1px] rounded-full bg-amber-500/15 text-amber-500 font-medium shrink-0"
              >
                本机推荐
              </span>
            </div>
            <span
              v-if="opt.backend_label"
              class="text-[9.5px] font-mono-tech text-[var(--text-muted)] shrink-0"
            >
              {{ opt.backend_label }}
            </span>
          </div>
          <div class="text-[10.5px] font-medium text-[var(--accent)] mt-0.5">
            {{ opt.bestFor }}
          </div>
          <p class="text-[10.5px] text-[var(--text-secondary)] leading-relaxed mt-1">
            {{ opt.desc }}
          </p>
        </div>

        <div
          v-if="supportsRtxVsr"
          class="p-2.5 rounded-xl border transition-colors"
          :class="
            vsrStack && isInterpSelected
              ? 'bg-emerald-500/10 border-emerald-500/35'
              : 'bg-[var(--bg-surface)]/80 border-[var(--border-subtle)]'
          "
        >
          <div class="flex items-center justify-between gap-1.5">
            <span class="font-semibold text-[11.5px] text-[var(--text-primary)]">
              叠加 RTX VSR 超分（进阶开关）
            </span>
            <span class="text-[9.5px] font-mono-tech text-[var(--text-muted)] shrink-0">
              RTX 专属
            </span>
          </div>
          <div class="text-[10.5px] font-medium text-[var(--accent)] mt-0.5">
            720p / 低码率糊流同时享受倍帧与高清超分
          </div>
          <p class="text-[10.5px] text-[var(--text-secondary)] leading-relaxed mt-1">
            在补帧之后追加 NVIDIA RTX VSR 硬件超分（自动关闭 RCAS 避免双重锐化白边）。推荐搭配「MVT 2× + VSR」（CPU/GPU 零争抢最稳）或「DRBA 轻量 + VSR」（均衡流畅）；「DRBA 2× / RIFE 2× + VSR」会同时争抢 GPU 张量核心，中端显卡易卡顿掉帧，仅适合高阶桌面独显。原画高码率流提升有限，日常建议关闭以省电降温。需先在 NVIDIA App 开启「RTX 视频增强 → 超分辨率」。
          </p>
        </div>
      </div>
    </div>

    <!-- 底部主控悬浮条：三段式布局，完整同步浅色 / 深色主题 -->
    <div
      class="theme-surface w-full h-[54px] shrink-0 rounded-2xl bg-[var(--hud-bar-bg)] backdrop-blur-xl border border-[var(--hud-bar-border)] px-3.5 flex items-center justify-between gap-2.5"
      style="box-shadow: var(--hud-bar-shadow);"
    >
      <!-- 左：暂停、刷新与蓝色音量条 (0-100%) -->
      <div class="flex items-center gap-1.5 shrink-0">
        <button
          type="button"
          :title="paused ? '继续 (空格)' : '暂停 (空格)'"
          class="velo-press w-8 h-8 rounded-lg bg-[var(--hud-btn-bg)] hover:bg-[var(--hud-btn-hover)] text-[var(--text-primary)] flex items-center justify-center transition-colors cursor-pointer shrink-0"
          @click="togglePause"
        >
          <Play v-if="paused" class="w-4 h-4 fill-current" />
          <Pause v-else class="w-4 h-4 fill-current" />
        </button>

        <button
          type="button"
          title="刷新重连直播流"
          aria-label="刷新直播流"
          class="velo-press w-8 h-8 rounded-lg hover:bg-[var(--hud-btn-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center transition-colors cursor-pointer shrink-0"
          @click="reloadStream"
        >
          <RotateCw class="w-3.5 h-3.5" :class="reloading ? 'animate-spin' : ''" />
        </button>

        <button
          type="button"
          :title="muted ? '取消静音 (M)' : '静音 (M)'"
          class="velo-press w-8 h-8 rounded-lg hover:bg-[var(--hud-btn-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center transition-colors cursor-pointer shrink-0"
          @click="toggleMute"
        >
          <VolumeX v-if="muted || volume === 0" class="w-4 h-4 text-[var(--text-muted)]" />
          <Volume2 v-else class="w-4 h-4" />
        </button>
        <input
          type="range"
          min="0"
          max="100"
          :value="muted ? 0 : volume"
          class="hud-slider h-1 shrink-0"
          :class="inWindowFs ? 'w-16' : 'w-20'"
          aria-label="音量"
          @input="onVol"
        />
        <span class="text-[11px] font-mono-tech text-[var(--text-muted)] w-8 text-right shrink-0 whitespace-nowrap">
          {{ muted ? 0 : volume }}%
        </span>
      </div>

      <!-- 中：在音量条与右侧小窗按钮之间精确居中 -->
      <div class="flex-1 min-w-0 flex items-center justify-center">
        <div class="flex items-center gap-1.5 min-w-0 max-w-full">
          <button
            v-if="streamLines.length"
            type="button"
            class="velo-press h-7 px-2.5 rounded-lg border text-[11.5px] whitespace-nowrap shrink-0 flex items-center gap-1 transition-colors cursor-pointer"
            :class="
              activeMenu === 'line'
                ? 'bg-[var(--hud-btn-active)] border-[var(--hud-btn-border-active)] text-[var(--text-primary)] font-medium'
                : 'bg-[var(--hud-btn-bg)] border-[var(--hud-btn-border)] text-[var(--text-primary)] hover:bg-[var(--hud-btn-hover)]'
            "
            @click="toggleMenu('line', $event)"
          >
            <span>{{ activeLine?.name || "线路" }}</span>
            <ChevronUp
              class="w-3 h-3 opacity-70 shrink-0 transition-transform duration-150"
              :class="activeMenu === 'line' ? 'rotate-180 opacity-100' : ''"
            />
          </button>

          <button
            v-if="activeLineQualities.length"
            type="button"
            :title="activeQualityLabel"
            class="velo-press h-7 px-2.5 rounded-lg border text-[11.5px] whitespace-nowrap flex items-center gap-1 transition-colors cursor-pointer min-w-0"
            :class="[
              inWindowFs ? 'max-w-[235px]' : 'max-w-[260px]',
              activeMenu === 'quality'
                ? 'bg-[var(--hud-btn-active)] border-[var(--hud-btn-border-active)] text-[var(--text-primary)] font-medium'
                : 'bg-[var(--hud-btn-bg)] border-[var(--hud-btn-border)] text-[var(--text-primary)] hover:bg-[var(--hud-btn-hover)]',
            ]"
            @click="toggleMenu('quality', $event)"
          >
            <span class="min-w-0 overflow-hidden text-ellipsis whitespace-nowrap">{{ activeQualityLabel }}</span>
            <ChevronUp
              class="w-3 h-3 opacity-70 shrink-0 transition-transform duration-150"
              :class="activeMenu === 'quality' ? 'rotate-180 opacity-100' : ''"
            />
          </button>

          <button
            type="button"
            class="velo-press h-7 px-2.5 rounded-lg border text-[11.5px] whitespace-nowrap shrink-0 flex items-center gap-1 transition-colors cursor-pointer"
            :class="
              activeMenu === 'engine'
                ? 'bg-[var(--hud-btn-active)] border-[var(--hud-btn-border-active)] text-[var(--text-primary)] font-medium'
                : 'bg-[var(--hud-btn-bg)] border-[var(--hud-btn-border)] text-[var(--text-primary)] hover:bg-[var(--hud-btn-hover)]'
            "
            @click="toggleMenu('engine', $event)"
          >
            <span>{{ activeEngineShort }}</span>
            <ChevronUp
              class="w-3 h-3 opacity-70 shrink-0 transition-transform duration-150"
              :class="activeMenu === 'engine' ? 'rotate-180 opacity-100' : ''"
            />
          </button>

          <button
            type="button"
            class="velo-press h-7 px-2.5 rounded-lg border text-[11.5px] whitespace-nowrap shrink-0 flex items-center gap-1 transition-colors cursor-pointer"
            :class="
              activeMenu === 'aspect'
                ? 'bg-[var(--hud-btn-active)] border-[var(--hud-btn-border-active)] text-[var(--text-primary)] font-medium'
                : 'bg-[var(--hud-btn-bg)] border-[var(--hud-btn-border)] text-[var(--text-primary)] hover:bg-[var(--hud-btn-hover)]'
            "
            @click="toggleMenu('aspect', $event)"
          >
            <span>{{ activeAspectShort }}</span>
            <ChevronUp
              class="w-3 h-3 opacity-70 shrink-0 transition-transform duration-150"
              :class="activeMenu === 'aspect' ? 'rotate-180 opacity-100' : ''"
            />
          </button>

          <button
            type="button"
            class="velo-press h-7 px-2.5 rounded-lg text-[11.5px] font-medium whitespace-nowrap shrink-0 flex items-center gap-1.5 transition-all cursor-pointer"
            :class="
              activeMenu === 'danmaku' || dmEnabled
                ? 'bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white'
                : 'bg-[var(--hud-btn-bg)] border border-[var(--hud-btn-border)] text-[var(--text-secondary)] hover:bg-[var(--hud-btn-hover)] hover:text-[var(--text-primary)]'
            "
            @click="toggleMenu('danmaku', $event)"
          >
            <MessageSquareText class="w-3.5 h-3.5 shrink-0" />
            <span>{{ inWindowFs ? "弹幕" : "弹幕设置" }}</span>
          </button>
        </div>
      </div>

      <!-- 右：小窗 / 窗口全屏或屏幕全屏 / 退出 -->
      <div class="flex items-center gap-1.5 shrink-0">
        <button
          type="button"
          title="切换小窗播放 (P)"
          aria-label="小窗播放"
          class="velo-press h-7 rounded-lg bg-[var(--hud-btn-bg)] hover:bg-[var(--hud-btn-hover)] text-[var(--text-primary)] text-[11.5px] font-medium whitespace-nowrap shrink-0 flex items-center justify-center gap-1 transition-colors cursor-pointer"
          :class="inWindowFs ? 'w-7' : 'px-2.5'"
          @click="enterMiniFromFullscreen"
        >
          <PictureInPicture2 class="w-3.5 h-3.5 shrink-0" />
          <span v-if="!inWindowFs">小窗</span>
        </button>

        <button
          v-if="inWindowFs"
          type="button"
          title="切换屏幕全屏 (F / 双击画面)"
          aria-label="屏幕全屏"
          class="velo-press w-7 h-7 rounded-lg bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white shrink-0 flex items-center justify-center transition-colors cursor-pointer"
          @click="enterOsFullscreen"
        >
          <Maximize2 class="w-3.5 h-3.5 shrink-0" />
        </button>

        <button
          v-else
          type="button"
          title="切换窗口全屏 (T)"
          aria-label="窗口全屏"
          class="velo-press h-7 px-2.5 rounded-lg bg-[var(--hud-btn-bg)] hover:bg-[var(--hud-btn-hover)] text-[var(--text-primary)] text-[11.5px] font-medium whitespace-nowrap shrink-0 flex items-center gap-1 transition-colors cursor-pointer"
          @click="enterWindowFullscreen"
        >
          <TvMinimal class="w-3.5 h-3.5 shrink-0" />
          <span>窗口全屏</span>
        </button>

        <button
          type="button"
          :title="inWindowFs ? '退出窗口全屏 (T / ESC)' : '退出全屏 (F / ESC / 双击画面)'"
          :aria-label="inWindowFs ? '退出窗口全屏' : '退出全屏'"
          class="velo-press h-7 rounded-lg bg-[var(--hud-btn-bg)] hover:bg-[var(--hud-btn-hover)] text-[var(--text-primary)] text-[11.5px] font-medium whitespace-nowrap shrink-0 flex items-center justify-center gap-1 transition-colors cursor-pointer"
          :class="inWindowFs ? 'w-7' : 'px-2.5'"
          @click="exitCurrentFullscreen"
        >
          <Minimize2 class="w-3.5 h-3.5 shrink-0" />
          <span v-if="!inWindowFs">退出全屏</span>
        </button>
      </div>
    </div>
  </div>
</template>
