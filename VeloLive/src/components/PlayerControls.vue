<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  Play,
  Pause,
  RotateCw,
  Circle,
  Square,
  Volume2,
  VolumeX,
  MessageSquareText,
  SlidersHorizontal,
  Maximize2,
  PanelRightClose,
  PanelRightOpen,
  Activity,
  PictureInPicture2,
  TvMinimal,
  ChevronUp,
} from "lucide-vue-next";
import { useAppStore } from "../stores/app";
import { tauriBridge } from "../api/client";
import { ASPECT_OPTIONS, ENGINE_OPTIONS, type AspectMode } from "../types";
import { resolveActiveLine } from "../utils/quality";

type PopoverKind = "line" | "quality" | "engine" | "aspect" | "volume";

const store = useAppStore();
const barRef = ref<HTMLElement | null>(null);
const barWidth = ref(960);
const activePopover = ref<PopoverKind | null>(null);

let resizeObs: ResizeObserver | null = null;
let unlistenPopClosed: UnlistenFn | null = null;

// 当窗口缩窄到 700px 以下导致行内音量条隐藏时，悬停音量图标自动向上展开竖向音量条
const isVolumeCompact = computed(() => barWidth.value > 0 && barWidth.value <= 700);

const isPaused = computed(() => store.telemetry.paused);
const isPlayingActive = computed(() =>
  ["starting", "compiling_trt", "playing"].includes(store.playerState)
);

const streamLines = computed(() => store.currentRoom?.stream_lines || []);
const activeLine = computed(() =>
  resolveActiveLine(streamLines.value, store.selectedQuality)
);
const activeLineQualities = computed(() => activeLine.value?.qualities || []);

const activeQualityLabel = computed(() => {
  const found = activeLineQualities.value.find((q) => q.code === store.selectedQuality);
  return found ? found.label : "蓝光原画";
});

const isInterpActive = computed(() =>
  ["drba", "drba_lite", "rife", "mvt", "svp"].includes(store.config.engine.engine)
);

const activeEngineShort = computed(() => {
  const base =
    ENGINE_OPTIONS.find((e) => e.id === store.config.engine.engine)?.short || "DRBA 2×";
  if (isInterpActive.value && store.config.engine.vsr_stack && store.supportsRtxVsr) {
    return `${base} + VSR`;
  }
  return base;
});

const activeAspectShort = computed(() => {
  const mode = (store.config.visual.aspect_mode || "auto") as AspectMode;
  return ASPECT_OPTIONS.find((a) => a.id === mode)?.short || "自动比例";
});

onMounted(async () => {
  if (barRef.value) {
    barWidth.value = barRef.value.getBoundingClientRect().width;
    resizeObs = new ResizeObserver((entries) => {
      for (const entry of entries) {
        barWidth.value = entry.contentRect.width;
      }
    });
    resizeObs.observe(barRef.value);
  }
  if (tauriBridge.isTauri()) {
    unlistenPopClosed = await listen("velo://bar-popover-closed", () => {
      activePopover.value = null;
    });
  }
});

onBeforeUnmount(() => {
  if (resizeObs) resizeObs.disconnect();
  if (unlistenPopClosed) unlistenPopClosed();
  tauriBridge.hideBarPopover();
});

async function getPhysicalRect(el: HTMLElement): Promise<{
  anchorX: number;
  anchorY: number;
  triggerRect: [number, number, number, number];
}> {
  const rect = el.getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  let originX = Math.round(window.screenX * dpr);
  let originY = Math.round(window.screenY * dpr);
  if (tauriBridge.isTauri()) {
    try {
      const pos = await getCurrentWindow().innerPosition();
      originX = pos.x;
      originY = pos.y;
    } catch {
      // ignore
    }
  }
  const left = originX + Math.round(rect.left * dpr);
  const top = originY + Math.round(rect.top * dpr);
  const right = originX + Math.round(rect.right * dpr);
  const bottom = originY + Math.round(rect.bottom * dpr);
  return {
    anchorX: Math.round((left + right) / 2),
    anchorY: top,
    triggerRect: [left, top, right, bottom],
  };
}

function calcPopoverDimensions(kind: PopoverKind): { w: number; h: number } {
  if (kind === "volume") return { w: 56, h: 170 };
  if (kind === "line") {
    const rows = Math.max(1, streamLines.value.length);
    // 全量展示全部官方线路，去掉上下滚动条
    return { w: 184, h: Math.min(640, 56 + rows * 34) };
  }
  if (kind === "quality") {
    const rows = Math.max(1, activeLineQualities.value.length);
    const maxChars = activeLineQualities.value.reduce((acc, q) => Math.max(acc, q.label.length), 14);
    const dynW = Math.max(284, Math.min(348, maxChars * 12 + 72));
    return { w: dynW, h: Math.min(480, 56 + rows * 34) };
  }
  if (kind === "engine") {
    const rows = Math.max(1, store.adaptiveEngineOptions.length);
    const vsrRowExtra = store.supportsRtxVsr || store.config.engine.vsr_stack ? 64 : 0;
    return { w: 326, h: Math.max(384, 60 + rows * 56 + vsrRowExtra) };
  }
  // aspect（画面比例与填充）：全量展示 5 项，去掉上下滚动条
  return { w: 228, h: 56 + ASPECT_OPTIONS.length * 34 };
}

async function toggleMenuPopover(kind: Exclude<PopoverKind, "volume">, e: MouseEvent) {
  const btn = e.currentTarget as HTMLElement | null;
  if (!btn) return;
  if (activePopover.value === kind) {
    activePopover.value = null;
    await tauriBridge.hideBarPopover();
    return;
  }
  const { anchorX, anchorY, triggerRect } = await getPhysicalRect(btn);
  const { w, h } = calcPopoverDimensions(kind);
  activePopover.value = kind;
  await tauriBridge.showBarPopover(kind, anchorX, anchorY, w, h, triggerRect);
}

async function onVolumeHover(e: MouseEvent) {
  if (!isVolumeCompact.value) return;
  const btn = e.currentTarget as HTMLElement | null;
  if (!btn) return;
  const { anchorX, anchorY, triggerRect } = await getPhysicalRect(btn);
  const { w, h } = calcPopoverDimensions("volume");
  activePopover.value = "volume";
  await tauriBridge.showBarPopover("volume", anchorX, anchorY, w, h, triggerRect);
}

function togglePause() {
  store.updateVisualLive({ paused: !isPaused.value }, true);
}

function toggleMute() {
  store.updateVisualLive({ muted: !store.config.visual.muted }, true);
}

function onVolumeInput(e: Event) {
  const val = Math.max(0, Math.min(100, Number((e.target as HTMLInputElement).value)));
  store.updateVisualLive({ volume: val, muted: val === 0 });
}

function openDrawerTab(tab: "chat" | "danmaku" | "quality") {
  if (store.drawerOpen && store.drawerTab === tab) {
    store.drawerOpen = false;
  } else {
    store.drawerTab = tab;
    store.drawerOpen = true;
  }
}
</script>

<template>
  <div
    v-show="!store.isFullscreen && !store.isMiniMode && !store.isWindowFullscreen"
    class="theme-surface shrink-0 bg-[var(--bg-canvas)] px-3 pt-2 pb-2.5 select-none"
  >
    <div
      ref="barRef"
      role="toolbar"
      aria-label="直播播放控制栏"
      aria-controls="mpv-viewport"
      class="player-bar-container h-[48px] rounded-[14px] bg-[var(--bg-surface)] border border-[var(--border-subtle)] px-3 flex items-center justify-between gap-2 overflow-hidden"
      style="box-shadow: var(--card-shadow);"
    >
    <!-- 左：播放、重载、关闭、静音与暖色音量条（窄窗口下悬停音量图标向上弹出竖向滑条） -->
    <div role="group" aria-label="播放与音量" class="flex items-center gap-0.5 shrink-0">
      <button
        type="button"
        :disabled="!isPlayingActive"
        :title="isPaused ? '继续 (空格)' : '暂停 (空格)'"
        :aria-label="isPaused ? '继续播放' : '暂停播放'"
        class="velo-press w-7 h-7 rounded-full bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-active)] disabled:opacity-30 text-[var(--text-primary)] flex items-center justify-center transition-all cursor-pointer shrink-0"
        @click="togglePause"
      >
        <Play v-if="isPaused" class="w-3.5 h-3.5 fill-current ml-0.5" />
        <Pause v-else class="w-3.5 h-3.5 fill-current" />
      </button>

      <button
        type="button"
        :disabled="!store.currentRoom"
        title="重新拉流"
        aria-label="重新拉流"
        class="velo-press w-7 h-7 rounded-full hover:bg-[var(--bg-hover)] disabled:opacity-30 text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center transition-all cursor-pointer shrink-0"
        @click="store.currentRoom && store.openRoom(store.currentRoom.room_id, store.selectedQuality, store.currentRoom.platform)"
      >
        <RotateCw class="w-3.5 h-3.5" />
      </button>

      <button
        type="button"
        :disabled="!isPlayingActive && !store.isRecording"
        :title="
          store.isRecording
            ? `正在无损录屏（点击停止）：${store.recordingPath}`
            : '无损录制直播流（保存至非 C 盘 VeloRecordings）'
        "
        :aria-label="store.isRecording ? '停止录屏' : '开始录屏'"
        :aria-pressed="store.isRecording"
        class="velo-press w-7 h-7 rounded-full disabled:opacity-30 flex items-center justify-center transition-all cursor-pointer shrink-0"
        :class="
          store.isRecording
            ? 'bg-red-500/18 text-red-500 ring-1 ring-red-500/40'
            : 'hover:bg-[var(--heart-soft)] text-[var(--text-secondary)] hover:text-red-500'
        "
        @click="store.toggleRecording()"
      >
        <Square v-if="store.isRecording" class="w-2.5 h-2.5 fill-current animate-pulse" />
        <Circle v-else class="w-3.5 h-3.5 fill-current" />
      </button>

      <span role="separator" aria-orientation="vertical" class="w-px h-4 bg-[var(--border-subtle)] mx-1 shrink-0" />

      <button
        type="button"
        :aria-pressed="store.config.visual.muted"
        :title="
          isVolumeCompact
            ? `悬停调节音量 / 点击${store.config.visual.muted ? '取消静音' : '静音'} (M)`
            : store.config.visual.muted
              ? '取消静音 (M)'
              : '静音 (M)'
        "
        aria-label="音量与静音"
        class="velo-press w-7 h-7 rounded-full flex items-center justify-center transition-all cursor-pointer shrink-0"
        :class="
          activePopover === 'volume'
            ? 'bg-[var(--accent-soft)] text-[var(--accent-text)]'
            : 'hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
        "
        @mouseenter="onVolumeHover"
        @click="toggleMute"
      >
        <VolumeX
          v-if="store.config.visual.muted || store.config.visual.volume === 0"
          class="w-4 h-4 text-[var(--text-muted)]"
        />
        <Volume2 v-else class="w-4 h-4" />
      </button>
      <input
        type="range"
        min="0"
        max="100"
        :value="store.config.visual.muted ? 0 : Math.min(100, store.config.visual.volume)"
        class="pc-vol-slider w-16 h-1 shrink-0"
        aria-label="音量"
        @input="onVolumeInput"
      />
      <span class="pc-vol-pct text-[11px] font-mono-tech text-[var(--text-muted)] w-8 text-right shrink-0">
        {{ store.config.visual.muted ? 0 : Math.min(100, store.config.visual.volume) }}%
      </span>
    </div>

    <!-- 中间自适应槽：IINA 温润悬浮参数胶囊，所有菜单仍通过 Tauri Owned Popover 向上浮出 -->
    <div class="flex-1 min-w-0 overflow-hidden flex items-center justify-center">
      <div
        role="group"
        aria-label="画质与弹幕控制"
        class="max-w-full flex items-center gap-1 p-[3px] rounded-full bg-[var(--bg-surface-alt)] border border-[var(--border-subtle)] overflow-hidden"
      >
        <button
          v-if="streamLines.length"
          type="button"
          aria-haspopup="menu"
          :aria-expanded="activePopover === 'line'"
          title="切换官方线路（向上展开）"
          class="pc-line-select velo-press h-7 px-2.5 rounded-full text-[11.5px] whitespace-nowrap shrink-0 flex items-center gap-1 transition-colors cursor-pointer"
          :class="
            activePopover === 'line'
              ? 'bg-[var(--bg-surface)] text-[var(--accent-text)] font-semibold shadow-sm'
              : 'bg-transparent hover:bg-[var(--bg-surface)] text-[var(--text-primary)]'
          "
          @click="toggleMenuPopover('line', $event)"
        >
          <span>{{ activeLine?.name || "线路" }}</span>
          <ChevronUp
            class="w-3 h-3 opacity-60 transition-transform duration-150 shrink-0"
            :class="activePopover === 'line' ? 'rotate-180 opacity-100' : ''"
          />
        </button>

        <button
          v-if="activeLineQualities.length"
          type="button"
          aria-haspopup="menu"
          :aria-expanded="activePopover === 'quality'"
          :title="`${activeQualityLabel}（点击切换当前线路画质）`"
          class="pc-quality-select velo-press h-7 px-2.5 rounded-full text-[11.5px] whitespace-nowrap flex items-center gap-1 transition-colors cursor-pointer max-w-[235px] min-w-[68px]"
          :class="
            activePopover === 'quality'
              ? 'bg-[var(--bg-surface)] text-[var(--accent-text)] font-semibold shadow-sm'
              : 'bg-transparent hover:bg-[var(--bg-surface)] text-[var(--text-primary)]'
          "
          @click="toggleMenuPopover('quality', $event)"
        >
          <span class="min-w-0 overflow-hidden text-ellipsis whitespace-nowrap">{{ activeQualityLabel }}</span>
          <ChevronUp
            class="w-3 h-3 opacity-60 transition-transform duration-150 shrink-0"
            :class="activePopover === 'quality' ? 'rotate-180 opacity-100' : ''"
          />
        </button>

        <span role="separator" aria-orientation="vertical" class="pc-sep-mid w-px h-3.5 bg-[var(--border-subtle)] shrink-0" />

        <button
          type="button"
          aria-haspopup="menu"
          :aria-expanded="activePopover === 'engine'"
          title="切换补帧 / 超分模式（向上展开）"
          class="pc-engine-select velo-press h-7 px-2.5 rounded-full text-[11.5px] font-medium whitespace-nowrap shrink-0 flex items-center gap-1 transition-colors cursor-pointer"
          :class="
            activePopover === 'engine'
              ? 'bg-[var(--accent)] text-[var(--accent-fg)] shadow-sm'
              : 'bg-[var(--accent-soft)] text-[var(--accent-text)] hover:brightness-95'
          "
          @click="toggleMenuPopover('engine', $event)"
        >
          <span>{{ activeEngineShort }}</span>
          <ChevronUp
            class="w-3 h-3 opacity-70 transition-transform duration-150 shrink-0"
            :class="activePopover === 'engine' ? 'rotate-180 opacity-100' : ''"
          />
        </button>

        <button
          type="button"
          aria-haspopup="menu"
          :aria-expanded="activePopover === 'aspect'"
          title="切换画面比例与填充（向上展开）"
          class="pc-aspect-select velo-press h-7 px-2.5 rounded-full text-[11.5px] whitespace-nowrap shrink-0 flex items-center gap-1 transition-colors cursor-pointer"
          :class="
            activePopover === 'aspect'
              ? 'bg-[var(--bg-surface)] text-[var(--accent-text)] font-semibold shadow-sm'
              : 'bg-transparent hover:bg-[var(--bg-surface)] text-[var(--text-primary)]'
          "
          @click="toggleMenuPopover('aspect', $event)"
        >
          <span>{{ activeAspectShort }}</span>
          <ChevronUp
            class="w-3 h-3 opacity-60 transition-transform duration-150 shrink-0"
            :class="activePopover === 'aspect' ? 'rotate-180 opacity-100' : ''"
          />
        </button>

        <button
          type="button"
          :aria-pressed="store.config.danmaku.enabled"
          title="开关滚动弹幕 (D)"
          class="velo-press h-7 px-2.5 rounded-full text-[11.5px] font-medium whitespace-nowrap flex items-center gap-1.5 transition-all cursor-pointer shrink-0 border"
          :class="
            store.config.danmaku.enabled
              ? 'bg-[var(--accent)] border-transparent text-[var(--accent-fg)]'
              : 'bg-transparent border-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]'
          "
          @click="store.updateDanmakuLive({ enabled: !store.config.danmaku.enabled }, true)"
        >
          <MessageSquareText class="w-3.5 h-3.5 shrink-0" />
          <span class="pc-dm-label">弹幕</span>
        </button>
      </div>
    </div>

    <!-- 右：画质监控、微调、侧栏、窗口全屏、小窗、全屏 -->
    <div role="group" aria-label="视图与工具" class="flex items-center gap-0.5 shrink-0">
      <button
        type="button"
        :aria-pressed="store.statsMonitorVisible"
        aria-label="视频画质监控"
        title="视频画质监控 (I / 右键画面)"
        class="velo-press w-7 h-7 rounded-full flex items-center justify-center transition-all cursor-pointer"
        :class="
          store.statsMonitorVisible
            ? 'bg-[var(--accent-soft)] text-[var(--accent-text)]'
            : 'hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
        "
        @click="store.toggleStatsMonitor()"
      >
        <Activity class="w-3.5 h-3.5" />
      </button>

      <button
        type="button"
        :aria-pressed="store.drawerOpen && store.drawerTab !== 'chat'"
        aria-label="弹幕与画质微调"
        title="弹幕与画质微调"
        class="pc-tune-btn velo-press w-7 h-7 rounded-full flex items-center justify-center transition-all cursor-pointer"
        :class="
          store.drawerOpen && store.drawerTab !== 'chat'
            ? 'bg-[var(--accent-soft)] text-[var(--accent-text)]'
            : 'hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
        "
        @click="openDrawerTab('danmaku')"
      >
        <SlidersHorizontal class="w-3.5 h-3.5" />
      </button>

      <span role="separator" aria-orientation="vertical" class="w-px h-4 bg-[var(--border-subtle)] mx-0.5" />

      <button
        type="button"
        :aria-pressed="store.drawerOpen"
        aria-label="切换右侧面板"
        :title="store.drawerOpen ? '收起侧栏' : '展开侧栏'"
        class="velo-press w-7 h-7 rounded-full hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center transition-all cursor-pointer"
        @click="store.drawerOpen = !store.drawerOpen"
      >
        <PanelRightClose v-if="store.drawerOpen" class="w-4 h-4" />
        <PanelRightOpen v-else class="w-4 h-4" />
      </button>

      <button
        type="button"
        :disabled="!store.currentRoom"
        aria-label="窗口全屏"
        title="窗口全屏：纯直播铺满当前窗口 (T)"
        class="velo-press w-7 h-7 rounded-full hover:bg-[var(--bg-hover)] disabled:opacity-30 text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center transition-all cursor-pointer"
        @click="store.setWindowFullscreen(true)"
      >
        <TvMinimal class="w-3.5 h-3.5" />
      </button>

      <button
        type="button"
        :disabled="!store.currentRoom"
        aria-label="小窗播放"
        title="小窗播放 (P)"
        class="velo-press w-7 h-7 rounded-full hover:bg-[var(--bg-hover)] disabled:opacity-30 text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center transition-all cursor-pointer"
        @click="store.setMiniMode(true)"
      >
        <PictureInPicture2 class="w-3.5 h-3.5" />
      </button>

      <button
        type="button"
        aria-label="全屏播放"
        title="全屏 (F / 双击画面)"
        class="velo-press w-7 h-7 rounded-full hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center transition-all cursor-pointer"
        @click="store.setFullscreen(true)"
      >
        <Maximize2 class="w-3.5 h-3.5" />
      </button>
    </div>
    </div>
  </div>
</template>
