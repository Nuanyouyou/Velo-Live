<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import { Check, Lock, Volume2, VolumeX } from "lucide-vue-next";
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
const selectedAspect = ref<AspectMode>("auto");
const engineAvail = ref<EngineAvailability[]>([]);
const volume = ref(100);
const muted = ref(false);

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
      backend_label: m ? m.backend_label : "",
    };
  });
});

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
    selectedAspect.value = fullCfg.visual.aspect_mode || "auto";

    const st = await api.getPlayerStatus();
    if (st.platform) currentPlatform.value = st.platform;
    if (st.stream_lines?.length) streamLines.value = st.stream_lines;
    if (st.selected_quality) selectedQuality.value = st.selected_quality;
    if (st.engine?.engine) selectedEngine.value = st.engine.engine;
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
  initThemeSync();

  if (tauriBridge.isTauri()) {
    try {
      const initialKind = await tauriBridge.getBarPopoverKind();
      if (initialKind) parsePopoverKind(initialKind);
      await listen<string>("velo://bar-popover-opened", (ev) => {
        parsePopoverKind(ev.payload || "quality");
        openSeq.value += 1;
        if (kind.value !== "search-platform") {
          syncState();
        }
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

    <!-- 线路 / 画质 / 补帧 / 画面比例 统一向上浮出菜单 -->
    <div
      v-else
      :key="`${kind}-${openSeq}`"
      role="menu"
      class="popover-enter w-full max-h-full overflow-y-auto rounded-2xl bg-[var(--menu-bg)] backdrop-blur-xl p-1.5 text-[12px] text-[var(--text-primary)] space-y-0.5"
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

      <template v-else-if="kind === 'engine'">
        <div class="px-2.5 py-1 flex items-center justify-between text-[10.5px] text-[var(--text-muted)]">
          <span>补帧 / 超分模式</span>
          <span>选不懂就选推荐或原画</span>
        </div>
        <button
          v-for="opt in visibleEngines"
          :key="opt.id"
          type="button"
          role="menuitemradio"
          :disabled="!opt.available"
          :aria-checked="selectedEngine === opt.id"
          class="w-full px-2.5 py-2 rounded-xl flex items-start justify-between text-left transition-colors gap-2"
          :class="
            !opt.available
              ? 'opacity-45 cursor-not-allowed text-[var(--text-muted)]'
              : selectedEngine === opt.id
                ? 'bg-[var(--accent-soft)] text-[var(--accent)] cursor-pointer'
                : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer'
          "
          @click="opt.available && chooseEngine(opt.id)"
        >
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-1.5">
              <span class="font-medium truncate">{{ opt.name }}</span>
              <span
                v-if="opt.backend_label"
                class="text-[9.5px] font-mono-tech px-1.5 py-[1px] rounded bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] shrink-0"
              >
                {{ opt.backend_label }}
              </span>
            </div>
            <div class="text-[10.5px] text-[var(--text-muted)] mt-0.5 leading-snug line-clamp-2">
              {{ opt.summary }}
            </div>
          </div>
          <Check v-if="selectedEngine === opt.id" class="w-3.5 h-3.5 shrink-0 mt-0.5" />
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
