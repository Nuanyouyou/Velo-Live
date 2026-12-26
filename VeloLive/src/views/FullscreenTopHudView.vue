<script setup lang="ts">
import { onMounted, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import { Minus, Minimize2, Maximize2, X } from "lucide-vue-next";
import { api, tauriBridge, waitForBackend } from "../api/client";
import { initThemeSync } from "../composables/useTheme";
import type { PlayerTelemetry } from "../types";

const title = ref("流帧直播 · Velo Live");
const streamer = ref("");
const roomId = ref("");
const stats = ref("");
const inWindowFs = ref(false);

async function refreshRoom() {
  try {
    const st = await api.getPlayerStatus();
    if (st.title) title.value = st.title;
    streamer.value = st.streamer || "";
    roomId.value = st.room_id || "";
  } catch {
    // ignore
  }
}

onMounted(async () => {
  document.documentElement.classList.add("hud-mode");
  initThemeSync();
  if (tauriBridge.isTauri()) {
    inWindowFs.value = await tauriBridge.getWindowFullscreen();
    await listen<boolean>("velo://window-fs-changed", (ev) => {
      inWindowFs.value = Boolean(ev.payload);
    });
    await listen<boolean>("liveflow://fullscreen-changed", (ev) => {
      if (ev.payload) inWindowFs.value = false;
    });
  }
  try {
    const info = await waitForBackend();
    await refreshRoom();

    const ws = new WebSocket(info.wsUrl);
    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(ev.data);
        if (msg.type === "player.telemetry") {
          const t = msg.data as PlayerTelemetry;
          if (t.out_fps > 1) {
            const br = t.bitrate_mbps > 0 ? ` · ${t.bitrate_mbps.toFixed(1)} Mbps` : "";
            stats.value = `${t.height}p · ${Math.round(t.src_fps)}→${Math.round(t.out_fps)} fps${br}`;
          }
        } else if (msg.type === "player.state" && msg.data?.state === "playing") {
          refreshRoom();
        }
      } catch {
        // ignore
      }
    };
  } catch {
    // ignore
  }
});

function onHeaderMouseDown(e: MouseEvent) {
  if (e.button === 0 && inWindowFs.value) {
    tauriBridge.startMainDrag();
  }
}

async function minimizeApp() {
  await tauriBridge.minimizeMainApp();
}

async function exitCurrentFullscreen() {
  if (inWindowFs.value) {
    await tauriBridge.setWindowFullscreen(false);
  } else {
    await tauriBridge.setFullscreen(false);
  }
}

async function enterOsFullscreen() {
  await tauriBridge.setFullscreen(true);
}

async function closeApp() {
  try {
    const cfg = await api.getConfig();
    if (cfg.close_behavior === "exit") {
      await tauriBridge.closeApp();
      return;
    }
    if (cfg.close_behavior === "minimize") {
      await tauriBridge.minimizeMainApp();
      return;
    }
  } catch {
    // ignore
  }
  await tauriBridge.showCloseDialog();
}
</script>

<template>
  <div
    class="w-full h-full px-5 flex items-center justify-between gap-4 select-none text-[var(--text-primary)]"
    :class="inWindowFs ? 'cursor-move' : ''"
    style="background: linear-gradient(to bottom, var(--hud-top-from), var(--hud-top-via), transparent);"
    @mousedown.self="onHeaderMouseDown"
  >
    <div class="flex items-center gap-2.5 min-w-0 pointer-events-none">
      <span
        v-if="inWindowFs"
        class="px-1.5 py-[1px] rounded bg-[var(--accent-soft)] border border-[var(--accent-border)] text-[10px] font-medium text-[var(--accent)] shrink-0"
      >
        窗口全屏
      </span>
      <span class="text-[12.5px] font-medium text-[var(--text-secondary)] truncate">{{ title }}</span>
      <span
        v-if="streamer"
        class="w-px h-3 bg-[var(--border-strong)] shrink-0"
        aria-hidden="true"
      />
      <span v-if="streamer" class="inline-flex items-baseline gap-1.5 shrink-0">
        <span class="text-[13.5px] font-semibold text-[var(--text-primary)]">{{ streamer }}</span>
        <span v-if="roomId" class="text-[11px] font-mono-tech text-[var(--text-muted)]">{{ roomId }}</span>
      </span>
    </div>

    <div class="flex items-center gap-1.5 shrink-0">
      <span v-if="stats" class="text-[11px] font-mono-tech text-[var(--text-secondary)] mr-2 hidden sm:inline">{{ stats }}</span>

      <button
        type="button"
        title="最小化"
        class="w-8 h-7 rounded-lg hover:bg-[var(--hud-btn-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center transition-colors cursor-pointer"
        @click.stop="minimizeApp"
      >
        <Minus class="w-3.5 h-3.5" />
      </button>
      <button
        v-if="inWindowFs"
        type="button"
        title="切换屏幕全屏 (F)"
        class="w-8 h-7 rounded-lg hover:bg-[var(--hud-btn-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center transition-colors cursor-pointer"
        @click.stop="enterOsFullscreen"
      >
        <Maximize2 class="w-3.5 h-3.5" />
      </button>
      <button
        type="button"
        :title="inWindowFs ? '退出窗口全屏 (T / ESC)' : '退出全屏 (F / ESC)'"
        class="w-8 h-7 rounded-lg hover:bg-[var(--hud-btn-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center transition-colors cursor-pointer"
        @click.stop="exitCurrentFullscreen"
      >
        <Minimize2 class="w-3.5 h-3.5" />
      </button>
      <button
        type="button"
        title="关闭软件"
        class="w-8 h-7 rounded-lg hover:bg-red-500 text-[var(--text-secondary)] hover:text-white flex items-center justify-center transition-colors cursor-pointer"
        @click.stop="closeApp"
      >
        <X class="w-4 h-4" />
      </button>
    </div>
  </div>
</template>
