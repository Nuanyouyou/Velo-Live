<script setup lang="ts">
import { computed, onMounted, onBeforeUnmount, ref, watch, nextTick } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { Loader2, AlertCircle, RotateCw, KeyRound } from "lucide-vue-next";
import { useAppStore } from "../stores/app";
import { tauriBridge } from "../api/client";

const store = useAppStore();
const viewportEl = ref<HTMLElement | null>(null);
let observer: ResizeObserver | null = null;
let syncRaf: number | null = null;
let unlistenResizeSettled: UnlistenFn | null = null;
let inFlight = false;
let pendingSync = false;
let lastSentKey = "";

const isAuthRelatedError = computed(() => {
  const msg = store.statusMessage || "";
  return /cookie|登录|过期|签名|鉴权|902/i.test(msg);
});

async function openAuthFix() {
  const plat = store.currentRoom?.platform || store.lastAttemptedRoom?.platform;
  if (tauriBridge.isTauri() && (plat === "douyu" || plat === "bilibili")) {
    await tauriBridge.showAuthDialog(
      plat,
      "best",
      plat === "douyu" ? "更新斗鱼 Cookie 以恢复原画拉流" : "重新登录 B站账号"
    );
  } else {
    store.setActivePage("settings");
  }
}

function shouldShowNativeMpv(): boolean {
  if (store.activePage !== "live") return false;
  return ["starting", "compiling_trt", "playing"].includes(store.playerState);
}

async function syncBounds(force = false) {
  if (store.isFullscreen || store.isMiniMode || store.isWindowFullscreen) return;
  if (inFlight) {
    pendingSync = true;
    return;
  }
  const el = viewportEl.value;
  if (!el || !shouldShowNativeMpv()) {
    const hideKey = "0,0,0,0,0";
    if (!force && lastSentKey === hideKey) return;
    lastSentKey = hideKey;
    inFlight = true;
    try {
      await tauriBridge.setViewportBounds(0, 0, 0, 0, false);
    } finally {
      inFlight = false;
      if (pendingSync) {
        pendingSync = false;
        scheduleSync();
      }
    }
    return;
  }

  const rect = el.getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  const x = Math.round(rect.left * dpr);
  const y = Math.round(rect.top * dpr);
  const w = Math.round(rect.width * dpr);
  const h = Math.round(rect.height * dpr);
  const vis = rect.width > 8 && rect.height > 8;
  const key = `${x},${y},${w},${h},${vis ? 1 : 0}`;
  if (!force && key === lastSentKey) return;
  lastSentKey = key;

  inFlight = true;
  try {
    await tauriBridge.setViewportBounds(x, y, w, h, vis);
  } finally {
    inFlight = false;
    if (pendingSync) {
      pendingSync = false;
      scheduleSync();
    }
  }
}

function scheduleSync(force = false) {
  if (syncRaf !== null) cancelAnimationFrame(syncRaf);
  syncRaf = requestAnimationFrame(() => {
    syncRaf = null;
    syncBounds(force);
  });
}

onMounted(async () => {
  if (viewportEl.value) {
    observer = new ResizeObserver(() => scheduleSync(false));
    observer.observe(viewportEl.value);
  }
  if (tauriBridge.isTauri()) {
    unlistenResizeSettled = await listen("velo://resize-settled", () => {
      scheduleSync(true);
    });
  }
  scheduleSync(true);
});

onBeforeUnmount(() => {
  if (observer) observer.disconnect();
  if (syncRaf !== null) cancelAnimationFrame(syncRaf);
  if (unlistenResizeSettled) unlistenResizeSettled();
  tauriBridge.setViewportBounds(0, 0, 0, 0, false);
});

watch(
  () => [
    store.activePage,
    store.playerState,
    store.drawerOpen,
    store.leftRailCollapsed,
    store.theaterMode,
    store.isFullscreen,
    store.isWindowFullscreen,
    store.isMiniMode,
  ],
  async () => {
    if (store.isFullscreen || store.isMiniMode || store.isWindowFullscreen) return;
    if (store.activePage !== "live") {
      lastSentKey = "0,0,0,0,0";
      await tauriBridge.setViewportBounds(0, 0, 0, 0, false);
      return;
    }
    await nextTick();
    scheduleSync(true);
    window.setTimeout(() => {
      if (
        !store.isFullscreen &&
        !store.isMiniMode &&
        !store.isWindowFullscreen &&
        store.activePage === "live"
      ) {
        scheduleSync(true);
      }
    }, 270);
  }
);
</script>

<template>
  <!-- 媒体画布独立强制深色影院舞台 -->
  <div
    ref="viewportEl"
    id="mpv-viewport"
    class="cinema-surface relative flex-1 overflow-hidden flex items-center justify-center"
  >
    <div
      v-if="store.playerState === 'idle'"
      class="flex flex-col items-center text-center px-6 max-w-xs"
    >
      <p class="font-display text-[15px] font-medium text-zinc-200 mb-1.5">没有正在播放的直播间</p>
      <p class="text-[12px] text-zinc-500 leading-relaxed mb-5">
        在顶部搜索框输入房间号或粘贴 虎牙 / 斗鱼 / B站 链接，或回到「首页」浏览我的关注与直播广场。
      </p>
      <button
        type="button"
        class="px-4 py-1.5 rounded-full bg-[var(--accent)] hover:bg-[var(--accent-hover)] active:scale-[0.97] text-[var(--accent-fg)] font-semibold text-[12px] transition-all cursor-pointer"
        @click="store.setActivePage('home')"
      >
        前往首页
      </button>
    </div>

    <div
      v-else-if="store.playerState === 'resolving'"
      class="flex flex-col items-center gap-2.5 text-center px-6"
    >
      <Loader2 class="w-6 h-6 text-[#e59a4b] animate-spin" />
      <p class="text-xs text-[#d9d2c7]">{{ store.statusMessage || "正在获取直播流..." }}</p>
    </div>

    <div
      v-else-if="store.playerState === 'offline' || store.playerState === 'error'"
      class="flex flex-col items-center text-center px-6 max-w-md"
    >
      <AlertCircle class="w-7 h-7 text-[#8e857a] mb-2.5" />
      <p class="text-xs text-[#d9d2c7] mb-4 leading-relaxed">{{ store.statusMessage }}</p>
      <div class="flex items-center gap-2.5">
        <button
          type="button"
          class="px-4 py-1.5 rounded-full bg-[#e59a4b] hover:bg-[#eea85e] active:scale-[0.97] text-[#19130c] font-semibold text-xs transition-all cursor-pointer"
          @click="store.stopRoom(true)"
        >
          返回首页
        </button>
        <button
          v-if="store.currentRoom || store.lastAttemptedRoom"
          type="button"
          class="px-3.5 py-1.5 rounded-full bg-white/[0.1] hover:bg-white/[0.16] active:scale-[0.97] text-[#f4f0e8] text-xs flex items-center gap-1.5 transition-all cursor-pointer"
          @click="
            store.openRoom(
              (store.currentRoom || store.lastAttemptedRoom)!.room_id,
              undefined,
              (store.currentRoom || store.lastAttemptedRoom)!.platform
            )
          "
        >
          <RotateCw class="w-3.5 h-3.5" />
          重试
        </button>
        <button
          v-if="isAuthRelatedError"
          type="button"
          class="px-3.5 py-1.5 rounded-full bg-[#e59a4b]/20 hover:bg-[#e59a4b]/30 border border-[#e59a4b]/40 active:scale-[0.97] text-[#f4d4a8] text-xs flex items-center gap-1.5 transition-all cursor-pointer"
          @click="openAuthFix"
        >
          <KeyRound class="w-3.5 h-3.5" />
          <span>更新凭据 / Cookie</span>
        </button>
      </div>
    </div>

    <div v-else class="flex flex-col items-center gap-2 text-[#a69d91] text-xs">
      <Loader2 class="w-5 h-5 animate-spin text-[#e59a4b]" />
      <span>{{ store.statusMessage || "正在启动播放器..." }}</span>
    </div>
  </div>
</template>
