<script setup lang="ts">
import { onMounted, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  Play,
  Pause,
  Volume2,
  VolumeX,
  MessageSquareText,
  Maximize2,
  PictureInPicture2,
  TvMinimal,
  Ratio,
  RotateCw,
  LogOut,
  Check,
} from "lucide-vue-next";
import { api, tauriBridge, waitForBackend } from "../api/client";
import { ASPECT_OPTIONS, type AspectMode } from "../types";
import { initThemeSync } from "../composables/useTheme";

const statsVisible = ref(false);
const paused = ref(false);
const muted = ref(false);
const dmEnabled = ref(true);
const aspectMode = ref<AspectMode>("auto");
const openSeq = ref(0);

function aspectShortLabel(mode: AspectMode): string {
  return ASPECT_OPTIONS.find((a) => a.id === mode)?.short || "自动比例";
}

async function refreshMenuState() {
  try {
    statsVisible.value = await tauriBridge.getStatsMonitorVisible();
    const cfg = await api.getConfig();
    muted.value = cfg.visual.muted;
    dmEnabled.value = cfg.danmaku.enabled;
    aspectMode.value = cfg.visual.aspect_mode || "auto";
  } catch {
    // ignore
  }
}

onMounted(async () => {
  document.documentElement.classList.add("hud-mode");
  initThemeSync();
  if (tauriBridge.isTauri()) {
    await listen("velo://ctx-menu-opened", () => {
      openSeq.value += 1;
      refreshMenuState();
    });
    await listen<boolean>("velo://stats-visible-changed", (ev) => {
      statsVisible.value = Boolean(ev.payload);
    });
  }
  try {
    const info = await waitForBackend();
    await refreshMenuState();
    const ws = new WebSocket(info.wsUrl);
    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(ev.data);
        if (msg.type === "player.telemetry") {
          paused.value = Boolean(msg.data?.paused);
          muted.value = Boolean(msg.data?.muted);
        }
      } catch {
        // ignore
      }
    };
  } catch {
    // ignore
  }
});

async function runAction(action: string) {
  await tauriBridge.hideContextMenu();
  await tauriBridge.dispatchPlayerAction(action);
}
</script>

<template>
  <div class="w-full h-full p-1.5 bg-transparent select-none">
    <div
      :key="openSeq"
      role="menu"
      aria-label="直播间快捷菜单"
      class="menu-pop-enter w-full rounded-2xl bg-[var(--menu-bg)] backdrop-blur-xl p-1.5 text-[12px] text-[var(--text-primary)] space-y-0.5"
      style="box-shadow: var(--menu-shadow);"
    >
      <button
        type="button"
        role="menuitem"
        class="w-full px-2.5 py-2 rounded-xl flex items-center justify-between gap-2 transition-colors cursor-pointer"
        :class="
          statsVisible
            ? 'bg-[var(--accent-soft)] text-[var(--accent)] font-medium'
            : 'hover:bg-[var(--bg-hover)] text-[var(--text-primary)]'
        "
        @click="runAction('toggle_stats')"
      >
        <span class="flex items-center gap-2">
          <Activity class="w-3.5 h-3.5 shrink-0" />
          <span>视频画质监控</span>
        </span>
        <span class="flex items-center gap-1.5">
          <Check v-if="statsVisible" class="w-3.5 h-3.5 text-[var(--accent)]" />
          <kbd class="text-[10px] font-mono-tech text-[var(--text-muted)]">I</kbd>
        </span>
      </button>

      <div class="h-px bg-[var(--border-subtle)] my-1 mx-1.5" />

      <button
        type="button"
        role="menuitem"
        class="w-full px-2.5 py-1.5 rounded-xl hover:bg-[var(--bg-hover)] flex items-center justify-between gap-2 transition-colors cursor-pointer"
        @click="runAction('toggle_pause')"
      >
        <span class="flex items-center gap-2">
          <Play v-if="paused" class="w-3.5 h-3.5 shrink-0 text-[var(--text-secondary)]" />
          <Pause v-else class="w-3.5 h-3.5 shrink-0 text-[var(--text-secondary)]" />
          <span>{{ paused ? "继续播放" : "暂停播放" }}</span>
        </span>
        <kbd class="text-[10px] font-mono-tech text-[var(--text-muted)]">Space</kbd>
      </button>

      <button
        type="button"
        role="menuitem"
        class="w-full px-2.5 py-1.5 rounded-xl hover:bg-[var(--bg-hover)] flex items-center justify-between gap-2 transition-colors cursor-pointer"
        @click="runAction('toggle_mute')"
      >
        <span class="flex items-center gap-2">
          <VolumeX v-if="muted" class="w-3.5 h-3.5 shrink-0 text-[var(--text-secondary)]" />
          <Volume2 v-else class="w-3.5 h-3.5 shrink-0 text-[var(--text-secondary)]" />
          <span>{{ muted ? "取消静音" : "静音" }}</span>
        </span>
        <kbd class="text-[10px] font-mono-tech text-[var(--text-muted)]">M</kbd>
      </button>

      <button
        type="button"
        role="menuitem"
        class="w-full px-2.5 py-1.5 rounded-xl hover:bg-[var(--bg-hover)] flex items-center justify-between gap-2 transition-colors cursor-pointer"
        @click="runAction('toggle_danmaku')"
      >
        <span class="flex items-center gap-2">
          <MessageSquareText class="w-3.5 h-3.5 shrink-0 text-[var(--text-secondary)]" />
          <span>{{ dmEnabled ? "隐藏滚动弹幕" : "显示滚动弹幕" }}</span>
        </span>
        <kbd class="text-[10px] font-mono-tech text-[var(--text-muted)]">D</kbd>
      </button>

      <button
        type="button"
        role="menuitem"
        class="w-full px-2.5 py-1.5 rounded-xl hover:bg-[var(--bg-hover)] flex items-center justify-between gap-2 transition-colors cursor-pointer"
        @click="runAction('cycle_aspect')"
      >
        <span class="flex items-center gap-2">
          <Ratio class="w-3.5 h-3.5 shrink-0 text-[var(--text-secondary)]" />
          <span>画面比例</span>
        </span>
        <span class="text-[10.5px] font-medium text-[var(--accent)]">{{ aspectShortLabel(aspectMode) }}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        class="w-full px-2.5 py-1.5 rounded-xl hover:bg-[var(--bg-hover)] flex items-center justify-between gap-2 transition-colors cursor-pointer"
        @click="runAction('toggle_window_fs')"
      >
        <span class="flex items-center gap-2">
          <TvMinimal class="w-3.5 h-3.5 shrink-0 text-[var(--text-secondary)]" />
          <span>窗口全屏 / 恢复</span>
        </span>
        <kbd class="text-[10px] font-mono-tech text-[var(--text-muted)]">T</kbd>
      </button>

      <button
        type="button"
        role="menuitem"
        class="w-full px-2.5 py-1.5 rounded-xl hover:bg-[var(--bg-hover)] flex items-center justify-between gap-2 transition-colors cursor-pointer"
        @click="runAction('toggle_mini')"
      >
        <span class="flex items-center gap-2">
          <PictureInPicture2 class="w-3.5 h-3.5 shrink-0 text-[var(--text-secondary)]" />
          <span>小窗播放 / 恢复窗口</span>
        </span>
        <kbd class="text-[10px] font-mono-tech text-[var(--text-muted)]">P</kbd>
      </button>

      <button
        type="button"
        role="menuitem"
        class="w-full px-2.5 py-1.5 rounded-xl hover:bg-[var(--bg-hover)] flex items-center justify-between gap-2 transition-colors cursor-pointer"
        @click="runAction('toggle_fullscreen')"
      >
        <span class="flex items-center gap-2">
          <Maximize2 class="w-3.5 h-3.5 shrink-0 text-[var(--text-secondary)]" />
          <span>切换全屏</span>
        </span>
        <kbd class="text-[10px] font-mono-tech text-[var(--text-muted)]">F</kbd>
      </button>

      <div class="h-px bg-[var(--border-subtle)] my-1 mx-1.5" />

      <button
        type="button"
        role="menuitem"
        class="w-full px-2.5 py-1.5 rounded-xl hover:bg-[var(--bg-hover)] flex items-center gap-2 transition-colors cursor-pointer"
        @click="runAction('reload_stream')"
      >
        <RotateCw class="w-3.5 h-3.5 shrink-0 text-[var(--text-secondary)]" />
        <span>重新拉流刷新</span>
      </button>

      <button
        type="button"
        role="menuitem"
        class="w-full px-2.5 py-1.5 rounded-xl hover:bg-red-500/15 text-red-500 flex items-center gap-2 transition-colors cursor-pointer"
        @click="runAction('stop_and_home')"
      >
        <LogOut class="w-3.5 h-3.5 shrink-0" />
        <span>关闭直播间并返回首页</span>
      </button>
    </div>
  </div>
</template>
