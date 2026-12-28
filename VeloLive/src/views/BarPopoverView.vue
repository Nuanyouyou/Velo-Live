<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { Check, HelpCircle, Lock, Sparkles, Volume2, VolumeX, X } from "lucide-vue-next";
import { api, tauriBridge, waitForBackend } from "../api/client";
import { initThemeSync } from "../composables/useTheme";
import {
  ASPECT_OPTIONS,
  ENGINE_OPTIONS,
  PLATFORM_LIST,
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

type PopoverKind = "line" | "quality" | "engine" | "aspect" | "volume" | "search-platform";

const kind = ref<PopoverKind>("quality");
const searchPlatform = ref<PlatformType>("huya");
const openSeq = ref(0);

function parsePopoverKind(raw: string) {
  if (raw.startsWith("search-platform")) {
    kind.value = "search-platform";
    const p = raw.split(":")[1];
    if (p === "huya" || p === "douyu" || p === "bilibili") {
      searchPlatform.value = p;
    }
    return;
  }
  kind.value = (raw || "quality") as PopoverKind;
}

const streamLines = ref<StreamLineGroup[]>([]);
const currentPlatform = ref<PlatformType>("huya");
const selectedQuality = ref("best");
const selectedEngine = ref<EngineType>("drba");
const vsrStack = ref(false);
const selectedAspect = ref<AspectMode>("auto");
const engineAvail = ref<EngineAvailability[]>([]);
const gpuSummary = ref("");
const engineGuideHovered = ref(false);
const engineGuidePinned = ref(false);
const guideSide = ref<"right" | "left">("right");
const hoveredEngineId = ref<EngineType | null>(null);
const volume = ref(100);
const muted = ref(false);
let guideLeaveTimer: number | null = null;

const showEngineGuide = computed(
  () => kind.value === "engine" && (engineGuideHovered.value || engineGuidePinned.value)
);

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

function calcEnginePopoverHeight(): number {
  const rows = Math.max(1, visibleEngines.value.length);
  const vsrRowExtra = supportsRtxVsr.value ? 64 : 0;
  return Math.max(384, 60 + rows * 56 + vsrRowExtra);
}

watch(showEngineGuide, (open) => {
  if (kind.value !== "engine") return;
  const h = calcEnginePopoverHeight();
  // 展开与收起保持完全一致的窗口高度，绝不移动 Y 坐标，彻底消除悬停闪烁与跳动
  if (open) {
    tauriBridge.resizeBarPopover(684, h);
  } else {
    guideSide.value = "right";
    tauriBridge.resizeBarPopover(326, h);
  }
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
let volDebounce: number | null = null;

const activeLine = computed(() =>
  resolveActiveLine(streamLines.value, selectedQuality.value)
);
const activeLineQualities = computed(() => activeLine.value?.qualities || []);

async function syncState() {
  try {
    fullCfg = await api.getConfig();
    volume.value = Math.max(0, Math.min(100, fullCfg.visual.volume));
    muted.value = fullCfg.visual.muted;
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
      const initialKind = await tauriBridge.getBarPopoverKind();
      if (initialKind) parsePopoverKind(initialKind);
      await listen<string>("velo://bar-popover-opened", (ev) => {
        parsePopoverKind(ev.payload || "quality");
        engineGuideHovered.value = false;
        engineGuidePinned.value = false;
        guideSide.value = "right";
        hoveredEngineId.value = null;
        openSeq.value += 1;
        if (kind.value !== "search-platform") {
          syncState();
        }
      });
      await listen<string>("velo://bar-popover-guide-side", (ev) => {
        guideSide.value = ev.payload === "left" ? "left" : "right";
      });
    } catch {
      // ignore
    }
  }

  try {
    const info = await waitForBackend();
    await syncState();
    const ws = new WebSocket(info.wsUrl);
    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(ev.data);
        if (msg.type === "player.telemetry") {
          const t = msg.data as PlayerTelemetry;
          volume.value = Math.max(0, Math.min(100, t.volume));
          muted.value = t.muted;
          if (t.platform) currentPlatform.value = t.platform as PlatformType;
          if (t.quality) selectedQuality.value = t.quality;
          if (t.engine) selectedEngine.value = t.engine as EngineType;
        } else if (msg.type === "player.state" && msg.data?.state === "playing") {
          syncState();
        }
      } catch {
        // ignore
      }
    };
  } catch {
    // ignore
  }
});

async function chooseLine(line: StreamLineGroup) {
  await tauriBridge.hideBarPopover();
  if (!fullCfg) fullCfg = await api.getConfig();
  const nextCode = pickQualityForLine(line, selectedQuality.value, streamLines.value);
  selectedQuality.value = nextCode;
  await api.reloadEngine({ engine: fullCfg.engine, quality: nextCode });
  await tauriBridge.dispatchPlayerAction("sync_player");
}

async function chooseQuality(opt: QualityOption) {
  await tauriBridge.hideBarPopover();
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
  await api.reloadEngine({ engine: fullCfg.engine, quality: opt.code });
  await tauriBridge.dispatchPlayerAction("sync_player");
}

async function chooseEngine(eng: EngineType) {
  await tauriBridge.hideBarPopover();
  if (!fullCfg) fullCfg = await api.getConfig();
  selectedEngine.value = eng;
  fullCfg.engine.engine = eng;
  await api.reloadEngine({ engine: fullCfg.engine, quality: selectedQuality.value });
  await tauriBridge.dispatchPlayerAction("sync_player");
}

async function toggleVsrStack() {
  if (!isInterpSelected.value) return;
  await tauriBridge.hideBarPopover();
  if (!fullCfg) fullCfg = await api.getConfig();
  const next = !vsrStack.value;
  vsrStack.value = next;
  fullCfg.engine.vsr_stack = next;
  await api.reloadEngine({ engine: fullCfg.engine, quality: selectedQuality.value });
  await tauriBridge.dispatchPlayerAction("sync_player");
}

async function chooseAspect(mode: AspectMode) {
  await tauriBridge.hideBarPopover();
  selectedAspect.value = mode;
  await api.patchVisual({ aspect_mode: mode });
  await tauriBridge.dispatchPlayerAction("sync_config");
}

async function chooseSearchPlatform(p: PlatformType) {
  searchPlatform.value = p;
  await tauriBridge.hideBarPopover();
  await tauriBridge.dispatchPlayerAction(`set_search_platform:${p}`);
}

function onVolumeInput(e: Event) {
  const val = Math.max(0, Math.min(100, Number((e.target as HTMLInputElement).value)));
  volume.value = val;
  muted.value = val === 0;
  if (volDebounce) window.clearTimeout(volDebounce);
  volDebounce = window.setTimeout(async () => {
    try {
      await api.patchVisual({ volume: val, muted: val === 0 });
    } catch {
      // ignore
    }
  }, 24);
}

async function toggleMute() {
  muted.value = !muted.value;
  await api.patchVisual({ muted: muted.value });
}
</script>

<template>
  <div
    class="w-full h-full p-1.5 bg-transparent flex flex-col select-none"
    :class="kind === 'search-platform' ? 'justify-start' : 'justify-end'"
  >
    <!-- 窄窗口悬停音量图标：向上展开的竖向蓝色音量滑条 -->
    <div
      v-if="kind === 'volume'"
      :key="`vol-${openSeq}`"
      class="popover-enter w-full rounded-2xl bg-[var(--menu-bg)] backdrop-blur-xl py-2.5 px-1.5 flex flex-col items-center gap-2 text-[var(--text-primary)]"
      style="box-shadow: var(--menu-shadow);"
    >
      <span class="text-[10.5px] font-mono-tech font-medium text-[var(--text-secondary)] tabular-nums">
        {{ muted ? 0 : volume }}%
      </span>

      <div class="h-[92px] flex items-center justify-center">
        <input
          type="range"
          min="0"
          max="100"
          :value="muted ? 0 : volume"
          aria-label="调节音量"
          :aria-valuetext="`${muted ? 0 : volume}%`"
          class="velo-vertical-slider"
          @input="onVolumeInput"
        />
      </div>

      <button
        type="button"
        :title="muted ? '取消静音 (M)' : '静音 (M)'"
        aria-label="静音切换"
        class="velo-press w-6 h-6 rounded-lg hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center transition-colors cursor-pointer"
        @click="toggleMute"
      >
        <VolumeX v-if="muted || volume === 0" class="w-3.5 h-3.5 text-[var(--text-muted)]" />
        <Volume2 v-else class="w-3.5 h-3.5 text-[var(--accent)]" />
      </button>
    </div>

    <!-- 补帧 / 超分模式：全量展示无滚动条 + 悬停/点击隔壁详解浮层（仅说明面板内部滚动） -->
    <div
      v-else-if="kind === 'engine'"
      :key="`engine-${openSeq}`"
      class="w-full h-full flex items-end"
      :class="guideSide === 'left' ? 'flex-row-reverse' : 'flex-row'"
    >
      <div
        role="menu"
        class="popover-enter w-[314px] shrink-0 overflow-visible rounded-2xl bg-[var(--menu-bg)] backdrop-blur-xl p-1.5 text-[12px] text-[var(--text-primary)] space-y-0.5"
        style="box-shadow: var(--menu-shadow);"
      >
        <div class="px-2.5 py-1 flex items-center justify-between gap-2 text-[10.5px] text-[var(--text-muted)]">
          <span>补帧 / 超分模式</span>
          <button
            type="button"
            title="悬停或点击查看各模式详细选型说明"
            class="px-1.5 py-0.5 rounded-md border flex items-center gap-1 text-[10px] transition-colors cursor-pointer"
            :class="
              showEngineGuide
                ? 'bg-[var(--accent-soft)] border-[var(--accent)]/40 text-[var(--accent)] font-medium'
                : 'bg-[var(--bg-surface-alt)] border-[var(--border-subtle)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]'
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
          role="menuitemradio"
          :disabled="!opt.available"
          :aria-checked="selectedEngine === opt.id"
          class="w-full px-2.5 py-1.5 rounded-xl flex items-start justify-between text-left transition-colors gap-2"
          :class="
            !opt.available
              ? 'opacity-45 cursor-not-allowed text-[var(--text-muted)]'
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
              <span
                v-if="opt.backend_label"
                class="text-[9.5px] font-mono-tech px-1.5 py-[1px] rounded bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] shrink-0"
              >
                {{ opt.backend_label }}
              </span>
            </div>
            <div class="text-[10.5px] text-[var(--text-muted)] mt-0.5 leading-snug truncate">
              {{ opt.summary }}
            </div>
          </div>
          <Check v-if="selectedEngine === opt.id" class="w-3.5 h-3.5 shrink-0 mt-0.5" />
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

      <!-- 隔壁弹出的详细介绍面板：自带无间隙悬停桥接（pl-2/pr-2），保留内部流畅滚动 -->
      <div
        v-if="showEngineGuide"
        class="h-full shrink-0 flex items-end"
        :class="guideSide === 'left' ? 'pr-2' : 'pl-2'"
        @mouseenter="openGuideOnHover"
        @mouseleave="scheduleGuideClose"
      >
        <div
          class="popover-enter w-[348px] h-full overflow-y-auto rounded-2xl bg-[var(--menu-bg)] backdrop-blur-xl border border-[var(--border-subtle)] p-3 text-[11.5px] text-[var(--text-primary)] space-y-2"
          style="box-shadow: var(--menu-shadow);"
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
              :key="`guide-${opt.id}`"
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
              <div v-if="!opt.available && opt.reason" class="text-[10px] text-amber-500 mt-1">
                {{ opt.reason }}
              </div>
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
      </div>
    </div>

    <!-- 线路 / 画质 / 画面比例 / 搜索平台 统一浮出菜单（线路与画面比例全量展开无滚动条） -->
    <div
      v-else
      :key="`${kind}-${openSeq}`"
      role="menu"
      class="popover-enter w-full rounded-2xl bg-[var(--menu-bg)] backdrop-blur-xl p-1.5 text-[12px] text-[var(--text-primary)] space-y-0.5"
      :class="
        kind === 'aspect' || (kind === 'line' && streamLines.length <= 16)
          ? 'overflow-visible'
          : 'max-h-full overflow-y-auto'
      "
      style="box-shadow: var(--menu-shadow);"
    >
      <template v-if="kind === 'search-platform'">
        <div class="px-2.5 py-1 text-[10.5px] text-[var(--text-muted)]">搜索平台</div>
        <button
          v-for="p in PLATFORM_LIST"
          :key="p.id"
          type="button"
          role="menuitemradio"
          :aria-checked="searchPlatform === p.id"
          class="w-full px-2.5 py-1.5 rounded-xl flex items-center justify-between text-left transition-colors cursor-pointer gap-2"
          :class="
            searchPlatform === p.id
              ? 'bg-[var(--accent-soft)] text-[var(--accent)] font-medium'
              : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
          "
          @click="chooseSearchPlatform(p.id)"
        >
          <span class="flex items-center gap-2 whitespace-nowrap">
            <span
              class="w-2 h-2 rounded-full shrink-0"
              :style="{ backgroundColor: p.color }"
            />
            <span>{{ p.short }}</span>
          </span>
          <Check v-if="searchPlatform === p.id" class="w-3.5 h-3.5 shrink-0" />
        </button>
      </template>

      <template v-else-if="kind === 'line'">
        <div class="px-2.5 py-1 text-[10.5px] text-[var(--text-muted)]">选择官方播放线路</div>
        <button
          v-for="line in streamLines"
          :key="line.id"
          type="button"
          role="menuitemradio"
          :aria-checked="activeLine?.id === line.id"
          class="w-full px-2.5 py-1.5 rounded-xl flex items-center justify-between text-left transition-colors cursor-pointer"
          :class="
            activeLine?.id === line.id
              ? 'bg-[var(--accent-soft)] text-[var(--accent)] font-medium'
              : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
          "
          @click="chooseLine(line)"
        >
          <span>{{ line.name }}</span>
          <Check v-if="activeLine?.id === line.id" class="w-3.5 h-3.5 shrink-0" />
        </button>
      </template>

      <template v-else-if="kind === 'quality'">
        <div class="px-2.5 py-1 text-[10.5px] text-[var(--text-muted)]">
          {{ activeLine?.name || "当前线路" }} · 清晰度
        </div>
        <button
          v-for="opt in activeLineQualities"
          :key="opt.code"
          type="button"
          role="menuitemradio"
          :aria-checked="selectedQuality === opt.code"
          class="w-full px-2.5 py-1.5 rounded-xl flex items-center justify-between text-left transition-colors cursor-pointer gap-2"
          :class="
            selectedQuality === opt.code
              ? 'bg-[var(--accent-soft)] text-[var(--accent)] font-medium'
              : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
          "
          @click="chooseQuality(opt)"
        >
          <span class="whitespace-nowrap">{{ opt.label }}</span>
          <Check v-if="selectedQuality === opt.code" class="w-3.5 h-3.5 shrink-0" />
          <Lock v-else-if="opt.requires_auth" class="w-3 h-3 text-amber-400 shrink-0" />
        </button>
      </template>

      <template v-else-if="kind === 'aspect'">
        <div class="px-2.5 py-1 text-[10.5px] text-[var(--text-muted)]">画面比例与填充</div>
        <button
          v-for="opt in ASPECT_OPTIONS"
          :key="opt.id"
          type="button"
          role="menuitemradio"
          :aria-checked="selectedAspect === opt.id"
          class="w-full px-2.5 py-1.5 rounded-xl flex items-center justify-between text-left transition-colors cursor-pointer gap-2"
          :class="
            selectedAspect === opt.id
              ? 'bg-[var(--accent-soft)] text-[var(--accent)] font-medium'
              : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
          "
          @click="chooseAspect(opt.id)"
        >
          <span class="truncate">{{ opt.label }}</span>
          <Check v-if="selectedAspect === opt.id" class="w-3.5 h-3.5 shrink-0" />
        </button>
      </template>
    </div>
  </div>
</template>

<style scoped>
/* 标准 CSS 竖向滑块（下 0% → 上 100%，原生蓝色填充条与键盘/指针无障碍支持） */
.velo-vertical-slider {
  writing-mode: vertical-lr;
  direction: rtl;
  width: 18px;
  height: 90px;
  margin: 0;
  accent-color: var(--accent);
  cursor: pointer;
}
</style>
