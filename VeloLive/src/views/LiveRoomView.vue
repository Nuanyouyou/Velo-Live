<script setup lang="ts">
import { computed, onUnmounted, ref } from "vue";
import { Loader2, ChevronLeft, PanelRightClose, PanelRightOpen } from "lucide-vue-next";
import { useAppStore } from "../stores/app";
import { tauriBridge } from "../api/client";
import { PLATFORM_META } from "../types";
import PlatformIcon from "../components/PlatformIcon.vue";
import PlayerViewport from "../components/PlayerViewport.vue";
import PlayerControls from "../components/PlayerControls.vue";
import LiveDrawer from "../components/LiveDrawer.vue";

const store = useAppStore();
const heartAnim = ref<"like" | "unlike" | null>(null);
let heartAnimTimer: number | null = null;

function onToggleFavorite() {
  const willFollow = !store.isFavorited;
  store.toggleFavoriteCurrent();
  heartAnim.value = willFollow ? "like" : "unlike";
  if (heartAnimTimer !== null) window.clearTimeout(heartAnimTimer);
  heartAnimTimer = window.setTimeout(() => {
    heartAnim.value = null;
    heartAnimTimer = null;
  }, 560);
}

onUnmounted(() => {
  if (heartAnimTimer !== null) {
    window.clearTimeout(heartAnimTimer);
    heartAnimTimer = null;
  }
});

const techReadout = computed(() => {
  if (!["playing", "starting", "compiling_trt"].includes(store.playerState)) return "";
  const t = store.telemetry;
  if (!t.out_fps || t.out_fps < 1) return "";
  const parts: string[] = [];
  if (t.height) parts.push(`${t.height}p`);
  if (t.src_fps > 1) {
    parts.push(`${Math.round(t.src_fps)}→${Math.round(t.out_fps)}fps`);
  } else {
    parts.push(`${Math.round(t.out_fps)}fps`);
  }
  if (t.bitrate_mbps > 0) parts.push(`${t.bitrate_mbps.toFixed(1)} Mbps`);
  return parts.join(" · ");
});

function onRoomContextMenu(e: MouseEvent) {
  if (!store.currentRoom) return;
  const dpr = window.devicePixelRatio || 1;
  tauriBridge.showContextMenu(e.screenX * dpr, e.screenY * dpr);
}
</script>

<template>
  <div
    class="theme-surface flex-1 flex overflow-hidden min-w-0 bg-[var(--bg-canvas)]"
    @contextmenu.prevent="onRoomContextMenu"
  >
    <div class="flex-1 flex flex-col min-w-0 overflow-hidden">
      <!-- 方案 B 第二层柔和影院房头条（与顶部 TitleBar 构成优雅双层顶栏） -->
      <div
        v-show="!store.isFullscreen && !store.isMiniMode && !store.isWindowFullscreen"
        class="theme-surface h-[54px] shrink-0 bg-[var(--bg-canvas)] border-b border-[var(--border-subtle)] px-3.5 lg:px-5 flex items-center justify-between gap-2.5 lg:gap-4 overflow-hidden"
      >
        <div class="flex items-center gap-3 min-w-0">
          <button
            type="button"
            title="退出当前直播间并返回首页"
            class="h-[30px] pl-1.5 pr-3 rounded-full hover:bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] text-[12.5px] font-medium inline-flex items-center gap-1 transition-colors shrink-0 cursor-pointer"
            @click="store.stopRoom(true)"
          >
            <ChevronLeft class="w-4 h-4" />
            <span>返回</span>
          </button>

          <span class="w-px h-4 bg-[var(--border-strong)] shrink-0" aria-hidden="true" />

          <img
            v-if="store.currentRoom?.avatar"
            :src="store.currentRoom.avatar"
            alt=""
            class="w-[34px] h-[34px] rounded-full object-cover shrink-0 bg-[var(--bg-surface-alt)] ring-1 ring-[var(--border-subtle)]"
            referrerpolicy="no-referrer"
          />
          <div
            v-else-if="store.currentRoom"
            class="w-[34px] h-[34px] rounded-full bg-[var(--accent-soft)] text-[var(--accent-text)] text-xs font-bold flex items-center justify-center shrink-0"
          >
            {{ store.currentRoom.streamer.slice(0, 1) }}
          </div>

          <div class="min-w-0 flex flex-col gap-0.5">
            <div class="flex items-center gap-2 min-w-0">
              <span
                v-if="store.currentRoom"
                class="text-[14px] font-bold text-[var(--text-primary)] tracking-[-0.01em] max-w-[220px] truncate"
              >
                {{ store.currentRoom.streamer }}
              </span>
              <span
                v-else
                class="text-[13.5px] font-semibold text-[var(--text-secondary)]"
              >
                未在播放
              </span>
              <PlatformIcon
                v-if="store.currentRoom"
                :platform="store.currentRoom.platform"
                :size="14"
                :title="PLATFORM_META[store.currentRoom.platform]?.name"
                class="shrink-0"
              />
              <span
                v-if="store.currentRoom"
                class="px-1.5 py-[1px] rounded-md bg-[var(--bg-surface-alt)] text-[11px] font-mono-tech text-[var(--text-muted)] shrink-0"
              >
                #{{ store.currentRoom.room_id }}
              </span>
            </div>
            <p
              v-if="store.currentRoom?.title"
              class="text-[12px] text-[var(--text-secondary)] truncate m-0 leading-tight"
              :title="store.currentRoom.title"
            >
              {{ store.currentRoom.title }}
            </p>
          </div>
        </div>

        <div class="flex items-center gap-2 shrink-0">
          <button
            v-if="store.isRecording"
            type="button"
            :title="`正在无损录屏：${store.recordingPath || ''}（点击停止录制）`"
            class="velo-press px-2.5 h-7 rounded-full bg-red-500/15 hover:bg-red-500/25 border border-red-500/35 text-red-500 text-[11.5px] font-semibold inline-flex items-center gap-1.5 transition-colors cursor-pointer"
            @click="store.toggleRecording()"
          >
            <span class="w-2 h-2 rounded-full bg-red-500 animate-pulse shrink-0" />
            <span>录制中</span>
          </button>

          <div
            v-if="store.playerState === 'compiling_trt' || store.playerState === 'starting'"
            class="px-3 h-7 rounded-full bg-[var(--accent-soft)] text-[11.5px] text-[var(--accent-text)] font-medium flex items-center gap-1.5"
          >
            <Loader2 class="w-3 h-3 animate-spin" />
            <span>{{ store.playerState === "compiling_trt" ? "补帧初始化中" : "加载画面中" }}</span>
          </div>

          <div
            v-else-if="store.currentRoom && store.playerState === 'offline'"
            class="px-2.5 h-7 rounded-full bg-rose-500/12 text-rose-500 text-[11.5px] font-medium inline-flex items-center gap-1.5 shrink-0"
          >
            <span class="w-1.5 h-1.5 rounded-full bg-rose-500 shrink-0" />
            <span>暂未开播</span>
          </div>

          <button
            v-else-if="techReadout"
            type="button"
            title="点击或右键画面查看实时视频画质监控 (I)"
            class="velo-press px-3 h-7 rounded-full text-[11.5px] font-mono-tech font-medium flex items-center gap-1.5 transition-all cursor-pointer border"
            :class="
              store.statsMonitorVisible
                ? 'bg-[var(--accent)] border-transparent text-[var(--accent-fg)]'
                : 'bg-[var(--accent-soft)] border-transparent text-[var(--accent-text)] hover:border-[var(--accent-border)]'
            "
            @click="store.toggleStatsMonitor()"
          >
            <span
              class="w-1.5 h-1.5 rounded-full shrink-0"
              :class="store.statsMonitorVisible ? 'bg-current' : 'bg-[var(--accent)]'"
            />
            <span>{{ techReadout }}</span>
          </button>

          <button
            v-if="store.currentRoom"
            type="button"
            :title="store.isFavorited ? '取消关注' : '关注主播'"
            :aria-label="store.isFavorited ? '取消关注' : '关注主播'"
            :aria-pressed="store.isFavorited"
            class="velo-press relative h-7 px-3 rounded-full text-[12px] font-medium transition-all cursor-pointer inline-flex items-center gap-1.5"
            :class="
              store.isFavorited
                ? 'bg-[var(--heart-soft)] text-[var(--heart)]'
                : 'bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] hover:text-[var(--heart)]'
            "
            @click="onToggleFavorite"
          >
            <span v-if="heartAnim === 'like'" class="velo-fav-heart-ring" />
            <svg
              viewBox="0 0 24 24"
              width="14"
              height="14"
              aria-hidden="true"
              class="relative z-10 transition-colors duration-200"
              :class="{
                'velo-fav-heart-like': heartAnim === 'like',
                'velo-fav-heart-unlike': heartAnim === 'unlike',
              }"
            >
              <path
                d="M12 20.6C11.68 20.6 11.37 20.49 11.12 20.28C9.04 18.54 3 13.78 3 8.82C3 5.82 5.34 3.5 8.26 3.5C9.88 3.5 11.36 4.24 12 5.42C12.64 4.24 14.12 3.5 15.74 3.5C18.66 3.5 21 5.82 21 8.82C21 13.78 14.96 18.54 12.88 20.28C12.63 20.49 12.32 20.6 12 20.6Z"
                :fill="store.isFavorited ? 'currentColor' : 'none'"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
            <span>{{ store.isFavorited ? "已关注" : "关注" }}</span>
          </button>

          <button
            type="button"
            :title="store.drawerOpen ? '收起右侧互动栏' : '展开右侧互动栏'"
            aria-label="收起或展开右侧栏"
            class="w-7 h-7 rounded-lg hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] inline-flex items-center justify-center transition-colors cursor-pointer"
            @click="store.drawerOpen = !store.drawerOpen"
          >
            <PanelRightClose v-if="store.drawerOpen" class="w-4 h-4" />
            <PanelRightOpen v-else class="w-4 h-4" />
          </button>
        </div>
      </div>

      <!-- 纯净影院舞台容器：MPV Win32 子窗口严格绑定 #mpv-viewport，零遮挡 -->
      <div
        class="flex-1 min-h-0 flex flex-col"
        :class="
          store.isFullscreen || store.isMiniMode || store.isWindowFullscreen
            ? ''
            : 'bg-[var(--bg-canvas)] px-3 pt-2.5 pb-0'
        "
      >
        <div
          class="flex-1 min-h-0 flex flex-col overflow-hidden"
          :class="
            store.isFullscreen || store.isMiniMode || store.isWindowFullscreen
              ? ''
              : 'rounded-[14px] ring-1 ring-[var(--border-subtle)]'
          "
        >
          <PlayerViewport />
        </div>
      </div>

      <PlayerControls />
    </div>

    <LiveDrawer />
  </div>
</template>
